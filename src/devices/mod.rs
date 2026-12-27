//! Détection du matériel : quels ventilateurs existent, et comment les ouvrir.
//!
//! L'ordre de préférence par défaut (`auto`) :
//!
//! 1. `/proc/acpi/ibm/fan` **si** `fan_control=1` : interface ThinkPad native,
//!    crans 0..7, watchdog matériel ;
//! 2. sinon tous les canaux `pwmN` des `hwmon` qui exposent `pwmN_enable`
//!    (ThinkPad récent, ASUS, Dell, cartes mères…) : un par canal, avec le nom
//!    de la puce comme étiquette lisible.
//!
//! `backend = "tpacpi"` ou `"hwmon"` force l'ordre ; `--simulate` court-circuite
//! tout et branche un ventilateur simulé.
//!
//! Découpage : `spec` (descripteur), `detect` (helpers système),
//! `detect_fans` (stratégies), `diag` (diagnostic `list`/`check`).

mod detect;
mod detect_fans;
mod diag;
mod spec;

pub(crate) use detect::{hwmon_dirs, pwm_channels};
pub use detect::{fan_control_enabled, hwmon_devices, tpacpi_available, tpacpi_experimental};
pub use detect_fans::detect_devices;
pub use diag::{describe_environment, open_all};
pub use spec::DeviceSpec;

/// Interface procfs de `thinkpad_acpi`.
pub const PROC_TPACPI_FAN: &str = "/proc/acpi/ibm/fan";
/// Températures ACPI ThinkPad (`/proc/acpi/ibm/thermal`).
pub const PROC_TPACPI_THERMAL: &str = "/proc/acpi/ibm/thermal";

#[cfg(test)]
mod tests;
