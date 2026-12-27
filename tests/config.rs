//! Tests d'intégration de la configuration : validation et résolution.
//!
//! Chaque test part de `Config::builtin()` (valide) et casse **une seule**
//! chose : c'est ainsi qu'on vérifie qu'un refus vient bien de la règle testée
//! et pas d'un effet de bord.

use ventilator_manager::config::Config;

fn builtin() -> Config {
    Config::builtin().expect("configuration intégrée")
}

#[test]
fn the_builtin_configuration_is_valid_and_resolvable() {
    let config = builtin();
    config.validate().expect("valide");
    assert!(!config.fans.is_empty());
    let resolved = config.resolve().expect("résolution");
    assert_eq!(resolved.len(), config.fans.len());
}

#[test]
fn an_empty_configuration_is_refused() {
    assert!(Config::default().validate().is_err());
}

#[test]
fn absurd_polling_intervals_are_refused() {
    let mut config = builtin();
    config.general.poll_interval_ms = 10;
    assert!(config.validate().is_err());

    let mut config = builtin();
    config.general.poll_interval_ms = 1_000;
    config.general.refresh_ms = 500;
    assert!(
        config.validate().is_err(),
        "refresh plus rapide que le poll"
    );
}

#[test]
fn reversed_pwm_bounds_are_refused() {
    let mut config = builtin();
    config.fans[0].min_pwm = 200;
    config.fans[0].max_pwm = 100;
    assert!(config.validate().is_err());
}

#[test]
fn emergency_must_stay_below_panic() {
    let mut config = builtin();
    config.fans[0].emergency_c = config.fans[0].panic_c;
    assert!(config.validate().is_err());

    let mut config = builtin();
    config.fans[0].emergency_c = 200.0;
    assert!(config.validate().is_err());
}

#[test]
fn duplicate_and_empty_fan_names_are_refused() {
    let mut config = builtin();
    config.fans.push(config.fans[0].clone());
    assert!(config.validate().is_err(), "doublon accepté");

    let mut config = builtin();
    config.fans[0].name = "   ".to_string();
    assert!(config.validate().is_err(), "nom vide accepté");
}

#[test]
fn an_unknown_curve_reference_is_refused() {
    let mut config = builtin();
    config.fans[0].curve = "courbe-inexistante".to_string();
    assert!(config.resolve().is_err());
}

#[test]
fn broken_toml_is_reported_not_ignored() {
    for text in [
        "[[fan]",
        "[general]\npoll_interval_ms = \"beaucoup\"",
        "inconnu = 1",
    ] {
        assert!(Config::parse(text).is_err(), "T.O.M.L. accepté : {text}");
    }
}

#[test]
fn profiles_are_all_applicable() {
    for profile in ["silent", "balanced", "performance"] {
        let mut config = builtin();
        config
            .apply_profile(profile)
            .unwrap_or_else(|err| panic!("{profile}: {err}"));
        config.validate().expect(profile);
    }
    let mut config = builtin();
    assert!(config.apply_profile("nawak").is_err());
}

#[test]
fn curves_are_addressable_by_name() {
    let config = builtin();
    let curves = config.curves().expect("courbes");
    assert!(curves.contains_key("balanced"));
    for curve in curves.values() {
        assert!(!curve.levels.is_empty());
    }
}
