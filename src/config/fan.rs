//! Configuration d'un ventilateur : entrée TOML et valeurs par défaut.
#![allow(unused_imports)]

use super::*;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use anyhow::{bail, Context, Result};
use serde::{Deserialize, Deserializer};
use crate::curve::{builtin, Curve, Level};
use crate::util;

/// Courbe telle qu'écrite dans le TOML (triplets `[pwm, up, down]`).
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CurveCfg {
    pub levels: Vec<Vec<RawNum>>,
}

impl CurveCfg {
    pub(crate) fn to_curve(&self, name: &str) -> Result<Curve> {
        let mut levels = Vec::with_capacity(self.levels.len());
        for (i, row) in self.levels.iter().enumerate() {
            if row.len() != 3 {
                bail!(
                    "courbe « {name} » ligne {} : attendu [pwm, up, down], trouvé {} valeur(s)",
                    i + 1,
                    row.len()
                );
            }
            levels.push(Level::new(
                row[0].as_u8().with_context(|| format!("courbe « {name} » ligne {}", i + 1))?,
                row[1].as_f32(),
                row[2].as_f32(),
            ));
        }
        Curve::new(name, levels)
    }
}

/// Politique d'un ventilateur.
#[derive(Clone, Debug, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct FanCfg {
    pub name: String,
    pub device: String,
    pub curve: String,
    pub sensors: Vec<String>,
    #[serde(deserialize_with = "de_f32")]
    pub smoothing_s: f32,
    #[serde(deserialize_with = "de_f32")]
    pub anticipation_s: f32,
    #[serde(deserialize_with = "de_f32")]
    pub temp_offset_c: f32,
    pub min_pwm: u8,
    pub max_pwm: u8,
    #[serde(deserialize_with = "de_f32")]
    pub emergency_c: f32,
    #[serde(deserialize_with = "de_f32")]
    pub panic_c: f32,
    pub kick_pwm: u8,
    pub kick_ms: u64,
    pub min_dwell_ms: u64,
    pub max_step_up: u8,
    pub max_step_down: u8,
    pub rpm_guard: bool,
}

impl Default for FanCfg {
    fn default() -> Self {
        Self {
            name: "ventilateur".to_string(),
            device: "auto".to_string(),
            curve: "balanced".to_string(),
            sensors: vec!["cpu".to_string()],
            smoothing_s: 4.0,
            anticipation_s: 3.0,
            temp_offset_c: 0.0,
            min_pwm: 0,
            max_pwm: 255,
            emergency_c: 92.0,
            panic_c: 97.0,
            kick_pwm: 0,
            kick_ms: 4_000,
            min_dwell_ms: 6_000,
            max_step_up: 0,
            max_step_down: 36,
            rpm_guard: true,
        }
    }
}
