//! Table de routage de l'API interne.
//!
//! Tout est synchrone et sans allocation inutile : on lit la télémétrie, on
//! répond. Les seules écritures possibles sont une consigne manuelle temporaire,
//! le basculement `--dry-run`, la remise au BIOS et l'arrêt du démon — chacune
//! journalisée, donc visible dans `GET /logs` et dans le journal systemd.

use std::net::SocketAddr;

use crate::json::Json;
use crate::logging::level_rank;

use super::commands;
use super::config_dto;
use super::dto;
use super::http::{Method, Request, Response};
use super::meta;
use super::state::ApiState;

/// Nombre de lignes de log renvoyées par défaut.
const DEFAULT_LOG_LINES: usize = 100;
/// Plafond de lignes de log par requête.
const MAX_LOG_LINES: usize = 1000;

/// Point d'entrée : autorisation, routage, réponse.
pub fn handle(state: &ApiState, request: &Request, remote: SocketAddr) -> Response {
    let anonymous = matches!(request.path.as_str(), "/healthz");
    if !anonymous && !state.authorized(request, remote) {
        return Response::error(
            401,
            "jeton manquant ou invalide (en-tête X-Api-Token ou Authorization: Bearer …)".to_string(),
        );
    }

    match (request.method, request.path.as_str()) {
        (Method::Get, "/") => Response::json(200, &meta::help(state)),
        (Method::Get, "/healthz") => Response::json(200, &health(state)),
        (Method::Get, "/status") => Response::json(200, &dto::status(state)),
        (Method::Get, "/fans") => Response::json(200, &fan_list(state)),
        (Method::Get, "/sensors") => Response::json(200, &dto::sensors(state)),
        (Method::Get, "/config") => Response::json(200, &config_dto::config(state)),
        (Method::Get, "/curves") => match config_dto::curves(state) {
            Ok(value) => Response::json(200, &value),
            Err(err) => Response::error(500, err.to_string()),
        },
        (Method::Get, "/plan") => Response::json(200, &config_dto::plan(state)),
        (Method::Get, "/logs") => Response::json(200, &logs(state, request)),
        (Method::Post, "/mode") => commands::post_mode(state, request),
        (Method::Post, "/dry-run") => commands::post_dry_run(state, request),
        (Method::Post, "/restore") => commands::post_restore(state),
        (Method::Post, "/stop") => commands::post_stop(),
        (Method::Get, path) if path.starts_with("/fans/") => {
            let selector = &path["/fans/".len()..];
            match state.resolve_fans(selector) {
                Ok(indices) => Response::json(200, &dto::fan(state, indices[0])),
                Err(err) => Response::error(404, err.to_string()),
            }
        }
        (Method::Get, path) if path.starts_with("/curves/") => {
            let name = &path["/curves/".len()..];
            match config_dto::curve(state, name) {
                Ok(Some(value)) => Response::json(200, &value),
                Ok(None) => match config_dto::curve_names(state) {
                    Ok(known) => Response::error(404, config_dto::unknown_curve(name, &known)),
                    Err(err) => Response::error(500, err.to_string()),
                },
                Err(err) => Response::error(500, err.to_string()),
            }
        }
        (Method::Other, _) => Response::error(405, "méthode non gérée (GET ou POST)".to_string()),
        (_, path) if is_known_path(path) => {
            Response::error(405, "méthode incorrecte pour cette route".to_string())
        }
        (_, path) => Response::error(
            404,
            format!("route inconnue « {path} » — voyez GET / pour la liste"),
        ),
    }
}

/// Sondage de vie, sans jeton et sans détail.
fn health(state: &ApiState) -> Json {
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

fn fan_list(state: &ApiState) -> Json {
    let fans: Vec<Json> = (0..state.fan_count()).map(|index| dto::fan(state, index)).collect();
    Json::object(vec![
        ("count", Json::uint(fans.len() as u64)),
        ("fans", Json::Array(fans)),
    ])
}

fn logs(state: &ApiState, request: &Request) -> Json {
    let limit = request
        .param("limit")
        .and_then(|value| value.parse::<usize>().ok())
        .unwrap_or(DEFAULT_LOG_LINES)
        .clamp(1, MAX_LOG_LINES);
    let min_level = request
        .param("level")
        .and_then(crate::logging::rank_from_name)
        .unwrap_or_else(|| level_rank(log::Level::Info));
    meta::logs(limit, min_level)
}


fn is_known_path(path: &str) -> bool {
    matches!(
        path,
        "/" | "/healthz" | "/status" | "/fans" | "/sensors" | "/config" | "/curves" | "/plan"
            | "/logs" | "/mode" | "/dry-run" | "/restore" | "/stop"
    ) || path.starts_with("/fans/")
        || path.starts_with("/curves/")
}
