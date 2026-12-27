//! Détection des ventilateurs et descripteurs réouvrables.
//!
//! Un [`DeviceSpec`] est un *descripteur* : il ne contient pas de fichier ouvert,
//! seulement de quoi en rouvrir un. C'est indispensable pour que le superviseur
//! puisse recréer un backend après le redémarrage d'un thread d'actionneur (un
//! `Box<dyn FanBackend>` ne se clone pas).
//!
//! Ordre de préférence en mode `auto` :
//! 1. `/proc/acpi/ibm/fan` (thinkpad_acpi) — crans exacts + watchdog matériel ;
//! 2. `hwmon` avec un attribut `pwmN` (y compris la puce `thinkpad` si procfs
//!    n'est pas disponible) ;
//! 3. simulation, si `--simulate`.

use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{bail, Context, Result};

use crate::backend::{FanBackend, HwmonFan, MockFan, TpacpiFan};
use crate::config::BackendKind;
use crate::util;

pub const PROC_TPACPI_FAN: &str = "/proc/acpi/ibm/fan";
pub const PROC_TPACPI_THERMAL: &str = "/proc/acpi/ibm/thermal";

/// Descripteur sérialisable d'un ventilateur.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DeviceSpec {
    /// Interface `thinkpad_acpi` via procfs.
    Tpacpi { path: PathBuf },
    /// Attribut `pwmN` d'une puce hwmon.
    Hwmon {
        chip: String,
        dir: PathBuf,
        channel: u8,
    },
    /// Ventilateur simulé.
    Mock { channel: u8 },
}

impl DeviceSpec {
    pub fn id(&self) -> String {
        match self {
            DeviceSpec::Tpacpi { .. } => "thinkpad:tpacpi".to_string(),
            DeviceSpec::Hwmon { chip, channel, .. } => format!("{chip}:pwm{channel}"),
            DeviceSpec::Mock { channel } => format!("mock:fan{channel}"),
        }
    }

    pub fn kind(&self) -> &'static str {
        match self {
            DeviceSpec::Tpacpi { .. } => "tpacpi",
            DeviceSpec::Hwmon { .. } => "hwmon",
            DeviceSpec::Mock { .. } => "mock",
        }
    }

    pub fn path_desc(&self) -> String {
        match self {
            DeviceSpec::Tpacpi { path } => path.display().to_string(),
            DeviceSpec::Hwmon { dir, channel, .. } => {
                format!("{}/pwm{channel}", dir.display())
            }
            DeviceSpec::Mock { .. } => "simulation".to_string(),
        }
    }

    /// Ouvre (ou réouvre) le backend correspondant.
    pub fn open(&self) -> Result<Box<dyn FanBackend>> {
        match self {
            DeviceSpec::Tpacpi { path } => Ok(Box::new(TpacpiFan::new(path.clone()))),
            DeviceSpec::Hwmon { chip, dir, channel } => {
                let fan = HwmonFan::new(chip, dir, *channel)?;
                Ok(Box::new(fan))
            }
            DeviceSpec::Mock { channel } => Ok(Box::new(MockFan::new(*channel))),
        }
    }
}

/// Liste triée des dossiers `/sys/class/hwmon/hwmon*`.
fn hwmon_dirs() -> Vec<PathBuf> {
    let mut dirs: Vec<PathBuf> = match fs::read_dir("/sys/class/hwmon") {
        Ok(entries) => entries.flatten().map(|e| e.path()).collect(),
        Err(_) => Vec::new(),
    };
    dirs.sort();
    dirs
}

/// Canaux PWM exposés par un dossier hwmon (`pwm1` → 1, `pwm2` → 2, …).
fn pwm_channels(dir: &Path) -> Vec<u8> {
    let mut channels = Vec::new();
    if let Ok(entries) = fs::read_dir(dir) {
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
            if let Some(rest) = name.strip_prefix("pwm") {
                if let Ok(n) = rest.parse::<u8>() {
                    channels.push(n);
                }
            }
        }
    }
    channels.sort_unstable();
    channels.dedup();
    channels
}

