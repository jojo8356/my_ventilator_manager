//! Handlers de lecture (`GET`) : état, ventilateurs, capteurs, courbes, journal.
//!
//! Tous les handlers sont `async` parce que le trait `Handler` d'axum l'exige,
//! même quand le corps est calculé en une ligne : les verrous pris ici sont
//! relâchés avant le `await` suivant, donc un handler ne bloque jamais les
//! threads de régulation plus longtemps qu'un accès à l'état partagé.

#![allow(clippy::unused_async)]

use std::collections::HashMap;
use std::sync::Arc;

use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use log::Level;

use crate::json::Json;
use crate::logging::{level_rank, rank_from_name};

use super::config_dto;
use super::dto;
use super::limits::{DEFAULT_LOG_LINES, MAX_LOG_LINES};
use super::meta;
use super::response::ApiError;
use super::state::ApiState;

/// Paramètres de requête décodés (`?limit=50&level=warn`).
pub type QueryMap = HashMap<String, String>;

/// `GET /` : auto-description (routes, version, jeton, formats).
pub async fn help(State(state): State<Arc<ApiState>>) -> Json {
    meta::help(&state)
}

/// `GET /healthz` : sondage de vie, sans jeton et sans détail.
pub async fn health(State(state): State<Arc<ApiState>>) -> Json {
    let alive = {
        let (mutex, _cv) = &*state.shared;
        let shared = crate::util::lock(mutex);
        shared.sampler_alive
    };
    Json::object(vec![
        ("ok", Json::Bool(alive)),
        ("uptime_s", Json::uint(state.uptime_ms() / 1000)),
        ("fans", Json::uint(state.fan_count() as u64)),
    ])
}

/// `GET /status` : échantillonneur + un objet par ventilateur.
pub async fn status(State(state): State<Arc<ApiState>>) -> Json {
    dto::status(&state)
}

/// `GET /fans` : liste des ventilateurs.
pub async fn fans(State(state): State<Arc<ApiState>>) -> Json {
    let list: Vec<Json> = (0..state.fan_count())
        .map(|index| dto::fan(&state, index))
        .collect();
    Json::object(vec![
        ("count", Json::uint(list.len() as u64)),
        ("fans", Json::Array(list)),
    ])
}

/// `GET /fans/{selector}` : un ventilateur, par indice, nom ou identifiant.
pub async fn fan(
    State(state): State<Arc<ApiState>>,
    Path(selector): Path<String>,
) -> Result<Json, ApiError> {
    // Un segment vide après décodage (`/fans/%0A`) ne désigne aucun ventilateur.
    // Sans ce garde-fou, `resolve_fans("")` répondrait « tous », donc 200.
    if selector.trim().is_empty() {
        return Err(ApiError::not_found("ventilateur « » inconnu"));
    }
    match state.resolve_fans(&selector) {
        Ok(indices) => Ok(dto::fan(&state, indices[0])),
        Err(err) => Err(ApiError::not_found(err.to_string())),
    }
}

/// `GET /sensors` : températures de tous les capteurs.
pub async fn sensors(State(state): State<Arc<ApiState>>) -> Json {
    dto::sensors(&state)
}

/// `GET /config` : configuration effective.
pub async fn config(State(state): State<Arc<ApiState>>) -> Json {
    config_dto::config(&state)
}

/// `GET /curves` : toutes les courbes connues.
pub async fn curves(State(state): State<Arc<ApiState>>) -> Result<Json, ApiError> {
    Ok(config_dto::curves(&state)?)
}

/// `GET /curves/{nom}` : points d'une courbe, ou 404 avec la liste des noms.
pub async fn curve(
    State(state): State<Arc<ApiState>>,
    Path(name): Path<String>,
) -> Result<Json, ApiError> {
    match config_dto::curve(&state, &name)? {
        Some(value) => Ok(value),
        None => {
            let known = config_dto::curve_names(&state)?;
            Err(ApiError::not_found(config_dto::unknown_curve(
                &name, &known,
            )))
        }
    }
}

/// `GET /plan` : groupes d'actionneurs et politiques résolues.
pub async fn plan(State(state): State<Arc<ApiState>>) -> Json {
    config_dto::plan(&state)
}

/// `GET /logs?limit=&level=` : dernières lignes du tampon circulaire.
///
/// `limit` est ramené dans `1..=1000` (une valeur absurde ne fait pas grossir la
/// réponse), `level` inconnu retombe sur `info`.
pub async fn logs(Query(query): Query<QueryMap>) -> Json {
    let limit = query
        .get("limit")
        .and_then(|value| value.parse::<usize>().ok())
        .unwrap_or(DEFAULT_LOG_LINES)
        .clamp(1, MAX_LOG_LINES);
    let min_level = query
        .get("level")
        .and_then(|value| rank_from_name(value))
        .unwrap_or_else(|| level_rank(Level::Info));
    meta::logs(limit, min_level)
}

/// Route inconnue.
pub async fn not_found() -> ApiError {
    ApiError::not_found("route inconnue « … » — voyez GET / pour la liste")
}

/// Méthode connue mais pas pour cette route (`POST /status`, `PUT /mode`…).
pub async fn method_not_allowed() -> ApiError {
    ApiError::new(
        StatusCode::METHOD_NOT_ALLOWED,
        "méthode incorrecte pour cette route (GET ou POST)",
    )
}
