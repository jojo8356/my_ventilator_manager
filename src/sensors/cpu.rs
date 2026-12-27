//! Charge CPU (écart de `cpu` dans `/proc/stat`) et moyenne mobile.
#![allow(unused_imports)]

use super::*;
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use crate::util;

/// Échantillonneur de charge CPU basé sur `/proc/stat`.
///
/// Utilisé uniquement si `cpu_load_anticipation = true` : une charge qui monte
/// annonce une montée en température, ce qui permet de prendre de l'avance sur
/// l'inertie de l'EC.
#[derive(Debug, Default)]
pub struct CpuLoadSampler {
    prev_idle: u64,
    prev_total: u64,
    primed: bool,
}

impl CpuLoadSampler {
    pub fn new() -> Self {
        Self::default()
    }

    /// Charge CPU 0.0..=1.0 depuis le dernier appel.
    pub fn sample(&mut self) -> Option<f32> {
        let content = util::read_trimmed("/proc/stat").ok()?;
        let line = content.lines().next()?;
        let mut fields = line.split_whitespace();
        if fields.next()? != "cpu" {
            return None;
        }
        let values: Vec<u64> = fields.filter_map(|f| f.parse::<u64>().ok()).collect();
        if values.len() < 4 {
            return None;
        }
        let idle = values[3] + values.get(4).copied().unwrap_or(0);
        let total: u64 = values.iter().sum();
        if !self.primed {
            self.prev_idle = idle;
            self.prev_total = total;
            self.primed = true;
            return None;
        }
        let d_total = total.saturating_sub(self.prev_total);
        let d_idle = idle.saturating_sub(self.prev_idle);
        self.prev_idle = idle;
        self.prev_total = total;
        if d_total == 0 {
            return None;
        }
        let busy = (d_total - d_idle) as f32 / d_total as f32;
        Some(util::clamp_f32(busy, 0.0, 1.0))
    }
}
