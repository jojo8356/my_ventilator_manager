//! Réglage de la bande d'hystérésis à partir des oscillations constatées.
//!
//! La règle tient en une phrase : une bande doit dépasser l'amplitude que la
//! machine parcourt réellement pendant l'oscillation, plus une marge. Et elle ne
//! se rétrécit jamais — élargir retarde une descente, donc refroidit.
use crate::curve::Curve;

/// Amplitude retenue pour une frontière de courbe.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Swing {
    pub pwm_a: u8,
    pub pwm_b: u8,
    pub amplitude_c: f32,
    pub samples: usize,
}

/// Réglage proposé pour une frontière de courbe.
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

/// Marge ajoutée à l'amplitude mesurée.
pub const MARGIN_C: f32 = 2.0;

/// Retient une oscillation constatée : c'est la plus large qui compte.
pub fn record(swings: &mut Vec<Swing>, pwm_a: u8, pwm_b: u8, amplitude_c: f32) {
    if let Some(known) = swings
        .iter_mut()
        .find(|s| s.pwm_a == pwm_a && s.pwm_b == pwm_b)
    {
        known.amplitude_c = known.amplitude_c.max(amplitude_c);
        known.samples = known.samples.saturating_add(1);
        return;
    }
    swings.push(Swing {
        pwm_a,
        pwm_b,
        amplitude_c,
        samples: 1,
    });
}

/// Propose d'élargir `down` des frontières dont la bande est plus étroite que
/// l'amplitude constatée.
pub fn suggestions(swings: &[Swing], curve: &Curve) -> Vec<Suggestion> {
    let mut out = Vec::new();
    for swing in swings {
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
