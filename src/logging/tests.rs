//! Tests du format de journal et du tampon circulaire.

use super::buffer;
use super::format::{hhmmss_ms, iso8601, json_line, rank_from_name, text_line};
use log::Level;
use std::sync::Mutex;
use std::time::{Duration, UNIX_EPOCH};

/// Le tampon de journal est **global** au processus : deux tests qui le vident
/// en même temps se voient l'un l'autre et échouent au hasard. Ce verrou les
/// sérialise — c'est le seul état mutable partagé entre tests de la bibliothèque.
static BUFFER_LOCK: Mutex<()> = Mutex::new(());

#[test]
fn dates_are_converted() {
    // 2026-12-27T00:00:00Z = 20 809 jours après l'époque.
    let at = UNIX_EPOCH + Duration::from_secs(1_798_329_600);
    assert_eq!(iso8601(at), "2026-12-27T00:00:00.000Z");
    let at = UNIX_EPOCH
        + Duration::from_secs(1_798_329_600 + 3_600 + 60 + 7)
        + Duration::from_millis(412);
    assert_eq!(iso8601(at), "2026-12-27T01:01:07.412Z");
    assert_eq!(hhmmss_ms(at), "01:01:07.412");
}

#[test]
fn epoch_and_leap_day() {
    assert_eq!(iso8601(UNIX_EPOCH), "1970-01-01T00:00:00.000Z");
    let leap = UNIX_EPOCH + Duration::from_secs(1_709_164_800); // 2024-02-29
    assert_eq!(iso8601(leap), "2024-02-29T00:00:00.000Z");
}

#[test]
fn json_lines_carry_level_and_target() {
    let at = UNIX_EPOCH + Duration::from_secs(1_798_329_600);
    let line = json_line(
        Level::Warn,
        "ventilator_manager::api::routes",
        "coucou \"x\"",
        at,
        1234,
    );
    assert!(
        line.starts_with(r#"{"ts":"2026-12-27T00:00:00.000Z","level":"warn""#),
        "{line}"
    );
    assert!(line.contains(r#""target":"api::routes""#), "{line}");
    assert!(line.contains(r#""msg":"coucou \"x\"""#), "{line}");
    assert!(line.contains(r#""uptime_ms":1234"#), "{line}");
}

#[test]
fn text_lines_stay_readable() {
    let at = UNIX_EPOCH;
    let line = text_line(Level::Info, "ventilator_manager::curve", "ok", at);
    assert_eq!(line, "00:00:00.000 INFO  curve: ok");
}

#[test]
fn level_names_map_both_ways() {
    for level in [
        Level::Error,
        Level::Warn,
        Level::Info,
        Level::Debug,
        Level::Trace,
    ] {
        assert_eq!(rank_from_name(level_name(level)), Some(level_rank(level)));
    }
    assert_eq!(rank_from_name("nawak"), None);
}

use super::*;

#[test]
fn lines_are_filtered_and_ordered() {
    // Sérialisé : voir BUFFER_LOCK.
    let _guard = BUFFER_LOCK.lock().unwrap_or_else(|err| err.into_inner());
    buffer::clear();
    buffer::push(
        Level::Info,
        "ventilator_manager::curve",
        "premier",
        UNIX_EPOCH,
        10,
    );
    buffer::push(
        Level::Warn,
        "ventilator_manager::api",
        "deuxième",
        UNIX_EPOCH,
        20,
    );
    buffer::push(
        Level::Error,
        "ventilator_manager::backend",
        "troisième",
        UNIX_EPOCH,
        30,
    );

    let all = buffer::recent(10, 5);
    assert_eq!(all.len(), 3);
    assert_eq!(all[0].message, "troisième");
    assert_eq!(all[2].message, "premier");
    assert_eq!(all[0].target, "backend");

    let serious = buffer::recent(10, 2);
    assert_eq!(serious.len(), 2);
    assert!(serious.iter().all(|line| line.level <= 2));

    assert_eq!(buffer::recent(1, 5).len(), 1);
    assert_eq!(buffer::len(), 3);
    buffer::clear();
    assert!(buffer::recent(10, 5).is_empty());
}

#[test]
fn messages_cannot_forge_log_lines() {
    // Injection de journal : un message contenant un saut de ligne ne doit pas
    // pouvoir fabriquer une fausse entrée (« log forging »).
    let line = text_line(
        Level::Info,
        "supervisor::run",
        "ok\nERROR faux incident",
        UNIX_EPOCH,
    );
    assert!(!line.contains('\n'), "ligne multi-lignes : {line}");
    assert!(line.contains("\\n"), "{line}");
    assert_eq!(sanitise("a\tb\u{7}c"), "a\\tb\\u{0007}c");
}

#[test]
fn json_lines_stay_valid_json_for_hostile_messages() {
    let line = json_line(
        Level::Warn,
        "api::write",
        "msg \"avec\" des \\ et \ndes sauts",
        UNIX_EPOCH,
        12,
    );
    assert!(!line.contains('\n'), "{line}");
    let value: serde_json::Value = serde_json::from_str(&line).expect("JSON valide");
    assert_eq!(value["level"], "warn");
    assert_eq!(value["target"], "api::write");
    assert_eq!(value["uptime_ms"], 12);
    assert!(value["msg"].as_str().expect("msg").contains("des sauts"));
}

#[test]
fn level_names_are_mapped_both_ways() {
    assert_eq!(rank_from_name("WARN"), Some(2));
    assert_eq!(rank_from_name("warning"), Some(2));
    assert_eq!(rank_from_name("nawak"), None);
    assert_eq!(rank_from_name(""), None);
}

#[test]
fn the_buffer_never_grows_past_its_capacity() {
    // Sérialisé : voir BUFFER_LOCK.
    let _guard = BUFFER_LOCK.lock().unwrap_or_else(|err| err.into_inner());
    buffer::clear();
    for index in 0..(CAPACITY + 50) {
        buffer::push(
            Level::Info,
            "test",
            &format!("ligne {index}"),
            UNIX_EPOCH,
            index as u64,
        );
    }
    assert_eq!(buffer::len(), CAPACITY);
    assert_eq!(buffer::recent(3, 5).len(), 3);
    // Les plus anciennes ont été évincées (les tests tournent en parallèle et
    // peuvent ajouter des lignes : on n'exige donc pas un contenu exact).
    let kept = buffer::recent(CAPACITY, 5);
    assert!(
        kept.iter().all(|line| line.message != "ligne 0"),
        "la première ligne n'a pas été évincée"
    );
    assert!(
        kept.iter()
            .any(|line| line.message == format!("ligne {}", CAPACITY + 49)),
        "la dernière ligne n'est pas en tampon"
    );
    buffer::clear();
}
