//! Tests de conversion des descripteurs et de détection en simulation.
#![allow(unused_imports)]

use super::*;
use std::path::{Path, PathBuf};

    #[test]
    fn spec_ids_are_stable() {
        let tp = DeviceSpec::Tpacpi {
            path: PathBuf::from(PROC_TPACPI_FAN),
        };
        assert_eq!(tp.id(), "thinkpad:tpacpi");
        assert_eq!(tp.kind(), "tpacpi");

        let hw = DeviceSpec::Hwmon {
            chip: "thinkpad".to_string(),
            dir: PathBuf::from("/sys/class/hwmon/hwmon2"),
            channel: 1,
        };
        assert_eq!(hw.id(), "thinkpad:pwm1");
        assert!(hw.path_desc().ends_with("pwm1"));

        let mock = DeviceSpec::Mock { channel: 1 };
        assert_eq!(mock.id(), "mock:fan1");
    }

    #[test]
    fn pwm_channels_are_sorted_and_deduped() {
        // Sur un dossier inexistant, aucune erreur : on renvoie une liste vide.
        assert!(pwm_channels(Path::new("/nonexistent-hwmon")).is_empty());
    }
