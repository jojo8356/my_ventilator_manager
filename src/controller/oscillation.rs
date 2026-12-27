//! Détection du yo-yo : une consigne qui va et vient plus vite que l'inertie.
//!
//! Le contrôleur ne peut pas deviner l'inertie d'un châssis. En revanche, il
//! peut constater qu'il change de sens trop souvent pour que chaque décision
//! ait eu le temps de produire son effet. C'est le symptôme observé quand
//! `min_pwm = 0` sur une machine qui ne tient pas le repos à l'arrêt : le
//! ventilateur s'arrête, la température monte de plusieurs degrés, il repart,
//! elle retombe — et la bande d'hystérésis est franchie à chaque fois.

use super::band::{self, Swing};
use crate::curve::Curve;

/// Durée de la fenêtre d'observation.
pub const WINDOW_MS: u64 = 120_000;
/// Nombre de changements de sens qui dénonce un yo-yo.
pub const MIN_REVERSALS: usize = 5;
/// Délai avant de réavertir : le temps de lire, corriger et rejouer.
pub const COOLDOWN_MS: u64 = 600_000;

/// Constat de yo-yo, prêt à être journalisé.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Oscillation {
    /// Changements de sens constatés dans la fenêtre.
    pub reversals: usize,
    /// Largeur de la fenêtre, en secondes.
    pub window_s: u64,
    /// Température la plus basse vue dans la fenêtre.
    pub temp_min: f32,
    /// Température la plus haute vue dans la fenêtre.
    pub temp_max: f32,
    /// Plus petite des deux consignes entre lesquelles la courbe hésite.
    pub pwm_a: u8,
    /// Plus grande des deux consignes entre lesquelles la courbe hésite.
    pub pwm_b: u8,
}

/// Compte les changements de sens d'une consigne, fenêtre glissante grossière.
///
/// La fenêtre est *tumbling* et non glissante au sens strict : elle repart de
/// zéro quand elle est écoulée. C'est suffisant pour distinguer un yo-yo d'une
/// montée en charge (qui ne change jamais de sens) et cela tient en un compteur.
#[derive(Clone, Debug, Default)]
pub struct OscillationWatch {
    last_pwm: Option<u8>,
    direction: i8,
    reversals: usize,
    window_start_ms: u64,
    warned_at_ms: Option<u64>,
    temp_min: f32,
    temp_max: f32,
    swings: Vec<Swing>,
}

impl OscillationWatch {
    pub fn new() -> Self {
        Self::default()
    }

    /// Observe la consigne et la température du cycle. Renvoie un constat au
    /// plus une fois par `COOLDOWN_MS`, et seulement si `MIN_REVERSALS` bascules
    /// ont eu lieu dans la fenêtre courante.
    ///
    /// La température est suivie sur la même fenêtre : c'est la *plage* où la
    /// consigne va et vient qui explique le diagnostic, pas la valeur d'un
    /// instant — annoncer « à 49 °C » alors que l'alternance couvre 48 à 58 °C
    /// ferait croire à un faux positif.
    pub fn observe(&mut self, pwm: u8, temp_c: f32, now_ms: u64) -> Option<Oscillation> {
        let previous = match self.last_pwm {
            Some(previous) => previous,
            None => {
                self.last_pwm = Some(pwm);
                self.window_start_ms = now_ms;
                self.temp_min = temp_c;
                self.temp_max = temp_c;
                return None;
            }
        };
        if now_ms.saturating_sub(self.window_start_ms) > WINDOW_MS {
            self.window_start_ms = now_ms;
            self.reversals = 0;
            self.temp_min = temp_c;
            self.temp_max = temp_c;
        }
        self.temp_min = self.temp_min.min(temp_c);
        self.temp_max = self.temp_max.max(temp_c);
        if pwm == previous {
            return None;
        }
        self.last_pwm = Some(pwm);
        let direction = if pwm > previous { 1 } else { -1 };
        if self.direction != 0 && direction != self.direction {
            self.reversals = self.reversals.saturating_add(1);
        }
        self.direction = direction;
        if self.reversals < MIN_REVERSALS {
            return None;
        }
        if let Some(at) = self.warned_at_ms {
            if now_ms.saturating_sub(at) < COOLDOWN_MS {
                return None;
            }
        }
        self.warned_at_ms = Some(now_ms);
        self.reversals = 0;
        self.window_start_ms = now_ms;
        let (pwm_a, pwm_b) = if previous < pwm {
            (previous, pwm)
        } else {
            (pwm, previous)
        };
        // La mesure n'est prise que sur une oscillation *confirmée* : cinq
        // bascules en deux minutes. Un pic de charge ne produit qu'un seul
        // changement de sens — l'attribuer à la courbe ferait élargir la bande
        // à cause d'une compilation, constaté sur le T560 (8,5 °C mesurés
        // pendant une montée en charge, sans aucune oscillation).
        band::record(
            &mut self.swings,
            pwm_a,
            pwm_b,
            self.temp_max - self.temp_min,
        );
        Some(Oscillation {
            reversals: MIN_REVERSALS,
            window_s: WINDOW_MS / 1_000,
            temp_min: self.temp_min,
            temp_max: self.temp_max,
            pwm_a,
            pwm_b,
        })
    }

    /// Amplitude retenue pour chaque frontière ayant oscillé.
    pub fn swings(&self) -> &[Swing] {
        &self.swings
    }

    /// Propose d'élargir `down` des frontières qui oscillent. Voir `band`.
    pub fn suggestions(&self, curve: &Curve) -> Vec<band::Suggestion> {
        band::suggestions(&self.swings, curve)
    }
}
