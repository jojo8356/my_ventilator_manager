//! Tests de l'analyse de `--listen`.
//!
//! Une adresse mal comprise est une erreur de configuration, pas une écoute
//! silencieuse sur autre chose : on vérifie donc les formes acceptées **et** le
//! refus explicite de tout le reste.

use super::parse_listen;

#[test]
fn a_bare_port_listens_on_loopback_only() {
    let addr = parse_listen("7654").expect("port");
    assert_eq!(addr.to_string(), "127.0.0.1:7654");
    assert!(addr.ip().is_loopback());
}

#[test]
fn addresses_are_taken_verbatim() {
    assert_eq!(
        parse_listen("0.0.0.0:80").expect("any").to_string(),
        "0.0.0.0:80"
    );
    assert_eq!(
        parse_listen("127.0.0.1:7654").expect("local").to_string(),
        "127.0.0.1:7654"
    );
    assert_eq!(
        parse_listen("[::1]:7654").expect("v6").to_string(),
        "[::1]:7654"
    );
    assert_eq!(parse_listen("0").expect("port 0").port(), 0);
}

#[test]
fn surrounding_whitespace_is_tolerated() {
    assert_eq!(parse_listen("  7654\n").expect("trim").port(), 7654);
}

#[test]
fn everything_else_is_refused_with_a_message() {
    for text in [
        "",
        "abc",
        "127.0.0.1",
        "localhost:7654",
        "70000",
        ":7654",
        "1.2.3.4.5:1",
    ] {
        let error = parse_listen(text).expect_err(text);
        assert!(
            error.to_string().contains("invalide"),
            "« {text} » → {error}"
        );
    }
}
