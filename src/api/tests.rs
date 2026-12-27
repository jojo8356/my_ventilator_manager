//! Tests de l'API : routage, lecture, autorisation (sans socket).

use std::net::SocketAddr;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;
use std::time::Instant;

use super::http::{Method, Request, Response};
use super::routes;
use super::state::ApiState;
use crate::config::Config;
use crate::devices::DeviceSpec;
use crate::json::Fields;
use crate::sensors::SensorSet;
use crate::supervisor::{manual_for, new_shared, FanTel, Plan};

pub(super) const LOCAL: &str = "127.0.0.1:5555";
pub(super) const REMOTE: &str = "10.1.2.3:5555";

pub(super) fn remote(text: &str) -> SocketAddr {
    text.parse().unwrap()
}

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

pub(super) fn get(state: &ApiState, path: &str, from: &str) -> Response {
    let request = Request {
        method: Method::Get,
        path: path.to_string(),
        query: Fields::new(),
        headers: Vec::new(),
        body: String::new(),
    };
    routes::handle(state, &request, remote(from))
}

pub(super) fn post(state: &ApiState, path: &str, body: &str) -> Response {
    let request = Request {
        method: Method::Post,
        path: path.to_string(),
        query: Fields::new(),
        headers: vec![("Content-Type".to_string(), "application/json".to_string())],
        body: body.to_string(),
    };
    routes::handle(state, &request, remote(LOCAL))
}

pub(super) fn post_with_token(state: &ApiState, path: &str, body: &str, token: &str) -> Response {
    let request = Request {
        method: Method::Post,
        path: path.to_string(),
        query: Fields::new(),
        headers: vec![("x-api-token".to_string(), token.to_string())],
        body: body.to_string(),
    };
    routes::handle(state, &request, remote(LOCAL))
}

#[test]
fn root_describes_the_routes() {
    let state = state_with(None);
    let response = get(&state, "/", LOCAL);
    assert_eq!(response.status, 200);
    assert!(response.body.contains("/status"), "{}", response.body);
    assert!(response.body.contains("\"service\":\"ventilator-manager\""));
    assert!(response.body.contains("\"token_required\":false"));
}

#[test]
fn status_and_fans_expose_telemetry() {
    let state = state_with(None);
    let response = get(&state, "/status", LOCAL);
    assert_eq!(response.status, 200);
    assert!(response.body.contains("\"dry_run\":true"), "{}", response.body);
    assert!(response.body.contains("\"fan\":["), "{}", response.body);
    assert!(response.body.contains("\"sampler\""), "{}", response.body);

    let fans = get(&state, "/fans", LOCAL);
    assert!(fans.body.contains("\"count\":1"), "{}", fans.body);
    let one = get(&state, "/fans/0", LOCAL);
    assert_eq!(one.status, 200);
    assert!(one.body.contains("\"device\":\"mock:fan1\""), "{}", one.body);
}

#[test]
fn config_curves_and_plan_are_serialized() {
    let state = state_with(None);
    for path in ["/config", "/curves", "/plan", "/sensors", "/logs"] {
        let response = get(&state, path, LOCAL);
        assert_eq!(response.status, 200, "{path}: {}", response.body);
        assert!(response.body.starts_with('{'), "{path}: {}", response.body);
    }
    let curve = get(&state, "/curves/balanced", LOCAL);
    assert_eq!(curve.status, 200);
    assert!(curve.body.contains("\"levels\""), "{}", curve.body);
    let unknown = get(&state, "/curves/nawak", LOCAL);
    assert_eq!(unknown.status, 404);
    assert!(unknown.body.contains("inconnue"), "{}", unknown.body);
}

#[test]
fn unknown_routes_and_methods_are_reported() {
    let state = state_with(None);
    assert_eq!(get(&state, "/nawak", LOCAL).status, 404);
    assert_eq!(post(&state, "/status", "").status, 405);
}
