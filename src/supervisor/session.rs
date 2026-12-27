//! État d'une exécution et cycle de vie des threads d'actionneurs.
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

/// Tout ce qu'il faut pour lancer ou relancer un actionneur.
pub(crate) struct Session {
    pub plan: Plan,
    pub options: RunOptions,
    pub shared: Shared,
    pub tel: Arc<Vec<FanTel>>,
    pub policies: Arc<Vec<Policy>>,
    pub specs: Arc<Vec<DeviceSpec>>,
    pub refresh: Duration,
    pub stale: Duration,
    pub start: Instant,
    /// Drapeau `--dry-run`, partagé avec l'API (`POST /dry-run`).
    pub dry_run: Arc<AtomicBool>,
    restarts: Vec<u32>,
}

impl Session {
    pub(crate) fn new(
        plan: Plan,
        options: RunOptions,
        shared: Shared,
        tel: Arc<Vec<FanTel>>,
        refresh: Duration,
        stale: Duration,
        start: Instant,
        dry_run: Arc<AtomicBool>,
    ) -> Self {
        let policies = Arc::new(plan.policies.clone());
        let specs = Arc::new(plan.specs.clone());
        let restarts = vec![0u32; plan.groups.len()];
        Session {
            plan,
            options,
            shared,
            tel,
            policies,
            specs,
            refresh,
            stale,
            start,
            dry_run,
            restarts,
        }
    }

    /// Contexte d'un actionneur (clones d'`Arc`, jamais de copie de données).
    fn context(&self, group: &Group) -> ActuatorContext {
        ActuatorContext {
            group: group.clone(),
            policies: self.policies.clone(),
            specs: self.specs.clone(),
            tel: self.tel.clone(),
            shared: self.shared.clone(),
            dry_run: self.dry_run.clone(),
            refresh: self.refresh,
        }
    }

    /// Lance un thread par groupe ; la moindre erreur annule le démarrage.
    pub(crate) fn spawn_all(&self) -> Result<Vec<(Group, JoinHandle<()>)>> {
        let mut handles = Vec::with_capacity(self.plan.groups.len());
        for group in &self.plan.groups {
            let handle = spawn_actuator(self.context(group))?;
            handles.push((group.clone(), handle));
        }
        Ok(handles)
    }

    /// Relance les actionneurs terminés (backoff borné, puis quarantaine).
    pub(crate) fn restart_dead(&mut self, handles: &mut Vec<(Group, JoinHandle<()>)>) {
        let mut index = 0;
        while index < handles.len() {
            if !handles[index].1.is_finished() {
                index += 1;
                continue;
            }
            let (group, handle) = handles.remove(index);
            let panicked = handle.join().is_err();
            let group_index = group.index;
            let attempt = self.restarts[group_index].saturating_add(1);
            self.restarts[group_index] = attempt;
            for &fan in &group.fans {
                self.tel[fan].restarts.store(attempt, Ordering::Relaxed);
            }
            if panicked {
                error!(
                    "actionneur {} : panique d'un thread (tentative {attempt}/{})",
                    group_index, self.options.max_restarts
                );
            } else {
                warn!(
                    "actionneur {} terminé prématurément (tentative {attempt}/{})",
                    group_index, self.options.max_restarts
                );
            }

            if attempt > self.options.max_restarts {
                quarantaine(&self.plan, &group, "trop d'échecs consécutifs");
                index += 1;
                continue;
            }

            // Backoff exponentiel borné, interruptible par un signal d'arrêt.
            let factor = 1u64 << attempt.min(4);
            let delay = self
                .options
                .restart_backoff
                .saturating_mul(factor as u32)
                .min(Duration::from_secs(5));
            info!("redémarrage de l'actionneur {group_index} dans {} ms", delay.as_millis());
            let deadline = Instant::now() + delay;
            while Instant::now() < deadline && !signals::stop_requested() {
                std::thread::sleep(Duration::from_millis(100));
            }
            match spawn_actuator(self.context(&group)) {
                Ok(handle) => handles.push((group, handle)),
                Err(err) => {
                    error!("actionneur {group_index} : relance impossible ({err:#})");
                    index += 1;
                }
            }
        }
    }

    /// Demande l'arrêt : réveille l'échantillonneur et tous les actionneurs.
    pub(crate) fn stop(&self) {
        let (m, cv) = &*self.shared;
        let mut state = util::lock(m);
        state.stop = true;
        cv.notify_all();
    }
}
