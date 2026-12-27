//! Lissage exponentiel, estimation de pente et anticipation.
#![allow(unused_imports)]

use super::*;
use crate::config::ResolvedFan;
use crate::curve::{self, Curve, CurveState, StepLimits};

/// Lissage exponentiel + estimation de pente, avec anticipation.
///
/// `tau_s` est la constante de temps du filtre (plus grand = plus doux).
/// L'anticipation ajoute `pente * anticipation_s` (bornée) quand la température
/// monte : on compense le délai de réaction de l'EC et de l'inertie thermique.
/// La descente n'est jamais anticipée (on ne refroidit pas « en avance »).
#[derive(Clone, Debug, Default)]
pub struct TempTracker {
    value: Option<f32>,
    slope: f32,
    tau_s: f32,
    anticipation_s: f32,
}

impl TempTracker {
    pub fn new(tau_s: f32, anticipation_s: f32) -> Self {
        Self {
            value: None,
            slope: 0.0,
            tau_s: tau_s.max(0.0),
            anticipation_s: anticipation_s.max(0.0),
        }
    }

    pub fn smoothed(&self) -> Option<f32> {
        self.value
    }

    pub fn slope(&self) -> f32 {
        self.slope
    }

    /// Met à jour le filtre et renvoie la température « effective » (°C) utilisée
    /// pour lire la courbe.
    pub fn update(&mut self, raw: f32, dt_s: f32) -> f32 {
        let dt = dt_s.clamp(0.05, 15.0);
        let previous = self.value;
        let value = match previous {
            None => raw,
            Some(prev) => {
                if self.tau_s <= 0.01 {
                    raw
                } else {
                    // Constante de temps indépendante de la période d'échantillonnage.
                    let alpha = 1.0 - (-dt / self.tau_s).exp();
                    prev + alpha * (raw - prev)
                }
            }
        };
        let instant_slope = previous.map(|p| (value - p) / dt).unwrap_or(0.0);
        // Moyenne glissante de la pente : évite les pics d'anticipation.
        self.slope = 0.6 * self.slope + 0.4 * instant_slope;
        self.value = Some(value);
        let anticipation = (self.slope.max(0.0) * self.anticipation_s).clamp(0.0, 6.0);
        value + anticipation
    }
}
