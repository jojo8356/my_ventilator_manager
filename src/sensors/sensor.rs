//! Types de capteurs et lecture d'un capteur unique.
#![allow(unused_imports)]

use super::*;
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use crate::util;

/// Nature d'un capteur simulé (voir `--simulate`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MockKind {
    Cpu,
    Board,
}

/// Un capteur de température utilisable.
#[derive(Clone, Debug)]
pub struct TempSensor {
    /// Identifiant stable et lisible, ex. `coretemp:temp1`.
    pub id: String,
    /// Nom du pilote hwmon, ex. `coretemp`.
    pub chip: String,
    /// Libellé matériel si le pilote en fournit un (`Package id 0`, `CPU`, …).
    pub label: String,
    /// Chemin du `tempN_input` (vide pour un capteur simulé).
    pub path: PathBuf,
    /// Renseigné uniquement en mode `--simulate`.
    pub mock: Option<MockKind>,
}

impl TempSensor {
    /// Température en °C, ou `None` si la lecture échoue.
    pub fn read_c(&self) -> Option<f32> {
        if let Some(kind) = self.mock {
            return Some(crate::mock::temp_c(kind));
        }
        util::read_i64_opt(&self.path).map(|milli| milli as f32 / 1000.0)
    }

    /// Description courte pour l'affichage.
    pub fn describe(&self) -> String {
        if self.label.is_empty() {
            self.id.clone()
        } else {
            format!("{} ({})", self.id, self.label)
        }
    }
}
