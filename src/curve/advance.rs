//! Automate : hystérésis, temps de résidence et pentes bornées.
#![allow(unused_imports)]

use super::*;
use anyhow::{bail, Result};

/// Limites de vitesse de variation, exprimées en unités PWM.
#[derive(Clone, Copy, Debug)]
pub struct StepLimits {
    /// Variation maximale à la hausse par cycle (0 = pas de limite).
    pub max_step_up: u8,
    /// Variation maximale à la baisse par cycle (0 = pas de limite).
    pub max_step_down: u8,
    /// Temps minimal avant de pouvoir redescendre (anti-yo-yo).
    pub min_dwell_ms: u64,
}

impl Default for StepLimits {
    fn default() -> Self {
        Self {
            max_step_up: 0,
            max_step_down: 36,
            min_dwell_ms: 6_000,
        }
    }
}

/// État courant de l'automate de courbe.
#[derive(Clone, Debug, Default)]
pub struct CurveState {
    pub index: usize,
    pub changed_at_ms: u64,
}

impl CurveState {
    pub fn new() -> Self {
        Self::default()
    }
}

/// Nombre de crans franchissables pour une variation PWM donnée.
fn steps_for(pwm_step: u8) -> usize {
    if pwm_step == 0 {
        0 // 0 = illimité
    } else {
        (usize::from(pwm_step) / usize::from(PWM_PER_LEVEL)).max(1)
    }
}

/// Fait avancer l'automate d'un cycle.
///
/// - montée : immédiate mais bornée par `max_step_up` (protection contre les
///   pics thermiques brutaux → on sature progressivement) ;
/// - descente : seulement si la température est passée sous le seuil `down` du
///   niveau courant **et** que `min_dwell_ms` est écoulé.
///
/// Renvoie `true` si le niveau a changé.
pub fn advance(
    curve: &Curve,
    state: &mut CurveState,
    temp_c: f32,
    now_ms: u64,
    limits: &StepLimits,
) -> bool {
    let target = curve.target_index(temp_c);
    let mut changed = false;

    if target > state.index {
        let max_steps = steps_for(limits.max_step_up);
        let next = if max_steps == 0 {
            target
        } else {
            (state.index + max_steps).min(target)
        };
        if next != state.index {
            state.index = next;
            changed = true;
        }
    } else if target < state.index {
        let current = curve.level_at(state.index);
        let dwell_done = now_ms.saturating_sub(state.changed_at_ms) >= limits.min_dwell_ms;
        if temp_c <= current.down && dwell_done {
            let max_steps = steps_for(limits.max_step_down);
            let next = if max_steps == 0 {
                target
            } else {
                let floor = state.index.saturating_sub(max_steps).max(target);
                floor
            };
            if next != state.index {
                state.index = next;
                changed = true;
            }
        }
    }

    if changed {
        state.changed_at_ms = now_ms;
    }
    changed
}
