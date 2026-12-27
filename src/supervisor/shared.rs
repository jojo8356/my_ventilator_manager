//! État partagé entre l'échantillonneur, les actionneurs et l'API.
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

/// Échantillon de capteurs partagé entre threads.
#[derive(Clone, Debug)]
pub struct Sample {
    /// Numéro de séquence, strictement croissant.
    pub seq: u64,
    /// Horodatage (ms depuis le démarrage du processus).
    pub at_ms: u64,
    /// Une valeur par capteur, dans l'ordre de [`SensorSet::all`].
    pub temps: Vec<Option<f32>>,
    /// Charge CPU 0..=1 si connue.
    pub load: Option<f32>,
}

/// Consigne manuelle temporaire imposée par l'API (`POST /mode`).
///
/// Elle court-circuite la courbe — c'est le but — mais **pas** les garde-fous :
/// une température au-delà du seuil de panique reprend la main (voir
/// `supervisor::actuator_loop`). Une échéance évite qu'une commande oubliée
/// laisse le ventilateur figé indéfiniment.
#[derive(Clone, Copy, Debug)]
pub struct Manual {
    /// Consigne PWM 0..=255.
    pub pwm: u8,
    /// Fin de validité (`None` = jusqu'à annulation explicite ou arrêt).
    pub until: Option<Instant>,
}

impl Manual {
    pub fn is_expired(&self) -> bool {
        matches!(self.until, Some(until) if Instant::now() >= until)
    }

    pub fn remaining_ms(&self) -> Option<u64> {
        self.until
            .map(|until| until.saturating_duration_since(Instant::now()).as_millis() as u64)
    }
}

/// État partagé protégé par le couple mutex/condition.
#[derive(Debug)]
pub struct SharedState {
    pub sample: Option<Sample>,
    pub stop: bool,
    pub sampler_alive: bool,
    pub sampler_hb: Instant,
    pub sampler_errors: u64,
    /// Consigne manuelle par ventilateur (API), indexée comme [`Plan::policies`].
    pub manual: Vec<Option<Manual>>,
}

impl SharedState {
    fn new(fans: usize) -> Self {
        Self {
            sample: None,
            stop: false,
            sampler_alive: true,
            sampler_hb: Instant::now(),
            sampler_errors: 0,
            manual: vec![None; fans],
        }
    }
}

pub type Shared = Arc<(Mutex<SharedState>, Condvar)>;

pub(crate) fn new_shared(fans: usize) -> Shared {
    Arc::new((Mutex::new(SharedState::new(fans)), Condvar::new()))
}

/// Impose ou lève une consigne manuelle, et réveille les actionneurs qui dorment.
pub(crate) fn set_manual(shared: &Shared, fan: usize, value: Option<Manual>) {
    let (mutex, cv) = &**shared;
    let mut state = util::lock(mutex);
    if let Some(slot) = state.manual.get_mut(fan) {
        *slot = value;
    }
    drop(state);
    cv.notify_all();
}

/// Consigne manuelle active d'un ventilateur ; purge au passage les expirées.
pub(crate) fn manual_for(shared: &Shared, fan: usize) -> Option<Manual> {
    let (mutex, cv) = &**shared;
    let mut state = util::lock(mutex);
    let command = state.manual.get(fan).copied().flatten()?;
    if command.is_expired() {
        if let Some(slot) = state.manual.get_mut(fan) {
            *slot = None;
        }
        drop(state);
        cv.notify_all();
        return None;
    }
    Some(command)
}
