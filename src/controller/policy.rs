//! Politique de régulation d'un ventilateur (immuable pendant l'exécution).
#![allow(unused_imports)]

use super::*;
use crate::config::ResolvedFan;
use crate::curve::{self, Curve, CurveState, StepLimits};

/// Politique de régulation d'un ventilateur (immuable pendant l'exécution).
#[derive(Clone, Debug)]
pub struct Policy {
    pub fan_name: String,
    pub curve: Curve,
    /// Indices des capteurs retenus (dans [`crate::sensors::SensorSet::all`]).
    pub sensors: Vec<usize>,
    pub smoothing_s: f32,
    pub anticipation_s: f32,
    pub offset_c: f32,
    pub min_pwm: u8,
    pub max_pwm: u8,
    pub emergency_c: f32,
    pub panic_c: f32,
    pub kick_pwm: u8,
    pub kick_ms: u64,
    pub limits: StepLimits,
    pub rpm_guard: bool,
    pub load_anticipation: bool,
}

impl Policy {
    /// Construit la politique d'un ventilateur.
    pub fn build(fan: &ResolvedFan, sensors: Vec<usize>, load_anticipation: bool) -> Self {
        let cfg = &fan.cfg;
        Self {
            fan_name: cfg.name.clone(),
            curve: fan.curve.clone(),
            sensors,
            smoothing_s: cfg.smoothing_s,
            anticipation_s: cfg.anticipation_s,
            offset_c: cfg.temp_offset_c,
            min_pwm: cfg.min_pwm,
            max_pwm: cfg.max_pwm,
            emergency_c: cfg.emergency_c,
            panic_c: cfg.panic_c,
            kick_pwm: cfg.kick_pwm,
            kick_ms: cfg.kick_ms,
            limits: StepLimits {
                max_step_up: cfg.max_step_up,
                max_step_down: cfg.max_step_down,
                min_dwell_ms: cfg.min_dwell_ms,
            },
            rpm_guard: cfg.rpm_guard,
            load_anticipation,
        }
    }

    /// Empreinte de la politique : deux ventilateurs qui partagent la même
    /// empreinte peuvent être pilotés par un seul thread (moins de réveils, moins
    /// de dérives entre actionneurs).
    pub fn group_key(&self) -> String {
        format!(
            "{}|{:?}|{:?}|{}|{}|{}|{}|{}|{}|{}|{:?}|{}|{}",
            self.curve.name,
            self.sensors,
            self.curve.levels,
            self.smoothing_s,
            self.anticipation_s,
            self.offset_c,
            self.min_pwm,
            self.max_pwm,
            self.emergency_c,
            self.panic_c,
            self.limits,
            self.rpm_guard,
            self.load_anticipation
        )
    }
}
