//! Tests d'analyse des mesures de calibration.
#![allow(unused_imports)]

use super::*;

    #[test]
    fn suggestions_are_monotonic_and_deduped() {
        let measured = vec![
            (0, 0, Some(0)),
            (1, 36, Some(1_800)),
            (2, 73, Some(1_820)),
            (3, 110, Some(2_600)),
            (4, 146, Some(3_400)),
            (5, 182, Some(3_450)),
            (6, 219, Some(4_200)),
            (7, 255, Some(4_400)),
        ];
        let levels = suggest_levels(&measured);
        // Les paliers 1/2 et 4/5 font doublon : il doit rester moins de 8 crans.
        assert!(levels.len() < 8, "levels={levels:?}");
        assert_eq!(levels[0].1, 0);
        for pair in levels.windows(2) {
            assert!(pair[1].0 >= pair[0].0, "pwm doit croître");
            assert!(pair[1].1 >= pair[0].1, "seuils up doivent croître");
        }
    }

    #[test]
    fn sanitize_keeps_readable_names() {
        assert_eq!(sanitize("thinkpad:pwm1"), "thinkpad-pwm1");
    }
