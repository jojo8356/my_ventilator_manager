//! Backends matériels : un objet par ventilateur physique.
//!
//! Trois implémentations, un seul contrat ([`FanBackend`]) :
//!
//! 1. [`TpacpiFan`] — interface historique `thinkpad_acpi`, `/proc/acpi/ibm/fan`.
//!    C'est la plus fidèle sur ThinkPad : on écrit des **crans** 0..7, le noyau
//!    refuse ce qui n'existe pas, et un watchdog matériel est disponible.
//! 2. [`HwmonFan`] — interface `hwmon` générique (`pwmN`, `pwmN_enable`,
//!    `fanN_input`), celle utilisée par `fancontrol`. Fonctionne sur les
//!    ThinkPad récents (puce `thinkpad`) comme sur les cartes mères de bureau.
//! 3. [`MockFan`] — ventilateur simulé (`--simulate`).
//!
//! Toutes les écritures sont des `write(2)` uniques sur un pseudo-fichier, donc
//! les erreurs (`EPERM`, `EINVAL`, `EIO`) doivent être remontées à l'appelant :
//! le superviseur s'en sert pour décider d'un redémarrage ou d'un retour au mode
//! automatique.

use std::path::{Path, PathBuf};

use anyhow::{bail, Context, Result};

use crate::curve;
use crate::mock;
use crate::util;

/// Mode de fonctionnement courant d'un ventilateur.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FanMode {
    /// Piloté par le BIOS / l'EC.
    Auto,
    /// Piloté par logiciel (c'est nous).
    Manual,
    /// Plein régime non régulé (`level full-speed`).
    FullSpeed,
    Unknown,
}

impl FanMode {
    pub fn label(&self) -> &'static str {
        match self {
            FanMode::Auto => "auto",
            FanMode::Manual => "manuel",
            FanMode::FullSpeed => "plein-régime",
            FanMode::Unknown => "inconnu",
        }
    }

    pub fn code(&self) -> u8 {
        match self {
            FanMode::Auto => 0,
            FanMode::Manual => 1,
            FanMode::FullSpeed => 2,
            FanMode::Unknown => 3,
        }
    }
}

/// Capacités déclarées par un backend.
#[derive(Clone, Copy, Debug)]
pub struct Caps {
    /// Valeur PWM maximale réellement supportée.
    pub max_pwm: u8,
    /// Nombre de crans matériels (8 sur un ThinkPad), `None` si continu.
    pub level_count: Option<u8>,
    pub supports_auto: bool,
    pub supports_watchdog: bool,
    pub supports_full_speed: bool,
}

impl Default for Caps {
    fn default() -> Self {
        Self {
            max_pwm: 255,
            level_count: None,
            supports_auto: true,
            supports_watchdog: false,
            supports_full_speed: false,
        }
    }
}

/// Contrat commun à tous les ventilateurs.
///
/// `Send` est requis : chaque backend vit dans un thread d'actionneur dédié.
pub trait FanBackend: Send {
    /// Identifiant stable (`thinkpad:tpacpi`, `thinkpad:pwm1`, `mock:cpu`, …).
    fn id(&self) -> &str;

    /// Pilote noyau d'origine (`thinkpad`, `nct6775`, `mock`, …).
    fn chip(&self) -> &'static str;

    fn caps(&self) -> Caps;

    fn read_rpm(&mut self) -> Result<Option<u32>>;

    fn read_mode(&mut self) -> Result<FanMode>;

    /// Applique une consigne PWM 0..=255 (le backend quantifie si nécessaire).
    fn set_pwm(&mut self, pwm: u8) -> Result<()>;

    /// Rend la main au firmware.
    fn set_auto(&mut self) -> Result<()>;

    /// Plein régime (dernier recours en cas de surchauffe).
    fn set_full_speed(&mut self) -> Result<()> {
        let max = self.caps().max_pwm;
        self.set_pwm(max)
    }

    /// Arme le watchdog matériel (`0` = désarmé). Sans effet si non supporté.
    fn arm_watchdog(&mut self, _secs: u32) -> Result<()> {
        Ok(())
    }

