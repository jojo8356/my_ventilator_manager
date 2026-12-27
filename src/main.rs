//! `ventilator-manager` — gestion intelligente des ventilateurs sous Linux
//! (ThinkPad et matériel `hwmon`).
//!
//! Organisation des modules :
//!
//! | module | rôle |
//! |---|---|
//! | [`cli`] | définition des arguments (clap) |
//! | [`config`] | lecture/validation du TOML, courbes, profils |
//! | [`sensors`] | découverte et lecture des capteurs de température |
//! | [`devices`] | détection des ventilateurs, descripteurs réouvrables |
//! | [`backend`] | E/S matérielles (`thinkpad_acpi`, `hwmon`, simulation) |
//! | [`curve`] | courbes, hystérésis, pentes |
//! | [`controller`] | fusion/lissage/anticipation → consigne PWM (logique pure) |
//! | [`supervisor`] | threads, supervision, arrêt propre, watchdog |
//! | [`monitor`] | affichage temps réel en lecture seule |
//! | [`calibrate`] | mesure consigne → régime |
//! | [`mock`] | monde simulé (tests et `--simulate`) |
//! | [`signals`] | SIGINT/SIGTERM → arrêt propre |
//! | [`util`] | sysfs/procfs, verrous tolérants, conversions |
//!
//! Tout ce qui touche au matériel est dans `backend` + `util`; tout ce qui décide
//! est dans `curve` + `controller` (sans E/S, donc testable).

// Quelques accesseurs publics forment une API volontairement complète (tests,
// extensions futures) sans être tous utilisés par le binaire.
#![allow(dead_code)]

mod backend;
mod calibrate;
mod cli;
mod config;
mod controller;
mod curve;
mod devices;
mod mock;
mod monitor;
mod sensors;
mod signals;
mod supervisor;
mod util;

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

fn main() -> std::process::ExitCode {
    let cli = Cli::parse();
    init_logging(&cli);

    // Un panic ne doit jamais laisser le ventilateur en mode manuel sans le dire.
    std::panic::set_hook(Box::new(|info| {
        eprintln!("ventilator-manager : erreur interne — {info}");
        eprintln!(
            "Si le ventilateur est resté bloqué en mode manuel, exécutez :\n  \
             sudo ventilator-manager restore"
        );
    }));

    match dispatch(&cli) {
        Ok(code) => code,
        Err(err) => {
            log::error!("{err:#}");
            std::process::ExitCode::FAILURE
        }
    }
}

fn init_logging(cli: &Cli) {
    let default_level = if cli.quiet {
        "error"
    } else {
        match cli.verbose {
            0 => "info",
            1 => "debug",
            _ => "trace",
        }
    };
    // RUST_LOG reste prioritaire : pratique pour cibler un module.
    let env = env_logger::Env::default().default_filter_or(default_level);
    env_logger::Builder::from_env(env).init();
}

/// Exécute la sous-commande demandée.
fn dispatch(cli: &Cli) -> Result<std::process::ExitCode> {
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

fn discover_sensors(cli: &Cli) -> SensorSet {
    if cli.simulate {
        SensorSet::mock()
    } else {
        SensorSet::discover()
    }
}

fn load_config(cli: &Cli) -> Result<Config> {
    let (cfg, origin) = Config::load(cli.config.as_deref())?;
    info!("configuration : {origin}");
    Ok(cfg)
}

// ---------------------------------------------------------------------------
// list
// ---------------------------------------------------------------------------

fn cmd_list(cli: &Cli) -> Result<std::process::ExitCode> {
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

fn cmd_monitor(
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
    monitor::run(&sensors, &specs, &options)?;
    Ok(std::process::ExitCode::SUCCESS)
}

// ---------------------------------------------------------------------------
// run
// ---------------------------------------------------------------------------

fn cmd_run(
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
    };

    supervisor::run(plan, options)?;
    Ok(std::process::ExitCode::SUCCESS)
}

// ---------------------------------------------------------------------------
// calibrate
// ---------------------------------------------------------------------------

fn cmd_calibrate(cli: &Cli, dwell: f64, max_temp: f32) -> Result<std::process::ExitCode> {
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

    let options = calibrate::CalibrateOptions {
        dwell: Duration::from_secs_f64(dwell.max(3.0)),
        max_temp: max_temp.clamp(60.0, 100.0),
    };
    calibrate::run(&specs, &sensors, &options)?;
    Ok(std::process::ExitCode::SUCCESS)
}

// ---------------------------------------------------------------------------
// restore
// ---------------------------------------------------------------------------

fn cmd_restore(cli: &Cli) -> Result<std::process::ExitCode> {
    let cfg = Config::load(cli.config.as_deref())?.0;
    let specs = devices::detect_devices(cfg.backend.kind, cli.simulate)?;
    let mut restored = 0usize;
    for spec in &specs {
        let mut backend = spec
            .open()
            .with_context(|| format!("ouverture de {}", spec.id()))?;
        if backend.caps().supports_watchdog {
            if let Err(err) = backend.arm_watchdog(0) {
                warn!("{} : désarmement du watchdog impossible ({err:#})", spec.id());
            }
        }
        backend
            .set_auto()
            .with_context(|| format!("remise en automatique de {}", spec.id()))?;
        println!("{} : mode automatique (BIOS/EC)", spec.id());
        restored += 1;
    }
    println!("{restored} ventilateur(s) rendu(s) au firmware.");
    Ok(std::process::ExitCode::SUCCESS)
}

// ---------------------------------------------------------------------------
// check
// ---------------------------------------------------------------------------

fn cmd_check(cli: &Cli) -> Result<std::process::ExitCode> {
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

fn cmd_gen_config(path: Option<PathBuf>, force: bool) -> Result<std::process::ExitCode> {
    let target = util::expand_tilde(
        path.unwrap_or_else(|| PathBuf::from(config::SYSTEM_CONFIG)),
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
    std::fs::write(&target, config::BUILTIN_TOML)
        .with_context(|| format!("écriture de {}", target.display()))?;
    println!("configuration écrite dans {}", target.display());
    Ok(std::process::ExitCode::SUCCESS)
}

/// Rend visible pour les tests l'inventaire de détection sans toucher au matériel.
#[cfg(test)]
mod tests {
    use super::*;
    use crate::devices::DeviceSpec;

    #[test]
    fn cli_is_well_formed() {
        // Vérifie que clap lui-même est cohérent (arguments, conflits).
        Cli::command().debug_assert();
    }

    #[test]
    fn simulate_plan_is_buildable() {
        let sensors = Arc::new(SensorSet::mock());
        let specs = vec![DeviceSpec::Mock { channel: 1 }];
        let plan = Plan::build(
            Config::builtin().expect("config"),
            specs,
            sensors,
            true,
            true,
            None,
        )
        .expect("plan simulé");
        assert_eq!(plan.policies.len(), 1);
    }
}
