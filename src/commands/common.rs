//! Helpers partagés par les sous-commandes (capteurs, configuration).
use super::*;
use crate::cli::Cli;
use crate::config::Config;
use crate::sensors::SensorSet;
use anyhow::Result;
use clap::{CommandFactory, Parser};
use log::info;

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
