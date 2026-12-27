//! Réponses JSON décrivant la configuration : paramètres, courbes, plan.

use crate::config::{FanCfg, General};
use crate::json::Json;

// Les routes appellent `config_dto::curves` & co : ce ré-export garde les
// chemins d'appel intacts malgré le déplacement dans `curves_dto`.
use super::curves_dto::curves_object;
pub use super::curves_dto::{curve, curve_names, curves, unknown_curve};
use super::state::ApiState;

/// Configuration effective (celle qui tourne, pas celle du fichier).
pub fn config(state: &ApiState) -> Json {
    let fans: Vec<Json> = state.config.fans.iter().map(fan_cfg).collect();
    Json::object(vec![
        ("general", general(&state.config.general)),
        (
            "backend",
            Json::object(vec![(
                "kind",
                Json::string(format!("{:?}", state.config.backend.kind).to_lowercase()),
            )]),
        ),
        ("fans", Json::Array(fans)),
        (
            "curves",
            match state.config.curves() {
                Ok(curves) => curves_object(&curves),
                Err(err) => Json::object(vec![("error", Json::string(err.to_string()))]),
            },
        ),
    ])
}

/// Plan d'exécution : groupes de threads et politiques résolues.
pub fn plan(state: &ApiState) -> Json {
    let groups: Vec<Json> = state
        .groups
        .iter()
        .map(|group| {
            Json::object(vec![
                ("index", Json::uint(group.index as u64)),
                ("key", Json::string(group.key.clone())),
                (
                    "fans",
                    Json::Array(
                        group
                            .fans
                            .iter()
                            .map(|&fan| Json::uint(fan as u64))
                            .collect(),
                    ),
                ),
            ])
        })
        .collect();
    let policies: Vec<Json> = state
        .policies
        .iter()
        .enumerate()
        .map(|(index, policy)| {
            Json::object(vec![
                ("index", Json::uint(index as u64)),
                ("name", Json::string(policy.fan_name.clone())),
                ("curve", Json::string(policy.curve.name.clone())),
                (
                    "sensors",
                    Json::Array(
                        policy
                            .sensors
                            .iter()
                            .map(|&sensor| Json::uint(sensor as u64))
                            .collect(),
                    ),
                ),
                ("smoothing_s", Json::float(policy.smoothing_s)),
                ("anticipation_s", Json::float(policy.anticipation_s)),
                ("offset_c", Json::float(policy.offset_c)),
                ("min_pwm", Json::uint(u64::from(policy.min_pwm))),
                ("max_pwm", Json::uint(u64::from(policy.max_pwm))),
                ("emergency_c", Json::float(policy.emergency_c)),
                ("panic_c", Json::float(policy.panic_c)),
                ("kick_pwm", Json::uint(u64::from(policy.kick_pwm))),
                ("kick_ms", Json::uint(policy.kick_ms)),
                (
                    "limits",
                    Json::object(vec![
                        (
                            "max_step_up",
                            Json::uint(u64::from(policy.limits.max_step_up)),
                        ),
                        (
                            "max_step_down",
                            Json::uint(u64::from(policy.limits.max_step_down)),
                        ),
                        ("min_dwell_ms", Json::uint(policy.limits.min_dwell_ms)),
                    ]),
                ),
                ("rpm_guard", Json::Bool(policy.rpm_guard)),
                ("load_anticipation", Json::Bool(policy.load_anticipation)),
            ])
        })
        .collect();
    Json::object(vec![
        ("simulate", Json::Bool(state.simulate)),
        ("dry_run", Json::Bool(state.dry_run())),
        ("groups", Json::Array(groups)),
        ("policies", Json::Array(policies)),
    ])
}

fn general(general: &General) -> Json {
    Json::object(vec![
        ("poll_interval_ms", Json::uint(general.poll_interval_ms)),
        ("refresh_ms", Json::uint(general.refresh_ms)),
        ("sensor_stale_ms", Json::uint(general.sensor_stale_ms)),
        (
            "arm_watchdog_s",
            Json::uint(u64::from(general.arm_watchdog_s)),
        ),
        ("restore_on_exit", Json::Bool(general.restore_on_exit)),
        ("max_restarts", Json::uint(u64::from(general.max_restarts))),
        ("restart_backoff_ms", Json::uint(general.restart_backoff_ms)),
        ("stats_interval_s", Json::uint(general.stats_interval_s)),
        (
            "cpu_load_anticipation",
            Json::Bool(general.cpu_load_anticipation),
        ),
    ])
}

fn fan_cfg(fan: &FanCfg) -> Json {
    Json::object(vec![
        ("name", Json::string(fan.name.clone())),
        ("device", Json::string(fan.device.clone())),
        ("curve", Json::string(fan.curve.clone())),
        (
            "sensors",
            Json::Array(
                fan.sensors
                    .iter()
                    .map(|sensor| Json::string(sensor.clone()))
                    .collect(),
            ),
        ),
        ("smoothing_s", Json::float(fan.smoothing_s)),
        ("anticipation_s", Json::float(fan.anticipation_s)),
        ("temp_offset_c", Json::float(fan.temp_offset_c)),
        ("min_pwm", Json::uint(u64::from(fan.min_pwm))),
        ("max_pwm", Json::uint(u64::from(fan.max_pwm))),
        ("emergency_c", Json::float(fan.emergency_c)),
        ("panic_c", Json::float(fan.panic_c)),
        ("kick_pwm", Json::uint(u64::from(fan.kick_pwm))),
        ("kick_ms", Json::uint(fan.kick_ms)),
        ("min_dwell_ms", Json::uint(fan.min_dwell_ms)),
        ("max_step_up", Json::uint(u64::from(fan.max_step_up))),
        ("max_step_down", Json::uint(u64::from(fan.max_step_down))),
        ("rpm_guard", Json::Bool(fan.rpm_guard)),
    ])
}
