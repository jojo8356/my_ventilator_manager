//! Authentification et contrôle d'accès de l'API.
//!
//! Trois règles, dans cet ordre :
//! 1. `GET /healthz` est **toujours** anonyme (sondage de vie) et ne divulgue
//!    rien : ni température, ni régime, ni configuration ;
//! 2. si un jeton est configuré, il est exigé **partout** (y compris depuis le
//!    loopback : une fois qu'un secret existe, il n'y a plus d'exception) ;
//! 3. sans jeton, seules les connexions **locales** passent. `0.0.0.0`, une IP de
//!    LAN et l'absence d'information de connexion comptent comme distantes.
//!
//! Le jeton se lit uniquement dans les en-têtes (`X-Api-Token` ou
//! `Authorization: Bearer …`) : jamais dans l'URL, qui finit dans les journaux et
//! dans l'historique du shell. La comparaison est à durée constante.

use std::net::{IpAddr, SocketAddr};
use std::sync::Arc;

use axum::extract::{ConnectInfo, Request, State};
use axum::http::header::{self, HeaderMap};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};

use super::response::ApiError;
use super::state::ApiState;

/// En-tête portant le jeton.
pub const TOKEN_HEADER: &str = "x-api-token";

/// Route toujours accessible sans jeton.
const HEALTH_PATH: &str = "/healthz";

/// Middleware : refuse la requête avant qu'elle n'atteigne un handler.
pub async fn require(
    State(state): State<Arc<ApiState>>,
    ConnectInfo(remote): ConnectInfo<SocketAddr>,
    request: Request,
    next: Next,
) -> Response {
    if request.uri().path() == HEALTH_PATH {
        return next.run(request).await;
    }
    if authorized(&state, request.headers(), Some(remote)) {
        next.run(request).await
    } else {
        ApiError::unauthorized(
            "jeton manquant ou invalide (en-tête X-Api-Token ou Authorization: Bearer …)",
        )
        .into_response()
    }
}

/// Décide si la requête peut atteindre un handler.
///
/// `remote` vaut `None` quand le serveur n'a pas pu déterminer l'adresse
/// (montage particulier) : on refuse, jamais on n'accepte « par défaut ».
pub fn authorized(state: &ApiState, headers: &HeaderMap, remote: Option<SocketAddr>) -> bool {
    match &state.token {
        None => remote.map(is_local).unwrap_or(false),
        Some(expected) => match token_from(headers) {
            Some(given) => constant_time_eq(given.as_bytes(), expected.as_bytes()),
            None => false,
        },
    }
}

/// Jeton fourni par le client, s'il y en a un.
pub fn token_from(headers: &HeaderMap) -> Option<String> {
    if let Some(value) = headers.get(TOKEN_HEADER) {
        return value.to_str().ok().map(str::to_string);
    }
    let value = headers.get(header::AUTHORIZATION)?.to_str().ok()?;
    let token = value
        .strip_prefix("Bearer ")
        .or_else(|| value.strip_prefix("bearer "))?;
    Some(token.trim().to_string())
}

/// Vrai si la connexion vient de la machine elle-même.
///
/// On couvre `127.0.0.0/8`, `::1` et les adresses IPv4 mappées en IPv6
/// (`::ffff:127.0.0.1`), que le noyau peut renvoyer selon la famille écoutée.
pub fn is_local(addr: SocketAddr) -> bool {
    match addr.ip() {
        IpAddr::V4(ip) => ip.is_loopback(),
        IpAddr::V6(ip) => {
            ip.is_loopback()
                || ip
                    .to_ipv4_mapped()
                    .map(|mapped| mapped.is_loopback())
                    .unwrap_or(false)
        }
    }
}

/// Comparaison à durée constante : ne laisse pas fuir la longueur du préfixe
/// commun d'un jeton, même sur une socket locale.
pub fn constant_time_eq(left: &[u8], right: &[u8]) -> bool {
    if left.len() != right.len() {
        return false;
    }
    let mut diff = 0u8;
    for (a, b) in left.iter().zip(right.iter()) {
        diff |= a ^ b;
    }
    diff == 0
}