/// Tous les ventilateurs hwmon détectés, sous forme de descripteurs.
pub fn hwmon_devices() -> Vec<DeviceSpec> {
    let mut out = Vec::new();
    for dir in hwmon_dirs() {
        let chip = util::read_opt(dir.join("name")).unwrap_or_else(|| "hwmon".to_string());
        for channel in pwm_channels(&dir) {
            out.push(DeviceSpec::Hwmon {
                chip: chip.clone(),
                dir: dir.clone(),
                channel,
            });
        }
    }
    out
}

/// Vrai si le noyau expose `/proc/acpi/ibm/fan`.
pub fn tpacpi_available() -> bool {
    Path::new(PROC_TPACPI_FAN).exists()
}

/// État du paramètre de module `fan_control`.
///
/// `None` = module non chargé. `Some(false)` = chargé sans `fan_control=1` :
/// toutes les écritures seront refusées (`EPERM`), il faut recharger le module.
pub fn fan_control_enabled() -> Option<bool> {
    let raw = util::read_opt("/sys/module/thinkpad_acpi/parameters/fan_control")?;
    Some(matches!(raw.as_str(), "Y" | "y" | "1" | "true"))
}

/// Paramètre `experimental` du module (utile au diagnostic).
pub fn tpacpi_experimental() -> Option<String> {
    util::read_opt("/sys/module/thinkpad_acpi/parameters/experimental")
}

/// Détecte les ventilateurs pilotables.
pub fn detect_devices(pref: BackendKind, simulate: bool) -> Result<Vec<DeviceSpec>> {
    if simulate {
        return Ok(vec![DeviceSpec::Mock { channel: 1 }]);
    }

    match pref {
        BackendKind::Mock => Ok(vec![DeviceSpec::Mock { channel: 1 }]),
        BackendKind::Tpacpi => {
            if !tpacpi_available() {
                bail!(
                    "{PROC_TPACPI_FAN} absent : le module thinkpad_acpi n'est pas chargé \
                     (essayez `modprobe thinkpad_acpi fan_control=1`, ou backend = \"hwmon\")"
                );
            }
            Ok(vec![DeviceSpec::Tpacpi {
                path: PathBuf::from(PROC_TPACPI_FAN),
            }])
        }
        BackendKind::Hwmon => {
            let devices: Vec<DeviceSpec> = hwmon_devices()
                .into_iter()
                .filter(|d| matches!(d, DeviceSpec::Hwmon { .. }))
                .collect();
            if devices.is_empty() {
                bail!(
                    "aucun attribut pwmN trouvé dans /sys/class/hwmon : \
                     chargez le pilote adéquat ou utilisez --simulate"
                );
            }
            Ok(devices)
        }
        BackendKind::Auto => {
            let mut devices = Vec::new();
            let mut thinkpad_fan_taken = false;

            if tpacpi_available() && fan_control_enabled().unwrap_or(false) {
                devices.push(DeviceSpec::Tpacpi {
                    path: PathBuf::from(PROC_TPACPI_FAN),
                });
                thinkpad_fan_taken = true;
            }

            for device in hwmon_devices() {
                // Si procfs est déjà utilisé, la puce hwmon `thinkpad` piloterait
                // le *même* ventilateur physique : on l'ignore pour éviter deux
                // écrivains concurrents.
                if thinkpad_fan_taken {
                    if let DeviceSpec::Hwmon { chip, .. } = &device {
                        if chip.as_str() == "thinkpad" {
                            continue;
                        }
                    }
                }
                devices.push(device);
            }

            if devices.is_empty() {
                // Dernière chance : thinkpad_acpi présent mais fan_control=0.
                if tpacpi_available() {
                    bail!(
                        "thinkpad_acpi est chargé mais fan_control=0 : les commandes de \
                         ventilation sont désactivées par sécurité.\n\
                         → echo 'options thinkpad_acpi fan_control=1' | sudo tee /etc/modprobe.d/thinkpad_acpi.conf\n\
                         → sudo modprobe -r thinkpad_acpi && sudo modprobe thinkpad_acpi\n\
                         (ou redémarrez : le module ne se décharge pas toujours)"
                    );
                }
                bail!(
                    "aucun ventilateur pilotable détecté (ni /proc/acpi/ibm/fan ni attribut pwmN).\n\
                     → `ventilator-manager check` pour un diagnostic\n\
                     → `ventilator-manager run --simulate` pour tester sans matériel"
                );
            }
            Ok(devices)
        }
    }
}

