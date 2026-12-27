//! Résolution des descripteurs : un backend par ventilateur déclaré.
use super::*;
use anyhow::{bail, Result};
use crate::config::Config;
use crate::devices::DeviceSpec;

/// Associe chaque ventilateur de la configuration à un backend détecté.
pub(crate) fn map_devices(config: &Config, specs: &[DeviceSpec]) -> Result<Vec<DeviceSpec>> {
    if specs.is_empty() {
        bail!("aucun backend de ventilation détecté");
    }
    let mut mapping = Vec::with_capacity(config.fans.len());
    for (index, fan) in config.fans.iter().enumerate() {
        let selector = fan.device.trim();
        let spec = if selector.is_empty() || selector == "auto" {
            if config.fans.len() == specs.len() {
                specs[index].clone()
            } else if config.fans.len() == 1 {
                specs[0].clone()
            } else {
                specs[index % specs.len()].clone()
            }
        } else {
            match specs.iter().find(|s| s.id() == selector) {
                Some(spec) => spec.clone(),
                None => bail!(
                    "fan « {} » : backend « {} » inconnu (disponibles : {})",
                    fan.name,
                    selector,
                    specs
                        .iter()
                        .map(|s| s.id())
                        .collect::<Vec<_>>()
                        .join(", ")
                ),
            }
        };
        mapping.push(spec);
    }
    // Un même backend physique ne doit pas être piloté par deux politiques.
    for i in 0..mapping.len() {
        for j in (i + 1)..mapping.len() {
            if mapping[i] == mapping[j] {
                bail!(
                    "les ventilateurs « {} » et « {} » pointent sur le même backend {}",
                    config.fans[i].name,
                    config.fans[j].name,
                    mapping[i].id()
                );
            }
        }
    }
    Ok(mapping)
}
