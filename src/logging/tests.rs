//! Tests du format de journal et du tampon circulaire.

use super::buffer;
use super::format::{hhmmss_ms, iso8601, json_line, rank_from_name, text_line};
use log::Level;
use std::time::{Duration, UNIX_EPOCH};

#[test]
fn dates_are_converted() {
    // 2026-12-27T00:00:00Z = 20 809 jours après l'époque.
    let at = UNIX_EPOCH + Duration::from_secs(1_798_329_600);
    assert_eq!(iso8601(at), "2026-12-27T00:00:00.000Z");
    let at = UNIX_EPOCH + Duration::from_secs(1_798_329_600 + 3_600 + 60 + 7) + Duration::from_millis(412);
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
    let line = json_line(Level::Warn, "ventilator_manager::api::routes", "coucou \"x\"", at, 1234);
    assert!(line.starts_with(r#"{"ts":"2026-12-27T00:00:00.000Z","level":"warn""#), "{line}");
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
    for level in [Level::Error, Level::Warn, Level::Info, Level::Debug, Level::Trace] {
        assert_eq!(rank_from_name(level_name(level)), Some(level_rank(level)));
    }
    assert_eq!(rank_from_name("nawak"), None);
}

use super::*;
use std::time::UNIX_EPOCH;

#[test]
fn lines_are_filtered_and_ordered() {
    buffer::clear();
    buffer::push(Level::Info, "ventilator_manager::curve", "premier", UNIX_EPOCH, 10);
    buffer::push(Level::Warn, "ventilator_manager::api", "deuxième", UNIX_EPOCH, 20);
    buffer::push(Level::Error, "ventilator_manager::backend", "troisième", UNIX_EPOCH, 30);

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
