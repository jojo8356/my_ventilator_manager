//! Commandes de l'API : ce qui **modifie** l'état du démon.
//!
//! `/mode` (consigne manuelle temporaire), `/dry-run`, `/restore`, `/stop`.
//! Chacune est journalisée, donc visible dans le journal et dans `GET /logs`.

use std::time::{Duration, Instant};

use log::info;

use crate::curve::thinkpad_level_to_pwm;
use crate::json::{Fields, Json};
use crate::signals;
use crate::supervisor::{set_manual, Manual};

use super::http::{Request, Response};
use super::state::ApiState;

/// Durée de validité par défaut d'une consigne manuelle.
const DEFAULT_TTL_S: u64 = 30;
/// Plafond de sécurité : au-delà, on préfère une relance explicite.
const MAX_TTL_S: u64 = 3600;

/// `POST /mode` : consigne manuelle temporaire, ou retour au pilotage automatique.
pub(super) fn post_mode(state: &ApiState, request: &Request) -> Response {
    let fields = match request.fields() {
        Ok(fields) => fields,
        Err(err) => return Response::error(400, format!("corps invalide : {err}")),
    };
    let selector = pick(&fields, request, "fan").unwrap_or_else(|| "all".to_string());
    let fans = match state.resolve_fans(&selector) {
        Ok(fans) => fans,
        Err(err) => return Response::error(404, err.to_string()),
    };
    let mode = pick(&fields, request, "mode")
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
            Response::json(
                200,
                &Json::object(vec![
                    ("ok", Json::Bool(true)),
                    ("mode", Json::string("auto")),
                    ("fans", Json::array(fans.iter().map(|&f| Json::uint(f as u64)).collect())),
                ]),
            )
        }
        "manual" | "pwm" | "fixe" => {
            let pwm = match manual_pwm(&fields) {
                Ok(pwm) => pwm,
                Err(message) => return Response::error(422, message),
            };
            let ttl_s = pick(&fields, request, "ttl_s")
                .and_then(|value| value.parse::<u64>().ok())
                .unwrap_or(DEFAULT_TTL_S);
            if ttl_s > MAX_TTL_S {
                return Response::error(
                    422,
                    format!("ttl_s trop grand ({ttl_s} s, maximum {MAX_TTL_S} s)"),
                );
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
            Response::json(
                200,
                &Json::object(vec![
                    ("ok", Json::Bool(true)),
                    ("mode", Json::string("manual")),
                    ("pwm", Json::uint(u64::from(pwm))),
                    ("ttl_s", Json::uint(ttl_s)),
                    ("fans", Json::array(fans.iter().map(|&f| Json::uint(f as u64)).collect())),
                ]),
            )
        }
        other => Response::error(
            422,
            format!("mode « {other} » inconnu (attendu : manual ou auto)"),
        ),
    }
}

/// `POST /dry-run` : bascule la simulation d'écriture sans redémarrer.
pub(super) fn post_dry_run(state: &ApiState, request: &Request) -> Response {
    let fields = match request.fields() {
        Ok(fields) => fields,
        Err(err) => return Response::error(400, format!("corps invalide : {err}")),
    };
    let enabled = fields
        .get_bool("enabled")
        .or_else(|| request.param("enabled").and_then(parse_bool));
    let Some(enabled) = enabled else {
        return Response::error(
            422,
            format!(
                "champ « enabled » requis (true/false) — reçu : {:?}",
                fields.keys()
            ),
        );
    };
    let now = state.set_dry_run(enabled);
    info!("API : dry-run {now}");
    Response::json(
        200,
        &Json::object(vec![("ok", Json::Bool(true)), ("dry_run", Json::Bool(now))]),
    )
}

/// `POST /restore` : rend la main au BIOS/EC sur tous les ventilateurs.
pub(super) fn post_restore(state: &ApiState) -> Response {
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
    info!("API : remise au BIOS demandée sur {} ventilateur(s)", results.len());
    Response::json(
        200,
        &Json::object(vec![("ok", Json::Bool(all_ok)), ("fans", Json::Array(results))]),
    )
}

/// `POST /stop` : arrêt propre, comme `SIGTERM`.
pub(super) fn post_stop() -> Response {
    signals::request_stop();
    info!("API : arrêt demandé");
    Response::json(
        202,
        &Json::object(vec![("ok", Json::Bool(true)), ("stopping", Json::Bool(true))]),
    )
}

/// Valeur d'un champ : corps d'abord, chaîne de requête ensuite.
fn pick(fields: &Fields, request: &Request, key: &str) -> Option<String> {
    fields
        .get_str(key)
        .map(|value| value.to_string())
        .or_else(|| request.param(key).map(|value| value.to_string()))
}

/// PWM demandé : `pwm` (0..=255) ou `level` (cran ThinkPad 0..=7).
fn manual_pwm(fields: &Fields) -> Result<u8, String> {
    if let Some(pwm) = fields.get_u64("pwm") {
        if pwm > u64::from(u8::MAX) {
            return Err(format!("pwm {pwm} hors de 0..=255"));
        }
        return Ok(pwm as u8);
    }
    if let Some(level) = fields.get_u64("level") {
        if level > 7 {
            return Err(format!("level {level} hors de 0..=7"));
        }
        return Ok(thinkpad_level_to_pwm(level as u8));
    }
    Err("champ « pwm » (0..=255) ou « level » (0..=7) requis".to_string())
}

fn parse_bool(value: &str) -> Option<bool> {
    match value.to_ascii_lowercase().as_str() {
        "1" | "true" | "on" | "yes" | "oui" => Some(true),
        "0" | "false" | "off" | "no" | "non" => Some(false),
        _ => None,
    }
}