    /// Description lisible pour `list`.
    fn describe(&self) -> String {
        format!("{} [{}]", self.id(), self.chip())
    }
}

// ---------------------------------------------------------------------------
// /proc/acpi/ibm/fan
// ---------------------------------------------------------------------------

/// État décodé de `/proc/acpi/ibm/fan`.
#[derive(Clone, Debug, Default)]
pub struct TpacpiState {
    pub status: String,
    pub speed: Option<u32>,
    pub level: String,
}

impl TpacpiState {
    pub fn mode(&self) -> FanMode {
        match self.level.as_str() {
            "auto" => FanMode::Auto,
            "disengaged" | "full-speed" => FanMode::FullSpeed,
            "" => FanMode::Unknown,
            _ => FanMode::Manual,
        }
    }
}

/// Ventilateur piloté par `thinkpad_acpi` via son interface procfs.
pub struct TpacpiFan {
    id: String,
    path: PathBuf,
}

impl TpacpiFan {
    pub fn new(path: PathBuf) -> Self {
        Self {
            id: "thinkpad:tpacpi".to_string(),
            path,
        }
    }

    pub fn state(&self) -> Result<TpacpiState> {
        let raw = util::read_trimmed(&self.path)?;
        Ok(parse_tpacpi_state(&raw))
    }

    fn write_cmd(&mut self, cmd: &str) -> Result<()> {
        util::write_value(&self.path, cmd)
            .with_context(|| format!("commande « {cmd} » refusée par thinkpad_acpi (fan_control=1 ?)"))
    }
}

/// Décode le contenu de `/proc/acpi/ibm/fan` :
/// ```text
/// status:	enabled
/// speed:	2436
/// level:	auto
/// ```
pub fn parse_tpacpi_state(raw: &str) -> TpacpiState {
    let mut state = TpacpiState::default();
    for line in raw.lines() {
        let Some((key, value)) = line.split_once(':') else {
            continue;
        };
        let key = key.trim();
        let value = value.trim();
        match key {
            "status" => state.status = value.to_string(),
            "speed" => state.speed = value.parse::<u32>().ok(),
            "level" => state.level = value.to_string(),
            _ => {}
        }
    }
    state
}

impl FanBackend for TpacpiFan {
    fn id(&self) -> &str {
        &self.id
    }

    fn chip(&self) -> &'static str {
        "thinkpad"
    }

    fn caps(&self) -> Caps {
        Caps {
            max_pwm: 255,
            level_count: Some(8),
            supports_auto: true,
            supports_watchdog: true,
            supports_full_speed: true,
        }
    }

    fn read_rpm(&mut self) -> Result<Option<u32>> {
        Ok(self.state()?.speed)
    }

    fn read_mode(&mut self) -> Result<FanMode> {
        Ok(self.state()?.mode())
    }

    fn set_pwm(&mut self, pwm: u8) -> Result<()> {
        let level = curve::pwm_to_thinkpad_level(pwm);
        self.write_cmd(&format!("level {level}"))
    }

    fn set_auto(&mut self) -> Result<()> {
        self.write_cmd("level auto")
    }

    fn set_full_speed(&mut self) -> Result<()> {
        self.write_cmd("level full-speed")
    }

    fn arm_watchdog(&mut self, secs: u32) -> Result<()> {
        self.write_cmd(&format!("watchdog {}", secs.min(120)))
    }

    fn describe(&self) -> String {
        format!("{} [thinkpad_acpi, 8 crans, watchdog]", self.id)
    }
}

// ---------------------------------------------------------------------------
// hwmon générique
// ---------------------------------------------------------------------------

/// Ventilateur piloté par un attribut `pwmN` du sous-système hwmon.
pub struct HwmonFan {
    id: String,
    chip: String,
    pwm_path: PathBuf,
    enable_path: Option<PathBuf>,
    rpm_path: Option<PathBuf>,
    max_pwm: u8,
    watchdog_path: Option<PathBuf>,
    is_thinkpad: bool,
}

