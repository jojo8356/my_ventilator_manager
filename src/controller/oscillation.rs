//! Détection du yo-yo : une consigne qui va et vient plus vite que l'inertie.
//!
//! Le contrôleur ne peut pas deviner l'inertie d'un châssis. En revanche, il
//! peut constater qu'il change de sens trop souvent pour que chaque décision
//! ait eu le temps de produire son effet. C'est le symptôme observé quand
//! `min_pwm = 0` sur une machine qui ne tient pas le repos à l'arrêt : le
//! ventilateur s'arrête, la température monte de plusieurs degrés, il repart,
//! elle retombe — et la bande d'hystérésis est franchie à chaque fois.

/// Durée de la fenêtre d'observation.
pub const WINDOW_MS: u64 = 120_000;
/// Nombre de changements de sens qui dénonce un yo-yo.
pub const MIN_REVERSALS: usize = 5;
/// Délai avant de réavertir : le temps de lire, corriger et rejouer.
pub const COOLDOWN_MS: u64 = 600_000;

/// Constat de yo-yo, prêt à être journalisé.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Oscillation {
    /// Changements de sens constatés dans la fenêtre.
    pub reversals: usize,
    /// Largeur de la fenêtre, en secondes.
    pub window_s: u64,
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
}

impl OscillationWatch {
    pub fn new() -> Self {
        Self::default()
    }

    /// Observe la consigne du cycle. Renvoie un constat au plus une fois par
    /// `COOLDOWN_MS`, et seulement si `MIN_REVERSALS` bascules ont eu lieu dans
    /// la fenêtre courante.
    pub fn observe(&mut self, pwm: u8, now_ms: u64) -> Option<Oscillation> {
        let previous = match self.last_pwm {
            Some(previous) => previous,
            None => {
                self.last_pwm = Some(pwm);
                self.window_start_ms = now_ms;
                return None;
            }
        };
        if pwm == previous {
            return None;
        }
        self.last_pwm = Some(pwm);
        if now_ms.saturating_sub(self.window_start_ms) > WINDOW_MS {
            self.window_start_ms = now_ms;
            self.reversals = 0;
        }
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
        Some(Oscillation {
            reversals: MIN_REVERSALS,
            window_s: WINDOW_MS / 1_000,
        })
    }
}
