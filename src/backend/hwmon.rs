//! hwmon : ouverture d'un canal `pwmN` et helpers d'écriture.
#![allow(unused_imports)]

use super::*;
use std::path::{Path, PathBuf};
use anyhow::{bail, Context, Result};
use crate::curve;
use crate::mock;
use crate::util;


// ---------------------------------------------------------------------------
// hwmon générique
// ---------------------------------------------------------------------------

/// Ventilateur piloté par un attribut `pwmN` du sous-système hwmon.
/// Les champs sont `pub(crate)` : l'implémentation du contrat `FanBackend` vit
/// dans `hwmon_fan.rs` (découpage des fichiers), donc dans un autre module.
pub struct HwmonFan {
    pub(crate) id: String,
    pub(crate) chip: String,
    pub(crate) pwm_path: PathBuf,
    pub(crate) enable_path: Option<PathBuf>,
    pub(crate) rpm_path: Option<PathBuf>,
    pub(crate) max_pwm: u8,
    pub(crate) watchdog_path: Option<PathBuf>,
    pub(crate) is_thinkpad: bool,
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

    pub(crate) fn set_enable(&mut self, value: &str) -> Result<()> {
        match &self.enable_path {
            Some(p) => util::write_value(p, value),
            None => Ok(()),
        }
    }
}