impl HwmonFan {
    /// `dir` est le dossier `/sys/class/hwmon/hwmonN`, `channel` le numéro du
    /// ventilateur (1 pour `pwm1`, `fan1_input`, …).
    pub fn new(chip: &str, dir: &Path, channel: u8) -> Result<Self> {
        let pwm_path = dir.join(format!("pwm{channel}"));
        if !pwm_path.exists() {
            bail!("{} introuvable", pwm_path.display());
        }
        let enable_path = {
            let p = dir.join(format!("pwm{channel}_enable"));
            if p.exists() {
                Some(p)
            } else {
                None
            }
        };
        let rpm_path = {
            let p = dir.join(format!("fan{channel}_input"));
            if p.exists() {
                Some(p)
            } else {
                None
            }
        };
        let max_pwm = util::read_i64_opt(dir.join(format!("pwm{channel}_max")))
            .map(|v| util::clamp_pwm(v as i32))
            .filter(|v| *v > 0)
            .unwrap_or(255);

        // `fan_watchdog` n'est pas dans le dossier hwmon mais dans l'espace
        // d'attributs du pilote (cf. Documentation/admin-guide/laptops/thinkpad-acpi).
        let watchdog_path = {
            let candidates = [
                dir.join("fan_watchdog"),
                dir.parent()
                    .map(|p| p.join("fan_watchdog"))
                    .unwrap_or_default(),
                PathBuf::from("/sys/devices/platform/thinkpad_hwmon/fan_watchdog"),
            ];
            candidates.into_iter().find(|p| p.exists())
        };

        Ok(Self {
            id: format!("{chip}:pwm{channel}"),
            chip: chip.to_string(),
            pwm_path,
            enable_path,
            rpm_path,
            max_pwm,
            watchdog_path,
            is_thinkpad: chip == "thinkpad",
        })
    }

    fn set_enable(&mut self, value: &str) -> Result<()> {
        match &self.enable_path {
            Some(p) => util::write_value(p, value),
            None => Ok(()),
        }
    }
}

impl FanBackend for HwmonFan {
    fn id(&self) -> &str {
        &self.id
    }

    fn chip(&self) -> &'static str {
        if self.is_thinkpad {
            "thinkpad"
        } else {
            "hwmon"
        }
    }

    fn caps(&self) -> Caps {
        Caps {
            max_pwm: self.max_pwm,
            level_count: if self.is_thinkpad { Some(8) } else { None },
            supports_auto: self.enable_path.is_some(),
            supports_watchdog: self.watchdog_path.is_some(),
            supports_full_speed: self.is_thinkpad,
        }
    }

    fn read_rpm(&mut self) -> Result<Option<u32>> {
        match &self.rpm_path {
            Some(p) => Ok(util::read_i64_opt(p).map(|v| v.max(0) as u32)),
            None => Ok(None),
        }
    }

    fn read_mode(&mut self) -> Result<FanMode> {
        let Some(path) = &self.enable_path else {
            return Ok(FanMode::Manual);
        };
        let raw = util::read_trimmed(path)?;
        Ok(match raw.as_str() {
            "0" => FanMode::FullSpeed,
            "1" => FanMode::Manual,
            "2" => FanMode::Auto,
            _ => FanMode::Unknown,
        })
    }

    fn set_pwm(&mut self, pwm: u8) -> Result<()> {
        // 1 = « manual » : le firmware cesse de moduler le PWM.
        self.set_enable("1")?;
        let clamped = pwm.min(self.max_pwm);
        util::write_value(&self.pwm_path, &clamped.to_string())
            .with_context(|| format!("écriture PWM dans {}", self.pwm_path.display()))
    }

    fn set_auto(&mut self) -> Result<()> {
        if self.enable_path.is_some() {
            self.set_enable("2")
        } else {
            // Pas de pwmN_enable : on ne peut pas rendre la main, on met une
            // consigne prudente plutôt que de laisser un état arbitraire.
            util::write_value(&self.pwm_path, &(self.max_pwm).to_string())
        }
    }

    fn set_full_speed(&mut self) -> Result<()> {
        if self.is_thinkpad && self.enable_path.is_some() {
            // Sur thinkpad-acpi, pwm1_enable=0 == « pwm offline », c'est-à-dire
            // le mode disengaged/full-speed du firmware.
            self.set_enable("0")
        } else {
            self.set_enable("1")?;
            util::write_value(&self.pwm_path, &self.max_pwm.to_string())
        }
    }

    fn arm_watchdog(&mut self, secs: u32) -> Result<()> {
        match &self.watchdog_path {
            Some(p) => util::write_value(p, &secs.min(120).to_string()),
            None => Ok(()),
        }
    }

    fn describe(&self) -> String {
        let mut extra = Vec::new();
        if self.caps().level_count.is_some() {
            extra.push("8 crans".to_string());
        }
        if self.caps().supports_watchdog {
            extra.push("watchdog".to_string());
        }
        if self.rpm_path.is_none() {
            extra.push("pas de tachymètre".to_string());
        }
        if extra.is_empty() {
            format!("{} [hwmon]", self.id)
        } else {
            format!("{} [hwmon, {}]", self.id, extra.join(", "))
        }
    }
}

