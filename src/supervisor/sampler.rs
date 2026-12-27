//! Thread d'échantillonnage des capteurs (battement de cœur + données).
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

pub(crate) fn spawn_sampler(
    sensors: Arc<SensorSet>,
    shared: Shared,
    interval: Duration,
    simulate: bool,
) -> Result<JoinHandle<()>> {
    let builder = std::thread::Builder::new()
        .name("vm-sampler".to_string())
        .stack_size(256 * 1024);
    let handle = builder
        .spawn(move || sampler_main(sensors, shared, interval, simulate))
        .context("création du thread d'échantillonnage")?;
    Ok(handle)
}

fn sampler_main(sensors: Arc<SensorSet>, shared: Shared, interval: Duration, simulate: bool) {
    let start = Instant::now();
    let mut cpu = CpuLoadSampler::new();
    let mut seq: u64 = 0;
    let mut next = Instant::now() + interval;
    let mut previous = Instant::now();

    loop {
        let now = Instant::now();
        let dt = (now.saturating_duration_since(previous)).as_secs_f32();
        previous = now;

        if simulate {
            mock::advance(dt, start.elapsed().as_secs_f32());
        }
        let temps = sensors.read_all();
        if temps.iter().all(|t| t.is_none()) {
            let (m, _cv) = &*shared;
            let mut state = util::lock(m);
            state.sampler_errors = state.sampler_errors.saturating_add(1);
        }
        let load = if simulate { Some(mock::load()) } else { cpu.sample() };

        seq += 1;
        {
            let (m, cv) = &*shared;
            let mut state = util::lock(m);
            if state.stop {
                break;
            }
            state.sample = Some(Sample {
                seq,
                at_ms: util::now_ms(start),
                temps,
                load,
            });
            state.sampler_hb = Instant::now();
            cv.notify_all();
        }

        // Attente jusqu'à l'échéance suivante, interruptible par `stop`.
        {
            let (m, cv) = &*shared;
            let mut state = util::lock(m);
            while !state.stop {
                let now = Instant::now();
                if now >= next {
                    break;
                }
                let remaining = next.saturating_duration_since(now);
                state = util::wait_timeout(cv, state, remaining);
            }
            if state.stop {
                break;
            }
        }

        next += interval;
        if next <= Instant::now() {
            // On a pris du retard (machine saturée) : on recale sans rattraper.
            next = Instant::now() + interval;
        }
    }

    let (m, _cv) = &*shared;
    let mut state = util::lock(m);
    state.sampler_alive = false;
}

// ---------------------------------------------------------------------------
// Actionneur
// ---------------------------------------------------------------------------
