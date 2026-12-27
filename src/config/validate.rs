//! Validation de la configuration (tout ce qui est vérifiable hors matériel).
#![allow(unused_imports)]

use super::*;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use anyhow::{bail, Context, Result};
use serde::{Deserialize, Deserializer};
use crate::curve::{builtin, Curve, Level};
use crate::util;

impl Config {
    /// Vérifie la cohérence de la configuration et renvoie une erreur explicite
    /// (plutôt que de laisser un démon faire n'importe quoi).
    pub fn validate(&self) -> Result<()> {
        if self.fans.is_empty() {
            bail!("aucun [[fan]] défini dans la configuration");
        }
        if self.general.poll_interval_ms < 100 {
            bail!(
                "general.poll_interval_ms = {} : trop court (minimum 100 ms)",
                self.general.poll_interval_ms
            );
        }
        if self.general.refresh_ms < self.general.poll_interval_ms {
            bail!("general.refresh_ms doit être >= general.poll_interval_ms");
        }

        let mut seen = Vec::new();
        for (i, fan) in self.fans.iter().enumerate() {
            if fan.name.trim().is_empty() {
                bail!("[[fan]] #{} : nom vide", i + 1);
            }
            if seen.contains(&fan.name) {
                bail!("[[fan]] « {} » : nom dupliqué (les identifiants doivent être uniques)", fan.name);
            }
            seen.push(fan.name.clone());

            if fan.min_pwm > fan.max_pwm {
                bail!(
                    "fan « {} » : min_pwm ({}) > max_pwm ({})",
                    fan.name,
                    fan.min_pwm,
                    fan.max_pwm
                );
            }
            if fan.emergency_c >= fan.panic_c {
                bail!(
                    "fan « {} » : emergency_c ({}) doit être strictement inférieur à panic_c ({})",
                    fan.name,
                    fan.emergency_c,
                    fan.panic_c
                );
            }
            if fan.smoothing_s < 0.0 || fan.anticipation_s < 0.0 {
                bail!("fan « {} » : smoothing_s et anticipation_s doivent être >= 0", fan.name);
            }
            if fan.panic_c > 110.0 {
                bail!(
                    "fan « {} » : panic_c = {} °C est au-delà de la Tjmax du matériel",
                    fan.name,
                    fan.panic_c
                );
            }
            if fan.sensors.is_empty() {
                bail!("fan « {} » : aucun capteur sélectionné", fan.name);
            }
        }

        // Toutes les courbes référencées doivent exister (fichier ou intégrée).
        let curves = self.curves()?;
        for fan in &self.fans {
            if !curves.contains_key(&fan.curve) {
                bail!(
                    "fan « {} » : courbe « {} » inconnue (disponibles : {})",
                    fan.name,
                    fan.curve,
                    curves.keys().cloned().collect::<Vec<_>>().join(", ")
                );
            }
        }
        Ok(())
    }
}
