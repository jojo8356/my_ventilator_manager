//! Tests du guetteur de yo-yo.
use super::oscillation::MIN_REVERSALS;
use super::*;

/// Alterne 0 et 36 toutes les 10 s, comme le fait le profil `silent` sur une
/// machine qui ne tient pas le repos ventilateur arrêté ; la température suit
/// le régime (48 °C à l'arrêt, 58 °C quand il repart).
fn flap(watch: &mut OscillationWatch, from: u64, to: u64) -> Vec<(u64, Oscillation)> {
    let mut seen = Vec::new();
    for step in from..=to {
        let pwm = if step % 2 == 0 { 0 } else { 36 };
        let temp = if pwm == 0 { 48.0 } else { 58.0 };
        if let Some(osc) = watch.observe(pwm, temp, step * 10_000) {
            seen.push((step * 10_000, osc));
        }
    }
    seen
}

#[test]
fn stable_command_is_silent() {
    let mut watch = OscillationWatch::new();
    for step in 0..100u64 {
        assert_eq!(watch.observe(73, 60.0, step * 750), None);
    }
}

#[test]
fn slow_moves_are_not_a_yo_yo() {
    let mut watch = OscillationWatch::new();
    // Un changement toutes les 60 s : deux bascules au plus par fenêtre.
    let mut pwm = 0;
    for step in 0..40u64 {
        assert_eq!(watch.observe(pwm, 50.0, step * 60_000), None);
        pwm = if pwm == 0 { 36 } else { 0 };
    }
}

#[test]
fn flapping_after_five_reversals() {
    let mut watch = OscillationWatch::new();
    // 0 → 36 → 0 → 36 → 0 → 36 : cinq changements de sens au sixième changement,
    // soit 60 s après le début.
    let seen = flap(&mut watch, 0, 6);
    assert_eq!(seen.len(), 1);
    assert_eq!(seen[0].0, 60_000);
    assert_eq!(seen[0].1.reversals, MIN_REVERSALS);
    assert_eq!(seen[0].1.window_s, 120);
    // La plage, pas l'instant : le yo-yo couvre 48 à 58 °C.
    assert_eq!(seen[0].1.temp_min, 48.0);
    assert_eq!(seen[0].1.temp_max, 58.0);
    // Les deux crans en cause, ce que l'utilisateur doit élargir.
    assert_eq!(seen[0].1.pwm_a, 0);
    assert_eq!(seen[0].1.pwm_b, 36);
}

#[test]
fn cooldown_holds_then_expires() {
    let mut watch = OscillationWatch::new();
    assert_eq!(flap(&mut watch, 0, 6).len(), 1);
    // Le yo-yo continue : silence jusqu'à dix minutes après le premier constat.
    let mut alerts = 0;
    for step in 7..=65u64 {
        let pwm = if step % 2 == 0 { 0 } else { 36 };
        alerts += usize::from(watch.observe(pwm, 50.0, step * 10_000).is_some());
    }
    assert_eq!(alerts, 0);
    // Puis le délai de garde expire, et le constat revient.
    let seen = flap(&mut watch, 66, 66);
    assert_eq!(seen.len(), 1);
    assert_eq!(seen[0].0, 660_000);
}

#[test]
fn a_climb_never_counts_as_reversal() {
    let mut watch = OscillationWatch::new();
    // Montée franche 0 → 255 cran par cran, puis palier : aucun changement de sens.
    let climb = [0u8, 36, 73, 110, 146, 182, 219, 255, 255, 255];
    for (step, pwm) in climb.into_iter().enumerate() {
        assert_eq!(watch.observe(pwm, 40.0, step as u64 * 5_000), None);
    }
}
