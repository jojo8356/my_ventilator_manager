//! Tests de la mesure d'amplitude et des réglages proposés.
use super::*;
use crate::curve::builtin;

/// Trois allers-retours entre 36 et 73 PWM couvrant 8 °C.
fn yo_yo(watch: &mut SwingWatch) {
    let cycle = [
        (36, 54.0),
        (73, 62.0),
        (36, 54.0),
        (73, 62.0),
        (36, 54.0),
        (73, 62.0),
    ];
    for (step, (pwm, temp)) in cycle.into_iter().enumerate() {
        watch.observe(pwm, temp, step as u64 * 10_000);
    }
}

#[test]
fn amplitude_is_measured_between_two_reversals() {
    let mut watch = SwingWatch::new();
    watch.observe(36, 54.0, 0);
    watch.observe(73, 62.0, 10_000); // première bascule : référence seulement
    watch.observe(36, 54.0, 20_000); // bascule inverse : amplitude 8 °C
    let swings = watch.swings();
    assert_eq!(swings.len(), 1);
    assert_eq!(swings[0].pwm_a, 36);
    assert_eq!(swings[0].pwm_b, 73);
    assert_eq!(swings[0].amplitude_c, 8.0);
    assert_eq!(swings[0].samples, 1);
}

#[test]
fn a_slow_swing_is_a_load_change_not_a_yo_yo() {
    let mut watch = SwingWatch::new();
    watch.observe(36, 50.0, 0);
    watch.observe(73, 70.0, 10_000);
    watch.observe(36, 50.0, 400_000); // 6 min 30 plus tard : charge, pas régulation
    assert!(watch.swings().is_empty());
}

#[test]
fn a_few_samples_are_not_enough() {
    let mut watch = SwingWatch::new();
    watch.observe(36, 54.0, 0);
    watch.observe(73, 62.0, 10_000);
    watch.observe(36, 54.0, 20_000);
    watch.observe(73, 62.0, 30_000); // deux bascules mesurées
    let curve = builtin("silent").expect("courbe livrée");
    assert!(watch.suggestions(&curve).is_empty());
}

#[test]
fn the_band_is_widened_beyond_the_measured_amplitude() {
    let mut watch = SwingWatch::new();
    yo_yo(&mut watch);
    let curve = builtin("silent").expect("courbe livrée");
    let suggestions = watch.suggestions(&curve);
    assert_eq!(suggestions.len(), 1);
    let s = suggestions[0];
    assert_eq!(s.pwm_b, 73);
    assert_eq!(s.up, 60.0);
    assert_eq!(s.down_current, 57.0);
    assert_eq!(s.down_suggested, 50.0); // 60 − (8 + 2)
    assert!(s.down_suggested < s.down_current);
}

#[test]
fn a_small_amplitude_never_narrows_the_band() {
    let mut watch = SwingWatch::new();
    for step in 0..6u64 {
        let pwm = if step % 2 == 0 { 36 } else { 73 };
        let temp = if pwm == 36 { 59.0 } else { 59.5 };
        watch.observe(pwm, temp, step * 10_000);
    }
    let curve = builtin("silent").expect("courbe livrée");
    // Amplitude 0,5 °C + marge 2 °C = 2,5 : la bande actuelle (3 °C) suffit, et
    // le garde-fou refuse de proposer une bande plus étroite que l'existante.
    assert!(watch.suggestions(&curve).is_empty());
}
