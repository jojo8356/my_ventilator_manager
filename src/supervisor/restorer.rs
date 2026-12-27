//! Sortie propre : on rend la main au BIOS/EC, quoi qu'il arrive.
use crate::devices::DeviceSpec;
use log::{debug, info, warn};

/// Garde-fou RAII : rend les ventilateurs au BIOS/EC, quoi qu'il arrive (retour
/// normal, erreur, `SIGINT`, `SIGTERM`).
pub struct Restorer {
    specs: Vec<DeviceSpec>,
    enabled: bool,
}

impl Restorer {
    /// `enabled = false` laisse les ventilateurs dans leur dernier état. Deux
    /// raisons : `general.restore_on_exit = false`, parce qu'un autre
    /// gestionnaire (BIOS, `thinkfan`) reprend la main ; ou l'exécution en
    /// `--dry-run`, où rien n'a été écrit, donc il n'y a rien à défaire.
    pub fn new(specs: Vec<DeviceSpec>, enabled: bool) -> Self {
        Self { specs, enabled }
    }

    fn restore(&self) {
        if !self.enabled {
            debug!(
                "aucune remise au BIOS (restore_on_exit = false, ou --dry-run) : \
                 {} ventilateur(s) laissé(s) au dernier état connu",
                self.specs.len()
            );
            return;
        }
        for spec in &self.specs {
            match spec.open() {
                Ok(mut backend) => {
                    if backend.caps().supports_watchdog {
                        let _ = backend.arm_watchdog(0);
                    }
                    match backend.set_auto() {
                        Ok(()) => info!("{} : remis en mode automatique", spec.id()),
                        Err(err) => warn!(
                            "{} : impossible de rendre la main au BIOS ({err:#}) — \
                             utilisez `ventilator-manager restore` en root",
                            spec.id()
                        ),
                    }
                }
                Err(err) => warn!("{} : réouverture impossible ({err:#})", spec.id()),
            }
        }
    }
}

impl Drop for Restorer {
    fn drop(&mut self) {
        self.restore();
    }
}
