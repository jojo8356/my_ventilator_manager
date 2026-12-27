//! Plan d'exécution : un groupe de threads par politique distincte.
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

/// Groupe d'actionneurs : des ventilateurs pilotés par un seul thread.
#[derive(Clone, Debug)]
pub struct Group {
    pub index: usize,
    pub fans: Vec<usize>,
    pub key: String,
}

/// Plan d'exécution prêt à tourner.
#[derive(Clone)]
pub struct Plan {
    pub config: Config,
    pub policies: Vec<Policy>,
    pub specs: Vec<DeviceSpec>,
    pub groups: Vec<Group>,
    pub sensors: Arc<SensorSet>,
    pub simulate: bool,
    pub dry_run: bool,
}

impl Plan {
    /// Construit le plan : résolution des capteurs, des backends et des groupes.
    pub fn build(
        mut config: Config,
        specs: Vec<DeviceSpec>,
        sensors: Arc<SensorSet>,
        simulate: bool,
        dry_run: bool,
        profile: Option<&str>,
    ) -> Result<Self> {
        if let Some(profile) = profile {
            config
                .apply_profile(profile)
                .with_context(|| format!("application du profil « {profile} »"))?;
        }
        config.validate()?;
        let resolved = config.resolve()?;
        let fan_specs = map_devices(&config, &specs)?;

        let mut policies = Vec::with_capacity(resolved.len());
        for fan in &resolved {
            let (indices, missing) = sensors.resolve(&fan.cfg.sensors);
            for m in &missing {
                warn!(
                    "fan « {} » : motif de capteur « {} » sans correspondance (voir `list`)",
                    fan.cfg.name, m
                );
            }
            let selection = if indices.is_empty() {
                let fallback = sensors.default_selection();
                warn!(
                    "fan « {} » : aucun capteur ne correspond, utilisation de {} capteur(s) par défaut",
                    fan.cfg.name,
                    fallback.len()
                );
                fallback
            } else {
                indices
            };
            if selection.is_empty() {
                bail!(
                    "fan « {} » : aucun capteur de température disponible",
                    fan.cfg.name
                );
            }
            policies.push(Policy::build(
                fan,
                selection,
                config.general.cpu_load_anticipation,
            ));
        }

        let mut groups: Vec<Group> = Vec::new();
        for (index, policy) in policies.iter().enumerate() {
            let key = policy.group_key();
            let mut existing: Option<usize> = None;
            for (gi, group) in groups.iter().enumerate() {
                if group.key == key {
                    existing = Some(gi);
                    break;
                }
            }
            match existing {
                Some(gi) => groups[gi].fans.push(index),
                None => {
                    let group_index = groups.len();
                    groups.push(Group {
                        index: group_index,
                        fans: vec![index],
                        key,
                    });
                }
            }
        }

        Ok(Self {
            config,
            policies,
            specs: fan_specs,
            groups,
            sensors,
            simulate,
            dry_run,
        })
    }
}
