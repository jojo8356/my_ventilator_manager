//! Descripteur d'un ventilateur physique (ce qu'il faut pour l'ouvrir).
#![allow(unused_imports)]

use super::*;
use std::fs;
use std::path::{Path, PathBuf};
use anyhow::{bail, Context, Result};
use crate::backend::{FanBackend, HwmonFan, MockFan, TpacpiFan};
use crate::config::BackendKind;
use crate::util;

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