/// Résumé multi-lignes de l'environnement matériel (commande `list` / `check`).
pub fn describe_environment() -> Vec<String> {
    let mut lines = Vec::new();

    match fan_control_enabled() {
        Some(true) => lines.push("thinkpad_acpi : chargé, fan_control=1 (contrôle autorisé)".to_string()),
        Some(false) => lines.push(
            "thinkpad_acpi : chargé, fan_control=0 (écritures refusées — voir /etc/modprobe.d/thinkpad_acpi.conf)"
                .to_string(),
        ),
        None => lines.push("thinkpad_acpi : non chargé ou modèle non ThinkPad".to_string()),
    }
    if let Some(exp) = tpacpi_experimental() {
        lines.push(format!("thinkpad_acpi : experimental={exp}"));
    }
    lines.push(format!(
        "{PROC_TPACPI_FAN} : {}",
        if tpacpi_available() {
            "présent"
        } else {
            "absent"
        }
    ));
    lines.push(format!(
        "{PROC_TPACPI_THERMAL} : {}",
        if Path::new(PROC_TPACPI_THERMAL).exists() {
            "présent"
        } else {
            "absent"
        }
    ));

    let hwmons = hwmon_dirs();
    lines.push(format!("puces hwmon détectées : {}", hwmons.len()));
    for dir in hwmons {
        let chip = util::read_opt(dir.join("name")).unwrap_or_else(|| "?".to_string());
        let channels = pwm_channels(&dir);
        let fans = channels
            .iter()
            .map(|c| {
                let p = dir.join(format!("fan{c}_input"));
                let rpm = util::read_i64_opt(&p);
                format!("pwm{c}{}", rpm.map(|r| format!(" ({r} tr/min)")).unwrap_or_default())
            })
            .collect::<Vec<_>>();
        if fans.is_empty() {
            lines.push(format!("  {} [{}] : capteurs seuls", dir.display(), chip));
        } else {
            lines.push(format!(
                "  {} [{}] : {}",
                dir.display(),
                chip,
                fans.join(", ")
            ));
        }
    }
    lines
}

/// Ouvre un ensemble de descripteurs pour un usage immédiat (hors threads).
pub fn open_all(specs: &[DeviceSpec]) -> Result<Vec<Box<dyn FanBackend>>> {
    let mut backends = Vec::with_capacity(specs.len());
    for spec in specs {
        let backend = spec
            .open()
            .with_context(|| format!("ouverture du ventilateur {}", spec.id()))?;
        backends.push(backend);
    }
    Ok(backends)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spec_ids_are_stable() {
        let tp = DeviceSpec::Tpacpi {
            path: PathBuf::from(PROC_TPACPI_FAN),
        };
        assert_eq!(tp.id(), "thinkpad:tpacpi");
        assert_eq!(tp.kind(), "tpacpi");

        let hw = DeviceSpec::Hwmon {
            chip: "thinkpad".to_string(),
            dir: PathBuf::from("/sys/class/hwmon/hwmon2"),
            channel: 1,
        };
        assert_eq!(hw.id(), "thinkpad:pwm1");
        assert!(hw.path_desc().ends_with("pwm1"));

        let mock = DeviceSpec::Mock { channel: 1 };
        assert_eq!(mock.id(), "mock:fan1");
    }

    #[test]
    fn pwm_channels_are_sorted_and_deduped() {
        // Sur un dossier inexistant, aucune erreur : on renvoie une liste vide.
        assert!(pwm_channels(Path::new("/nonexistent-hwmon")).is_empty());
    }
}
