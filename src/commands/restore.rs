//! `restore` : rendre la main au BIOS/EC sur tous les ventilateurs.
#![allow(unused_imports)]

use super::*;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;
use anyhow::{bail, Context, Result};
use clap::{CommandFactory, Parser};
use log::{info, warn};
use crate::backend::FanBackend;
use crate::cli::{Cli, Command};
use crate::config::Config;
use crate::monitor::MonitorOptions;
use crate::sensors::SensorSet;
use crate::supervisor::{Plan, RunOptions};

pub(crate) fn cmd_restore(cli: &Cli) -> Result<std::process::ExitCode> {
    let cfg = Config::load(cli.config.as_deref())?.0;
    let specs = devices::detect_devices(cfg.backend.kind, cli.simulate)?;
    let mut restored = 0usize;
    for spec in &specs {
        let mut backend = spec
            .open()
            .with_context(|| format!("ouverture de {}", spec.id()))?;
        if backend.caps().supports_watchdog {
            if let Err(err) = backend.arm_watchdog(0) {
                warn!("{} : désarmement du watchdog impossible ({err:#})", spec.id());
            }
        }
        backend
            .set_auto()
            .with_context(|| format!("remise en automatique de {}", spec.id()))?;
        println!("{} : mode automatique (BIOS/EC)", spec.id());
        restored += 1;
    }
    println!("{restored} ventilateur(s) rendu(s) au firmware.");
    Ok(std::process::ExitCode::SUCCESS)
}

// ---------------------------------------------------------------------------
// check
// ---------------------------------------------------------------------------
