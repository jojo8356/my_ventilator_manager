//! Tests d'entrées hostiles : sélecteurs, paramètres de requête, corps.
//!
//! L'objectif de chaque test est le même : une entrée hostile doit produire une
//! erreur **propre** (4xx + JSON), jamais un panic, une écriture disque ou une
//! réponse qui grossit sans borne.

use super::support::{call, get, post, state_with, LOCAL};

#[tokio::test]
async fn traversal_like_selectors_never_touch_the_filesystem() {
    let state = state_with(None);
    for path in [
        "/fans/../../etc/passwd",
        "/fans/%2e%2e%2f%2e%2e%2fetc%2fpasswd",
        "/fans/..%2F..%2Fetc%2Fshadow",
        "/curves/..%2f..%2fetc%2fpasswd",
        "/curves/%2e%2e%2f%2e%2e%2fpasswd",
        "/curves/%00",
    ] {
        let sent = call(&state, get(path, LOCAL)).await;
        assert_eq!(sent.status, 404, "{path} → {} : {}", sent.status, sent.body);
        assert_eq!(sent.json()["ok"], false, "{path}");
    }
}

#[tokio::test]
async fn odd_characters_are_errors_not_crashes() {
    let state = state_with(None);
    for path in [
        "/fans/%C3%A9",
        "/fans/%0A",
        "/fans/%22%3E%3Cscript%3E",
        "/fans/a%00b",
        "/curves/%FF",
    ] {
        let sent = call(&state, get(path, LOCAL)).await;
        assert!(
            sent.status.is_client_error() || sent.status == 404,
            "{path} → {} : {}",
            sent.status,
            sent.body
        );
    }
}

#[tokio::test]
async fn a_very_long_selector_is_refused_without_panic() {
    let state = state_with(None);
    let selector = "a".repeat(8_000);
    let sent = call(&state, get(&format!("/fans/{selector}"), LOCAL)).await;
    assert_eq!(sent.status, 404);
    // La réponse d'erreur ne doit pas recopier l'entrée (amplification).
    assert!(
        sent.body.len() < 4_096,
        "réponse de {} octets",
        sent.body.len()
    );
}

#[tokio::test]
async fn log_query_parameters_are_clamped() {
    let state = state_with(None);
    for query in [
        "?limit=0",
        "?limit=1",
        "?limit=4294967296",
        "?limit=-1",
        "?limit=abc",
        "?limit=999999",
        "?level=nawak",
        "?level=error",
        "?limit=%31%30&level=%77arn",
    ] {
        let sent = call(&state, get(&format!("/logs{query}"), LOCAL)).await;
        assert_eq!(sent.status, 200, "{query} : {}", sent.body);
        let json = sent.json();
        let count = json["count"].as_u64().expect("compteur");
        assert!(
            count <= super::limits::MAX_LOG_LINES as u64,
            "{query} → {count}"
        );
    }
}

#[tokio::test]
async fn oversized_bodies_are_rejected() {
    let state = state_with(None);
    let huge = format!("{{\"pwm\":{}}}", "1".repeat(super::limits::MAX_BODY));
    let sent = call(&state, post("/mode", &huge)).await;
    assert!(
        sent.status == 413 || sent.status == 400,
        "corps de {} octets → {}",
        huge.len(),
        sent.status
    );
}

#[tokio::test]
async fn malformed_json_bodies_are_400() {
    let state = state_with(None);
    for body in ["{", "{\"mode\":}", "{\"mode\":\"manual\",}", "{\"pwm\":1"] {
        let sent = call(&state, post("/mode", body)).await;
        assert_eq!(sent.status, 400, "corps « {body} » → {}", sent.body);
        assert_eq!(sent.json()["ok"], false, "corps « {body} »");
    }
}

#[tokio::test]
async fn nested_values_are_refused() {
    // L'API n'accepte qu'un objet **plat** : une imbrication profonde (bombe de
    // profondeur) doit être refusée sans récursion dans l'analyseur.
    let state = state_with(None);
    let mut body = String::from("{\"a\":");
    for _ in 0..64 {
        body.push('[');
    }
    body.push_str("1");
    for _ in 0..64 {
        body.push(']');
    }
    body.push('}');
    let sent = call(&state, post("/mode", &body)).await;
    assert_eq!(sent.status, 400, "imbrication → {}", sent.body);
}

#[tokio::test]
async fn non_json_scalars_are_client_errors() {
    let state = state_with(None);
    for body in ["null", "[1,2,3]", "42", "true"] {
        let sent = call(&state, post("/mode", body)).await;
        assert!(
            sent.status.is_client_error(),
            "corps « {body} » → {} : {}",
            sent.status,
            sent.body
        );
    }
}

#[tokio::test]
async fn unknown_fields_are_ignored_but_required_ones_are_not() {
    let state = state_with(None);
    let sent = call(
        &state,
        post("/mode", r#"{"mode":"manual","pwm":90,"inconnu":true}"#),
    )
    .await;
    assert_eq!(sent.status, 200, "{}", sent.body);
    let missing = call(&state, post("/dry-run", r#"{"inutile":1}"#)).await;
    assert_eq!(missing.status, 422);
    assert!(missing.error().contains("enabled"), "{}", missing.body);
}
