//! Calibration : on balaie les crans du ventilateur pour mesurer la relation
//! consigne → régime, et on propose une courbe adaptée au bruit de la machine.
//!
//! Intérêt concret : la courbe parfaite dépend du modèle de ventilateur monté
//! (un T560 peut recevoir un Delta `00UR840/00UR842` ou un AVC `00UR841/00UR843`
//! selon la carte graphique) et de l'état du roulement. Mesurer plutôt que
//! deviner évite d'écrire une courbe qui fait décoller le ventilateur pour rien.
//!
//! Sécurité :
//! * le watchdog matériel est armé avant le premier changement ;
//! * la température CPU est surveillée avant chaque palier ; au-delà de
//!   `--max-temp` la calibration s'arrête ;
//! * un [`crate::supervisor::Restorer`] remet le ventilateur en `auto` à la fin,
//!   même en cas d'erreur ou de `Ctrl-C`.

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
fn cpu_temp(sensors: &SensorSet) -> Option<f32> {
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

/// Déduplique les paliers qui produisent (à peu près) le même régime, puis
/// répartit les seuils de température de façon monotone.
fn suggest_levels(measured: &[(u8, u8, Option<u32>)]) -> Vec<(u8, i32, i32)> {
    let mut kept: Vec<(u8, Option<u32>)> = Vec::new();
    let total = measured.len();

    for (index, &(_, pwm, rpm)) in measured.iter().enumerate() {
        let duplicate = match (kept.last(), rpm) {
            // Même régime (±5 %, au moins 30 tr/min) que le palier retenu
            // précédent : ce cran n'apporte rien, on l'écarte.
            (Some((_, Some(previous))), Some(current)) => {
                let tolerance = ((*previous as i32) / 20).max(30);
                ((*previous as i32) - current as i32).abs() <= tolerance
            }
            _ => false,
        };
        // Le dernier palier est toujours conservé : la courbe doit pouvoir
        // atteindre la consigne maximale.
        if !duplicate || index + 1 == total {
            kept.push((pwm, rpm));
        }
    }

    if kept.is_empty() {
        return vec![(0, 0, 46), (255, 86, 82)];
    }

    let count = kept.len();
    let low = 46.0f32;
    let high = 86.0f32;
    let mut levels = Vec::with_capacity(count);
    for (index, (pwm, _)) in kept.iter().enumerate() {
        if index == 0 {
            levels.push((*pwm, 0, (low + 2.0) as i32));
        } else {
            let up = low + (high - low) * (index as f32 / (count - 1) as f32);
            let down = up - 4.0;
            levels.push((*pwm, up.round() as i32, down.round() as i32));
        }
    }
    levels
}

fn sanitize(value: &str) -> String {
    value
        .chars()
        .map(|c| if c.is_alphanumeric() || c == '-' { c } else { '-' })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn suggestions_are_monotonic_and_deduped() {
        let measured = vec![
            (0, 0, Some(0)),
            (1, 36, Some(1_800)),
            (2, 73, Some(1_820)),
            (3, 110, Some(2_600)),
            (4, 146, Some(3_400)),
            (5, 182, Some(3_450)),
            (6, 219, Some(4_200)),
            (7, 255, Some(4_400)),
        ];
        let levels = suggest_levels(&measured);
        // Les paliers 1/2 et 4/5 font doublon : il doit rester moins de 8 crans.
        assert!(levels.len() < 8, "levels={levels:?}");
        assert_eq!(levels[0].1, 0);
        for pair in levels.windows(2) {
            assert!(pair[1].0 >= pair[0].0, "pwm doit croître");
            assert!(pair[1].1 >= pair[0].1, "seuils up doivent croître");
        }
    }

    #[test]
    fn sanitize_keeps_readable_names() {
        assert_eq!(sanitize("thinkpad:pwm1"), "thinkpad-pwm1");
    }
}