// ---------------------------------------------------------------------------
// Backend simulé
// ---------------------------------------------------------------------------

/// Ventilateur simulé, adossé au modèle thermique de [`crate::mock`].
pub struct MockFan {
    id: String,
}

impl MockFan {
    pub fn new(channel: u8) -> Self {
        Self {
            id: format!("mock:fan{channel}"),
        }
    }
}

impl FanBackend for MockFan {
    fn id(&self) -> &str {
        &self.id
    }

    fn chip(&self) -> &'static str {
        "mock"
    }

    fn caps(&self) -> Caps {
        Caps {
            max_pwm: 255,
            level_count: Some(8),
            supports_auto: true,
            supports_watchdog: true,
            supports_full_speed: true,
        }
    }

    fn read_rpm(&mut self) -> Result<Option<u32>> {
        Ok(Some(mock::rpm()))
    }

    fn read_mode(&mut self) -> Result<FanMode> {
        Ok(if mock::is_auto() {
            FanMode::Auto
        } else {
            FanMode::Manual
        })
    }

    fn set_pwm(&mut self, pwm: u8) -> Result<()> {
        mock::set_pwm(pwm);
        Ok(())
    }

    fn set_auto(&mut self) -> Result<()> {
        mock::set_auto();
        Ok(())
    }

    fn set_full_speed(&mut self) -> Result<()> {
        mock::set_full_speed();
        Ok(())
    }

    fn arm_watchdog(&mut self, _secs: u32) -> Result<()> {
        Ok(())
    }

    fn describe(&self) -> String {
        format!("{} [simulation]", self.id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_proc_fan_output() {
        let raw = "status:\tenabled\nspeed:\t2436\nlevel:\tauto\ncommands:\tlevel <level>\n";
        let st = parse_tpacpi_state(raw);
        assert_eq!(st.status, "enabled");
        assert_eq!(st.speed, Some(2436));
        assert_eq!(st.mode(), FanMode::Auto);

        let st = parse_tpacpi_state("status:\tenabled\nspeed:\t0\nlevel:\t0\n");
        assert_eq!(st.mode(), FanMode::Manual);

        let st = parse_tpacpi_state("level:\tdisengaged\n");
        assert_eq!(st.mode(), FanMode::FullSpeed);
    }

    #[test]
    fn mode_codes_are_stable() {
        assert_eq!(FanMode::Auto.code(), 0);
        assert_eq!(FanMode::Manual.code(), 1);
        assert_eq!(FanMode::FullSpeed.code(), 2);
    }

    #[test]
    fn mock_backend_roundtrip() {
        mock::reset();
        let mut fan = MockFan::new(1);
        fan.set_pwm(200).expect("pwm");
        assert_eq!(fan.read_mode().expect("mode"), FanMode::Manual);
        fan.set_auto().expect("auto");
        assert_eq!(fan.read_mode().expect("mode"), FanMode::Auto);
        assert_eq!(fan.caps().level_count, Some(8));
    }
}
