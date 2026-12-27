//! Tests d'intégration de la ligne de commande (clap), vus de l'extérieur.
//!
//! On vérifie le contrat public : quelles combinaisons d'arguments sont
//! acceptées, lesquelles doivent échouer, et qu'un `--help` reste cohérent. Ces
//! tests n'ouvrent aucun fichier et ne demandent aucun privilège.

use clap::{CommandFactory, Parser};
use ventilator_manager::cli::Cli;
use ventilator_manager::logging::LogFormat;

fn parse(args: &[&str]) -> Result<Cli, clap::Error> {
    let mut full = vec!["ventilator-manager"];
    full.extend_from_slice(args);
    Cli::try_parse_from(full)
}

#[test]
fn the_definition_is_coherent() {
    // Détecte les conflits, arguments dupliqués ou valeurs par défaut invalides.
    Cli::command().debug_assert();
}

#[test]
fn defaults_are_conservative() {
    let cli = parse(&["list"]).expect("list");
    assert_eq!(cli.log_format, LogFormat::Text);
    assert!(cli.listen.is_none());
    assert!(cli.api_token_file.is_none());
    assert!(!cli.dry_run);
    assert!(!cli.simulate);
    assert!(!cli.quiet);
    assert_eq!(cli.verbose, 0);
}

#[test]
fn global_flags_are_accepted_before_and_after_the_subcommand() {
    let before = parse(&["--log-format", "json", "--simulate", "list"]).expect("avant");
    assert_eq!(before.log_format, LogFormat::Json);
    assert!(before.simulate);

    let after = parse(&["list", "--log-format", "json", "--simulate"]).expect("après");
    assert_eq!(after.log_format, LogFormat::Json);
    assert!(after.simulate);
}

#[test]
fn an_unknown_log_format_is_refused() {
    assert!(parse(&["list", "--log-format", "yaml"]).is_err());
    assert!(parse(&["list", "--log-format", ""]).is_err());
}

#[test]
fn the_token_and_the_token_file_are_mutually_exclusive() {
    assert!(parse(&[
        "run",
        "--api-token",
        "secret",
        "--api-token-file",
        "/tmp/jeton"
    ])
    .is_err());
    assert!(parse(&["run", "--api-token", "secret"]).is_ok());
    assert!(parse(&["run", "--api-token-file", "/tmp/jeton"]).is_ok());
}

#[test]
fn listen_accepts_a_string_and_is_validated_later() {
    let cli = parse(&["run", "--listen", "127.0.0.1:0"]).expect("listen");
    assert_eq!(cli.listen.as_deref(), Some("127.0.0.1:0"));
    // La validation syntaxique appartient à `commands::run` (elle dépend du
    // contexte) : `--listen` reste une chaîne libre côté clap.
    assert!(parse(&["run", "--listen", "n'importe quoi"]).is_ok());
}

#[test]
fn a_subcommand_is_required_and_unknown_ones_are_refused() {
    assert!(parse(&[]).is_err());
    assert!(parse(&["nawak"]).is_err());
    assert!(parse(&["list", "--inconnu"]).is_err());
}

#[test]
fn numeric_arguments_reject_garbage() {
    assert!(parse(&["monitor", "--interval", "zero"]).is_err());
    assert!(parse(&["calibrate", "--max-temp", "trop"]).is_err());
    assert!(parse(&["run", "--duration=-5"]).is_ok()); // signe accepté : borné par le code
    assert!(parse(&["monitor", "--interval", "0.5"]).is_ok());
}
