//! Tests de chargement, validation et cohérence des courbes.
#![allow(unused_imports)]

use super::*;

    #[test]
    fn builtin_config_is_valid() {
        let cfg = Config::builtin().expect("la configuration embarquée doit être valide");
        assert_eq!(cfg.backend.kind, BackendKind::Auto);
        assert_eq!(cfg.fans.len(), 1);
        assert_eq!(cfg.fans[0].name, "cpu");
        assert_eq!(cfg.general.poll_interval_ms, 750);
        let resolved = cfg.resolve().expect("courbes résolues");
        assert_eq!(resolved[0].curve.name, "balanced");
        assert_eq!(resolved[0].curve.len(), 8);
    }

    #[test]
    fn accepts_integers_or_floats_for_temperatures() {
        let toml = r#"
[general]
poll_interval_ms = 500

[[fan]]
name = "cpu"
curve = "balanced"
emergency_c = 90
panic_c = 96.5
smoothing_s = 3
"#;
        let cfg = Config::parse(toml).expect("valide");
        assert_eq!(cfg.fans[0].emergency_c, 90.0);
        assert_eq!(cfg.fans[0].panic_c, 96.5);
        assert_eq!(cfg.fans[0].smoothing_s, 3.0);
        // Valeurs par défaut conservées pour les champs absents.
        assert_eq!(cfg.fans[0].anticipation_s, 3.0);
        assert_eq!(cfg.backend.kind, BackendKind::Auto);
    }

    #[test]
    fn custom_curve_overrides_builtin() {
        let toml = r#"
[curves.balanced]
levels = [[0, 0, 40], [128, 50, 45], [255, 70, 65]]

[[fan]]
name = "cpu"
curve = "balanced"
"#;
        let cfg = Config::parse(toml).expect("valide");
        let resolved = cfg.resolve().expect("résolu");
        assert_eq!(resolved[0].curve.len(), 3);
        assert_eq!(resolved[0].curve.pwm_at(1), 128);
    }

    #[test]
    fn rejects_unknown_field() {
        let toml = r#"
[[fan]]
name = "cpu"
curvee = "balanced"
"#;
        assert!(Config::parse(toml).is_err());
    }

    #[test]
    fn rejects_bad_curve_reference() {
        let toml = r#"
[[fan]]
name = "cpu"
curve = "turbo-du-futur"
"#;
        assert!(Config::parse(toml).is_err());
    }

    #[test]
    fn rejects_malformed_levels() {
        let toml = r#"
[curves.balanced]
levels = [[0, 0]]

[[fan]]
name = "cpu"
curve = "balanced"
"#;
        assert!(Config::parse(toml).is_err());
    }

    #[test]
    fn rejects_duplicate_fan_names() {
        let toml = r#"
[[fan]]
name = "cpu"
curve = "balanced"

[[fan]]
name = "cpu"
curve = "silent"
"#;
        assert!(Config::parse(toml).is_err());
    }

    #[test]
    fn apply_profile_switches_every_fan() {
        let mut cfg = Config::builtin().expect("valide");
        cfg.apply_profile("silent").expect("profil connu");
        assert_eq!(cfg.fans[0].curve, "silent");
        assert!(cfg.apply_profile("inexistant").is_err());
    }

    #[test]
    fn default_is_balanced() {
        assert_eq!(balanced_levels().len(), 8);
    }
