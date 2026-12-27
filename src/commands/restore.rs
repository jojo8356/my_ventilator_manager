//! `restore` : rendre la main au BIOS/EC sur tous les ventilateurs.
use super::*;
use crate::cli::Cli;
use crate::config::Config;
use anyhow::{Context, Result};
use clap::{CommandFactory, Parser};
use log::warn;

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
                warn!(
                    "{} : désarmement du watchdog impossible ({err:#})",
                    spec.id()
                );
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
