//! Tests de la consigne manuelle imposée par l'API (`POST /mode`).
//!
//! Deux propriétés de sûreté sont vérifiées ici : une consigne **expire** toute
//! seule (aucune commande oubliée ne fige un ventilateur) et une commande sur un
//! indice inexistant ne fait **rien** (pas de panic dans un thread).

use std::time::{Duration, Instant};

use super::{manual_for, new_shared, set_manual, Manual};

fn command(pwm: u8, ttl: Option<Duration>) -> Manual {
    Manual {
        pwm,
        until: ttl.map(|ttl| Instant::now() + ttl),
    }
}

#[test]
fn an_expired_command_is_purged_on_read() {
    let shared = new_shared(1);
    set_manual(
        &shared,
        0,
        Some(Manual {
            pwm: 100,
            until: Some(Instant::now() - Duration::from_secs(1)),
        }),
    );
    assert!(manual_for(&shared, 0).is_none(), "consigne expirée rendue");
    // La purge est faite : la seconde lecture ne trouve plus rien non plus.
    assert!(manual_for(&shared, 0).is_none());
}

#[test]
fn a_command_without_deadline_survives_and_reports_no_remaining_time() {
    let shared = new_shared(1);
    set_manual(&shared, 0, Some(command(120, None)));
    let command = manual_for(&shared, 0).expect("consigne");
    assert_eq!(command.pwm, 120);
    assert!(!command.is_expired());
    assert_eq!(command.remaining_ms(), None);
}

#[test]
fn remaining_time_shrinks_but_never_exceeds_the_ttl() {
    let shared = new_shared(1);
    set_manual(
        &shared,
        0,
        Some(command(200, Some(Duration::from_secs(60)))),
    );
    let remaining = manual_for(&shared, 0).expect("consigne").remaining_ms();
    assert!(
        matches!(remaining, Some(ms) if ms > 0 && ms <= 60_000),
        "restant : {remaining:?}"
    );
}

#[test]
fn clearing_removes_the_override() {
    let shared = new_shared(1);
    set_manual(&shared, 0, Some(command(90, Some(Duration::from_secs(30)))));
    assert!(manual_for(&shared, 0).is_some());
    set_manual(&shared, 0, None);
    assert!(manual_for(&shared, 0).is_none());
}

#[test]
fn the_last_write_wins() {
    let shared = new_shared(1);
    set_manual(&shared, 0, Some(command(100, None)));
    set_manual(&shared, 0, Some(command(210, None)));
    assert_eq!(manual_for(&shared, 0).map(|c| c.pwm), Some(210));
}

#[test]
fn indices_out_of_range_are_silently_ignored() {
    let shared = new_shared(1);
    set_manual(&shared, 99, Some(command(1, None)));
    assert!(manual_for(&shared, 99).is_none());
    // La consigne du ventilateur existant n'est pas affectée.
    assert!(manual_for(&shared, 0).is_none());
}

#[test]
fn every_fan_has_its_own_slot() {
    let shared = new_shared(3);
    set_manual(&shared, 1, Some(command(64, None)));
    assert!(manual_for(&shared, 0).is_none());
    assert_eq!(manual_for(&shared, 1).map(|c| c.pwm), Some(64));
    assert!(manual_for(&shared, 2).is_none());
}
