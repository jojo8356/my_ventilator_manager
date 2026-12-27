//! Lecture complète d'un tour de capteurs.
#![allow(unused_imports)]

use super::*;
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use crate::util;

impl SensorSet {
    /// Lit tous les capteurs ; l'index de chaque valeur correspond à celui de
    /// [`SensorSet::all`]. Un capteur en erreur vaut `None` (jamais 0 °C, qui
    /// serait interprété comme « il fait froid »).
    pub fn read_all(&self) -> Vec<Option<f32>> {
        self.sensors.iter().map(|s| s.read_c()).collect()
    }
}
