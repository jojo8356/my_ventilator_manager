//! Tests des primitives d'accès : comparaison, adresses, lecture du jeton.

use axum::http::{header, HeaderMap, HeaderValue};

use super::auth::{authorized, constant_time_eq, is_local, token_from};
use super::support::{state_with, LOCAL, REMOTE};

fn addr(text: &str) -> std::net::SocketAddr {
    text.parse().expect("adresse")
}

#[test]
fn constant_time_comparison_is_exact() {
    assert!(constant_time_eq(b"secret", b"secret"));
    assert!(constant_time_eq(b"", b""));
    assert!(!constant_time_eq(b"", b"x"));
    assert!(!constant_time_eq(b"secret", b"secreT"));
    assert!(!constant_time_eq(b"secret", b"secret "));
    assert!(!constant_time_eq(b"secret", b"secre"));
    assert!(!constant_time_eq(b"secre", b"secret"));
    assert!(!constant_time_eq(b"secret", b"secret2"));
}

#[test]
fn local_addresses_are_recognised() {
    for text in [
        "127.0.0.1:1",
        "127.255.255.254:1",
        "[::1]:1",
        "[::ffff:127.0.0.1]:1",
    ] {
        assert!(is_local(addr(text)), "{text} devrait être local");
    }
    for text in [
        "10.0.0.1:1",
        "192.168.1.10:1",
        "0.0.0.0:1",
        "[::ffff:10.0.0.1]:1",
        "[2001:db8::1]:1",
    ] {
        assert!(!is_local(addr(text)), "{text} ne devrait pas être local");
    }
}

#[test]
fn tokens_are_read_from_headers_only() {
    let mut headers = HeaderMap::new();
    headers.insert("x-api-token", HeaderValue::from_static("s3cret"));
    assert_eq!(token_from(&headers).as_deref(), Some("s3cret"));

    let mut bearer = HeaderMap::new();
    bearer.insert(
        header::AUTHORIZATION,
        HeaderValue::from_static("Bearer s3cret"),
    );
    assert_eq!(token_from(&bearer).as_deref(), Some("s3cret"));

    let mut lowercase = HeaderMap::new();
    lowercase.insert(
        header::AUTHORIZATION,
        HeaderValue::from_static("bearer s3cret"),
    );
    assert_eq!(token_from(&lowercase).as_deref(), Some("s3cret"));

    let mut basic = HeaderMap::new();
    basic.insert(
        header::AUTHORIZATION,
        HeaderValue::from_static("Basic czNjcmV0"),
    );
    assert_eq!(token_from(&basic), None);

    let mut invalid = HeaderMap::new();
    invalid.insert(
        "x-api-token",
        HeaderValue::from_bytes(b"\xff\xfe").expect("valeur brute"),
    );
    assert_eq!(token_from(&invalid), None);

    assert_eq!(token_from(&HeaderMap::new()), None);
}

#[test]
fn authorization_matrix() {
    let open = state_with(None);
    let mut no_header = HeaderMap::new();
    assert!(authorized(&open, &no_header, Some(addr(LOCAL))));
    assert!(!authorized(&open, &no_header, Some(addr(REMOTE))));
    assert!(
        !authorized(&open, &no_header, None),
        "sans adresse, on refuse"
    );

    let sealed = state_with(Some("s3cret"));
    assert!(
        !authorized(&sealed, &no_header, Some(addr(LOCAL))),
        "un jeton configuré s'applique aussi au loopback"
    );
    no_header.insert("x-api-token", HeaderValue::from_static("s3cret"));
    assert!(authorized(&sealed, &no_header, Some(addr(LOCAL))));
    assert!(authorized(&sealed, &no_header, Some(addr(REMOTE))));
    assert!(authorized(&sealed, &no_header, None));

    let mut wrong = HeaderMap::new();
    wrong.insert("x-api-token", HeaderValue::from_static("s3cre"));
    assert!(!authorized(&sealed, &wrong, Some(addr(LOCAL))));
}
