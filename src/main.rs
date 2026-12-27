//! `ventilator-manager` — gestion intelligente des ventilateurs sous Linux
//! (ThinkPad et matériel `hwmon`).
//!
//! Organisation des modules :
//!
//! | module | rôle |
//! |---|---|
//! | [`cli`] | définition des arguments (clap) |
//! | [`commands`] | implémentation des sous-commandes |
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
mod commands;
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

use clap::{CommandFactory, Parser};

use crate::cli::Cli;
use crate::commands::dispatch;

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

/// Rend visible pour les tests l'inventaire de détection sans toucher au matériel.
#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    use crate::config::Config;
    use crate::devices::DeviceSpec;
    use crate::sensors::SensorSet;
    use crate::supervisor::Plan;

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
