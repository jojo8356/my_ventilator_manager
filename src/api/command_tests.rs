//! Tests des commandes de l'API (consigne manuelle, dry-run, restore, jeton).

use super::tests::{get, post, post_with_token, remote, state_with, LOCAL, REMOTE};
use crate::supervisor::manual_for;

#[test]
fn manual_mode_sets_then_clears_an_override() {
    let state = state_with(None);
    let response = post(&state, "/mode", r#"{"mode":"manual","pwm":128,"ttl_s":30}"#);
    assert_eq!(response.status, 200, "{}", response.body);
    let command = manual_for(&state.shared, 0).expect("consigne manuelle");
    assert_eq!(command.pwm, 128);
    assert!(!command.is_expired());

    let cleared = post(&state, "/mode", r#"{"mode":"auto"}"#);
    assert_eq!(cleared.status, 200);
    assert!(manual_for(&state.shared, 0).is_none());
}

#[test]
fn levels_are_converted_to_pwm() {
    let state = state_with(None);
    let response = post(&state, "/mode", r#"{"mode":"manual","level":7}"#);
    assert_eq!(response.status, 200, "{}", response.body);
    assert_eq!(manual_for(&state.shared, 0).map(|command| command.pwm), Some(255));
}

#[test]
fn invalid_commands_are_rejected() {
    let state = state_with(None);
    assert_eq!(post(&state, "/mode", r#"{"mode":"manual"}"#).status, 422);
    assert_eq!(post(&state, "/mode", r#"{"mode":"manual","pwm":999}"#).status, 422);
    assert_eq!(
        post(&state, "/mode", r#"{"mode":"manual","pwm":10,"ttl_s":99999}"#).status,
        422
    );
    assert_eq!(post(&state, "/mode", r#"{"mode":"nawak"}"#).status, 422);
    assert_eq!(post(&state, "/mode", r#"{"mode":"manual","fan":"zorg"}"#).status, 404);
    assert_eq!(post(&state, "/dry-run", r#"{}"#).status, 422);
    assert_eq!(post(&state, "/mode", "{").status, 400);
}

#[test]
fn forms_are_accepted_too() {
    let state = state_with(None);
    let response = post(&state, "/mode", "mode=manual&level=3&ttl_s=10");
    assert_eq!(response.status, 200, "{}", response.body);
    let command = manual_for(&state.shared, 0).expect("consigne manuelle");
    assert!(command.pwm > 0 && command.pwm < 255);
}

#[test]
fn dry_run_can_be_toggled_at_runtime() {
    let state = state_with(None);
    assert!(state.dry_run());
    let response = post(&state, "/dry-run", r#"{"enabled":false}"#);
    assert_eq!(response.status, 200);
    assert!(!state.dry_run());
    assert!(response.body.contains("\"dry_run\":false"), "{}", response.body);
}

#[test]
fn restore_releases_every_fan() {
    let state = state_with(None);
    post(&state, "/mode", r#"{"mode":"manual","pwm":200}"#);
    let response = post(&state, "/restore", r#"{}"#);
    assert_eq!(response.status, 200, "{}", response.body);
    assert!(response.body.contains("\"ok\":true"), "{}", response.body);
    assert!(manual_for(&state.shared, 0).is_none());
}

#[test]
fn token_is_enforced_when_configured() {
    let state = state_with(Some("s3cret"));
    assert_eq!(get(&state, "/status", LOCAL).status, 401);
    assert_eq!(post_with_token(&state, "/dry-run", r#"{"enabled":true}"#, "mauvais").status, 401);
    assert_eq!(post_with_token(&state, "/dry-run", r#"{"enabled":true}"#, "s3cret").status, 200);
    // `/healthz` reste anonyme (sondage de vie).
    assert_eq!(get(&state, "/healthz", REMOTE).status, 200);
}

#[test]
fn non_local_callers_are_refused_without_token() {
    let state = state_with(None);
    assert_eq!(get(&state, "/status", REMOTE).status, 401);
    assert_eq!(get(&state, "/healthz", REMOTE).status, 200);
}
