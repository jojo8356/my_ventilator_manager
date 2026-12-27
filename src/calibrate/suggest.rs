//! Analyse des mesures : proposition de courbe, gardes de plausibilité.
#![allow(unused_imports)]

use super::*;
use std::time::Duration;
use anyhow::{bail, Result};
use log::{info, warn};
use crate::backend::FanBackend;
use crate::curve::{thinkpad_level_to_pwm, PWM_PER_LEVEL};
use crate::devices::DeviceSpec;
use crate::sensors::SensorSet;
use crate::supervisor::Restorer;

/// Déduplique les paliers qui produisent (à peu près) le même régime, puis
/// répartit les seuils de température de façon monotone.
pub(crate) fn suggest_levels(measured: &[(u8, u8, Option<u32>)]) -> Vec<(u8, i32, i32)> {
    let mut kept: Vec<(u8, Option<u32>)> = Vec::new();
    let total = measured.len();

    for (index, &(_, pwm, rpm)) in measured.iter().enumerate() {
        let duplicate = match (kept.last(), rpm) {
            // Même régime (±5 %, au moins 30 tr/min) que le palier retenu
            // précédent : ce cran n'apporte rien, on l'écarte.
            (Some((_, Some(previous))), Some(current)) => {
                let tolerance = ((*previous as i32) / 20).max(30);
                ((*previous as i32) - current as i32).abs() <= tolerance
            }
            _ => false,
        };
        // Le dernier palier est toujours conservé : la courbe doit pouvoir
        // atteindre la consigne maximale.
        if !duplicate || index + 1 == total {
            kept.push((pwm, rpm));
        }
    }

    if kept.is_empty() {
        return vec![(0, 0, 46), (255, 86, 82)];
    }

    let count = kept.len();
    let low = 46.0f32;
    let high = 86.0f32;
    let mut levels = Vec::with_capacity(count);
    for (index, (pwm, _)) in kept.iter().enumerate() {
        if index == 0 {
            levels.push((*pwm, 0, (low + 2.0) as i32));
        } else {
            let up = low + (high - low) * (index as f32 / (count - 1) as f32);
            let down = up - 4.0;
            levels.push((*pwm, up.round() as i32, down.round() as i32));
        }
    }
    levels
}

pub(crate) fn sanitize(value: &str) -> String {
    value
        .chars()
        .map(|c| if c.is_alphanumeric() || c == '-' { c } else { '-' })
        .collect()
}
