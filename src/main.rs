//! Point d'entrée du binaire `ventilator-manager`.
//!
//! Toute la logique vit dans la bibliothèque (`ventilator_manager`, voir
//! `src/lib.rs`) : ce fichier se limite à analyser les arguments, installer la
//! journalisation et le crochet de panique, puis traduire le résultat en code de
//! sortie. C'est aussi ce qui rend le crate testable de l'extérieur
//! (répertoire `tests/`).

use clap::Parser;

use ventilator_manager::cli::Cli;
use ventilator_manager::commands::dispatch;
use ventilator_manager::logging;

fn main() -> std::process::ExitCode {
    let cli = Cli::parse();
    logging::init(cli.log_format, cli.quiet, cli.verbose);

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
