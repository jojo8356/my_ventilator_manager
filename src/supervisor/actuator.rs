//! Actionneur : contexte, lancement, attente d'un échantillon, publication.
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

/// Contexte d'un actionneur. Champs `pub(crate)` : il est construit par
/// `supervisor::session` et lu par `supervisor::actuator_loop`, deux modules
/// distincts depuis le découpage en fichiers.
pub(crate) struct ActuatorContext {
    pub(crate) group: Group,
    pub(crate) policies: Arc<Vec<Policy>>,
    pub(crate) specs: Arc<Vec<DeviceSpec>>,
    pub(crate) tel: Arc<Vec<FanTel>>,
    pub(crate) shared: Shared,
    /// `--dry-run`, basculable à chaud par `POST /dry-run`.
    pub(crate) dry_run: Arc<AtomicBool>,
    pub(crate) refresh: Duration,
}

pub(crate) fn spawn_actuator(context: ActuatorContext) -> Result<JoinHandle<()>> {
    let name = format!("vm-fan-{}", context.group.index);
    let builder = std::thread::Builder::new()
        .name(name)
        .stack_size(256 * 1024);
    let handle = builder
        .spawn(move || {
            if let Err(err) = actuator_main(&context) {
                error!("actionneur {} : {err:#}", context.group.index);
                for &fan in &context.group.fans {
                    context.tel[fan].alive.store(false, Ordering::Relaxed);
                    context.tel[fan].degraded.store(true, Ordering::Relaxed);
                    if let Ok(mut backend) = context.specs[fan].open() {
                        let _ = backend.set_auto();
                    }
                }
            }
        })
        .context("création d'un thread d'actionneur")?;
    Ok(handle)
}

/// Attend le prochain échantillon ; `None` si un arrêt a été demandé.
pub(crate) fn wait_for_sample(shared: &Shared, last_seen: &mut u64) -> Option<Sample> {
    let (m, cv) = &**shared;
    let mut state = util::lock(m);
    loop {
        if state.stop {
            return None;
        }
        if let Some(sample) = &state.sample {
            if sample.seq > *last_seen {
                *last_seen = sample.seq;
                return Some(sample.clone());
            }
        }
        state = util::wait_timeout(cv, state, Duration::from_millis(500));
    }
}

pub(crate) fn publish(tel: &FanTel, target: &Target, rpm: Option<u32>) {
    tel.pwm.store(target.pwm, Ordering::Relaxed);
    tel.index
        .store(target.index.min(u8::MAX as usize) as u8, Ordering::Relaxed);
    tel.temp_milli
        .store((target.temp_effective * 1000.0) as i32, Ordering::Relaxed);
    tel.raw_milli
        .store((target.temp_raw * 1000.0) as i32, Ordering::Relaxed);
    tel.reason.store(target.reason.code(), Ordering::Relaxed);
    if let Some(rpm) = rpm {
        tel.rpm.store(rpm, Ordering::Relaxed);
    }
    tel.cycles.fetch_add(1, Ordering::Relaxed);
}
