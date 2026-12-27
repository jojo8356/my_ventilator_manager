//! État partagé entre l'échantillonneur et les actionneurs.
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

/// État partagé protégé par le couple mutex/condition.
#[derive(Debug)]
pub struct SharedState {
    pub sample: Option<Sample>,
    pub stop: bool,
    pub sampler_alive: bool,
    pub sampler_hb: Instant,
    pub sampler_errors: u64,
}

impl SharedState {
    fn new() -> Self {
        Self {
            sample: None,
            stop: false,
            sampler_alive: true,
            sampler_hb: Instant::now(),
            sampler_errors: 0,
        }
    }
}

pub type Shared = Arc<(Mutex<SharedState>, Condvar)>;

pub(crate) fn new_shared() -> Shared {
    Arc::new((Mutex::new(SharedState::new()), Condvar::new()))
}
