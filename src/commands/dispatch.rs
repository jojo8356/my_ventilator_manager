//! Aiguillage des sous-commandes.
use super::*;
use crate::cli::{Cli, Command};
use anyhow::Result;
use clap::{CommandFactory, Parser};

/// Exécute la sous-commande demandée.
pub fn dispatch(cli: &Cli) -> Result<std::process::ExitCode> {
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
