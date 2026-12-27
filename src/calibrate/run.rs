//! Déroulé de la calibration : crans forcés, stabilisation, mesures.
#![allow(unused_imports)]

use super::*;
use std::time::Duration;
use anyhow::{bail, Result};
use log::{info, warn};
use crate::backend::FanBackend;
use crate::curve::{thinkpad_level_to_pwm, PWM_PER_LEVEL};
use crate::devices::DeviceSpec;
use crate::sensors::SensorSet;
use crate::supervisor::Restorer;

pub struct CalibrateOptions {
    /// Temps d'attente par palier : l'EC met plusieurs secondes à suivre.
    pub dwell: Duration,
    /// Au-delà de cette température, on arrête tout.
    pub max_temp: f32,
}

impl Default for CalibrateOptions {
    fn default() -> Self {
        Self {
            dwell: Duration::from_secs(8),
            max_temp: 85.0,
        }
    }
}

/// Température CPU de référence (maximum des capteurs sélectionnés).
pub(crate) fn cpu_temp(sensors: &SensorSet) -> Option<f32> {
    let (indices, _) = sensors.resolve(&["cpu".to_string()]);
    let indices = if indices.is_empty() {
        sensors.default_selection()
    } else {
        indices
    };
    let temps = sensors.read_all();
    let mut best: Option<f32> = None;
    for index in indices {
        if let Some(Some(value)) = temps.get(index) {
            if value.is_finite() {
                best = Some(best.map(|b: f32| b.max(*value)).unwrap_or(*value));
            }
        }
    }
    best
}

/// Exécute la calibration sur chaque backend puis imprime un extrait TOML.
pub fn run(specs: &[DeviceSpec], sensors: &SensorSet, options: &CalibrateOptions) -> Result<()> {
    if options.dwell < Duration::from_secs(3) {
        bail!("--dwell doit valoir au moins 3 s : l'EC met plusieurs secondes à suivre");
    }
    info!(
        "calibration : {} palier(s) de {} s par ventilateur, arrêt au-delà de {:.0} °C",
        8,
        options.dwell.as_secs_f32(),
        options.max_temp
    );

    let _restorer = Restorer::new(specs.to_vec(), true);
    let mut reports: Vec<String> = Vec::new();

    for spec in specs {
        let mut backend = spec.open()?;
        let caps = backend.caps();
        let levels = caps.level_count.unwrap_or(8).max(1);

        if caps.supports_watchdog {
            if let Err(err) = backend.arm_watchdog(120) {
                warn!("{} : watchdog non armé ({err:#})", spec.id());
            }
        }

        println!();
        println!("== {} ==", backend.describe());
        println!(" cran  pwm   régime   température");
        reports.push(format!("[curves.{}]", sanitize(&spec.id())));

        let mut measured: Vec<(u8, u8, Option<u32>)> = Vec::new();
        let mut aborted = false;

        for level in 0..levels {
            let pwm = if caps.level_count.is_some() {
                thinkpad_level_to_pwm(level)
            } else {
                let span = u32::from(caps.max_pwm);
                ((u32::from(level) * span) / u32::from(levels.saturating_sub(1)).max(1)) as u8
            };

            backend.set_pwm(pwm)?;
            std::thread::sleep(options.dwell);

            let rpm = backend.read_rpm().unwrap_or(None);
            let temp = cpu_temp(sensors);
            println!(
                "  {level:>4}  {pwm:>3}  {:>6}   {:>6}",
                rpm.map(|r| r.to_string()).unwrap_or_else(|| "n/a".into()),
                temp.map(|t| format!("{t:.1} °C"))
                    .unwrap_or_else(|| "n/a".into())
            );
            measured.push((level, pwm, rpm));

            if let Some(temp) = temp {
                if temp >= options.max_temp {
                    warn!(
                        "température {temp:.1} °C >= limite {:.0} °C : calibration interrompue",
                        options.max_temp
                    );
                    aborted = true;
                    break;
                }
            }
        }

        // Rendre la main immédiatement après ce ventilateur.
        if let Err(err) = backend.set_auto() {
            warn!("{} : retour en auto impossible ({err:#})", spec.id());
        }

        // Suggestion de courbe : on regroupe les crans qui donnent le même régime
        // et on écarte les crans inutiles (bruit sans gain de refroidissement).
        let suggestions = suggest_levels(&measured);
        reports.push(format!(
            "levels = [{}]",
            suggestions
                .iter()
                .map(|(pwm, up, down)| format!("[{pwm}, {up}, {down}]"))
                .collect::<Vec<_>>()
                .join(", ")
        ));
        if aborted {
            reports.push("# ATTENTION : calibration interrompue (surchauffe)".to_string());
        }
    }

    println!();
    println!("== courbe proposée (à ajuster selon la tolérance au bruit) ==");
    for report in &reports {
        println!("{report}");
    }
    println!();
    println!(
        "Rappel : un ThinkPad n'a que 8 crans utiles ({} PWM par cran). \
         Au-delà du cran 5, le gain acoustique est négligeable : la pente utile \
         se joue entre 55 et 80 °C.",
        PWM_PER_LEVEL
    );
    Ok(())
}
