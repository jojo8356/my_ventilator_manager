//! Tests de l'encodeur et de l'analyseur JSON.

use super::*;

#[test]
fn strings_are_escaped() {
    assert_eq!(quoted("abc"), "\"abc\"");
    assert_eq!(quoted("a\"b"), "\"a\\\"b\"");
    assert_eq!(quoted("ligne\nsuivante"), "\"ligne\\nsuivante\"");
    assert_eq!(quoted("tab\there"), "\"tab\\there\"");
    assert_eq!(quoted("\u{1}"), "\"\\u0001\"");
    assert_eq!(quoted("éàü"), "\"éàü\"");
}

#[test]
fn objects_keep_declaration_order() {
    let value = Json::object(vec![
        ("b", Json::int(2)),
        ("a", Json::string("x")),
        ("c", Json::array(vec![Json::Bool(true), Json::Null])),
    ]);
    assert_eq!(value.encode(), r#"{"b":2,"a":"x","c":[true,null]}"#);
}

#[test]
fn floats_are_rounded_and_non_finite_become_null() {
    assert_eq!(Json::float(23.4567).encode(), "23.457");
    assert_eq!(Json::float(23.0).encode(), "23");
    assert_eq!(Json::float(f32::NAN).encode(), "null");
    assert_eq!(Json::float(f32::INFINITY).encode(), "null");
    assert_eq!(Json::opt_float(None).encode(), "null");
}

#[test]
fn flat_object_is_parsed() {
    let fields = Fields::parse_object(r#"{"mode":"manual","pwm":128,"ttl_s":30.5}"#).unwrap();
    assert_eq!(fields.get_str("mode"), Some("manual"));
    assert_eq!(fields.get_u8("pwm"), Some(128));
    assert_eq!(fields.get_u64("ttl_s"), Some(30));
    assert_eq!(fields.keys(), vec!["mode", "pwm", "ttl_s"]);
}

#[test]
fn booleans_and_escapes_are_parsed() {
    let fields = Fields::parse_object(r#"{"enabled":true,"name":"ve\"nt","u":"\u00e9"}"#).unwrap();
    assert_eq!(fields.get_bool("enabled"), Some(true));
    assert_eq!(fields.get_str("name"), Some("ve\"nt"));
    assert_eq!(fields.get_str("u"), Some("é"));
}

#[test]
fn nested_objects_are_rejected_with_a_hint() {
    let err = Fields::parse_object(r#"{"fan":{"index":0}}"#).unwrap_err();
    assert!(err.to_string().contains("imbriquées"), "{err}");
}

#[test]
fn malformed_object_is_rejected() {
    assert!(Fields::parse_object(r#"{"mode":"manual""#).is_err());
    assert!(Fields::parse_object(r#"{"mode"}"#).is_err());
    assert!(Fields::parse_object("").is_err());
}

#[test]
fn forms_are_decoded() {
    let fields = parse_form("mode=manual&fan=all&note=caf%C3%A9+noir");
    assert_eq!(fields.get_str("mode"), Some("manual"));
    assert_eq!(fields.get_str("fan"), Some("all"));
    assert_eq!(fields.get_str("note"), Some("café noir"));
    assert!(fields.has("mode"));
}

#[test]
fn body_kind_is_detected() {
    assert_eq!(from_body(r#"{"a":1}"#, None).unwrap().get_u8("a"), Some(1));
    assert_eq!(
        from_body("a=2", Some("text/plain")).unwrap().get_u8("a"),
        Some(2)
    );
    assert!(from_body("", None).unwrap().is_empty());
}
