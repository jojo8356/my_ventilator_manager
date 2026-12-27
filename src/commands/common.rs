//! Helpers partagés par les sous-commandes (capteurs, configuration).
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

pub(crate) fn discover_sensors(cli: &Cli) -> SensorSet {
    if cli.simulate {
        SensorSet::mock()
    } else {
        SensorSet::discover()
    }
}

pub(crate) fn load_config(cli: &Cli) -> Result<Config> {
    let (cfg, origin) = Config::load(cli.config.as_deref())?;
    info!("configuration : {origin}");
    Ok(cfg)
}

// ---------------------------------------------------------------------------
// list
// ---------------------------------------------------------------------------
