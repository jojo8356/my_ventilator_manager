//! Lecture des paramètres d'une commande : corps et chaîne de requête.
//!
//! Le corps peut être un objet JSON plat (`{"mode":"manual"}`) ou un formulaire
//! (`mode=manual`), au choix du client ; la chaîne de requête sert de repli,
//! ce qui permet de tout faire depuis un simple `curl -X POST '…?pwm=160'`.

use std::collections::HashMap;

use axum::body::Bytes;
use axum::http::{header, HeaderMap};

use crate::curve::thinkpad_level_to_pwm;
use crate::json::{from_body, Fields};

use super::limits::MAX_BODY;
use super::response::ApiError;

/// Paramètres de requête décodés (même type que les handlers de lecture).
pub type QueryMap = HashMap<String, String>;

/// Analyse le corps de la requête, en refusant tout ce qui dépasse la limite.
///
/// La couche `DefaultBodyLimit` d'axum rejette déjà les corps trop gros ; on
/// revérifie ici pour que le contrat soit vrai même si la couche est retirée ou
/// remplacée (défense en profondeur, et message d'erreur en JSON).
pub fn fields_from(headers: &HeaderMap, body: &Bytes) -> Result<Fields, ApiError> {
    if body.len() > MAX_BODY {
        return Err(ApiError::payload_too_large(format!(
            "corps de {} octets (maximum {MAX_BODY})",
            body.len()
        )));
    }
    let text =
        std::str::from_utf8(body).map_err(|_| ApiError::bad_request("corps non UTF-8"))?;
    let content_type = headers
        .get(header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok());
    from_body(text, content_type)
        .map_err(|err| ApiError::bad_request(format!("corps invalide : {err}")))
}

/// Valeur d'un champ : corps d'abord, chaîne de requête ensuite.
pub fn pick(fields: &Fields, query: &QueryMap, key: &str) -> Option<String> {
    fields
        .get_str(key)
        .map(|value| value.to_string())
        .or_else(|| query.get(key).map(|value| value.to_string()))
}

/// PWM demandé : `pwm` (0..=255) ou `level` (cran ThinkPad 0..=7).
///
/// Comme les autres champs, la valeur peut venir du corps **ou** de la chaîne de
/// requête (`curl -X POST '…/mode?pwm=160'`), mais jamais d'ailleurs.
pub fn manual_pwm(fields: &Fields, query: &QueryMap) -> Result<u8, String> {
    let number = |key: &str| pick(fields, query, key).and_then(|value| value.parse::<u64>().ok());
    if let Some(pwm) = number("pwm") {
        if pwm > u64::from(u8::MAX) {
            return Err(format!("pwm {pwm} hors de 0..=255"));
        }
        return Ok(pwm as u8);
    }
    if let Some(level) = number("level") {
        if level > 7 {
            return Err(format!("level {level} hors de 0..=7"));
        }
        return Ok(thinkpad_level_to_pwm(level as u8));
    }
    Err("champ « pwm » (0..=255) ou « level » (0..=7) requis".to_string())
}

/// Booléen tolérant (`true`, `1`, `on`, `yes`, `oui`, et leurs négations).
pub fn parse_bool(value: &str) -> Option<bool> {
    match value.to_ascii_lowercase().as_str() {
        "1" | "true" | "on" | "yes" | "oui" => Some(true),
        "0" | "false" | "off" | "no" | "non" => Some(false),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::json::parse_form;

    #[test]
    fn bools_are_parsed_leniently_but_strictly() {
        for value in ["true", "TRUE", "1", "on", "yes", "oui"] {
            assert_eq!(parse_bool(value), Some(true), "{value}");
        }
        for value in ["false", "0", "off", "no", "non"] {
            assert_eq!(parse_bool(value), Some(false), "{value}");
        }
        for value in ["", "2", "peut-être"] {
            assert_eq!(parse_bool(value), None, "{value}");
        }
    }

    #[test]
    fn pwm_and_level_are_checked() {
        let empty = QueryMap::new();
        assert_eq!(manual_pwm(&parse_form("pwm=160"), &empty), Ok(160));
        assert!(manual_pwm(&parse_form("pwm=256"), &empty).is_err());
        assert_eq!(manual_pwm(&parse_form("level=7"), &empty), Ok(255));
        assert!(manual_pwm(&parse_form("level=8"), &empty).is_err());
        assert!(manual_pwm(&parse_form("mode=manual"), &empty).is_err());
        assert!(manual_pwm(&parse_form("pwm=abc"), &empty).is_err());
        let mut query = QueryMap::new();
        query.insert("pwm".to_string(), "160".to_string());
        assert_eq!(manual_pwm(&parse_form(""), &query), Ok(160));
    }

    #[test]
    fn query_is_a_fallback_for_the_body() {
        let mut query = QueryMap::new();
        query.insert("pwm".to_string(), "42".to_string());
        assert_eq!(pick(&parse_form("pwm=7"), &query, "pwm"), Some("7".to_string()));
        assert_eq!(pick(&parse_form(""), &query, "pwm"), Some("42".to_string()));
        assert_eq!(pick(&parse_form(""), &query, "absent"), None);
    }

    #[test]
    fn oversized_and_non_utf8_bodies_are_rejected() {
        let headers = HeaderMap::new();
        let big = Bytes::from(vec![b'a'; MAX_BODY + 1]);
        assert_eq!(
            fields_from(&headers, &big).unwrap_err().status,
            axum::http::StatusCode::PAYLOAD_TOO_LARGE
        );
        let invalid = Bytes::from(vec![0xff, 0xfe]);
        assert_eq!(
            fields_from(&headers, &invalid).unwrap_err().status,
            axum::http::StatusCode::BAD_REQUEST
        );
    }
}
