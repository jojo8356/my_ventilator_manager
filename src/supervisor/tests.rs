//! Tests du superviseur : construction du plan et regroupement des threads.
#![allow(unused_imports)]

use super::*;
use std::sync::Arc;
use crate::config::Config;
use crate::devices::DeviceSpec;
use crate::sensors::SensorSet;

    fn simulate_plan(dry_run: bool) -> Plan {
        let config = Config::builtin().expect("config");
        let specs = vec![DeviceSpec::Mock { channel: 1 }];
        let sensors = Arc::new(SensorSet::mock());
        Plan::build(config, specs, sensors, true, dry_run, None).expect("plan")
    }

    #[test]
    fn plan_single_fan_single_group() {
        let plan = simulate_plan(true);
        assert_eq!(plan.policies.len(), 1);
        assert_eq!(plan.groups.len(), 1);
        assert_eq!(plan.groups[0].fans, vec![0]);
        assert!(!plan.policies[0].sensors.is_empty());
    }

    #[test]
    fn identical_policies_share_a_group() {
        let mut config = Config::builtin().expect("config");
        let mut twin = config.fans[0].clone();
        twin.name = "cpu2".to_string();
        // Deux ventilateurs simulés distincts mais politiques identiques.
        config.fans.push(twin);
        config.fans[0].name = "cpu".to_string();
        let specs = vec![
            DeviceSpec::Mock { channel: 1 },
            DeviceSpec::Mock { channel: 2 },
        ];
        let plan = Plan::build(
            config,
            specs,
            Arc::new(SensorSet::mock()),
            true,
            true,
            None,
        )
        .expect("plan");
        assert_eq!(plan.policies.len(), 2);
        assert_eq!(plan.groups.len(), 1, "politiques identiques → un seul thread");
        assert_eq!(plan.groups[0].fans, vec![0, 1]);
    }

    #[test]
    fn different_curves_use_separate_threads() {
        let mut config = Config::builtin().expect("config");
        let mut quiet = config.fans[0].clone();
        quiet.name = "cpu-silencieux".to_string();
        quiet.curve = "silent".to_string();
        config.fans.push(quiet);
        let specs = vec![
            DeviceSpec::Mock { channel: 1 },
            DeviceSpec::Mock { channel: 2 },
        ];
        let plan = Plan::build(
            config,
            specs,
            Arc::new(SensorSet::mock()),
            true,
            true,
            None,
        )
        .expect("plan");
        assert_eq!(plan.groups.len(), 2);
    }

    #[test]
    fn duplicate_backend_is_rejected() {
        let mut config = Config::builtin().expect("config");
        let mut twin = config.fans[0].clone();
        twin.name = "cpu2".to_string();
        config.fans.push(twin);
        let specs = vec![DeviceSpec::Mock { channel: 1 }];
        let result = Plan::build(
            config,
            specs,
            Arc::new(SensorSet::mock()),
            true,
            true,
            None,
        );
        assert!(result.is_err());
    }

    #[test]
    fn profile_override_is_applied() {
        let config = Config::builtin().expect("config");
        let specs = vec![DeviceSpec::Mock { channel: 1 }];
        let plan = Plan::build(
            config,
            specs,
            Arc::new(SensorSet::mock()),
            true,
            true,
            Some("performance"),
        )
        .expect("plan");
        assert_eq!(plan.policies[0].curve.name, "performance");
    }
