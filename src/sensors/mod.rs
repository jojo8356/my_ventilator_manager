//! Découverte et lecture des capteurs de température.
//!
//! Trois APIs selon l'âge de la machine :
//! - `hwmon` (`/sys/class/hwmon/hwmonN`) : le bon élève, `tempN_input` en
//!   millièmes de °C, `label`/`name` stables ;
//! - `thermal_zone` : passe-partout ACPI, une zone par paquet CPU/GPU ;
//! - `/proc/acpi/ibm/thermal` : ThinkPad historique, champs `x` pollués par le
//!   watchdog EC quand `fan_control=1`.
//!
//! Une valeur aberrante (0 °C, > 120 °C) est écartée : un capteur qui répond
//! `-273` ou `0` ne doit pas faire croire au programme qu'il fait froid.
//!
//! Découpage : `sensor` (types), `discover` (découverte), `select` (motifs et
//! alias), `load` (lectures), `cpu` (charge CPU), `basic` (accès à la liste).

mod basic;
mod cpu;
mod discover;
mod load;
mod select;
mod sensor;

pub use cpu::CpuLoadSampler;
pub use discover::SensorSet;
pub use sensor::{MockKind, TempSensor};

#[cfg(test)]
mod tests;
