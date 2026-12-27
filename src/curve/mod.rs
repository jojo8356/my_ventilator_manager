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
//!
//! Découpage : `level` (conversions et points), `shape` (courbe validée),
//! `advance` (automate hystérésis/pentes), `builtin` (profils fournis).

mod advance;
mod builtin;
mod level;
mod shape;

pub use advance::{advance, CurveState, StepLimits};
pub use builtin::{builtin, builtin_names};
pub use level::{pwm_to_thinkpad_level, thinkpad_level_to_pwm, Level, PWM_PER_LEVEL};
pub use shape::Curve;

#[cfg(test)]
mod tests;
