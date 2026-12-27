//! Tests de la logique de courbe (aucune E/S).
#![allow(unused_imports)]

use super::*;

    fn balanced() -> Curve {
        builtin("balanced").expect("courbe intégrée")
    }

    #[test]
    fn thinkpad_level_roundtrip() {
        assert_eq!(thinkpad_level_to_pwm(0), 0);
        assert_eq!(thinkpad_level_to_pwm(7), 255);
        assert_eq!(thinkpad_level_to_pwm(1), 36);
        for level in 0..=7u8 {
            assert_eq!(pwm_to_thinkpad_level(thinkpad_level_to_pwm(level)), level);
        }
        assert_eq!(pwm_to_thinkpad_level(0), 0);
        assert_eq!(pwm_to_thinkpad_level(255), 7);
        assert_eq!(pwm_to_thinkpad_level(18), 0);
        assert_eq!(pwm_to_thinkpad_level(19), 1);
    }

    #[test]
    fn target_index_picks_highest_reached() {
        let c = balanced();
        assert_eq!(c.target_index(30.0), 0);
        assert_eq!(c.target_index(50.0), 1);
        assert_eq!(c.target_index(55.9), 1);
        assert_eq!(c.target_index(56.0), 2);
        assert_eq!(c.target_index(120.0), 7);
    }

    #[test]
    fn hysteresis_prevents_flapping() {
        let c = balanced();
        let limits = StepLimits {
            max_step_up: 0,
            max_step_down: 0,
            min_dwell_ms: 0,
        };
        let mut st = CurveState::new();
        // On monte à 62 °C → niveau 3.
        assert!(advance(&c, &mut st, 62.0, 1_000, &limits));
        assert_eq!(st.index, 3);
        // La température retombe à 60 : au-dessus du `down` (59) → on ne bouge pas.
        assert!(!advance(&c, &mut st, 60.0, 2_000, &limits));
        assert_eq!(st.index, 3);
        // À 58.9 (sous 59) → on redescend.
        assert!(advance(&c, &mut st, 58.9, 3_000, &limits));
        assert!(st.index < 3);
    }

    #[test]
    fn dwell_time_blocks_descent() {
        let c = balanced();
        let limits = StepLimits {
            max_step_up: 0,
            max_step_down: 0,
            min_dwell_ms: 6_000,
        };
        let mut st = CurveState::new();
        advance(&c, &mut st, 62.0, 1_000, &limits);
        let idx = st.index;
        // 2 s plus tard, il fait froid : on ne doit pas encore redescendre.
        assert!(!advance(&c, &mut st, 20.0, 3_000, &limits));
        assert_eq!(st.index, idx);
        // 7 s plus tard, oui.
        assert!(advance(&c, &mut st, 20.0, 8_000, &limits));
        assert!(st.index < idx);
    }

    #[test]
    fn step_limits_slow_the_ramp() {
        let c = balanced();
        let limits = StepLimits {
            max_step_up: 36,
            max_step_down: 0,
            min_dwell_ms: 0,
        };
        let mut st = CurveState::new();
        // 90 °C demande le niveau 7, mais on ne monte que d'un cran par cycle.
        advance(&c, &mut st, 90.0, 0, &limits);
        assert_eq!(st.index, 1);
        advance(&c, &mut st, 90.0, 100, &limits);
        assert_eq!(st.index, 2);
    }

    #[test]
    fn rejects_non_monotonic_curve() {
        let bad = vec![Level::new(0, 0.0, 40.0), Level::new(255, 60.0, 55.0), Level::new(100, 70.0, 65.0)];
        assert!(Curve::new("bad", bad).is_err());
    }

    #[test]
    fn rejects_negative_hysteresis() {
        let bad = vec![Level::new(0, 0.0, 40.0), Level::new(36, 50.0, 55.0)];
        assert!(Curve::new("bad", bad).is_err());
    }

    #[test]
    fn first_level_is_pulled_down() {
        let c = Curve::new("x", vec![Level::new(0, 30.0, 20.0), Level::new(90, 60.0, 55.0)])
            .expect("valide");
        assert_eq!(c.levels[0].up, 0.0);
    }
