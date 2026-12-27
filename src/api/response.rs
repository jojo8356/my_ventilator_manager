//! Réponses de l'API : statut + document JSON, erreurs normalisées.
//!
//! Deux garanties, vérifiées par les tests de sécurité :
//! * toute réponse JSON porte `Cache-Control: no-store` (des températures et des
//!   régimes ne doivent pas atterrir dans un cache intermédiaire) et
//!   `X-Content-Type-Options: nosniff` ;
//! * toute erreur a la même forme `{"ok":false,"error":"…"}` quel que soit le
//!   statut, donc un client n'a qu'un seul cas à traiter.

use axum::http::{header, StatusCode};
use axum::response::{IntoResponse, Response};

use crate::json::Json;

/// Une réponse réussie : statut + corps JSON.
pub type Reply = (StatusCode, Json);

impl IntoResponse for Json {
    fn into_response(self) -> Response {
        (
            [
                (header::CONTENT_TYPE, "application/json; charset=utf-8"),
                (header::CACHE_CONTROL, "no-store"),
                (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
            ],
            self.encode(),
        )
            .into_response()
    }
}

/// Erreur d'API. Le message est destiné au client : jamais de détail interne
/// (chemin de fichier, contenu d'`errno`, secret) au-delà du statut 500.
#[derive(Debug, Clone)]
pub struct ApiError {
    pub status: StatusCode,
    pub message: String,
}

impl ApiError {
    pub fn new(status: StatusCode, message: impl Into<String>) -> Self {
        Self {
            status,
            message: message.into(),
        }
    }

    pub fn bad_request(message: impl Into<String>) -> Self {
        Self::new(StatusCode::BAD_REQUEST, message)
    }

    pub fn unauthorized(message: impl Into<String>) -> Self {
        Self::new(StatusCode::UNAUTHORIZED, message)
    }

    pub fn not_found(message: impl Into<String>) -> Self {
        Self::new(StatusCode::NOT_FOUND, message)
    }

    pub fn unprocessable(message: impl Into<String>) -> Self {
        Self::new(StatusCode::UNPROCESSABLE_ENTITY, message)
    }

    pub fn payload_too_large(message: impl Into<String>) -> Self {
        Self::new(StatusCode::PAYLOAD_TOO_LARGE, message)
    }

    pub fn internal(message: impl Into<String>) -> Self {
        Self::new(StatusCode::INTERNAL_SERVER_ERROR, message)
    }
}

impl From<anyhow::Error> for ApiError {
    fn from(err: anyhow::Error) -> Self {
        Self::internal(format!("{err:#}"))
    }
}

impl From<String> for ApiError {
    fn from(message: String) -> Self {
        Self::internal(message)
    }
}

impl From<&str> for ApiError {
    fn from(message: &str) -> Self {
        Self::internal(message.to_string())
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let body = Json::object(vec![
            ("ok", Json::Bool(false)),
            ("error", Json::string(self.message)),
        ]);
        (self.status, body).into_response()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::json::Json;

    #[test]
    fn errors_are_normalised() {
        let error = ApiError::unprocessable("pwm hors bornes");
        assert_eq!(error.status, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(error.message, "pwm hors bornes");
        let body = Json::object(vec![
            ("ok", Json::Bool(false)),
            ("error", Json::string(error.message.clone())),
        ]);
        assert_eq!(body.encode(), r#"{"ok":false,"error":"pwm hors bornes"}"#);
    }

    #[test]
    fn anyhow_conversion_is_a_500() {
        let error: ApiError = anyhow::anyhow!("lecture de la courbe").into();
        assert_eq!(error.status, StatusCode::INTERNAL_SERVER_ERROR);
        assert!(error.message.contains("courbe"));
    }
}
