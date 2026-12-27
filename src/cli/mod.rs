//! Interface en ligne de commande (clap, mode `derive`).
//!
//! Deux familles d'options :
//! * globales (`-v`, `-c`, `--dry-run`, `--simulate`, `--json`) ;
//! * propres à une sous-commande.
//!
//! `--dry-run` et `--simulate` sont volontairement globaux : on peut ainsi
//! valider une configuration complète (`check --simulate`) ou rejouer une courbe
//! (`run --dry-run`) sans jamais écrire dans le matériel.

mod command;
mod help;

pub use command::Command;

use crate::logging::LogFormat;
use clap::Parser;
use help::AFTER_HELP;
use std::path::PathBuf;

/// Ligne de commande complète.
#[derive(Parser, Debug)]
#[command(
    name = "ventilator-manager",
    version,
    about = "Gestion intelligente des ventilateurs (ThinkPad / hwmon) : courbes, hystérésis, supervision",
    after_help = AFTER_HELP,
    propagate_version = true
)]
pub struct Cli {
    /// Verbosité : -v (debug), -vv (trace)
    #[arg(short = 'v', long = "verbose", action = clap::ArgAction::Count, global = true)]
    pub verbose: u8,

    /// N'affiche que les erreurs
    #[arg(short = 'q', long = "quiet", global = true)]
    pub quiet: bool,

    /// Fichier de configuration TOML
    #[arg(short = 'c', long = "config", value_name = "FICHIER", global = true)]
    pub config: Option<PathBuf>,

    /// N'écrit rien dans le matériel : journalise seulement les consignes
    #[arg(long = "dry-run", global = true)]
    pub dry_run: bool,

    /// Utilise un ventilateur et des capteurs simulés (aucun privilège requis)
    #[arg(long = "simulate", global = true)]
    pub simulate: bool,

    /// Sortie JSON (pour `list` et `monitor`)
    #[arg(long = "json", global = true)]
    pub json: bool,

    /// Format du journal : `text` (lisible) ou `json` (une ligne = un objet)
    #[arg(
        long = "log-format",
        value_name = "FORMAT",
        value_enum,
        default_value = "text",
        global = true
    )]
    pub log_format: LogFormat,

    /// Écoute une API HTTP/JSON sur ADRESSE, ex. `127.0.0.1:7654` (commande `run`)
    #[arg(long = "listen", value_name = "ADRESSE", global = true)]
    pub listen: Option<String>,

    /// Jeton exigé par l'API ; obligatoire si `--listen` sort du loopback
    ///
    /// Visible dans `ps` : préférez `--api-token-file`.
    #[arg(
        long = "api-token",
        value_name = "JETON",
        env = "VM_API_TOKEN",
        global = true
    )]
    pub api_token: Option<String>,

    /// Fichier contenant le jeton d'API (0600 recommandé, invisible dans `ps`)
    #[arg(
        long = "api-token-file",
        value_name = "FICHIER",
        env = "VM_API_TOKEN_FILE",
        global = true,
        conflicts_with = "api_token"
    )]
    pub api_token_file: Option<PathBuf>,

    #[command(subcommand)]
    pub command: Command,
}
