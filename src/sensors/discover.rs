//! Découverte des capteurs disponibles sur la machine.
use super::*;
use crate::util;
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

/// Ensemble des capteurs détectés au démarrage.
#[derive(Clone, Debug, Default)]
pub struct SensorSet {
    /// `pub(crate)` : les accesseurs sont répartis dans `basic`, `load` et
    /// `select` (un fichier par famille de méthodes).
    pub(crate) sensors: Vec<TempSensor>,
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

    /// Ensemble simulé, calqué sur la configuration embarquée : `coretemp:temp1`,
    /// `thinkpad:temp1` et `acpitz:temp1`, branchés sur le modèle thermique de
    /// `crate::mock`.
    ///
    /// Les identifiants sont ceux du **matériel réel** à dessein : `--simulate`
    /// exerce ainsi réellement la résolution des motifs de capteur de la
    /// configuration. Avec des noms inventés, chaque motif finissait sans
    /// correspondance et le programme retombait sur la sélection par défaut en
    /// le signalant à l'utilisateur, ce qui ressemblait à une erreur de
    /// configuration alors que la simulation était en cause.
    pub fn mock() -> Self {
        Self {
            sensors: vec![
                simulated(
                    "coretemp:temp1",
                    "coretemp",
                    "Package id 0 (simulé)",
                    MockKind::Cpu,
                ),
                simulated("thinkpad:temp1", "thinkpad", "CPU (simulé)", MockKind::Cpu),
                simulated(
                    "acpitz:temp1",
                    "acpitz",
                    "Carte mère (simulé)",
                    MockKind::Board,
                ),
            ],
        }
    }
}

pub(crate) fn list_dir(path: &Path) -> Vec<PathBuf> {
    match fs::read_dir(path) {
        Ok(entries) => entries
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.is_dir())
            .collect(),
        Err(_) => Vec::new(),
    }
}

/// Capteur simulé : même forme qu'un capteur hwmon, mais branché sur le modèle
/// thermique au lieu d'un fichier sysfs.
fn simulated(id: &str, chip: &str, label: &str, kind: MockKind) -> TempSensor {
    TempSensor {
        id: id.to_string(),
        chip: chip.to_string(),
        label: label.to_string(),
        path: PathBuf::new(),
        mock: Some(kind),
    }
}
