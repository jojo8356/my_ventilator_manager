//! Tests du contrôleur : fusion, lissage, courbe, garde-fous.
#![allow(unused_imports)]

use super::*;
use crate::config::FanCfg;
use crate::config::ResolvedFan;
use crate::curve;
use crate::curve::builtin;

    fn policy() -> Policy {
        let fan = ResolvedFan {
            cfg: FanCfg {
                name: "cpu".to_string(),
                smoothing_s: 0.0,      // pas de lissage : tests déterministes
                anticipation_s: 0.0,
                min_dwell_ms: 0,
                max_step_up: 0,
                max_step_down: 0,
                rpm_guard: false,
                kick_pwm: 0,
                ..FanCfg::default()
            },
            curve: builtin("balanced").expect("courbe"),
        };
        Policy::build(&fan, vec![0, 1], false)
    }

    #[test]
    fn fuse_takes_max_and_ignores_garbage() {
        let p = policy();
        let temps = vec![Some(50.0), Some(60.0)];
        assert_eq!(fuse(&p, &temps), Some(60.0));

        let temps = vec![Some(50.0), Some(0.0)];
        assert_eq!(fuse(&p, &temps), Some(50.0));

        let temps = vec![Some(50.0), Some(f32::NAN)];
        assert_eq!(fuse(&p, &temps), Some(50.0));

        let temps = vec![Some(50.0), None];
        assert_eq!(fuse(&p, &temps), Some(50.0));

        let temps = vec![None, None];
        assert_eq!(fuse(&p, &temps), None);
    }

    #[test]
    fn tracker_smooths_and_anticipates_rise() {
        let mut tracker = TempTracker::new(4.0, 3.0);
        let first = tracker.update(50.0, 1.0);
        assert_eq!(first, 50.0);
        // Un bond à 70 °C n'est suivi que partiellement...
        let second = tracker.update(70.0, 1.0);
        assert!(second > 50.0 && second < 70.0, "second={second}");
        // ...mais la pente positive ajoute de l'anticipation.
        assert!(tracker.slope() > 0.0);
    }

    #[test]
    fn evaluate_follows_curve() {
        let p = policy();
        let mut rt = Runtime::new(&p);
        let t = evaluate(&p, &mut rt, 40.0, 0, None, Some(1_000));
        assert_eq!(t.index, 0);
        assert_eq!(t.pwm, 0);
        assert_eq!(t.reason, Reason::Steady);

        let t = evaluate(&p, &mut rt, 63.0, 1_000, None, Some(4_000));
        assert_eq!(t.index, 3);
        assert_eq!(t.pwm, p.curve.pwm_at(3));
        assert_eq!(t.reason, Reason::Up);
    }

    #[test]
    fn panic_overrides_everything() {
        let p = policy();
        let mut rt = Runtime::new(&p);
        let t = evaluate(&p, &mut rt, 99.0, 0, None, Some(5_000));
        assert_eq!(t.reason, Reason::Panic);
        assert_eq!(t.pwm, p.max_pwm);
        assert_eq!(t.index, p.curve.len() - 1);
    }

    #[test]
    fn emergency_then_panic_ordering() {
        let mut p = policy();
        p.emergency_c = 92.0;
        p.panic_c = 97.0;
        let mut rt = Runtime::new(&p);
        let t = evaluate(&p, &mut rt, 93.0, 0, None, Some(5_000));
        assert_eq!(t.reason, Reason::Emergency);
        assert_eq!(t.pwm, p.max_pwm);
    }

    #[test]
    fn kick_only_from_stopped_state() {
        let mut p = policy();
        p.kick_pwm = 90;
        p.kick_ms = 4_000;
        let mut rt = Runtime::new(&p);
        // Démarrage : last_target_pwm est inconnu → pas de coup de fouet.
        let t = evaluate(&p, &mut rt, 40.0, 0, None, Some(1_000));
        assert_eq!(t.pwm, 0);
        // Cycle suivant, on était bien à l'arrêt → coup de fouet.
        let t = evaluate(&p, &mut rt, 40.0, 1_000, None, Some(1_000));
        assert_eq!(t.pwm, 90);
        assert_eq!(t.reason, Reason::Kick);
        // Après la fenêtre, retour à la consigne de courbe.
        let t = evaluate(&p, &mut rt, 40.0, 6_000, None, Some(1_000));
        assert_eq!(t.pwm, 0);
    }

    #[test]
    fn rpm_guard_bumps_duty_when_tachometer_is_silent() {
        let mut p = policy();
        p.rpm_guard = true;
        let mut rt = Runtime::new(&p);
        let mut last = None;
        // Il faut 3 cycles consécutifs muets pour déclencher le garde-fou.
        for cycle in 0..3u64 {
            let t = evaluate(&p, &mut rt, 70.0, cycle * 1_000, None, Some(0));
            last = Some(t);
        }
        let t = last.expect("un cycle");
        assert_eq!(t.reason, Reason::RpmGuard);
        assert!(t.pwm >= 40 + curve::PWM_PER_LEVEL);
    }

    #[test]
    fn min_and_max_pwm_are_respected() {
        let mut p = policy();
        p.min_pwm = 60;
        p.max_pwm = 120;
        let mut rt = Runtime::new(&p);
        let t = evaluate(&p, &mut rt, 30.0, 0, None, Some(900));
        assert_eq!(t.pwm, 60);
        let t = evaluate(&p, &mut rt, 95.0, 2_000, None, Some(5_000));
        assert_eq!(t.pwm, 120);
    }

    #[test]
    fn load_anticipation_adds_a_step() {
        let mut p = policy();
        p.load_anticipation = true;
        p.emergency_c = 200.0;
        p.panic_c = 210.0;
        let mut rt = Runtime::new(&p);
        let without = evaluate(&p, &mut rt, 57.0, 0, Some(0.1), Some(3_000));
        let mut rt2 = Runtime::new(&p);
        let with = evaluate(&p, &mut rt2, 57.0, 0, Some(0.95), Some(3_000));
        assert!(with.index > without.index);
        assert_eq!(with.reason, Reason::Anticipation);
    }

    #[test]
    fn group_key_is_stable_and_discriminating() {
        let a = policy();
        let b = policy();
        assert_eq!(a.group_key(), b.group_key());
        let mut c = policy();
        c.max_pwm = 200;
        assert_ne!(a.group_key(), c.group_key());
    }
