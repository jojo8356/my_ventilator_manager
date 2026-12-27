//! Construction des réponses JSON : état courant, ventilateurs, capteurs.

use crate::curve::pwm_to_thinkpad_level;
use crate::json::Json;
use crate::supervisor::manual_for;
use crate::util;

use super::state::ApiState;

/// Vue d'ensemble : service, échantillonneur, un objet par ventilateur.
pub fn status(state: &ApiState) -> Json {
    let fan_count = state.fan_count();
    let (alive, heartbeat_age_ms, sampler_errors, seq, sample_at_ms, load) = {
        let (mutex, _cv) = &*state.shared;
        let shared = util::lock(mutex);
        let sample = shared.sample.as_ref();
        (
            shared.sampler_alive,
            shared.sampler_hb.elapsed().as_millis() as u64,
            shared.sampler_errors,
            sample.map(|sample| sample.seq),
            sample.map(|sample| sample.at_ms),
            sample.and_then(|sample| sample.load),
        )
    };
    let uptime_ms = state.uptime_ms();
    let sample_age_ms = sample_at_ms.map(|at| uptime_ms.saturating_sub(at));
    let stale = sample_age_ms
        .map(|age| age > state.config.general.sensor_stale_ms)
        .unwrap_or(true);

    Json::object(vec![
        ("ok", Json::Bool(alive)),
        ("service", Json::string("ventilator-manager")),
        ("version", Json::string(state.version)),
        ("pid", Json::uint(u64::from(std::process::id()))),
        ("uptime_ms", Json::uint(uptime_ms)),
        ("uptime_s", Json::uint(uptime_ms / 1000)),
        ("dry_run", Json::Bool(state.dry_run())),
        ("simulate", Json::Bool(state.simulate)),
        ("fans", Json::uint(fan_count as u64)),
        ("groups", Json::uint(state.groups.len() as u64)),
        ("sensors", Json::uint(state.sensors.len() as u64)),
        (
            "poll_interval_ms",
            Json::uint(state.config.general.poll_interval_ms),
        ),
        ("log_lines", Json::uint(crate::logging::buffered() as u64)),
        ("cpu_load", Json::opt_float(load)),
        (
            "sampler",
            Json::object(vec![
                ("alive", Json::Bool(alive)),
                ("heartbeat_age_ms", Json::uint(heartbeat_age_ms)),
                ("errors", Json::uint(sampler_errors)),
                ("seq", Json::opt_uint(seq)),
                ("sample_age_ms", Json::opt_uint(sample_age_ms)),
                ("stale", Json::Bool(stale)),
            ]),
        ),
        (
            "fan",
            Json::Array((0..fan_count).map(|index| fan(state, index)).collect()),
        ),
    ])
}

/// Un ventilateur : consigne, télémétrie, politique appliquée.
pub fn fan(state: &ApiState, index: usize) -> Json {
    let tel = &state.tel[index];
    let policy = &state.policies[index];
    let pwm = tel.pwm.load(std::sync::atomic::Ordering::Relaxed);
    let manual = manual_for(&state.shared, index);
    Json::object(vec![
        ("index", Json::uint(index as u64)),
        ("name", Json::string(policy.fan_name.clone())),
        ("device", Json::string(state.specs[index].id())),
        ("curve", Json::string(policy.curve.name.clone())),
        ("mode", Json::string(tel.mode().name())),
        ("pwm", Json::uint(u64::from(pwm))),
        ("level", Json::uint(u64::from(pwm_to_thinkpad_level(pwm)))),
        (
            "rpm",
            Json::uint(u64::from(
                tel.rpm.load(std::sync::atomic::Ordering::Relaxed),
            )),
        ),
        ("temp_c", Json::float(tel.temp_c())),
        ("temp_raw_c", Json::float(tel.raw_c())),
        ("reason", Json::string(tel.reason_label())),
        (
            "writes",
            Json::uint(tel.writes.load(std::sync::atomic::Ordering::Relaxed)),
        ),
        (
            "errors",
            Json::uint(tel.errors.load(std::sync::atomic::Ordering::Relaxed)),
        ),
        (
            "cycles",
            Json::uint(tel.cycles.load(std::sync::atomic::Ordering::Relaxed)),
        ),
        (
            "restarts",
            Json::uint(u64::from(
                tel.restarts.load(std::sync::atomic::Ordering::Relaxed),
            )),
        ),
        (
            "alive",
            Json::Bool(tel.alive.load(std::sync::atomic::Ordering::Relaxed)),
        ),
        (
            "degraded",
            Json::Bool(tel.degraded.load(std::sync::atomic::Ordering::Relaxed)),
        ),
        ("min_pwm", Json::uint(u64::from(policy.min_pwm))),
        ("max_pwm", Json::uint(u64::from(policy.max_pwm))),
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
        (
            "manual",
            match manual {
                Some(command) => Json::object(vec![
                    ("active", Json::Bool(!command.is_expired())),
                    ("pwm", Json::uint(u64::from(command.pwm))),
                    ("remaining_ms", Json::opt_uint(command.remaining_ms())),
                ]),
                None => Json::object(vec![
                    ("active", Json::Bool(false)),
                    ("pwm", Json::Null),
                    ("remaining_ms", Json::Null),
                ]),
            },
        ),
    ])
}

/// Capteurs : valeurs courantes, alignées sur l'ordre de `SensorSet::all()`.
pub fn sensors(state: &ApiState) -> Json {
    let (temps, sample_at_ms) = {
        let (mutex, _cv) = &*state.shared;
        let shared = util::lock(mutex);
        match shared.sample.as_ref() {
            Some(sample) => (sample.temps.clone(), Some(sample.at_ms)),
            None => (Vec::new(), None),
        }
    };
    let uptime_ms = state.uptime_ms();
    let age_ms = sample_at_ms.map(|at| uptime_ms.saturating_sub(at));
    let list: Vec<Json> = state
        .sensors
        .all()
        .iter()
        .enumerate()
        .map(|(index, sensor)| {
            let temp = temps.get(index).copied().flatten();
            Json::object(vec![
                ("index", Json::uint(index as u64)),
                ("id", Json::string(sensor.id.clone())),
                ("chip", Json::string(sensor.chip.clone())),
                ("label", Json::string(sensor.label.clone())),
                ("temp_c", Json::opt_float(temp)),
            ])
        })
        .collect();
    Json::object(vec![
        ("count", Json::uint(state.sensors.len() as u64)),
        ("age_ms", Json::opt_uint(age_ms)),
        (
            "stale",
            Json::Bool(
                age_ms
                    .map(|age| age > state.config.general.sensor_stale_ms)
                    .unwrap_or(true),
            ),
        ),
        ("sensors", Json::Array(list)),
    ])
}
