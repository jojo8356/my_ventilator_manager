//! Outils de test partagés : `ApiState` simulé et appels au routeur sans socket.
//!
//! On passe par `tower::ServiceExt::oneshot` : le routeur complet est exercé
//! (couches d'authentification et de limites comprises) sans ouvrir de port, ce
//! qui rend les tests rapides et parallélisables. L'adresse du client est
//! injectée à la main (`ConnectInfo`), exactement comme le fait `axum::serve`.

use std::net::SocketAddr;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;
use std::time::Instant;

use axum::body::Body;
use axum::extract::ConnectInfo;
use axum::http::{HeaderMap, Request, StatusCode};
use http_body_util::BodyExt;
use tower::ServiceExt;

use crate::config::Config;
use crate::devices::DeviceSpec;
use crate::sensors::SensorSet;
use crate::supervisor::{new_shared, FanTel, Plan};

use super::state::ApiState;

/// Client local (loopback).
pub(super) const LOCAL: &str = "127.0.0.1:5555";
/// Client distant (LAN) : ne doit jamais passer sans jeton.
pub(super) const REMOTE: &str = "10.1.2.3:5555";

/// Réponse capturée pour les assertions.
pub(super) struct Sent {
    pub status: StatusCode,
    pub headers: HeaderMap,
    pub body: String,
}

impl Sent {
    /// Corps relu comme JSON (panique avec le corps brut en cas d'échec).
    pub fn json(&self) -> serde_json::Value {
        serde_json::from_str(&self.body)
            .unwrap_or_else(|err| panic!("corps non JSON ({err}) : {}", self.body))
    }

    pub fn header(&self, name: &str) -> Option<String> {
        self.headers
            .get(name)
            .and_then(|value| value.to_str().ok())
            .map(str::to_string)
    }

    /// Message d'erreur normalisé (`{"ok":false,"error":"…"}`).
    pub fn error(&self) -> String {
        self.json()["error"]
            .as_str()
            .unwrap_or_default()
            .to_string()
    }
}

/// État d'API sur un plan **simulé** (aucun accès matériel, aucun privilège).
pub(super) fn state_with(token: Option<&str>) -> Arc<ApiState> {
    let sensors = Arc::new(SensorSet::mock());
    let specs = vec![DeviceSpec::Mock { channel: 1 }];
    let plan = Plan::build(
        Config::builtin().expect("config"),
        specs,
        sensors.clone(),
        true,
        true,
        None,
    )
    .expect("plan simulé");
    let fan_count = plan.policies.len();
    let tel = Arc::new((0..fan_count).map(|_| FanTel::new()).collect::<Vec<_>>());
    Arc::new(ApiState::from_plan(
        new_shared(fan_count),
        tel,
        &plan,
        Arc::new(AtomicBool::new(true)),
        Instant::now(),
        token.map(|value| value.to_string()),
    ))
}

/// Construit une requête, avec l'adresse du client et éventuellement le jeton.
pub(super) fn req(
    method: &str,
    path: &str,
    body: &str,
    from: &str,
    token: Option<&str>,
) -> Request<Body> {
    let mut builder = Request::builder()
        .method(method)
        .uri(path)
        .extension(ConnectInfo(from.parse::<SocketAddr>().expect("adresse")));
    if let Some(token) = token {
        builder = builder.header(super::TOKEN_HEADER, token);
    }
    builder.body(Body::from(body.to_string())).expect("requête")
}

pub(super) fn get(path: &str, from: &str) -> Request<Body> {
    req("GET", path, "", from, None)
}

pub(super) fn post(path: &str, body: &str) -> Request<Body> {
    req("POST", path, body, LOCAL, None)
}

/// Exécute la requête sur un routeur neuf et capture la réponse.
pub(super) async fn call(state: &Arc<ApiState>, request: Request<Body>) -> Sent {
    let app = super::app(state.clone());
    let response = app.oneshot(request).await.expect("réponse du routeur");
    let status = response.status();
    let headers = response.headers().clone();
    let bytes = response
        .into_body()
        .collect()
        .await
        .expect("corps lisible")
        .to_bytes();
    Sent {
        status,
        headers,
        body: String::from_utf8_lossy(&bytes).into_owned(),
    }
}
