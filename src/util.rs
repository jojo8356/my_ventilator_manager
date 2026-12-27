//! Utilitaires système : lecture/écriture sysfs & procfs, conversions, verrous tolérants.
//!
//! Toutes les entrées/sorties « matériel » du projet passent par ici afin de garder
//! un seul endroit où se trouve le `unsafe` et la gestion d'erreurs de fichier.

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use anyhow::{Context, Result};

extern "C" {
    fn geteuid() -> u32;
}

/// Vrai si le processus tourne avec les privilèges root (nécessaire pour écrire
/// dans `/sys/class/hwmon/*/pwm*` ou `/proc/acpi/ibm/fan`).
///
/// Seule dérogation à `#![deny(unsafe_code)]` avec [`crate::signals::install`] :
/// `geteuid` est un appel système trivial, sans pointeur, qui ne peut pas
/// échouer ni invalider de mémoire.
#[allow(unsafe_code)]
pub fn is_root() -> bool {
    // `geteuid` est trivial, sans allocation, et ne peut pas échouer.
    unsafe { geteuid() == 0 }
}

/// Lit un fichier texte et renvoie son contenu « trimé ».
pub fn read_trimmed<P: AsRef<Path>>(path: P) -> Result<String> {
    let p = path.as_ref();
    let raw = fs::read_to_string(p).with_context(|| format!("lecture de {}", p.display()))?;
    Ok(raw.trim().to_string())
}

/// Comme [`read_trimmed`] mais renvoie `None` au lieu d'une erreur.
pub fn read_opt<P: AsRef<Path>>(path: P) -> Option<String> {
    fs::read_to_string(path.as_ref())
        .ok()
        .map(|s| s.trim().to_string())
}

/// Lit un entier (premier champ) dans un fichier sysfs/procfs.
pub fn read_i64_opt<P: AsRef<Path>>(path: P) -> Option<i64> {
    let s = read_opt(path)?;
    s.split_whitespace().next()?.parse::<i64>().ok()
}

/// Écrit une valeur dans un attribut sysfs/procfs.
///
/// Ouverture en écriture seule, sans `truncate` ni `seek` : c'est le mode attendu
/// par les pseudo-fichiers du noyau (un seul `write(2)` complet).
pub fn write_value<P: AsRef<Path>>(path: P, value: &str) -> Result<()> {
    let p = path.as_ref();
    let mut f = fs::OpenOptions::new()
        .write(true)
        .open(p)
        .with_context(|| format!("ouverture en écriture de {}", p.display()))?;
    f.write_all(value.as_bytes())
        .with_context(|| format!("écriture de {:?} dans {}", value, p.display()))?;
    // `flush` sur un attribut sysfs ne fait rien d'utile, mais ne casse rien non plus.
    let _ = f.flush();
    Ok(())
}

/// Développe un `~` initial en utilisant `$HOME`.
pub fn expand_tilde<P: AsRef<Path>>(path: P) -> PathBuf {
    let p = path.as_ref();
    let s = p.to_string_lossy();
    if s == "~" {
        return home_dir().unwrap_or_else(|| PathBuf::from("."));
    }
    if let Some(rest) = s.strip_prefix("~/") {
        if let Some(home) = home_dir() {
            return home.join(rest);
        }
    }
    p.to_path_buf()
}

pub fn home_dir() -> Option<PathBuf> {
    std::env::var_os("HOME").map(PathBuf::from)
}

/// Borne un flottant dans `[lo, hi]` sans paniquer si les bornes sont inversées.
pub fn clamp_f32(v: f32, lo: f32, hi: f32) -> f32 {
    let (lo, hi) = if lo <= hi { (lo, hi) } else { (hi, lo) };
    v.max(lo).min(hi)
}

/// Borne une valeur PWM dans `[0, 255]` (l'échelle hwmon standard).
pub fn clamp_pwm(v: i32) -> u8 {
    v.clamp(0, 255) as u8
}

/// Formate une durée en millisecondes façon `1h02m03s`.
pub fn human_ms(ms: u64) -> String {
    let total_s = ms / 1000;
    let h = total_s / 3600;
    let m = (total_s % 3600) / 60;
    let s = total_s % 60;
    if h > 0 {
        format!("{h}h{m:02}m{s:02}s")
    } else if m > 0 {
        format!("{m}m{s:02}s")
    } else if ms >= 1000 {
        format!("{s}s")
    } else {
        format!("{ms}ms")
    }
}

/// Verrou qui ignore l'empoisonnement (`poisoning`) : un thread de contrôle qui
/// panique ne doit jamais empêcher les autres de remettre le ventilateur en
/// mode automatique.
pub fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    match m.lock() {
        Ok(g) => g,
        Err(poisoned) => poisoned.into_inner(),
    }
}

/// `Condvar::wait_timeout` qui ignore lui aussi l'empoisonnement.
pub fn wait_timeout<'a, T>(
    cv: &Condvar,
    guard: MutexGuard<'a, T>,
    d: Duration,
) -> MutexGuard<'a, T> {
    match cv.wait_timeout(guard, d) {
        Ok((g, _)) => g,
        Err(poisoned) => poisoned.into_inner().0,
    }
}

/// Espace de noms de temps : on mesure tout depuis le démarrage du processus.
pub fn now_ms(start: Instant) -> u64 {
    start.elapsed().as_millis() as u64
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn human_ms_formats() {
        assert_eq!(human_ms(500), "500ms");
        assert_eq!(human_ms(2500), "2s");
        assert_eq!(human_ms(65_000), "1m05s");
        assert_eq!(human_ms(3_725_000), "1h02m05s");
    }

    #[test]
    fn clamp_pwm_bounds() {
        assert_eq!(clamp_pwm(-5), 0);
        assert_eq!(clamp_pwm(300), 255);
        assert_eq!(clamp_pwm(73), 73);
    }

    #[test]
    fn clamp_f32_reversed_bounds() {
        assert_eq!(clamp_f32(50.0, 60.0, 40.0), 50.0);
        assert_eq!(clamp_f32(30.0, 60.0, 40.0), 40.0);
    }
}
