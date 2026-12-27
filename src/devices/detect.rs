//! Helpers de découverte : canaux hwmon, disponibilité de `thinkpad_acpi`.
#![allow(unused_imports)]

use super::*;
use std::fs;
use std::path::{Path, PathBuf};
use anyhow::{bail, Context, Result};
use crate::backend::{FanBackend, HwmonFan, MockFan, TpacpiFan};
use crate::config::BackendKind;
use crate::util;

/// Liste triée des dossiers `/sys/class/hwmon/hwmon*`.
pub(crate) fn hwmon_dirs() -> Vec<PathBuf> {
    let mut dirs: Vec<PathBuf> = match fs::read_dir("/sys/class/hwmon") {
        Ok(entries) => entries.flatten().map(|e| e.path()).collect(),
        Err(_) => Vec::new(),
    };
    dirs.sort();
    dirs
}

/// Canaux PWM exposés par un dossier hwmon (`pwm1` → 1, `pwm2` → 2, …).
pub(crate) fn pwm_channels(dir: &Path) -> Vec<u8> {
    let mut channels = Vec::new();
    if let Ok(entries) = fs::read_dir(dir) {
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
            if let Some(rest) = name.strip_prefix("pwm") {
                if let Ok(n) = rest.parse::<u8>() {
                    channels.push(n);
                }
            }
        }
    }
    channels.sort_unstable();
    channels.dedup();
    channels
}

/// Tous les ventilateurs hwmon détectés, sous forme de descripteurs.
pub fn hwmon_devices() -> Vec<DeviceSpec> {
    let mut out = Vec::new();
    for dir in hwmon_dirs() {
        let chip = util::read_opt(dir.join("name")).unwrap_or_else(|| "hwmon".to_string());
        for channel in pwm_channels(&dir) {
            out.push(DeviceSpec::Hwmon {
                chip: chip.clone(),
                dir: dir.clone(),
                channel,
            });
        }
    }
    out
}

/// Vrai si le noyau expose `/proc/acpi/ibm/fan`.
pub fn tpacpi_available() -> bool {
    Path::new(PROC_TPACPI_FAN).exists()
}

/// État du paramètre de module `fan_control`.
///
/// `None` = module non chargé. `Some(false)` = chargé sans `fan_control=1` :
/// toutes les écritures seront refusées (`EPERM`), il faut recharger le module.
pub fn fan_control_enabled() -> Option<bool> {
    let raw = util::read_opt("/sys/module/thinkpad_acpi/parameters/fan_control")?;
    Some(matches!(raw.as_str(), "Y" | "y" | "1" | "true"))
}

/// Paramètre `experimental` du module (utile au diagnostic).
pub fn tpacpi_experimental() -> Option<String> {
    util::read_opt("/sys/module/thinkpad_acpi/parameters/experimental")
}
