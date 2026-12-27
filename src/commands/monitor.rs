//! `monitor` : affichage temps réel, lecture seule.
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

pub(crate) fn cmd_monitor(
    cli: &Cli,
    interval: f64,
    samples: Option<u64>,
    no_clear: bool,
) -> Result<std::process::ExitCode> {
    let cfg = load_config(cli)?;
    let sensors = discover_sensors(cli);
    let specs = devices::detect_devices(cfg.backend.kind, cli.simulate)?;
    signals::install();

    let options = MonitorOptions {
        interval: Duration::from_secs_f64(interval.clamp(0.1, 60.0)),
        samples,
        json: cli.json,
        clear: !no_clear,
    };
    crate::monitor::run(&sensors, &specs, &options)?;
    Ok(std::process::ExitCode::SUCCESS)
}

// ---------------------------------------------------------------------------
// run
// ---------------------------------------------------------------------------
