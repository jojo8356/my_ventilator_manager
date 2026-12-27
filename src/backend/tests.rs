//! Tests des backends (analyse procfs, codes de mode, mock).
#![allow(unused_imports)]

use super::*;

    #[test]
    fn parses_proc_fan_output() {
        let raw = "status:\tenabled\nspeed:\t2436\nlevel:\tauto\ncommands:\tlevel <level>\n";
        let st = parse_tpacpi_state(raw);
        assert_eq!(st.status, "enabled");
        assert_eq!(st.speed, Some(2436));
        assert_eq!(st.mode(), FanMode::Auto);

        let st = parse_tpacpi_state("status:\tenabled\nspeed:\t0\nlevel:\t0\n");
        assert_eq!(st.mode(), FanMode::Manual);

        let st = parse_tpacpi_state("level:\tdisengaged\n");
        assert_eq!(st.mode(), FanMode::FullSpeed);
    }

    #[test]
    fn mode_codes_are_stable() {
        assert_eq!(FanMode::Auto.code(), 0);
        assert_eq!(FanMode::Manual.code(), 1);
        assert_eq!(FanMode::FullSpeed.code(), 2);
    }

    #[test]
    fn mock_backend_roundtrip() {
        crate::mock::reset();
        let mut fan = MockFan::new(1);
        fan.set_pwm(200).expect("pwm");
        assert_eq!(fan.read_mode().expect("mode"), FanMode::Manual);
        fan.set_auto().expect("auto");
        assert_eq!(fan.read_mode().expect("mode"), FanMode::Auto);
        assert_eq!(fan.caps().level_count, Some(8));
    }
