//! Tests d'entrées hostiles pour l'analyseur JSON et les formulaires.
//!
//! Objectif : aucun corps reçu par l'API ne doit pouvoir provoquer un panic, une
//! allocation non bornée ou une récursion profonde. Chaque test est un cas
//! d'attaque réaliste contre un analyseur maison.

use super::{from_body, parse_form, percent_decode, Fields, Json};

#[test]
fn deep_nesting_is_rejected_without_recursion() {
    // « Bombe de profondeur » : 500 niveaux imbriqués. L'analyseur n'accepte
    // qu'un objet plat, donc le refus est immédiat et sans récursion.
    let mut text = String::from("{\"a\":");
    text.push_str(&"[".repeat(500));
    text.push('1');
    text.push_str(&"]".repeat(500));
    text.push('}');
    assert!(Fields::parse_object(&text).is_err());
}

#[test]
fn absurd_numbers_do_not_overflow() {
    if let Ok(fields) = Fields::parse_object(r#"{"pwm":99999999999999999999999999999999}"#) {
        assert!(
            fields.get_u64("pwm").is_none(),
            "une valeur hors 64 bits a été acceptée"
        );
    }
}

#[test]
fn broken_escapes_are_errors() {
    for text in [
        r#"{"a":"\q"}"#,
        r#"{"a":"\u12"}"#,
        r#"{"a":"non terminé}"#,
        r#"{"a" 1}"#,
        r#"{"a":}"#,
    ] {
        assert!(Fields::parse_object(text).is_err(), "{text} accepté");
    }
}

#[test]
fn lone_surrogates_and_control_characters_do_not_panic() {
    for text in [
        r#"{"a":"\ud800"}"#,
        "{\"a\":\"ligne\nbrute\"}",
        "{\"a\":\"\u{7}\"}",
        r#"{"":"vide"}"#,
    ] {
        let _ = Fields::parse_object(text);
    }
}

#[test]
fn duplicate_keys_are_accepted_deterministically() {
    // Un doublon est accepté, mais une seule valeur subsiste : la **dernière**.
    // (RFC 8259 laisse le choix ; on tranche et on le documente.)
    let fields = Fields::parse_object(r#"{"pwm":1,"pwm":2}"#).expect("objet");
    assert_eq!(
        fields.get_u64("pwm"),
        Some(2),
        "la dernière valeur doit gagner"
    );
    assert_eq!(fields.keys().len(), 1, "pas de clé fantôme");
}

#[test]
fn percent_decoding_handles_every_input() {
    assert_eq!(percent_decode("a+b"), "a b");
    assert_eq!(percent_decode("%C3%A9"), "é");
    assert_eq!(percent_decode("%"), "%");
    assert_eq!(percent_decode("%z1"), "%z1");
    assert_eq!(percent_decode("%4"), "%4");
    // Octet invalide isolé : un caractère de remplacement, jamais un panic.
    assert_eq!(percent_decode("%FF"), "\u{FFFD}");
    assert_eq!(percent_decode("caf%C3%A9+noir"), "café noir");
}

#[test]
fn large_forms_are_bounded_by_their_input() {
    let body = (0..2_000)
        .map(|index| format!("k{index}=v{index}"))
        .collect::<Vec<_>>()
        .join("&");
    let fields = parse_form(&body);
    assert_eq!(fields.keys().len(), 2_000);
    assert_eq!(fields.get_str("k1999"), Some("v1999"));
}

#[test]
fn body_kind_detection_is_forgiving_but_not_silent() {
    assert!(from_body("   ", None).expect("vide").is_empty());
    assert!(from_body("", Some("application/json")).is_err());
    assert_eq!(
        from_body(r#" {"pwm":7} "#, Some("application/json"))
            .expect("json")
            .get_u64("pwm"),
        Some(7)
    );
    assert_eq!(
        from_body("pwm=7", Some("application/x-www-form-urlencoded"))
            .expect("form")
            .get_u64("pwm"),
        Some(7)
    );
}

#[test]
fn encoding_never_emits_raw_control_characters() {
    let encoded = Json::string("\u{0}\u{1b}\u{7}").encode();
    assert_eq!(encoded, r#""\u0000\u001b\u0007""#);
    assert!(!encoded.contains('\u{0}'));
}

#[test]
fn truncation_cannot_break_a_document() {
    // Toutes les troncatures d'un document valide doivent être refusées ou
    // acceptées proprement, jamais acceptées à moitié.
    let text = r#"{"mode":"manual","pwm":128,"ttl_s":30}"#;
    for cut in 1..text.len() {
        if let Ok(fields) = Fields::parse_object(&text[..cut]) {
            assert!(
                fields.get_str("mode").is_some() || fields.get_u64("pwm").is_some(),
                "troncature à {cut} acceptée à moitié"
            );
        }
    }
}
