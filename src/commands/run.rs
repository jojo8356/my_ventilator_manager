//! `run` : régulation en continu (le service systemd).
#![allow(unused_imports)]

use super::*;
use std::net::SocketAddr;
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

pub(crate) fn cmd_run(
    cli: &Cli,
    profile: Option<String>,
    duration: Option<f64>,
    once: bool,
    stats_interval: f64,
    no_watchdog: bool,
    max_restarts: Option<u32>,
) -> Result<std::process::ExitCode> {
    let cfg = load_config(cli)?;
    let general = cfg.general.clone();
    let specs = devices::detect_devices(cfg.backend.kind, cli.simulate)?;

    if !util::is_root() && !cli.dry_run && !cli.simulate {
        warn!(
            "exécution sans privilèges root : les écritures dans /sys et /proc \
             seront probablement refusées (utilisez sudo, ou --dry-run pour tester)"
        );
    }

    let listen = match cli.listen.as_deref() {
        Some(text) => Some(parse_listen(text)?),
        None => None,
    };

    let sensors = Arc::new(discover_sensors(cli));
    if sensors.is_empty() {
        bail!(
            "aucun capteur de température détecté : impossible de réguler \
             (chargez coretemp/thinkpad_acpi, ou utilisez --simulate)"
        );
    }

    let plan = Plan::build(
        cfg,
        specs,
        sensors,
        cli.simulate,
        cli.dry_run,
        profile.as_deref(),
    )?;

    let options = RunOptions {
        dry_run: cli.dry_run,
        duration: duration.and_then(|seconds| {
            if seconds > 0.0 {
                Some(Duration::from_secs_f64(seconds))
            } else {
                None
            }
        }),
        once,
        stats_interval: if stats_interval > 0.0 {
            Some(Duration::from_secs_f64(stats_interval))
        } else {
            None
        },
        arm_watchdog_s: if no_watchdog {
            0
        } else {
            general.arm_watchdog_s
        },
        max_restarts: max_restarts.unwrap_or(general.max_restarts),
        restart_backoff: Duration::from_millis(general.restart_backoff_ms),
        listen,
        api_token: resolve_token(cli)?,
    };

    crate::supervisor::run(plan, options)?;
    Ok(std::process::ExitCode::SUCCESS)
}

/// Jeton effectif de l'API : `--api-token`, sinon le contenu de
/// `--api-token-file` (les deux sont exclusifs, clap s'en charge).
fn resolve_token(cli: &Cli) -> Result<Option<String>> {
    if let Some(token) = &cli.api_token {
        return Ok(Some(token.clone()));
    }
    match &cli.api_token_file {
        Some(path) => Ok(Some(crate::api::token::load(path)?)),
        None => Ok(None),
    }
}

/// `--listen` : `127.0.0.1:7654`, `[::1]:7654`, ou un simple numéro de port.
fn parse_listen(text: &str) -> Result<SocketAddr> {
    let text = text.trim();
    if let Ok(addr) = text.parse::<SocketAddr>() {
        return Ok(addr);
    }
    if let Ok(port) = text.parse::<u16>() {
        return Ok(SocketAddr::from(([127, 0, 0, 1], port)));
    }
    bail!("adresse d'écoute invalide « {text} » (attendu : 127.0.0.1:7654, [::1]:7654 ou 7654)")
}

#[cfg(test)]
mod run_tests;

// ---------------------------------------------------------------------------
// calibrate
// ---------------------------------------------------------------------------
