//! Options d'exécution (durée, redémarrages, statistiques).
#![allow(unused_imports)]

use super::*;
use std::net::SocketAddr;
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

/// Options d'exécution.
#[derive(Clone, Debug)]
pub struct RunOptions {
    pub dry_run: bool,
    pub duration: Option<Duration>,
    pub once: bool,
    pub stats_interval: Option<Duration>,
    pub arm_watchdog_s: u32,
    pub max_restarts: u32,
    pub restart_backoff: Duration,
    /// Adresse d'écoute de l'API interne (`--listen`) ; `None` = pas d'API.
    pub listen: Option<SocketAddr>,
    /// Jeton exigé par l'API (`--api-token`), obligatoire hors loopback.
    pub api_token: Option<String>,
}

impl Default for RunOptions {
    fn default() -> Self {
        Self {
            dry_run: false,
            duration: None,
            once: false,
            stats_interval: Some(Duration::from_secs(60)),
            arm_watchdog_s: 120,
            max_restarts: 5,
            restart_backoff: Duration::from_millis(750),
            listen: None,
            api_token: None,
        }
    }
}
