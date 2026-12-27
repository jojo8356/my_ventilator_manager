//! `list` : inventaire matériel et capteurs, sans rien piloter.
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

pub(crate) fn cmd_list(cli: &Cli) -> Result<std::process::ExitCode> {
    let cfg = load_config(cli)?;
    let sensors = discover_sensors(cli);

    println!("== configuration ==");
    println!("  backend demandé : {:?}", cfg.backend.kind);

    println!("== environnement ==");
    for line in devices::describe_environment() {
        println!("  {line}");
    }

    println!("== capteurs de température ({}) ==", sensors.len());
    for sensor in sensors.all() {
        match sensor.read_c() {
            Some(value) => println!("  {:<44} {:>6.1} °C", sensor.describe(), value),
            None => println!("  {:<44}    n/a", sensor.describe()),
        }
    }

    println!("== ventilateurs pilotables ==");
    match devices::detect_devices(cfg.backend.kind, cli.simulate) {
        Ok(specs) => {
            for spec in &specs {
                match spec.open() {
                    Ok(mut backend) => {
                        let rpm = backend.read_rpm().unwrap_or(None);
                        let mode = backend.read_mode().unwrap_or(crate::backend::FanMode::Unknown);
                        println!(
                            "  {:<22} {:<34} {:>6} tr/min  {}",
                            spec.id(),
                            spec.path_desc(),
                            rpm.map(|r| r.to_string())
                                .unwrap_or_else(|| "n/a".to_string()),
                            mode.label()
                        );
                    }
                    Err(err) => println!("  {:<22} erreur : {err:#}", spec.id()),
                }
            }
            println!();
            println!("Suivre en direct : ventilator-manager monitor");
            println!("Tester sans matériel : ventilator-manager run --simulate");
        }
        Err(err) => {
            println!("  aucun ({err:#})");
        }
    }
    Ok(std::process::ExitCode::SUCCESS)
}

// ---------------------------------------------------------------------------
// monitor
// ---------------------------------------------------------------------------
