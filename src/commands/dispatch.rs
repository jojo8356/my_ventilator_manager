//! Aiguillage des sous-commandes.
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

/// Exécute la sous-commande demandée.
pub fn dispatch(cli: &Cli) -> Result<std::process::ExitCode> {
    match &cli.command {
        Command::List => cmd_list(cli),
        Command::Monitor {
            interval,
            samples,
            no_clear,
        } => cmd_monitor(cli, *interval, *samples, *no_clear),
        Command::Run {
            profile,
            duration,
            once,
            stats_interval,
            no_watchdog,
            max_restarts,
        } => cmd_run(
            cli,
            profile.clone(),
            *duration,
            *once,
            *stats_interval,
            *no_watchdog,
            *max_restarts,
        ),
        Command::Calibrate { dwell, max_temp } => cmd_calibrate(cli, *dwell, *max_temp),
        Command::Restore => cmd_restore(cli),
        Command::Check => cmd_check(cli),
        Command::GenConfig { path, force } => cmd_gen_config(path.clone(), *force),
        Command::Completions { shell } => {
            let mut command = Cli::command();
            let name = command.get_name().to_string();
            clap_complete::generate(*shell, &mut command, name, &mut std::io::stdout());
            Ok(std::process::ExitCode::SUCCESS)
        }
    }
}
