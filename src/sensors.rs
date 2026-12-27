//! Découverte et lecture des capteurs de température (`hwmon`, `thermal_zone`)
//! et de la charge CPU (`/proc/stat`).
//!
//! La découverte est *dynamique* : les numéros `hwmonN` changent d'un démarrage à
//! l'autre (l'ordre de chargement des modules n'est pas garanti). On identifie
//! donc chaque capteur par `nom_du_chip:tempN` (ex. `coretemp:temp1`) et jamais
//! par un chemin `hwmon0/temp1_input` codé en dur — c'est la cause d'échec la
//! plus fréquente des configurations `fancontrol`/`thinkfan` statiques.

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

/// Ensemble des capteurs détectés au démarrage.
#[derive(Clone, Debug, Default)]
pub struct SensorSet {
    sensors: Vec<TempSensor>,
}

impl SensorSet {
    /// Scanne `/sys/class/hwmon/*` puis `/sys/class/thermal/thermal_zone*`.
    pub fn discover() -> Self {
        let mut sensors = Vec::new();
        let mut used_ids: BTreeMap<String, u32> = BTreeMap::new();

        let mut hwmon_dirs: Vec<PathBuf> = list_dir(Path::new("/sys/class/hwmon"));
        hwmon_dirs.sort();

        for dir in hwmon_dirs {
            let chip = util::read_opt(dir.join("name")).unwrap_or_else(|| "hwmon".to_string());
            let mut temps: Vec<u32> = Vec::new();
            if let Ok(entries) = fs::read_dir(&dir) {
                for entry in entries.flatten() {
                    let fname = entry.file_name().to_string_lossy().to_string();
                    if let Some(rest) = fname.strip_prefix("temp") {
                        if let Some(num) = rest.strip_suffix("_input") {
                            if let Ok(n) = num.parse::<u32>() {
                                temps.push(n);
                            }
                        }
                    }
                }
            }
            temps.sort_unstable();
            temps.dedup();

            for n in temps {
                let path = dir.join(format!("temp{n}_input"));
                let label = util::read_opt(dir.join(format!("temp{n}_label"))).unwrap_or_default();
                // Les capteurs à 0 mK juste après le chargement du module, ou
                // franchement faux, existent : on les garde mais l'appelant peut
                // filtrer via `sensors = [...]`.
                let base_id = format!("{chip}:temp{n}");
                let count = used_ids.entry(base_id.clone()).or_insert(0);
                *count += 1;
                let id = if *count == 1 {
                    base_id
                } else {
                    format!("{base_id}#{}", *count)
                };
                sensors.push(TempSensor {
                    id,
                    chip: chip.clone(),
                    label,
                    path,
                    mock: None,
                });
            }
        }

        // Zones thermiques génériques (ACPI, SoC…) : utiles en secours quand
        // `thinkpad_acpi` n'expose aucun capteur.
        let mut zones: Vec<PathBuf> = list_dir(Path::new("/sys/class/thermal"));
        zones.sort();
        for dir in zones {
            if !dir
                .file_name()
                .map(|n| n.to_string_lossy().starts_with("thermal_zone"))
                .unwrap_or(false)
            {
                continue;
            }
            let path = dir.join("temp");
            if !path.exists() {
                continue;
            }
            let zone_type = util::read_opt(dir.join("type")).unwrap_or_else(|| "zone".to_string());
            let base_id = format!("thermal:{zone_type}");
            let count = used_ids.entry(base_id.clone()).or_insert(0);
            *count += 1;
            let id = if *count == 1 {
                base_id
            } else {
                format!("{base_id}#{}", *count)
            };
            sensors.push(TempSensor {
                id,
                chip: "thermal".to_string(),
                label: zone_type,
                path,
                mock: None,
            });
        }

        Self { sensors }
    }

    /// Construit un ensemble à partir d'une liste explicite (tests, `--simulate`).
    pub fn from_list(sensors: Vec<TempSensor>) -> Self {
        Self { sensors }
    }

    /// Ensemble simulé : deux capteurs (`mock:cpu`, `mock:carte`) branchés sur
    /// le modèle thermique de `crate::mock`.
    pub fn mock() -> Self {
        Self {
            sensors: vec![
                TempSensor {
                    id: "mock:cpu".to_string(),
                    chip: "mock".to_string(),
                    label: "Package id 0 (simulé)".to_string(),
                    path: PathBuf::new(),
                    mock: Some(MockKind::Cpu),
                },
                TempSensor {
                    id: "mock:carte".to_string(),
                    chip: "mock".to_string(),
                    label: "Carte mère (simulé)".to_string(),
                    path: PathBuf::new(),
                    mock: Some(MockKind::Board),
                },
            ],
        }
    }

