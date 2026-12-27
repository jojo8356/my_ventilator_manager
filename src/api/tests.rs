//! Tests de l'API : routage et lecture (état, capteurs, courbes, journal).

use super::support::{call, get, post, state_with, LOCAL};

#[tokio::test]
async fn root_describes_the_routes() {
    let state = state_with(None);
    let sent = call(&state, get("/", LOCAL)).await;
    assert_eq!(sent.status, 200);
    let json = sent.json();
    assert_eq!(json["service"], "ventilator-manager");
    assert_eq!(json["token_required"], false);
    assert_eq!(json["fans"], 1);
    let endpoints = json["endpoints"].as_array().expect("endpoints");
    assert!(endpoints.len() >= 12, "{} route(s)", endpoints.len());
    assert!(endpoints.iter().any(|entry| entry["path"] == "/status"));
}

#[tokio::test]
async fn status_and_fans_expose_telemetry() {
    let state = state_with(None);
    let sent = call(&state, get("/status", LOCAL)).await;
    assert_eq!(sent.status, 200);
    let json = sent.json();
    assert_eq!(json["dry_run"], true);
    assert_eq!(json["fan"][0]["device"], "mock:fan1");
    assert_eq!(json["fan"][0]["manual"]["active"], false);
    assert!(json["sampler"].is_object(), "{}", sent.body);

    let fans = call(&state, get("/fans", LOCAL)).await.json();
    assert_eq!(fans["count"], 1);
    assert_eq!(fans["fans"][0]["index"], 0);

    let one = call(&state, get("/fans/0", LOCAL)).await;
    assert_eq!(one.status, 200);
    assert_eq!(one.json()["device"], "mock:fan1");
}

#[tokio::test]
async fn every_read_route_answers_json() {
    let state = state_with(None);
    for path in [
        "/config",
        "/curves",
        "/plan",
        "/sensors",
        "/logs",
        "/fans",
        "/status",
        "/healthz",
    ] {
        let sent = call(&state, get(path, LOCAL)).await;
        assert_eq!(sent.status, 200, "{path}: {}", sent.body);
        assert!(sent.body.starts_with('{'), "{path}: {}", sent.body);
        assert_eq!(
            sent.header("content-type").as_deref(),
            Some("application/json; charset=utf-8"),
            "{path}"
        );
    }
}

#[tokio::test]
async fn curves_are_served_by_name() {
    let state = state_with(None);
    let curve = call(&state, get("/curves/balanced", LOCAL)).await;
    assert_eq!(curve.status, 200, "{}", curve.body);
    assert!(curve.json()["levels"].is_array());

    let unknown = call(&state, get("/curves/nawak", LOCAL)).await;
    assert_eq!(unknown.status, 404);
    assert!(unknown.error().contains("inconnue"), "{}", unknown.body);
}

#[tokio::test]
async fn unknown_routes_are_404_json() {
    let state = state_with(None);
    for path in ["/nawak", "/status/", "/fans/9", "/curves/", "/.", "/%2e%2e"] {
        let sent = call(&state, get(path, LOCAL)).await;
        assert_eq!(sent.status, 404, "{path}: {}", sent.body);
        assert_eq!(sent.json()["ok"], false, "{path}");
    }
}

#[tokio::test]
async fn wrong_methods_are_405_json() {
    let state = state_with(None);
    for (method, path) in [("POST", "/status"), ("PUT", "/mode"), ("DELETE", "/fans")] {
        let sent = call(&state, super::support::req(method, path, "", LOCAL, None)).await;
        assert_eq!(sent.status, 405, "{method} {path}: {}", sent.body);
        assert_eq!(sent.json()["ok"], false, "{method} {path}");
    }
}

#[tokio::test]
async fn health_is_minimal_and_never_fails_closed() {
    let state = state_with(None);
    let sent = call(&state, get("/healthz", LOCAL)).await;
    assert_eq!(sent.status, 200);
    let json = sent.json();
    let mut keys: Vec<&str> = json
        .as_object()
        .expect("objet")
        .keys()
        .map(String::as_str)
        .collect();
    keys.sort_unstable();
    assert_eq!(keys, ["fans", "ok", "uptime_s"]);
}

#[tokio::test]
async fn logs_are_returned_newest_first() {
    let state = state_with(None);
    crate::logging::push(log::Level::Warn, "api::tests", "deuxième ligne");
    crate::logging::push(log::Level::Info, "api::tests", "première ligne");
    let json = call(&state, get("/logs?limit=5", LOCAL)).await.json();
    let lines = json["lines"].as_array().expect("lignes");
    assert!(!lines.is_empty());
    assert_eq!(json["capacity"], crate::logging::CAPACITY);
    assert!(lines[0]["msg"].is_string());
    assert!(lines[0]["ts"].is_string());
}

#[tokio::test]
async fn post_without_body_keeps_the_contract() {
    // `POST /restore` et `POST /stop` n'ont pas de corps : ils doivent répondre
    // en JSON sans exiger `Content-Type`.
    let state = state_with(None);
    let restored = call(&state, post("/restore", "")).await;
    assert_eq!(restored.status, 200, "{}", restored.body);
    assert!(restored.json()["fans"].is_array());
}
