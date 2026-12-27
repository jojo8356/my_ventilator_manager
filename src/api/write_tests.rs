//! Tests des commandes : `/mode`, `/dry-run`, `/restore`, `/stop`.

use super::support::{call, get, post, req, state_with, LOCAL};
use crate::curve::thinkpad_level_to_pwm;
use crate::supervisor::manual_for;

#[tokio::test]
async fn manual_mode_sets_then_clears_an_override() {
    let state = state_with(None);
    let sent = call(
        &state,
        post("/mode", r#"{"mode":"manual","pwm":128,"ttl_s":30}"#),
    )
    .await;
    assert_eq!(sent.status, 200, "{}", sent.body);
    assert_eq!(sent.json()["mode"], "manual");
    assert_eq!(sent.json()["pwm"], 128);
    let command = manual_for(&state.shared, 0).expect("consigne manuelle");
    assert_eq!(command.pwm, 128);
    assert!(!command.is_expired());

    let cleared = call(&state, post("/mode", r#"{"mode":"auto"}"#)).await;
    assert_eq!(cleared.status, 200);
    assert_eq!(cleared.json()["mode"], "auto");
    assert!(manual_for(&state.shared, 0).is_none());
}

#[tokio::test]
async fn levels_are_converted_to_pwm() {
    let state = state_with(None);
    let sent = call(&state, post("/mode", r#"{"mode":"manual","level":7}"#)).await;
    assert_eq!(sent.status, 200, "{}", sent.body);
    assert_eq!(sent.json()["pwm"], u64::from(thinkpad_level_to_pwm(7)));
    assert_eq!(
        manual_for(&state.shared, 0).map(|command| command.pwm),
        Some(255)
    );
}

#[tokio::test]
async fn ttl_zero_means_until_cancelled() {
    let state = state_with(None);
    let sent = call(
        &state,
        post("/mode", r#"{"mode":"manual","pwm":100,"ttl_s":0}"#),
    )
    .await;
    assert_eq!(sent.status, 200, "{}", sent.body);
    let command = manual_for(&state.shared, 0).expect("consigne manuelle");
    assert_eq!(command.remaining_ms(), None);
}

#[tokio::test]
async fn invalid_commands_are_rejected() {
    let state = state_with(None);
    for (body, expected) in [
        (r#"{"mode":"manual"}"#, 422),
        (r#"{"mode":"manual","pwm":999}"#, 422),
        (r#"{"mode":"manual","level":9}"#, 422),
        (r#"{"mode":"manual","pwm":10,"ttl_s":99999}"#, 422),
        (r#"{"mode":"nawak"}"#, 422),
        (r#"{"mode":"manual","fan":"zorg"}"#, 404),
        (r#"{"mode":"manual","fan":"9"}"#, 404),
    ] {
        let sent = call(&state, post("/mode", body)).await;
        assert_eq!(sent.status, expected, "{body} → {}", sent.body);
        assert_eq!(sent.json()["ok"], false, "{body}");
    }
    // Une commande refusée ne doit rien avoir écrit.
    assert!(manual_for(&state.shared, 0).is_none());
}

#[tokio::test]
async fn forms_and_query_strings_are_accepted_too() {
    let state = state_with(None);
    let form = call(&state, post("/mode", "mode=manual&level=3&ttl_s=10")).await;
    assert_eq!(form.status, 200, "{}", form.body);
    let command = manual_for(&state.shared, 0).expect("consigne manuelle");
    assert!(command.pwm > 0 && command.pwm < 255);

    let query = call(&state, req("POST", "/mode?pwm=120", "", LOCAL, None)).await;
    assert_eq!(query.status, 200, "{}", query.body);
    assert_eq!(manual_for(&state.shared, 0).map(|c| c.pwm), Some(120));
}

#[tokio::test]
async fn dry_run_can_be_toggled_at_runtime() {
    let state = state_with(None);
    assert!(state.dry_run());
    let sent = call(&state, post("/dry-run", r#"{"enabled":false}"#)).await;
    assert_eq!(sent.status, 200, "{}", sent.body);
    assert!(!state.dry_run());
    assert_eq!(sent.json()["dry_run"], false);
    // Visible immédiatement dans l'état exposé.
    let status = call(&state, get("/status", LOCAL)).await.json();
    assert_eq!(status["dry_run"], false);
    let back = call(&state, req("POST", "/dry-run?enabled=oui", "", LOCAL, None)).await;
    assert_eq!(back.status, 200);
    assert!(state.dry_run());
}

#[tokio::test]
async fn restore_releases_every_fan() {
    let state = state_with(None);
    call(&state, post("/mode", r#"{"mode":"manual","pwm":200}"#)).await;
    assert!(manual_for(&state.shared, 0).is_some());
    let sent = call(&state, post("/restore", "")).await;
    assert_eq!(sent.status, 200, "{}", sent.body);
    assert_eq!(sent.json()["ok"], true);
    assert!(sent.json()["fans"].is_array());
    assert!(manual_for(&state.shared, 0).is_none());
}

#[tokio::test]
async fn stop_asks_for_a_clean_shutdown() {
    let state = state_with(None);
    crate::signals::reset();
    let sent = call(&state, post("/stop", "")).await;
    assert_eq!(sent.status, 202, "{}", sent.body);
    assert_eq!(sent.json()["stopping"], true);
    assert!(crate::signals::stop_requested());
    crate::signals::reset();
}

#[tokio::test]
async fn a_fan_can_be_selected_by_device_id_or_name() {
    let state = state_with(None);
    let sent = call(&state, post("/mode", r#"{"fan":"mock:fan1","pwm":64}"#)).await;
    assert_eq!(sent.status, 200, "{}", sent.body);
    assert_eq!(sent.json()["fans"][0], 0);
    assert!(manual_for(&state.shared, 0).is_some());
}
