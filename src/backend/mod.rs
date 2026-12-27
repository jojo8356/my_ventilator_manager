//! Backends matériels : un objet par ventilateur physique.
//!
//! Trois implémentations, un seul contrat (`FanBackend`) :
//!
//! 1. `TpacpiFan` — interface historique `thinkpad_acpi`, `/proc/acpi/ibm/fan`.
//!    C'est la plus fidèle sur ThinkPad : on écrit des **crans** 0..7, le noyau
//!    refuse ce qui n'existe pas, et un watchdog matériel est disponible.
//! 2. `HwmonFan` — interface `hwmon` générique (`pwmN`, `pwmN_enable`,
//!    `fanN_input`), celle utilisée par `fancontrol`. Fonctionne sur les
//!    ThinkPad récents (puce `thinkpad`) comme sur les cartes mères de bureau.
//! 3. `MockFan` — ventilateur simulé (`--simulate`).
//!
//! Toutes les écritures sont des `write(2)` uniques sur un pseudo-fichier, donc
//! les erreurs (`EPERM`, `EINVAL`, `EIO`) doivent être remontées à l'appelant :
//! le superviseur s'en sert pour décider d'un redémarrage ou d'un retour au mode
//! automatique.
//!
//! Découpage : `mode` (mode + capacités), `fan_trait` (le contrat), `tpacpi`,
//! `hwmon` (ouverture + E/S), `hwmon_fan` (implémentation du contrat), `mock`.

mod fan_trait;
mod hwmon;
mod hwmon_fan;
mod mock;
mod mode;
mod tpacpi;

pub use fan_trait::FanBackend;
pub use hwmon::HwmonFan;
pub use mock::MockFan;
pub use mode::{Caps, FanMode};
pub use tpacpi::{parse_tpacpi_state, TpacpiFan, TpacpiState};

#[cfg(test)]
mod tests;
