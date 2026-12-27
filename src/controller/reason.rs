//! Pourquoi une consigne a été choisie (journalisation et télémétrie).
#![allow(unused_imports)]

use super::*;
use crate::config::ResolvedFan;
use crate::curve::{self, Curve, CurveState, StepLimits};

/// Pourquoi une consigne a été choisie (utile dans les logs et le moniteur).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reason {
    /// Aucun changement.
    Steady,
    /// Montée de la courbe.
    Up,
    /// Descente de la courbe.
    Down,
    /// Surchauffe modérée : dernier cran forcé.
    Emergency,
    /// Surchauffe critique : plein régime.
    Panic,
    /// Coup de fouet de démarrage.
    Kick,
    /// Le tachymètre ne répond pas : on monte d'un cran.
    RpmGuard,
    /// Consigne ramenée dans `[min_pwm, max_pwm]`.
    Clamp,
    /// Montée préventive liée à la charge CPU.
    Anticipation,
    /// Consigne imposée de l'extérieur (`POST /mode` sur l'API interne).
    Manual,
}

impl Reason {
    /// Code stable, utilisé dans la télémétrie atomique (affichage/moniteur).
    pub fn code(&self) -> u8 {
        match self {
            Reason::Steady => 0,
            Reason::Up => 1,
            Reason::Down => 2,
            Reason::Emergency => 3,
            Reason::Panic => 4,
            Reason::Kick => 5,
            Reason::RpmGuard => 6,
            Reason::Clamp => 7,
            Reason::Anticipation => 8,
            Reason::Manual => 9,
        }
    }

    pub fn label(&self) -> &'static str {
        match self {
            Reason::Steady => "stable",
            Reason::Up => "montée",
            Reason::Down => "descente",
            Reason::Emergency => "urgence",
            Reason::Panic => "panique",
            Reason::Kick => "démarrage",
            Reason::RpmGuard => "tachy-muet",
            Reason::Clamp => "borné",
            Reason::Anticipation => "anticipation",
            Reason::Manual => "manuel",
        }
    }
}

/// Décode un code de [`Reason`] (symétrique de [`Reason::code`]).
pub fn reason_from_code(code: u8) -> Reason {
    match code {
        1 => Reason::Up,
        2 => Reason::Down,
        3 => Reason::Emergency,
        4 => Reason::Panic,
        5 => Reason::Kick,
        6 => Reason::RpmGuard,
        7 => Reason::Clamp,
        8 => Reason::Anticipation,
        9 => Reason::Manual,
        _ => Reason::Steady,
    }
}
