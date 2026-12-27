//! API interne HTTP/JSON : lire l'état, commander le démon, sans Rust.
//!
//! Construite sur **axum** (HTTP/1.1, routage typé, extracteurs, middleware) et
//! sur son propre runtime tokio confiné au thread `vm-api` — le superviseur reste
//! un programme à threads bloquants, rien n'est devenu asynchrone ailleurs.
//!
//! # Modèle de sécurité
//!
//! * écoute **loopback par défaut** ; toute autre adresse exige un jeton, sinon
//!   le démon refuse de démarrer ([`serve`]) ;
//! * jeton transmis par en-tête uniquement (`X-Api-Token` ou
//!   `Authorization: Bearer …`), jamais par URL — les URL finissent dans les
//!   journaux ; comparaison à durée constante ([`auth`]) ;
//! * `GET /healthz` est le seul point anonyme et ne divulgue rien ;
//! * corps limité à 16 Kio, 32 requêtes en vol au maximum, toute erreur dans la
//!   même forme `{"ok":false,"error":"…"}`, réponses en `no-store` ;
//! * l'API **partage** les `Arc` du superviseur : pas de second chemin de
//!   décision, donc rien à resynchroniser.
//!
//! # Découpage
//!
//! | fichier | rôle |
//! |---|---|
//! | `router` | table des routes et empilement des couches |
//! | `auth` | authentification, jeton, adresse locale |
//! | `read` / `write` | handlers `GET` / `POST` |
//! | `state` | `ApiState` (les `Arc` partagés) |
//! | `dto`, `config_dto`, `meta` | construction des documents JSON |
//! | `response` | `IntoResponse`, erreurs normalisées |
//! | `limits` | plafonds (corps, concurrence, journal) |
//! | `token` | lecture du jeton depuis un fichier |
//! | `server` | runtime tokio, écoute, arrêt propre |
//!
//! Tests : `tests` (lecture et routage), `security_tests` (jeton, entrées
//! hostiles, limites), `write_tests` (commandes), `auth_tests` (comparaison et
//! adresses). Le parcours réel sur une socket est couvert par `tests/api_e2e.rs`.

mod auth;
mod config_dto;
mod curves_dto;
mod dto;
mod limits;
mod meta;
mod read;
mod response;
mod router;
mod server;
mod state;
mod write;
mod write_fields;

pub mod token;

pub use response::{ApiError, Reply};
pub use router::app;
pub use server::{serve, ApiHandle};
pub use state::ApiState;

/// En-tête portant le jeton d'API (`X-Api-Token`).
pub use auth::TOKEN_HEADER;

#[cfg(test)]
mod auth_tests;
#[cfg(test)]
mod input_tests;
#[cfg(test)]
mod security_tests;
#[cfg(test)]
mod support;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod write_tests;
