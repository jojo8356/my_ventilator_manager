//! Diagnostic matériel (`list`, `check`) et ouverture groupée.
#![allow(unused_imports)]

use super::*;
use std::fs;
use std::path::{Path, PathBuf};
use anyhow::{bail, Context, Result};
use crate::backend::{FanBackend, HwmonFan, MockFan, TpacpiFan};
use crate::config::BackendKind;
use crate::util;

/// Résumé multi-lignes de l'environnement matériel (commande `list` / `check`).
pub fn describe_environment() -> Vec<String> {
    let mut lines = Vec::new();

    match fan_control_enabled() {
        Some(true) => lines.push("thinkpad_acpi : chargé, fan_control=1 (contrôle autorisé)".to_string()),
        Some(false) => lines.push(
            "thinkpad_acpi : chargé, fan_control=0 (écritures refusées — voir /etc/modprobe.d/thinkpad_acpi.conf)"
                .to_string(),
        ),
        None => lines.push("thinkpad_acpi : non chargé ou modèle non ThinkPad".to_string()),
    }
    if let Some(exp) = tpacpi_experimental() {
        lines.push(format!("thinkpad_acpi : experimental={exp}"));
    }
    lines.push(format!(
        "{PROC_TPACPI_FAN} : {}",
        if tpacpi_available() {
            "présent"
        } else {
            "absent"
        }
    ));
    lines.push(format!(
        "{PROC_TPACPI_THERMAL} : {}",
        if Path::new(PROC_TPACPI_THERMAL).exists() {
            "présent"
        } else {
            "absent"
        }
    ));

    let hwmons = hwmon_dirs();
    lines.push(format!("puces hwmon détectées : {}", hwmons.len()));
    for dir in hwmons {
        let chip = util::read_opt(dir.join("name")).unwrap_or_else(|| "?".to_string());
        let channels = pwm_channels(&dir);
        let fans = channels
            .iter()
            .map(|c| {
                let p = dir.join(format!("fan{c}_input"));
                let rpm = util::read_i64_opt(&p);
                format!("pwm{c}{}", rpm.map(|r| format!(" ({r} tr/min)")).unwrap_or_default())
            })
            .collect::<Vec<_>>();
        if fans.is_empty() {
            lines.push(format!("  {} [{}] : capteurs seuls", dir.display(), chip));
        } else {
            lines.push(format!(
                "  {} [{}] : {}",
                dir.display(),
                chip,
                fans.join(", ")
            ));
        }
    }
    lines
}

/// Ouvre un ensemble de descripteurs pour un usage immédiat (hors threads).
pub fn open_all(specs: &[DeviceSpec]) -> Result<Vec<Box<dyn FanBackend>>> {
    let mut backends = Vec::with_capacity(specs.len());
    for spec in specs {
        let backend = spec
            .open()
            .with_context(|| format!("ouverture du ventilateur {}", spec.id()))?;
        backends.push(backend);
    }
    Ok(backends)
}