    pub fn all(&self) -> &[TempSensor] {
        &self.sensors
    }

    pub fn len(&self) -> usize {
        self.sensors.len()
    }

    pub fn is_empty(&self) -> bool {
        self.sensors.is_empty()
    }

    /// Lit tous les capteurs ; l'index de chaque valeur correspond à celui de
    /// [`SensorSet::all`]. Un capteur en erreur vaut `None` (jamais 0 °C, qui
    /// serait interprété comme « il fait froid »).
    pub fn read_all(&self) -> Vec<Option<f32>> {
        self.sensors.iter().map(|s| s.read_c()).collect()
    }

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

fn list_dir(path: &Path) -> Vec<PathBuf> {
    match fs::read_dir(path) {
        Ok(entries) => entries
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.is_dir())
            .collect(),
        Err(_) => Vec::new(),
    }
}

/// Développe les alias lisibles en sous-chaînes de recherche.
fn expand_alias(pattern: &str) -> Vec<String> {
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

/// Échantillonneur de charge CPU basé sur `/proc/stat`.
///
/// Utilisé uniquement si `cpu_load_anticipation = true` : une charge qui monte
/// annonce une montée en température, ce qui permet de prendre de l'avance sur
/// l'inertie de l'EC.
#[derive(Debug, Default)]
pub struct CpuLoadSampler {
    prev_idle: u64,
    prev_total: u64,
    primed: bool,
}

impl CpuLoadSampler {
    pub fn new() -> Self {
        Self::default()
    }

    /// Charge CPU 0.0..=1.0 depuis le dernier appel.
    pub fn sample(&mut self) -> Option<f32> {
        let content = util::read_trimmed("/proc/stat").ok()?;
        let line = content.lines().next()?;
        let mut fields = line.split_whitespace();
        if fields.next()? != "cpu" {
            return None;
        }
        let values: Vec<u64> = fields.filter_map(|f| f.parse::<u64>().ok()).collect();
        if values.len() < 4 {
            return None;
        }
        let idle = values[3] + values.get(4).copied().unwrap_or(0);
        let total: u64 = values.iter().sum();
        if !self.primed {
            self.prev_idle = idle;
            self.prev_total = total;
            self.primed = true;
            return None;
        }
        let d_total = total.saturating_sub(self.prev_total);
        let d_idle = idle.saturating_sub(self.prev_idle);
        self.prev_idle = idle;
        self.prev_total = total;
        if d_total == 0 {
            return None;
        }
        let busy = (d_total - d_idle) as f32 / d_total as f32;
        Some(util::clamp_f32(busy, 0.0, 1.0))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fake(id: &str, chip: &str, label: &str) -> TempSensor {
        TempSensor {
            id: id.to_string(),
            chip: chip.to_string(),
            label: label.to_string(),
            path: PathBuf::from("/nonexistent"),
            mock: None,
        }
    }

    #[test]
    fn resolve_alias_matches_chip() {
        let set = SensorSet::from_list(vec![
            fake("coretemp:temp1", "coretemp", "Package id 0"),
            fake("coretemp:temp2", "coretemp", "Core 0"),
            fake("nvme:temp1", "nvme", "Composite"),
        ]);
        let (idxs, missing) = set.resolve(&["cpu".to_string()]);
        assert_eq!(idxs, vec![0, 1]);
        assert!(missing.is_empty());

        let (idxs, _) = set.resolve(&["ssd".to_string()]);
        assert_eq!(idxs, vec![2]);

        let (idxs, missing) = set.resolve(&["inexistant".to_string()]);
        assert!(idxs.is_empty());
        assert_eq!(missing, vec!["inexistant".to_string()]);
    }

    #[test]
    fn resolve_dedups_multiple_patterns() {
        let set = SensorSet::from_list(vec![
            fake("coretemp:temp1", "coretemp", "Package id 0"),
            fake("thinkpad:temp1", "thinkpad", "CPU"),
        ]);
        let patterns = vec!["coretemp".to_string(), "cpu".to_string()];
        let (idxs, _) = set.resolve(&patterns);
        assert_eq!(idxs, vec![0, 1]);
    }

    #[test]
    fn missing_sensor_reads_none() {
        let set = SensorSet::from_list(vec![fake("x:temp1", "x", "")]);
        assert_eq!(set.read_all(), vec![None]);
    }
}
