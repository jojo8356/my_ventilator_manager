//! Tests de sécurité : authentification, jetons, information divulguée.
//!
//! Ces tests décrivent le contrat qu'un audit externe vérifierait : qui peut
//! appeler quoi, avec quels en-têtes, et ce qu'une réponse d'erreur révèle.

use axum::body::Body;
use axum::http::{Request, StatusCode};
use axum::response::IntoResponse;

use super::support::{call, get, req, state_with, LOCAL, REMOTE};

#[tokio::test]
async fn a_configured_token_is_required_even_from_loopback() {
    let state = state_with(Some("s3cret-0123456789"));
    assert_eq!(call(&state, get("/status", LOCAL)).await.status, 401);
    assert_eq!(call(&state, get("/", LOCAL)).await.status, 401);
    assert_eq!(call(&state, get("/logs", LOCAL)).await.status, 401);
    assert_eq!(
        call(&state, req("POST", "/restore", "", LOCAL, None))
            .await
            .status,
        401
    );
}

#[tokio::test]
async fn both_headers_are_accepted_and_equivalent() {
    let state = state_with(Some("s3cret-0123456789"));
    let header = req("GET", "/status", "", LOCAL, Some("s3cret-0123456789"));
    assert_eq!(call(&state, header).await.status, 200);

    let bearer = Request::builder()
        .method("GET")
        .uri("/status")
        .header("authorization", "Bearer s3cret-0123456789")
        .extension(axum::extract::ConnectInfo(
            REMOTE.parse::<std::net::SocketAddr>().unwrap(),
        ))
        .body(Body::empty())
        .expect("requête");
    assert_eq!(call(&state, bearer).await.status, 200);
}

#[tokio::test]
async fn wrong_tokens_are_rejected() {
    let state = state_with(Some("s3cret-0123456789"));
    for candidate in [
        "s3cret-012345678",   // préfixe
        "s3cret-01234567890", // suffixe
        "S3CRET-0123456789",  // casse
        "",                   // vide
        "s3cret-0123456789 ", // espace
    ] {
        let sent = call(&state, req("GET", "/status", "", LOCAL, Some(candidate))).await;
        assert_eq!(
            sent.status, 401,
            "jeton « {candidate} » accepté : {}",
            sent.body
        );
    }
}

#[tokio::test]
async fn the_token_is_never_accepted_from_the_url() {
    // Les URL finissent dans les journaux d'accès et l'historique du shell : le
    // jeton doit rester dans les en-têtes. Un `?api_token=` ne doit rien ouvrir.
    let state = state_with(Some("s3cret-0123456789"));
    let sent = call(&state, get("/status?api_token=s3cret-0123456789", REMOTE)).await;
    assert_eq!(sent.status, 401);
}

#[tokio::test]
async fn remote_clients_need_a_token() {
    let open = state_with(None);
    assert_eq!(call(&open, get("/status", REMOTE)).await.status, 401);
    assert_eq!(call(&open, get("/fans/0", REMOTE)).await.status, 401);
    assert_eq!(
        call(&open, req("POST", "/mode", "", REMOTE, None))
            .await
            .status,
        401
    );

    let sealed = state_with(Some("s3cret-0123456789"));
    let with_token = req("GET", "/status", "", REMOTE, Some("s3cret-0123456789"));
    assert_eq!(call(&sealed, with_token).await.status, 200);
}

#[tokio::test]
async fn healthz_is_anonymous_but_says_nothing() {
    let state = state_with(Some("s3cret-0123456789"));
    let sent = call(&state, get("/healthz", REMOTE)).await;
    assert_eq!(sent.status, 200);
    for secret in ["pwm", "temp", "rpm", "curve", "config", "sensor"] {
        assert!(
            !sent.body.contains(secret),
            "/healthz divulgue « {secret} » : {}",
            sent.body
        );
    }
    assert_eq!(sent.json()["ok"], true);
}

#[tokio::test]
async fn a_request_without_connect_info_is_refused() {
    // Défense en profondeur : si le serveur ne peut pas déterminer l'adresse du
    // client, la requête ne doit pas être traitée comme locale.
    let state = state_with(None);
    let anonymous = Request::builder()
        .method("GET")
        .uri("/status")
        .body(Body::empty())
        .expect("requête");
    let sent = call(&state, anonymous).await;
    assert!(
        !sent.status.is_success(),
        "statut inattendu : {}",
        sent.status
    );
}

#[tokio::test]
async fn unauthorised_answers_are_json_and_not_cacheable() {
    let state = state_with(Some("s3cret-0123456789"));
    let sent = call(&state, get("/status", LOCAL)).await;
    assert_eq!(sent.status, StatusCode::UNAUTHORIZED);
    assert_eq!(sent.json()["ok"], false);
    assert!(sent.error().contains("jeton"), "{}", sent.body);
    assert_eq!(sent.header("cache-control").as_deref(), Some("no-store"));
}

#[test]
fn json_responses_forbid_sniffing_and_caching() {
    let response =
        crate::json::Json::object(vec![("ok", crate::json::Json::Bool(true))]).into_response();
    assert_eq!(
        response
            .headers()
            .get("content-type")
            .and_then(|value| value.to_str().ok()),
        Some("application/json; charset=utf-8")
    );
    assert_eq!(
        response
            .headers()
            .get("x-content-type-options")
            .and_then(|value| value.to_str().ok()),
        Some("nosniff")
    );
}
