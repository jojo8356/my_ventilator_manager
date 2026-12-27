//! `calibrate` : mesure consigne → régime.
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

pub(crate) fn cmd_calibrate(cli: &Cli, dwell: f64, max_temp: f32) -> Result<std::process::ExitCode> {
    let cfg = load_config(cli)?;
    let specs = devices::detect_devices(cfg.backend.kind, cli.simulate)?;
    let sensors = discover_sensors(cli);
    if sensors.is_empty() {
        bail!("aucun capteur de température : calibration impossible sans mesure");
    }
    if !util::is_root() && !cli.simulate {
        bail!("calibrate a besoin des droits root (écriture des attributs PWM)");
    }
    signals::install();

    let options = crate::calibrate::CalibrateOptions {
        dwell: Duration::from_secs_f64(dwell.max(3.0)),
        max_temp: max_temp.clamp(60.0, 100.0),
    };
    crate::calibrate::run(&specs, &sensors, &options)?;
    Ok(std::process::ExitCode::SUCCESS)
}

// ---------------------------------------------------------------------------
// restore
// ---------------------------------------------------------------------------
