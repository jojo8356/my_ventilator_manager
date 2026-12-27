//! Garde-fous du superviseur : watchdog matériel et quarantaine.
use super::*;
use log::{error, warn};
use crate::devices::DeviceSpec;

/// Met un groupe en quarantaine : on ne pilote plus, on rend la main au BIOS.
pub(crate) fn quarantaine(plan: &Plan, group: &Group, cause: &str) {
    for &fan in &group.fans {
        let name = &plan.policies[fan].fan_name;
        error!("ventilateur « {name} » en quarantaine ({cause}) : retour au BIOS/EC");
        match plan.specs[fan].open() {
            Ok(mut backend) => {
                if let Err(err) = backend.set_auto() {
                    warn!("« {name} » : mise en auto impossible ({err:#})");
                }
            }
            Err(err) => warn!("« {name} » : réouverture impossible ({err:#})"),
        }
    }
}

/// Arme le watchdog matériel de chaque backend qui le supporte.
pub(crate) fn arm_watchdog(specs: &[DeviceSpec], seconds: u32) -> Vec<String> {
    let mut notes = Vec::new();
    for spec in specs {
        match spec.open() {
            Ok(mut backend) => {
                if backend.caps().supports_watchdog {
                    match backend.arm_watchdog(seconds) {
                        Ok(()) => notes.push(format!(
                            "watchdog matériel armé à {seconds} s sur {}",
                            spec.id()
                        )),
                        Err(err) => notes.push(format!(
                            "watchdog impossible sur {} : {err:#}",
                            spec.id()
                        )),
                    }
                }
            }
            Err(err) => notes.push(format!("{} : ouverture impossible ({err:#})", spec.id())),
        }
    }
    notes
}

// ---------------------------------------------------------------------------
// Échantillonneur
// ---------------------------------------------------------------------------
