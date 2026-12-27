//! `check` : diagnostic complet (permissions, watchdog, cohérence).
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

pub(crate) fn cmd_check(cli: &Cli) -> Result<std::process::ExitCode> {
    let mut checks: Vec<(bool, String)> = Vec::new();

    checks.push((util::is_root(), "privilèges root (écriture sysfs/procfs)".to_string()));

    match devices::fan_control_enabled() {
        Some(true) => checks.push((true, "thinkpad_acpi : fan_control=1".to_string())),
        Some(false) => checks.push((
            false,
            "thinkpad_acpi : fan_control=0 → écritures refusées (voir docs/installation.md)".to_string(),
        )),
        None => checks.push((false, "thinkpad_acpi : module non chargé".to_string())),
    }

    checks.push((
        std::path::Path::new(devices::PROC_TPACPI_FAN).exists(),
        format!("{} présent", devices::PROC_TPACPI_FAN),
    ));

    let sensors = discover_sensors(cli);
    checks.push((
        !sensors.is_empty(),
        format!("capteurs de température détectés : {}", sensors.len()),
    ));

    let config_result = Config::load(cli.config.as_deref());
    match &config_result {
        Ok((cfg, origin)) => {
            checks.push((true, format!("configuration lisible : {origin}")));
            match cfg.validate() {
                Ok(()) => checks.push((true, "configuration valide".to_string())),
                Err(err) => checks.push((false, format!("configuration invalide : {err:#}"))),
            }
        }
        Err(err) => checks.push((false, format!("configuration illisible : {err:#}"))),
    }

    let backend_kind = config_result
        .as_ref()
        .map(|(cfg, _)| cfg.backend.kind)
        .unwrap_or_default();

    match devices::detect_devices(backend_kind, cli.simulate) {
        Ok(specs) => {
            for spec in &specs {
                match spec.open() {
                    Ok(mut backend) => {
                        let caps = backend.caps();
                        checks.push((true, format!("backend {} ouvrable ({})", spec.id(), spec.path_desc())));
                        checks.push((
                            caps.supports_watchdog,
                            if caps.supports_watchdog {
                                format!("{} : watchdog matériel disponible", spec.id())
                            } else {
                                format!("{} : pas de watchdog matériel", spec.id())
                            },
                        ));
                        match backend.read_rpm() {
                            Ok(Some(rpm)) => {
                                checks.push((true, format!("{} : tachymètre {} tr/min", spec.id(), rpm)))
                            }
                            Ok(None) => checks.push((
                                false,
                                format!("{} : pas de tachymètre lisible", spec.id()),
                            )),
                            Err(err) => checks.push((
                                false,
                                format!("{} : tachymètre illisible ({err:#})", spec.id()),
                            )),
                        }
                    }
                    Err(err) => checks.push((false, format!("{} : ouverture impossible ({err:#})", spec.id()))),
                }
            }
        }
        Err(err) => checks.push((false, format!("aucun backend : {err:#}"))),
    }

    println!("== diagnostic ==");
    let mut problems = 0usize;
    for (ok, message) in &checks {
        if *ok {
            println!("  [ok]   {message}");
        } else {
            println!("  [!!]   {message}");
            problems += 1;
        }
    }
    println!();
    if problems == 0 {
        println!("Tout est en ordre : `sudo ventilator-manager run` peut démarrer.");
        Ok(std::process::ExitCode::SUCCESS)
    } else {
        println!("{problems} point(s) à corriger. Voir docs/installation.md");
        Ok(std::process::ExitCode::FAILURE)
    }
}

// ---------------------------------------------------------------------------
// gen-config
// ---------------------------------------------------------------------------
