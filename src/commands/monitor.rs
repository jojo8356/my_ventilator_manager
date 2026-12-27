//! `monitor` : affichage temps réel, lecture seule.
use super::*;
use std::time::Duration;
use anyhow::Result;
use clap::{CommandFactory, Parser};
use crate::cli::Cli;
use crate::monitor::MonitorOptions;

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
