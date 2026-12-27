//! Mise en forme des lignes de journal : texte lisible ou JSON par ligne.

use std::time::{SystemTime, UNIX_EPOCH};

use clap::ValueEnum;
use log::Level;

use crate::json::Json;

/// Format de sortie du journal (`--log-format`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, ValueEnum)]
pub enum LogFormat {
    /// Une ligne lisible : `10:31:07.412 INFO  supervisor::run: …`
    #[default]
    Text,
    /// Un objet JSON par ligne, prêt pour Loki/Elastic/`jq`.
    Json,
}

/// Nom court et stable d'un niveau (`error`…`trace`).
pub fn level_name(level: Level) -> &'static str {
    match level {
        Level::Error => "error",
        Level::Warn => "warn",
        Level::Info => "info",
        Level::Debug => "debug",
        Level::Trace => "trace",
    }
}

/// Rang d'un niveau : 1 = erreur (le plus grave) … 5 = trace.
pub fn level_rank(level: Level) -> u8 {
    match level {
        Level::Error => 1,
        Level::Warn => 2,
        Level::Info => 3,
        Level::Debug => 4,
        Level::Trace => 5,
    }
}

/// Rang d'un niveau nommé, pour `GET /logs?level=warn`.
pub fn rank_from_name(name: &str) -> Option<u8> {
    match name.to_ascii_lowercase().as_str() {
        "error" | "err" => Some(1),
        "warn" | "warning" => Some(2),
        "info" => Some(3),
        "debug" => Some(4),
        "trace" => Some(5),
        _ => None,
    }
}

/// Cible abrégée : `ventilator_manager::supervisor::run` → `supervisor::run`.
pub fn short_target(target: &str) -> &str {
    target
        .strip_prefix("ventilator_manager::")
        .unwrap_or(target)
}

/// Ligne texte compacte (lisible, grep-able, une seule ligne).
pub fn text_line(level: Level, target: &str, message: &str, at: SystemTime) -> String {
    format!(
        "{} {:<5} {}: {}",
        hhmmss_ms(at),
        level_name(level).to_ascii_uppercase(),
        short_target(target),
        sanitise(message)
    )
}

/// Ramène un message sur **une** ligne.
///
/// Sans cela, un message contenant `\n` (un nom de dispositif lu dans sysfs, une
/// valeur reçue par l'API…) fabriquerait une fausse entrée de journal — la
/// classique « log forging », qui permet de maquiller une panne en événement
/// bénin. Les caractères de contrôle sont donc échappés, pas supprimés : on
/// garde l'information, on perd la mise en forme.
pub fn sanitise(message: &str) -> String {
    let mut out = String::with_capacity(message.len());
    for character in message.chars() {
        match character {
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            other if other.is_control() => {
                out.push_str(&format!("\\u{{{:04x}}}", other as u32));
            }
            other => out.push(other),
        }
    }
    out
}

/// Ligne JSON : `{"ts":…,"level":…,"target":…,"msg":…,"uptime_ms":…}`.
pub fn json_line(
    level: Level,
    target: &str,
    message: &str,
    at: SystemTime,
    uptime_ms: u64,
) -> String {
    Json::object(vec![
        ("ts", Json::string(iso8601(at))),
        ("level", Json::string(level_name(level))),
        ("target", Json::string(short_target(target))),
        ("msg", Json::string(message)),
        ("uptime_ms", Json::uint(uptime_ms)),
    ])
    .encode()
}

/// Horodatage ISO-8601 UTC, à la milliseconde : `2026-12-27T10:31:07.412Z`.
pub fn iso8601(at: SystemTime) -> String {
    let duration = at.duration_since(UNIX_EPOCH).unwrap_or_default();
    let seconds = duration.as_secs() as i64;
    let millis = duration.subsec_millis();
    let days = seconds.div_euclid(86_400);
    let seconds_of_day = seconds.rem_euclid(86_400);
    let (year, month, day) = civil_from_days(days);
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}.{millis:03}Z",
        seconds_of_day / 3600,
        (seconds_of_day % 3600) / 60,
        seconds_of_day % 60
    )
}

/// Heure seule, à la milliseconde : `10:31:07.412`.
pub fn hhmmss_ms(at: SystemTime) -> String {
    let duration = at.duration_since(UNIX_EPOCH).unwrap_or_default();
    let seconds_of_day = duration.as_secs() % 86_400;
    format!(
        "{:02}:{:02}:{:02}.{:03}",
        seconds_of_day / 3600,
        (seconds_of_day % 3600) / 60,
        seconds_of_day % 60,
        duration.subsec_millis()
    )
}

/// Conversion jours-depuis-1970 → (année, mois, jour), algorithme de Hinnant.
fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let shifted = days + 719_468;
    let era = if shifted >= 0 {
        shifted
    } else {
        shifted - 146_096
    } / 146_097;
    let day_of_era = (shifted - era * 146_097) as u64;
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let year = year_of_era as i64 + era * 400;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let mp = (5 * day_of_year + 2) / 153;
    let day = (day_of_year - (153 * mp + 2) / 5 + 1) as u32;
    let month = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if month <= 2 { year + 1 } else { year }, month, day)
}
