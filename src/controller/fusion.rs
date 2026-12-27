//! Fusion des capteurs de température d'un ventilateur.
#![allow(unused_imports)]

use super::*;
use crate::config::ResolvedFan;
use crate::curve::{self, Curve, CurveState, StepLimits};

/// Températures aberrantes rejetées (capteur non initialisé, valeur sentinelle).
pub const TEMP_MIN_VALID: f32 = -10.0;
pub const TEMP_MAX_VALID: f32 = 150.0;

/// Fusionne les capteurs d'une politique : **maximum** des valeurs valides.
///
/// Le maximum est le choix sûr : on refroidit pour le composant le plus chaud.
/// Les valeurs aberrantes (hors `[-10, 150] °C`, NaN) sont ignorées, ce qui évite
/// qu'un capteur non initialisé à 0 °C ne coupe la ventilation.
pub fn fuse(policy: &Policy, temps: &[Option<f32>]) -> Option<f32> {
    let mut best: Option<f32> = None;
    for &index in &policy.sensors {
        let Some(Some(value)) = temps.get(index) else {
            continue;
        };
        if !value.is_finite() || *value < TEMP_MIN_VALID || *value > TEMP_MAX_VALID {
            continue;
        }
        best = Some(match best {
            Some(current) => current.max(*value),
            None => *value,
        });
    }
    best
}
