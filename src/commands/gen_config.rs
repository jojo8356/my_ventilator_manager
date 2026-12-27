//! `gen-config` : écrit une configuration commentée prête à l'emploi.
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

pub(crate) fn cmd_gen_config(path: Option<PathBuf>, force: bool) -> Result<std::process::ExitCode> {
    let target = util::expand_tilde(
        path.unwrap_or_else(|| PathBuf::from(crate::config::SYSTEM_CONFIG)),
    );
    if target.exists() && !force {
        bail!(
            "{} existe déjà : utilisez --force pour l'écraser",
            target.display()
        );
    }
    if let Some(parent) = target.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent)
                .with_context(|| format!("création de {}", parent.display()))?;
        }
    }
    std::fs::write(&target, crate::config::BUILTIN_TOML)
        .with_context(|| format!("écriture de {}", target.display()))?;
    println!("configuration écrite dans {}", target.display());
    Ok(std::process::ExitCode::SUCCESS)
}
