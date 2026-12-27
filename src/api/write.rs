//! Handlers d'écriture (`POST`) : ce qui **modifie** l'état du démon.
//!
//! `/mode` (consigne manuelle temporaire), `/dry-run`, `/restore`, `/stop`.
//! Chacune est journalisée, donc visible dans le journal systemd **et** dans
//! `GET /logs` : une action d'administration laisse toujours une trace.
//!
//! Les accès matériels de `/restore` (ouverture/écriture sysfs) sont brefs mais
//! bloquants : ils s'exécutent sur le thread de travail courant. C'est acceptable
//! pour une opération d'administration rare derrière une API locale ; un
//! `spawn_blocking` serait justifié si `/restore` devenait un chemin chaud.

#![allow(clippy::unused_async)]

use std::sync::Arc;
use std::time::{Duration, Instant};

use axum::body::Bytes;
use axum::extract::{Query, State};
use axum::http::{HeaderMap, StatusCode};
use log::info;

use crate::json::Json;
use crate::signals;
use crate::supervisor::{set_manual, Manual};

use super::response::{ApiError, Reply};
use super::state::ApiState;
use super::write_fields::{fields_from, manual_pwm, parse_bool, pick, QueryMap};

/// Durée de validité par défaut d'une consigne manuelle.
pub const DEFAULT_TTL_S: u64 = 30;
/// Plafond : au-delà, on préfère une relance explicite à un ventilateur figé.
pub const MAX_TTL_S: u64 = 3600;

/// `POST /mode` : consigne manuelle temporaire, ou retour au pilotage automatique.
pub async fn mode(
    State(state): State<Arc<ApiState>>,
    Query(query): Query<QueryMap>,
    headers: HeaderMap,
    body: Bytes,
) -> Result<Reply, ApiError> {
    let fields = fields_from(&headers, &body)?;
    let selector = pick(&fields, &query, "fan").unwrap_or_else(|| "all".to_string());
    let fans = state
        .resolve_fans(&selector)
        .map_err(|err| ApiError::not_found(err.to_string()))?;
    let mode = pick(&fields, &query, "mode")
        .unwrap_or_else(|| "manual".to_string())
        .to_ascii_lowercase();

    match mode.as_str() {
        "auto" | "bios" | "firmware" => {
            for &fan in &fans {
                set_manual(&state.shared, fan, None);
            }
            info!(
                "API : retour au pilotage automatique pour {} ventilateur(s) {:?}",
                fans.len(),
                fans
            );
            Ok((StatusCode::OK, mode_auto(&fans)))
        }
        "manual" | "pwm" | "fixe" => {
            let pwm =
                manual_pwm(&fields, &query).map_err(|message| ApiError::unprocessable(message))?;
            let ttl_s = pick(&fields, &query, "ttl_s")
                .and_then(|value| value.parse::<u64>().ok())
                .unwrap_or(DEFAULT_TTL_S);
            if ttl_s > MAX_TTL_S {
                return Err(ApiError::unprocessable(format!(
                    "ttl_s trop grand ({ttl_s} s, maximum {MAX_TTL_S} s)"
                )));
            }
            let until = if ttl_s == 0 {
                None
            } else {
                Some(Instant::now() + Duration::from_secs(ttl_s))
            };
            for &fan in &fans {
                set_manual(&state.shared, fan, Some(Manual { pwm, until }));
            }
            info!(
                "API : consigne manuelle PWM {pwm} sur {} ventilateur(s) {:?} (ttl {} s)",
                fans.len(),
                fans,
                ttl_s
            );
            Ok((
                StatusCode::OK,
                Json::object(vec![
                    ("ok", Json::Bool(true)),
                    ("mode", Json::string("manual")),
                    ("pwm", Json::uint(u64::from(pwm))),
                    ("ttl_s", Json::uint(ttl_s)),
                    ("fans", Json::array(fan_ids(&fans))),
                ]),
            ))
        }
        other => Err(ApiError::unprocessable(format!(
            "mode « {other} » inconnu (attendu : manual ou auto)"
        ))),
    }
}

/// `POST /dry-run` : bascule la simulation d'écriture sans redémarrer.
pub async fn dry_run(
    State(state): State<Arc<ApiState>>,
    Query(query): Query<QueryMap>,
    headers: HeaderMap,
    body: Bytes,
) -> Result<Reply, ApiError> {
    let fields = fields_from(&headers, &body)?;
    let enabled = fields
        .get_bool("enabled")
        .or_else(|| query.get("enabled").and_then(|value| parse_bool(value)));
    let Some(enabled) = enabled else {
        return Err(ApiError::unprocessable(format!(
            "champ « enabled » requis (true/false) — reçu : {:?}",
            fields.keys()
        )));
    };
    let now = state.set_dry_run(enabled);
    info!("API : dry-run {now}");
    Ok((
        StatusCode::OK,
        Json::object(vec![("ok", Json::Bool(true)), ("dry_run", Json::Bool(now))]),
    ))
}

/// `POST /restore` : rend la main au BIOS/EC sur tous les ventilateurs.
pub async fn restore(State(state): State<Arc<ApiState>>) -> Result<Json, ApiError> {
    let mut results = Vec::with_capacity(state.specs.len());
    let mut all_ok = true;
    for spec in state.specs.iter() {
        let (ok, error) = match spec.open() {
            Ok(mut backend) => match backend.set_auto() {
                Ok(()) => (true, Json::Null),
                Err(err) => (false, Json::string(format!("{err:#}"))),
            },
            Err(err) => (false, Json::string(format!("{err:#}"))),
        };
        all_ok &= ok;
        results.push(Json::object(vec![
            ("device", Json::string(spec.id())),
            ("ok", Json::Bool(ok)),
            ("error", error),
        ]));
    }
    for fan in 0..state.fan_count() {
        set_manual(&state.shared, fan, None);
    }
    info!(
        "API : remise au BIOS demandée sur {} ventilateur(s)",
        results.len()
    );
    Ok(Json::object(vec![
        ("ok", Json::Bool(all_ok)),
        ("fans", Json::Array(results)),
    ]))
}

/// `POST /stop` : arrêt propre, exactement comme `SIGTERM`.
pub async fn stop() -> Reply {
    signals::request_stop();
    info!("API : arrêt demandé");
    (
        StatusCode::ACCEPTED,
        Json::object(vec![
            ("ok", Json::Bool(true)),
            ("stopping", Json::Bool(true)),
        ]),
    )
}

fn fan_ids(fans: &[usize]) -> Vec<Json> {
    fans.iter().map(|&fan| Json::uint(fan as u64)).collect()
}

fn mode_auto(fans: &[usize]) -> Json {
    Json::object(vec![
        ("ok", Json::Bool(true)),
        ("mode", Json::string("auto")),
        ("fans", Json::array(fan_ids(fans))),
    ])
}
