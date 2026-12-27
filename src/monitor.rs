//! Affichage temps réel **en lecture seule** (`ventilator-manager monitor`).
//!
//! Aucune écriture n'est effectuée : c'est l'outil de diagnostic à lancer pendant
//! une compilation ou un test de charge pour voir si la courbe réagit comme prévu.
//! Utile aussi pour identifier les capteurs avant d'écrire une configuration.

use std::io::{self, Write};
use std::time::{Duration, Instant};

use anyhow::Result;

use crate::backend::FanBackend;
use crate::devices::{open_all, DeviceSpec};
use crate::sensors::SensorSet;
use crate::util;

pub struct MonitorOptions {
    pub interval: Duration,
    pub samples: Option<u64>,
    pub json: bool,
    pub clear: bool,
}

impl Default for MonitorOptions {
    fn default() -> Self {
        Self {
            interval: Duration::from_secs(1),
            samples: None,
            json: false,
            clear: true,
        }
    }
}

/// Boucle d'affichage. Sort après `samples` itérations, ou sur `SIGINT`.
pub fn run(sensors: &SensorSet, specs: &[DeviceSpec], options: &MonitorOptions) -> Result<()> {
    let mut backends: Vec<Box<dyn FanBackend>> = open_all(specs)?;
    let start = Instant::now();
    let mut iteration: u64 = 0;
    let mut stdout = io::stdout();

    loop {
        if crate::signals::stop_requested() {
            break;
        }
        let temps = sensors.read_all();

        if options.json {
            println!("{}", render_json(start, sensors, &temps, &mut backends));
        } else {
            if options.clear && iteration > 0 {
                let _ = write!(stdout, "\x1b[2J\x1b[H");
            }
            let _ = write!(
                stdout,
                "{}",
                render_text(start, sensors, &temps, &mut backends)
            );
            let _ = stdout.flush();
        }

        iteration += 1;
        if let Some(limit) = options.samples {
            if iteration >= limit {
                break;
            }
        }
        std::thread::sleep(options.interval);
    }
    Ok(())
}

fn render_text(
    start: Instant,
    sensors: &SensorSet,
    temps: &[Option<f32>],
    backends: &mut [Box<dyn FanBackend>],
) -> String {
    let mut out = String::new();
    out.push_str(&format!(
        "ventilator-manager — moniteur (lecture seule) — {}\n",
        util::human_ms(util::now_ms(start))
    ));
    out.push_str("── ventilateurs ─────────────────────────────────────────────\n");
    for backend in backends.iter_mut() {
        let rpm = backend.read_rpm().unwrap_or(None);
        let mode = backend
            .read_mode()
            .unwrap_or(crate::backend::FanMode::Unknown);
        let caps = backend.caps();
        out.push_str(&format!(
            "  {:<22} {:<20} {:>6} tr/min   {:<14} {}\n",
            backend.id(),
            format!("[{}]", backend.chip()),
            rpm.map(|r| r.to_string())
                .unwrap_or_else(|| "n/a".to_string()),
            mode.label(),
            if caps.level_count.is_some() {
                "8 crans"
            } else {
                "PWM continu"
            }
        ));
    }
    out.push_str("── capteurs ─────────────────────────────────────────────────\n");
    for (index, sensor) in sensors.all().iter().enumerate() {
        let value = temps.get(index).copied().flatten();
        let shown = match value {
            Some(v) => format!("{v:6.1} °C"),
            None => "   n/a  ".to_string(),
        };
        out.push_str(&format!("  {:<40} {}\n", sensor.describe(), shown));
    }
    out
}

fn render_json(
    start: Instant,
    sensors: &SensorSet,
    temps: &[Option<f32>],
    backends: &mut [Box<dyn FanBackend>],
) -> String {
    let mut sensors_json = Vec::new();
    for (index, sensor) in sensors.all().iter().enumerate() {
        let value = temps.get(index).copied().flatten();
        sensors_json.push(format!(
            "{{\"id\":{},\"label\":{},\"c\":{}}}",
            json_str(&sensor.id),
            json_str(&sensor.label),
            value
                .map(|v| format!("{v:.2}"))
                .unwrap_or_else(|| "null".to_string())
        ));
    }
    let mut fans_json = Vec::new();
    for backend in backends.iter_mut() {
        let rpm = backend.read_rpm().unwrap_or(None);
        let mode = backend
            .read_mode()
            .unwrap_or(crate::backend::FanMode::Unknown);
        fans_json.push(format!(
            "{{\"id\":{},\"chip\":{},\"mode\":{},\"rpm\":{}}}",
            json_str(backend.id()),
            json_str(backend.chip()),
            json_str(mode.label()),
            rpm.map(|r| r.to_string())
                .unwrap_or_else(|| "null".to_string())
        ));
    }
    format!(
        "{{\"ms\":{},\"sensors\":[{}],\"fans\":[{}]}}",
        util::now_ms(start),
        sensors_json.join(","),
        fans_json.join(",")
    )
}

fn json_str(value: &str) -> String {
    let mut out = String::with_capacity(value.len() + 2);
    out.push('"');
    for ch in value.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn json_escapes_quotes_and_controls() {
        assert_eq!(json_str("a\"b"), "\"a\\\"b\"");
        assert_eq!(json_str("a\nb"), "\"a\\nb\"");
        assert_eq!(json_str("\u{1}"), "\"\\u0001\"");
    }
}
