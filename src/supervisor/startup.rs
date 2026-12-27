//! Journal de démarrage : ce que le programme croit piloter.
#![allow(unused_imports)]

use super::*;
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU32, AtomicU64, AtomicU8, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};
use anyhow::{bail, Context, Result};
use log::{debug, error, info, warn};
use crate::backend::{FanBackend, FanMode};
use crate::config::Config;
use crate::controller::{self, Policy, Runtime, Target};
use crate::devices::DeviceSpec;
use crate::sensors::{CpuLoadSampler, SensorSet};
use crate::signals;
use crate::util;
use crate::mock;

/// Trace le plan retenu, ventilateur par ventilateur.
pub(crate) fn log_startup(plan: &Plan) {
    info!(
        "ventilator-manager : {} ventilateur(s), {} actionneur(s), période {} ms, {} capteur(s){}",
        plan.policies.len(),
        plan.groups.len(),
        plan.config.general.poll_interval_ms,
        plan.sensors.len(),
        if plan.dry_run { " [DRY-RUN]" } else { "" }
    );
    for (index, policy) in plan.policies.iter().enumerate() {
        info!(
            "  « {} » → {} | courbe « {} » ({} niveaux) | capteurs {:?} | urgence {} °C / panique {} °C",
            policy.fan_name,
            plan.specs[index].id(),
            policy.curve.name,
            policy.curve.len(),
            policy.sensors,
            policy.emergency_c,
            policy.panic_c
        );
    }
    info!(
        "  lissage {} s, anticipation {} s, pente ↓ {} PWM/cycle, résidence {} ms",
        plan.policies[0].smoothing_s,
        plan.policies[0].anticipation_s,
        plan.policies[0].limits.max_step_down,
        plan.policies[0].limits.min_dwell_ms
    );
}
