//! Courbes de ventilation, hystérésis et limitation de pente.
//!
//! Une courbe est une liste de niveaux `(pwm, up, down)` :
//! - `pwm` : consigne envoyée au ventilateur, échelle hwmon 0..=255 ;
//! - `up`  : température (°C) à partir de laquelle on **monte** à ce niveau ;
//! - `down`: température (°C) à partir de laquelle on **redescend** au niveau
//!           précédent (doit être <= `up` : c'est la bande d'hystérésis).
//!
//! Le premier niveau est l'état de repos : son `up` doit être très bas (0 °C)
//! pour que l'automate soit toujours défini.
//!
//! Sur un ThinkPad, l'EC ne connaît que 8 crans (0..7), donc l'échelle PWM
//! 0..255 est quantifiée : `pwm_to_thinkpad_level()` fait la conversion. Autant
//! écrire directement les crans dans la courbe (`[0, 36, 73, 110, 146, 182,
//! 219, 255]`) pour éviter de croire à une résolution qui n'existe pas.

use anyhow::{bail, Result};

/// Un cran ThinkPad ≈ 255/7 = 36,4 unités PWM.
pub const PWM_PER_LEVEL: u8 = 36;

/// Convertit une consigne PWM 0..=255 en cran firmware ThinkPad 0..=7.
pub fn pwm_to_thinkpad_level(pwm: u8) -> u8 {
    let level = (u32::from(pwm) * 7 + 127) / 255;
    level.min(7) as u8
}

/// Convertit un cran firmware ThinkPad 0..=7 en consigne PWM 0..=255.
pub fn thinkpad_level_to_pwm(level: u8) -> u8 {
    let l = u32::from(level.min(7));
    ((l * 255 + 3) / 7) as u8
}

/// Un point de la courbe.
#[derive(Clone, Debug, PartialEq)]
pub struct Level {
    pub pwm: u8,
    pub up: f32,
    pub down: f32,
}

impl Level {
    pub fn new(pwm: u8, up: f32, down: f32) -> Self {
        Self { pwm, up, down }
    }
}

/// Courbe validée, immuable après construction.
#[derive(Clone, Debug, PartialEq)]
pub struct Curve {
    pub name: String,
    pub levels: Vec<Level>,
}

impl Curve {
    /// Construit et valide une courbe.
    ///
    /// Règles vérifiées :
    /// - au moins un niveau ;
    /// - `pwm` croissants (une courbe qui redescend crée des à-coups) ;
    /// - `up` croissants ;
    /// - `down <= up` pour chaque niveau (bande d'hystérésis positive) ;
    /// - le premier niveau démarre à `up <= 1 °C` (état de repos défini).
    pub fn new(name: &str, mut levels: Vec<Level>) -> Result<Self> {
        if levels.is_empty() {
            bail!("courbe « {name} » : aucun niveau défini");
        }
        for (i, lvl) in levels.iter().enumerate() {
            if lvl.down > lvl.up {
                bail!(
                    "courbe « {name} » niveau {i} : down ({}) > up ({}) — l'hystérésis serait négative",
                    lvl.down,
                    lvl.up
                );
            }
            if i > 0 {
                let prev = &levels[i - 1];
                if lvl.pwm < prev.pwm {
                    bail!(
                        "courbe « {name} » niveau {i} : pwm {} < pwm précédent {} (la courbe doit être monotone)",
                        lvl.pwm,
                        prev.pwm
                    );
                }
                if lvl.up < prev.up {
                    bail!(
                        "courbe « {name} » niveau {i} : up {} < up précédent {} (seuils non croissants)",
                        lvl.up,
                        prev.up
                    );
                }
            }
        }
        if levels[0].up > 1.0 {
            // On force l'état de repos à couvrir les basses températures plutôt
            // que de rejeter la config : c'est sans danger et évite un piège.
            levels[0].up = 0.0;
        }
        Ok(Self {
            name: name.to_string(),
            levels,
        })
    }

    pub fn len(&self) -> usize {
        self.levels.len()
    }

    pub fn is_empty(&self) -> bool {
        self.levels.is_empty()
    }

    /// Indice du niveau le plus haut dont le seuil `up` est atteint.
    pub fn target_index(&self, temp_c: f32) -> usize {
        let mut idx = 0usize;
        for (i, lvl) in self.levels.iter().enumerate() {
            if temp_c >= lvl.up {
                idx = i;
            }
        }
        idx
    }

    pub fn pwm_at(&self, index: usize) -> u8 {
        let i = index.min(self.levels.len().saturating_sub(1));
        self.levels[i].pwm
    }

    pub fn level_at(&self, index: usize) -> &Level {
        let i = index.min(self.levels.len().saturating_sub(1));
        &self.levels[i]
    }
}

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

