//! Types désérialisés : backend, nombres tolérants, section `[general]`.
#![allow(unused_imports)]

use super::*;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use anyhow::{bail, Context, Result};
use serde::{Deserialize, Deserializer};
use crate::curve::{builtin, Curve, Level};
use crate::util;

/// Backend à utiliser.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "lowercase")]
pub enum BackendKind {
    /// Détection automatique (tpacpi puis hwmon).
    #[default]
    Auto,
    /// N'attributs `pwmN` hwmon.
    Hwmon,
    /// `/proc/acpi/ibm/fan` uniquement.
    Tpacpi,
    /// Simulation, sans matériel.
    Mock,
}

/// Nombre TOML (entier ou flottant) : permet d'écrire `92` ou `92.0` dans les
/// fichiers de configuration sans erreur de désérialisation.
#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(untagged)]
pub enum RawNum {
    Int(i64),
    Float(f64),
}

impl RawNum {
    pub fn as_f32(self) -> f32 {
        match self {
            RawNum::Int(v) => v as f32,
            RawNum::Float(v) => v as f32,
        }
    }

    pub fn as_u8(self) -> Result<u8> {
        let v = match self {
            RawNum::Int(v) => v as f64,
            RawNum::Float(v) => v,
        };
        if !(0.0..=255.0).contains(&v) {
            bail!("valeur PWM {v} hors de l'intervalle 0..=255");
        }
        Ok(v.round() as u8)
    }
}

/// Désérialise un `f32` depuis un entier ou un flottant TOML.
pub(crate) fn de_f32<'de, D>(deserializer: D) -> Result<f32, D::Error>
where
    D: Deserializer<'de>,
{
    let raw = RawNum::deserialize(deserializer)?;
    Ok(raw.as_f32())
}

/// Réglages globaux.
#[derive(Clone, Debug, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct General {
    pub poll_interval_ms: u64,
    pub refresh_ms: u64,
    pub sensor_stale_ms: u64,
    pub arm_watchdog_s: u32,
    pub restore_on_exit: bool,
    pub max_restarts: u32,
    pub restart_backoff_ms: u64,
    pub stats_interval_s: u64,
    pub cpu_load_anticipation: bool,
}

impl Default for General {
    fn default() -> Self {
        Self {
            poll_interval_ms: 750,
            refresh_ms: 10_000,
            sensor_stale_ms: 5_000,
            arm_watchdog_s: 120,
            restore_on_exit: true,
            max_restarts: 5,
            restart_backoff_ms: 750,
            stats_interval_s: 60,
            cpu_load_anticipation: false,
        }
    }
}

/// Réglages du backend.
#[derive(Clone, Copy, Debug, Deserialize, Default)]
#[serde(default, deny_unknown_fields)]
pub struct BackendCfg {
    pub kind: BackendKind,
}
