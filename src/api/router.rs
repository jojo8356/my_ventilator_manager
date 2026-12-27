//! Table de routage de l'API (axum).
//!
//! Une ligne par route : ajouter une fonctionnalité consiste à écrire un handler
//! puis à l'inscrire ici — l'authentification, les limites de corps, la borne de
//! concurrence et les réponses d'erreur JSON sont déjà branchées par les couches
//! ci-dessous, dans cet ordre d'application.
//!
//! | couche | rôle |
//! |---|---|
//! | `auth::require` | 401 avant tout traitement (sauf `/healthz`) |
//! | `ConcurrencyLimitLayer` | au plus 32 requêtes en vol |
//! | `DefaultBodyLimit` | 16 Kio de corps maximum (413 au-delà) |
//! | `fallback` / `method_not_allowed_fallback` | 404 et 405 en JSON |

use std::sync::Arc;

use axum::extract::DefaultBodyLimit;
use axum::middleware;
use axum::routing::{get, post};
use axum::Router;
use tower::limit::ConcurrencyLimitLayer;

use super::auth;
use super::limits::{MAX_BODY, MAX_INFLIGHT};
use super::read;
use super::state::ApiState;
use super::write;

/// Construit le routeur complet, prêt pour `axum::serve`.
///
/// Le routeur n'est **pas** enveloppé dans `into_make_service_with_connect_info`
/// ici : c'est [`super::server::serve`] qui le fait, et les tests appellent le
/// routeur directement (`tower::ServiceExt::oneshot`) en injectant eux-mêmes
/// `ConnectInfo`.
pub fn app(state: Arc<ApiState>) -> Router {
    Router::new()
        .route("/", get(read::help))
        .route("/healthz", get(read::health))
        .route("/status", get(read::status))
        .route("/fans", get(read::fans))
        .route("/fans/{selector}", get(read::fan))
        .route("/sensors", get(read::sensors))
        .route("/config", get(read::config))
        .route("/curves", get(read::curves))
        .route("/curves/{name}", get(read::curve))
        .route("/plan", get(read::plan))
        .route("/logs", get(read::logs))
        .route("/mode", post(write::mode))
        .route("/dry-run", post(write::dry_run))
        .route("/restore", post(write::restore))
        .route("/stop", post(write::stop))
        .fallback(read::not_found)
        .method_not_allowed_fallback(read::method_not_allowed)
        .layer(DefaultBodyLimit::max(MAX_BODY))
        .layer(ConcurrencyLimitLayer::new(MAX_INFLIGHT))
        .layer(middleware::from_fn_with_state(state.clone(), auth::require))
        .with_state(state)
}