/// Courbes intégrées : utilisables sans fichier de configuration.
pub fn builtin(name: &str) -> Option<Curve> {
    let levels: Vec<Level> = match name {
        // Silencieux : on ne monte qu'à partir de 54 °C, refroidissement doux.
        "silent" => vec![
            Level::new(0, 0.0, 48.0),
            Level::new(36, 54.0, 51.0),
            Level::new(73, 60.0, 57.0),
            Level::new(110, 66.0, 63.0),
            Level::new(146, 72.0, 69.0),
            Level::new(182, 78.0, 75.0),
            Level::new(219, 84.0, 81.0),
            Level::new(255, 90.0, 86.0),
        ],
        // Équilibré : compromis bruit / température, adapté à un i7-6600U 15 W.
        "balanced" => vec![
            Level::new(0, 0.0, 46.0),
            Level::new(40, 50.0, 47.0),
            Level::new(73, 56.0, 53.0),
            Level::new(110, 62.0, 59.0),
            Level::new(146, 68.0, 65.0),
            Level::new(182, 74.0, 71.0),
            Level::new(219, 80.0, 77.0),
            Level::new(255, 86.0, 83.0),
        ],
        // Performance : ventilateur toujours actif, montée franche.
        "performance" => vec![
            Level::new(73, 0.0, 44.0),
            Level::new(110, 48.0, 45.0),
            Level::new(146, 55.0, 52.0),
            Level::new(182, 62.0, 59.0),
            Level::new(219, 70.0, 66.0),
            Level::new(255, 78.0, 74.0),
        ],
        _ => return None,
    };
    Curve::new(name, levels).ok()
}

/// Noms des courbes intégrées (pour l'aide CLI et la validation).
pub fn builtin_names() -> &'static [&'static str] {
    &["silent", "balanced", "performance"]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn balanced() -> Curve {
        builtin("balanced").expect("courbe intégrée")
    }

    #[test]
    fn thinkpad_level_roundtrip() {
        assert_eq!(thinkpad_level_to_pwm(0), 0);
        assert_eq!(thinkpad_level_to_pwm(7), 255);
        assert_eq!(thinkpad_level_to_pwm(1), 36);
        for level in 0..=7u8 {
            assert_eq!(pwm_to_thinkpad_level(thinkpad_level_to_pwm(level)), level);
        }
        assert_eq!(pwm_to_thinkpad_level(0), 0);
        assert_eq!(pwm_to_thinkpad_level(255), 7);
        assert_eq!(pwm_to_thinkpad_level(18), 0);
        assert_eq!(pwm_to_thinkpad_level(19), 1);
    }

    #[test]
    fn target_index_picks_highest_reached() {
        let c = balanced();
        assert_eq!(c.target_index(30.0), 0);
        assert_eq!(c.target_index(50.0), 1);
        assert_eq!(c.target_index(55.9), 1);
        assert_eq!(c.target_index(56.0), 2);
        assert_eq!(c.target_index(120.0), 7);
    }

    #[test]
    fn hysteresis_prevents_flapping() {
        let c = balanced();
        let limits = StepLimits {
            max_step_up: 0,
            max_step_down: 0,
            min_dwell_ms: 0,
        };
        let mut st = CurveState::new();
        // On monte à 62 °C → niveau 3.
        assert!(advance(&c, &mut st, 62.0, 1_000, &limits));
        assert_eq!(st.index, 3);
        // La température retombe à 60 : au-dessus du `down` (59) → on ne bouge pas.
        assert!(!advance(&c, &mut st, 60.0, 2_000, &limits));
        assert_eq!(st.index, 3);
        // À 58.9 (sous 59) → on redescend.
        assert!(advance(&c, &mut st, 58.9, 3_000, &limits));
        assert!(st.index < 3);
    }

    #[test]
    fn dwell_time_blocks_descent() {
        let c = balanced();
        let limits = StepLimits {
            max_step_up: 0,
            max_step_down: 0,
            min_dwell_ms: 6_000,
        };
        let mut st = CurveState::new();
        advance(&c, &mut st, 62.0, 1_000, &limits);
        let idx = st.index;
        // 2 s plus tard, il fait froid : on ne doit pas encore redescendre.
        assert!(!advance(&c, &mut st, 20.0, 3_000, &limits));
        assert_eq!(st.index, idx);
        // 7 s plus tard, oui.
        assert!(advance(&c, &mut st, 20.0, 8_000, &limits));
        assert!(st.index < idx);
    }

    #[test]
    fn step_limits_slow_the_ramp() {
        let c = balanced();
        let limits = StepLimits {
            max_step_up: 36,
            max_step_down: 0,
            min_dwell_ms: 0,
        };
        let mut st = CurveState::new();
        // 90 °C demande le niveau 7, mais on ne monte que d'un cran par cycle.
        advance(&c, &mut st, 90.0, 0, &limits);
        assert_eq!(st.index, 1);
        advance(&c, &mut st, 90.0, 100, &limits);
        assert_eq!(st.index, 2);
    }

    #[test]
    fn rejects_non_monotonic_curve() {
        let bad = vec![Level::new(0, 0.0, 40.0), Level::new(255, 60.0, 55.0), Level::new(100, 70.0, 65.0)];
        assert!(Curve::new("bad", bad).is_err());
    }

    #[test]
    fn rejects_negative_hysteresis() {
        let bad = vec![Level::new(0, 0.0, 40.0), Level::new(36, 50.0, 55.0)];
        assert!(Curve::new("bad", bad).is_err());
    }

    #[test]
    fn first_level_is_pulled_down() {
        let c = Curve::new("x", vec![Level::new(0, 30.0, 20.0), Level::new(90, 60.0, 55.0)])
            .expect("valide");
        assert_eq!(c.levels[0].up, 0.0);
    }
}
