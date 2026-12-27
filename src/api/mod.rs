//! API interne HTTP + JSON : piloter et interroger le démon sans Rust.
//!
//! Objectif : qu'un script shell, un widget, un Grafana, un plugin Waybar ou un
//! programme Go/Python puisse **lire** l'état (températures, PWM, régime, raison
//! de la consigne, journal) et **agir** (consigne manuelle temporaire, retour en
//! automatique, `--dry-run`, remise au BIOS, arrêt) sans lier de bibliothèque ni
//! parler le protocole interne.
//!
//! Caractéristiques :
//! - HTTP/1.1 sur une socket TCP, `Content-Type: application/json` ;
//! - corps accepté en **objet JSON plat** (`{"mode":"manual","pwm":128}`) ou en
//!   **formulaire** (`mode=manual&pwm=128`), au choix du client ;
//! - écoute **127.0.0.1** par défaut ; toute autre adresse exige `--api-token`
//!   (sinon le démon refuse de démarrer) ;
//! - une requête par connexion, `Connection: close`, délai de 5 s ;
//! - aucune donnée dupliquée : l'API lit la même télémétrie que le superviseur.
//!
//! Exemples :
//!
//! ```text
//! curl -s localhost:7654/status | jq '.fan[0].temp_c, .fan[0].pwm'
//! curl -s -X POST localhost:7654/mode -d '{"mode":"manual","pwm":160,"ttl_s":60}'
//! curl -s -X POST localhost:7654/mode -d 'mode=auto'
//! curl -s 'localhost:7654/logs?limit=20&level=warn' | jq -r '.lines[].msg'
//! ```
//!
//! Découpage : `http` + `response` (protocole), `state` (contexte partagé),
//! `dto` (état et ventilateurs), `meta` (journal, aide), `config_dto`
//! (configuration, courbes, plan), `routes` (table de routage), `commands`
//! (actions), `server` (socket et cycle de vie).

mod commands;
mod config_dto;
mod dto;
mod http;
mod meta;
mod response;
mod routes;
mod server;
mod state;

pub use server::{serve, ApiConfig};
pub use state::ApiState;

#[cfg(test)]
mod command_tests;
#[cfg(test)]
mod tests;
