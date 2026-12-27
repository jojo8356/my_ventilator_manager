//! Le cycle complet : garde-fous, courbe, bornes, coup de fouet, tachy.
#![allow(unused_imports)]

use super::*;
use crate::curve;
use crate::config::ResolvedFan;
use crate::curve::{self, Curve, CurveState, StepLimits};

/// Calcule la consigne PWM pour un cycle.
///
/// `raw_c` est la température fusionnée brute (°C), `rpm` le régime mesuré.
pub fn evaluate(
    policy: &Policy,
    runtime: &mut Runtime,
    raw_c: f32,
    now_ms: u64,
    load: Option<f32>,
    rpm: Option<u32>,
) -> Target {
    let dt = match runtime.last_sample_ms {
        Some(previous) => (now_ms.saturating_sub(previous) as f32 / 1000.0).clamp(0.05, 15.0),
        None => 1.0,
    };
    runtime.last_sample_ms = Some(now_ms);

    let temp = runtime.tracker.update(raw_c + policy.offset_c, dt);
    let max_index = policy.curve.len().saturating_sub(1);

    // 1. Garde-fous absolus : ils écrasent la courbe et les pentes.
    if temp >= policy.panic_c {
        runtime.state.index = max_index;
        runtime.state.changed_at_ms = now_ms;
        runtime.last_target_pwm = Some(policy.max_pwm);
        return Target {
            pwm: policy.max_pwm,
            index: max_index,
            temp_effective: temp,
            temp_raw: raw_c,
            reason: Reason::Panic,
        };
    }
    if temp >= policy.emergency_c {
        runtime.state.index = max_index;
        runtime.state.changed_at_ms = now_ms;
        runtime.last_target_pwm = Some(policy.max_pwm);
        return Target {
            pwm: policy.max_pwm,
            index: max_index,
            temp_effective: temp,
            temp_raw: raw_c,
            reason: Reason::Emergency,
        };
    }

    // 2. Courbe avec hystérésis, temps de résidence minimal et pentes bornées.
    let before = runtime.state.index;
    let changed = curve::advance(&policy.curve, &mut runtime.state, temp, now_ms, &policy.limits);
    let mut reason = if !changed {
        Reason::Steady
    } else if runtime.state.index > before {
        Reason::Up
    } else {
        Reason::Down
    };

    // 3. Anticipation par la charge : un cran d'avance si le CPU « pousse ».
    if policy.load_anticipation && runtime.state.index < max_index {
        if let Some(load) = load {
            if load > 0.70 && temp > 45.0 {
                runtime.state.index += 1;
                reason = Reason::Anticipation;
            }
        }
    }

    // 4. Bornes matérielles/logicielles.
    let mut pwm = policy.curve.pwm_at(runtime.state.index);
    let clamped = pwm.clamp(policy.min_pwm, policy.max_pwm);
    if clamped != pwm {
        pwm = clamped;
        if reason == Reason::Steady {
            reason = Reason::Clamp;
        }
    }

    // 5. Coup de fouet : uniquement si l'on repart d'un arrêt complet.
    if policy.kick_pwm > 0 && pwm < policy.kick_pwm {
        let was_stopped = runtime.last_target_pwm.map(|p| p == 0).unwrap_or(false);
        if was_stopped && now_ms >= runtime.kick_until_ms {
            runtime.kick_until_ms = now_ms.saturating_add(policy.kick_ms);
        }
        if now_ms < runtime.kick_until_ms {
            pwm = pwm.max(policy.kick_pwm).min(policy.max_pwm);
            reason = Reason::Kick;
        }
    }

    // 6. Garde tachymétrique : consigne haute mais ventilateur à l'arrêt.
    if policy.rpm_guard {
        match rpm {
            Some(0) if pwm >= 40 => runtime.zero_rpm_streak += 1,
            Some(_) => runtime.zero_rpm_streak = 0,
            None => {}
        }
        if runtime.zero_rpm_streak >= 3 {
            runtime.zero_rpm_streak = 0;
            runtime.state.index = (runtime.state.index + 1).min(max_index);
            pwm = pwm.saturating_add(curve::PWM_PER_LEVEL).min(policy.max_pwm);
            reason = Reason::RpmGuard;
        }
    }

    runtime.last_target_pwm = Some(pwm);
    Target {
        pwm,
        index: runtime.state.index,
        temp_effective: temp,
        temp_raw: raw_c,
        reason,
    }
}
