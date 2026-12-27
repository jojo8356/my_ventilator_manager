//! Motifs de sélection (`cpu`, `thinkpad:temp1`, …) et alias de capteurs.
#![allow(unused_imports)]

use super::*;
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use crate::util;

impl SensorSet {
    /// Résout des motifs de sélection (`cpu`, `coretemp`, `thinkpad:temp1`, …) en
    /// indices de capteurs.
    ///
    /// Un motif est comparé, sans tenir compte de la casse, comme préfixe ou
    /// sous-chaîne de l'identifiant ou du libellé. Les alias `cpu`, `gpu`,
    /// `carte`, `ssd`, `wifi` sont développés en plusieurs motifs.
    ///
    /// Un motif qui ne correspond à rien est signalé à l'appelant (voir le
    /// `Vec<String>` retourné par [`SensorSet::resolve`]).
    pub fn resolve(&self, patterns: &[String]) -> (Vec<usize>, Vec<String>) {
        let mut idxs: Vec<usize> = Vec::new();
        let mut unresolved: Vec<String> = Vec::new();

        for pattern in patterns {
            let expanded = expand_alias(pattern);
            let mut found = false;
            for (i, sensor) in self.sensors.iter().enumerate() {
                let haystack = format!("{} {}", sensor.id, sensor.label).to_lowercase();
                if expanded.iter().any(|needle| haystack.contains(needle.as_str())) {
                    found = true;
                    if !idxs.contains(&i) {
                        idxs.push(i);
                    }
                }
            }
            if !found {
                unresolved.push(pattern.clone());
            }
        }

        idxs.sort_unstable();
        (idxs, unresolved)
    }

    /// Sélection par défaut : le ou les capteurs CPU, sinon tout.
    pub fn default_selection(&self) -> Vec<usize> {
        let (idxs, _) = self.resolve(&["cpu".to_string()]);
        if idxs.is_empty() {
            (0..self.sensors.len()).collect()
        } else {
            idxs
        }
    }
}

/// Développe les alias lisibles en sous-chaînes de recherche.
pub(crate) fn expand_alias(pattern: &str) -> Vec<String> {
    let p = pattern.to_lowercase();
    let alias: &[&str] = match p.as_str() {
        "cpu" => &["coretemp", "k10temp", "zenpower", "cpu"],
        "gpu" => &["amdgpu", "radeon", "i915", "nouveau"],
        "carte" | "board" => &["thinkpad", "acpitz", "pch_", "soc"],
        "ssd" | "disque" => &["nvme", "drivetemp", "sd"],
        "wifi" => &["iwlwifi", "mt79", "ath"],
        "batterie" | "battery" => &["battery", "bat"],
        _ => return vec![p],
    };
    alias.iter().map(|s| s.to_string()).collect()
}
