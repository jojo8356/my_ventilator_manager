//! Cœur de la régulation : fusion de capteurs → lissage → courbe → consigne.
//!
//! Ce module est **pur** (aucune E/S, aucun thread) : il transforme un échantillon
//! de températures en une consigne PWM, et il est donc entièrement testable.
//!
//! Chaîne de traitement appliquée à chaque cycle :
//! ```text
//!  capteurs ──► fusion (max) ──► offset ──► lissage exponentiel ──► anticipation
//!            ──► hystérésis/pente (curve::advance) ──► bornes min/max
//!            ──► coup de fouet éventuel ──► garde tachymétrique ──► PWM
//! ```
//!
//! Découpage : `reason` (explications), `policy` (politique par ventilateur),
//! `tracker` (lissage/anticipation), `fusion` (capteurs), `runtime` (état),
//! `evaluate` (le cycle complet), `oscillation` (constat du yo-yo),
//! `swing` (mesure de son amplitude, pour régler la bande).

mod evaluate;
mod fusion;
mod oscillation;
mod policy;
mod reason;
mod runtime;
mod swing;
mod tracker;

pub use evaluate::evaluate;
pub use fusion::{fuse, TEMP_MAX_VALID, TEMP_MIN_VALID};
pub use oscillation::{Oscillation, OscillationWatch};
pub use policy::Policy;
pub use reason::{reason_from_code, Reason};
pub use runtime::{Runtime, Target};
pub use swing::{Suggestion, Swing, SwingWatch};
pub use tracker::TempTracker;

#[cfg(test)]
mod oscillation_tests;
#[cfg(test)]
mod swing_tests;
#[cfg(test)]
mod tests;
