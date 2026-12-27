//! Télémétrie par ventilateur (compteurs) et résumé périodique.
use super::*;
use crate::backend::FanMode;
use crate::controller;
use log::info;
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU32, AtomicU64, AtomicU8, Ordering};

/// Télémétrie sans verrou d'un ventilateur (lue par le moniteur, `SIGUSR`-libre).
#[derive(Debug)]
pub struct FanTel {
    pub pwm: AtomicU8,
    pub index: AtomicU8,
    pub rpm: AtomicU32,
    pub mode: AtomicU8,
    pub temp_milli: AtomicI32,
    pub raw_milli: AtomicI32,
    pub reason: AtomicU8,
    pub writes: AtomicU64,
    pub errors: AtomicU64,
    pub cycles: AtomicU64,
    pub alive: AtomicBool,
    pub degraded: AtomicBool,
    pub restarts: AtomicU32,
}

impl FanTel {
    pub fn new() -> Self {
        Self {
            pwm: AtomicU8::new(0),
            index: AtomicU8::new(0),
            rpm: AtomicU32::new(0),
            mode: AtomicU8::new(FanMode::Unknown.code()),
            temp_milli: AtomicI32::new(0),
            raw_milli: AtomicI32::new(0),
            reason: AtomicU8::new(0),
            writes: AtomicU64::new(0),
            errors: AtomicU64::new(0),
            cycles: AtomicU64::new(0),
            alive: AtomicBool::new(false),
            degraded: AtomicBool::new(false),
            restarts: AtomicU32::new(0),
        }
    }

    pub fn temp_c(&self) -> f32 {
        self.temp_milli.load(Ordering::Relaxed) as f32 / 1000.0
    }

    pub fn raw_c(&self) -> f32 {
        self.raw_milli.load(Ordering::Relaxed) as f32 / 1000.0
    }

    pub fn mode(&self) -> FanMode {
        match self.mode.load(Ordering::Relaxed) {
            0 => FanMode::Auto,
            1 => FanMode::Manual,
            2 => FanMode::FullSpeed,
            _ => FanMode::Unknown,
        }
    }

    pub fn reason_label(&self) -> &'static str {
        controller::reason_from_code(self.reason.load(Ordering::Relaxed)).label()
    }
}

impl Default for FanTel {
    fn default() -> Self {
        Self::new()
    }
}

pub(crate) fn log_stats(plan: &Plan, tel: &[FanTel]) {
    for (index, policy) in plan.policies.iter().enumerate() {
        let t = &tel[index];
        info!(
            "{} : PWM {}/255 (niveau {}/{}), {} tr/min, {:.1} °C (brut {:.1}), {}, mode {}, {} écriture(s), {} erreur(s)",
            policy.fan_name,
            t.pwm.load(Ordering::Relaxed),
            t.index.load(Ordering::Relaxed),
            policy.curve.len().saturating_sub(1),
            t.rpm.load(Ordering::Relaxed),
            t.temp_c(),
            t.raw_c(),
            t.reason_label(),
            t.mode().label(),
            t.writes.load(Ordering::Relaxed),
            t.errors.load(Ordering::Relaxed),
        );
    }
}

/// Propose, en fin d'exécution, d'élargir les bandes que la machine a montrées
/// trop étroites. La mesure vit dans `controller::oscillation` ; ici, le journal.
pub(crate) fn log_curve_suggestions(
    fans: &[usize],
    policies: &[controller::Policy],
    runtimes: &[controller::Runtime],
) {
    for (slot, &fan) in fans.iter().enumerate() {
        let policy = &policies[fan];
        for s in runtimes[slot].oscillation.suggestions(&policy.curve) {
            info!(
                "« {} » : cran {} <> {} oscillant sur {:.1} °C ({} constat(s)) — `down` proposé \
                 {:.0} °C (actuel {:.0} °C, montée à {:.0} °C)",
                policy.fan_name,
                s.pwm_a,
                s.pwm_b,
                s.amplitude_c,
                s.samples,
                s.down_suggested,
                s.down_current,
                s.up
            );
        }
    }
}
