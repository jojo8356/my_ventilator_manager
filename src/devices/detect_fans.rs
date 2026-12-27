//! Stratégies de détection : simulateur, `tpacpi`, `hwmon`, `auto`.
#![allow(unused_imports)]

use super::*;
use std::fs;
use std::path::{Path, PathBuf};
use anyhow::{bail, Context, Result};
use crate::backend::{FanBackend, HwmonFan, MockFan, TpacpiFan};
use crate::config::BackendKind;
use crate::util;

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
