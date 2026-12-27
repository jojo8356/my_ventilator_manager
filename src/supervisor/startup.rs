//! Journal de démarrage : ce que le programme croit piloter.
use super::*;
use log::info;

/// Trace le plan retenu, ventilateur par ventilateur.
pub(crate) fn log_startup(plan: &Plan) {
    info!(
        "ventilator-manager : {} ventilateur(s), {} actionneur(s), période {} ms, {} capteur(s){}",
        plan.policies.len(),
        plan.groups.len(),
        plan.config.general.poll_interval_ms,
        plan.sensors.len(),
        if plan.dry_run { " [DRY-RUN]" } else { "" }
    );
    for (index, policy) in plan.policies.iter().enumerate() {
        info!(
            "  « {} » → {} | courbe « {} » ({} niveaux) | capteurs {:?} | urgence {} °C / panique {} °C",
            policy.fan_name,
            plan.specs[index].id(),
            policy.curve.name,
            policy.curve.len(),
            policy.sensors,
            policy.emergency_c,
            policy.panic_c
        );
    }
    info!(
        "  lissage {} s, anticipation {} s, pente ↓ {} PWM/cycle, résidence {} ms",
        plan.policies[0].smoothing_s,
        plan.policies[0].anticipation_s,
        plan.policies[0].limits.max_step_down,
        plan.policies[0].limits.min_dwell_ms
    );
}
