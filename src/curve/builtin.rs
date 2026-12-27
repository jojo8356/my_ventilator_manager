//! Courbes intégrées (`silent`, `balanced`, `performance`).
#![allow(unused_imports)]

use super::*;
use anyhow::{bail, Result};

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
