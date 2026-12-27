//! Mesure de l'amplitude du yo-yo, frontière par frontière.
//!
//! Le réglage d'une bande d'hystérésis ne devrait pas se deviner : elle doit
//! dépasser l'amplitude que la machine parcourt réellement entre deux bascules.
//! Ce module mesure cette amplitude, et propose de quel montant élargir `down`.
//!
//! Deux garde-fous, appris à leurs dépens :
//! - une bascule survenue plus de [`MAX_PERIOD_MS`] après la précédente vient
//!   d'une variation de charge, pas du régulateur : elle n'est pas comptée
//!   (Eurotherm le dit de son « adaptive tune » : à ne pas employer là où des
//!   perturbations externes tromperaient l'algorithme) ;
//! - une bande n'est jamais rétrécie automatiquement : élargir retarde une
//!   descente, donc refroidit — l'inverse n'est pas vrai.
use crate::curve::Curve;

/// Bascules minimales avant de proposer un réglage.
pub const MIN_SAMPLES: usize = 3;
/// Au-delà de cette période, la bascule vient de la charge, pas du régulateur.
pub const MAX_PERIOD_MS: u64 = 60_000;
/// Marge ajoutée à l'amplitude mesurée.
pub const MARGIN_C: f32 = 2.0;

/// Une frontière de courbe et l'amplitude observée.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Swing {
    pub pwm_a: u8,
    pub pwm_b: u8,
    pub amplitude_c: f32,
    pub samples: usize,
}

/// Réglage proposé pour une frontière.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Suggestion {
    pub pwm_a: u8,
    pub pwm_b: u8,
    pub amplitude_c: f32,
    pub samples: usize,
    pub up: f32,
    pub down_current: f32,
    pub down_suggested: f32,
}

/// Compte les allers-retours d'une consigne et l'amplitude qu'ils couvrent.
#[derive(Clone, Debug, Default)]
pub struct SwingWatch {
    last_pwm: Option<u8>,
    direction: i8,
    swings: Vec<Swing>,
    last_reversal: Option<(u64, f32, u8)>,
}

impl SwingWatch {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn swings(&self) -> &[Swing] {
        &self.swings
    }

    /// Observe la consigne et la température du cycle.
    pub fn observe(&mut self, pwm: u8, temp_c: f32, now_ms: u64) {
        let previous = match self.last_pwm {
            Some(previous) => previous,
            None => {
                self.last_pwm = Some(pwm);
                return;
            }
        };
        if pwm == previous {
            return;
        }
        self.last_pwm = Some(pwm);
        let direction = if pwm > previous { 1 } else { -1 };
        let flipped = self.direction != 0 && direction != self.direction;
        if flipped {
            if let Some((at_ms, temp_at, pwm_at)) = self.last_reversal {
                let period = now_ms.saturating_sub(at_ms);
                if period > 0 && period <= MAX_PERIOD_MS {
                    let amplitude = (temp_c - temp_at).abs();
                    self.record(pwm.min(pwm_at), pwm.max(pwm_at), amplitude);
                }
            }
        }
        // La première montée n'est pas un changement de sens, mais elle fixe la
        // référence : sans cela, la première bascule mesurable serait perdue.
        if flipped || self.last_reversal.is_none() {
            self.last_reversal = Some((now_ms, temp_c, pwm));
        }
        self.direction = direction;
    }

    fn record(&mut self, pwm_a: u8, pwm_b: u8, amplitude_c: f32) {
        if let Some(known) = self
            .swings
            .iter_mut()
            .find(|s| s.pwm_a == pwm_a && s.pwm_b == pwm_b)
        {
            known.amplitude_c = known.amplitude_c.max(amplitude_c);
            known.samples = known.samples.saturating_add(1);
            return;
        }
        self.swings.push(Swing {
            pwm_a,
            pwm_b,
            amplitude_c,
            samples: 1,
        });
    }

    /// Propose d'élargir `down` de la frontière au-delà de l'amplitude mesurée.
    ///
    /// Ne renvoie que les frontières vues au moins [`MIN_SAMPLES`] fois dont la
    /// bande actuelle est plus étroite que l'amplitude constatée : le réglage
    /// proposé va toujours dans le sens d'une descente plus tardive.
    pub fn suggestions(&self, curve: &Curve) -> Vec<Suggestion> {
        let mut out = Vec::new();
        for swing in &self.swings {
            if swing.samples < MIN_SAMPLES {
                continue;
            }
            let index = match (0..curve.len()).find(|&i| curve.pwm_at(i) == swing.pwm_b) {
                Some(index) => index,
                None => continue,
            };
            let level = curve.level_at(index);
            let down_suggested = (level.up - (swing.amplitude_c + MARGIN_C)).floor();
            if down_suggested >= level.down {
                continue;
            }
            out.push(Suggestion {
                pwm_a: swing.pwm_a,
                pwm_b: swing.pwm_b,
                amplitude_c: swing.amplitude_c,
                samples: swing.samples,
                up: level.up,
                down_current: level.down,
                down_suggested,
            });
        }
        out
    }
}
