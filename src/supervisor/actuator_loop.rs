//! Boucle de régulation d'un groupe de ventilateurs.
use super::*;
use crate::backend::{FanBackend, FanMode};
use crate::controller::{self, Runtime};
use anyhow::{bail, Context, Result};
use log::{debug, warn};
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

pub(crate) fn actuator_main(context: &ActuatorContext) -> Result<()> {
    // 1. Ouvrir les backends du groupe (une seule fois par thread).
    let mut backends: Vec<Box<dyn FanBackend>> = Vec::new();
    for &fan in &context.group.fans {
        let spec = &context.specs[fan];
        let backend = spec
            .open()
            .with_context(|| format!("ouverture de {}", spec.id()))?;
        backends.push(backend);
    }

    let mut runtimes: Vec<Runtime> = context
        .group
        .fans
        .iter()
        .map(|&fan| Runtime::new(&context.policies[fan]))
        .collect();

    for &fan in &context.group.fans {
        context.tel[fan].alive.store(true, Ordering::Relaxed);
        context.tel[fan].degraded.store(false, Ordering::Relaxed);
    }

    let mut last_seen: u64 = 0;
    let mut last_refresh = Instant::now();
    let mut last_mode_poll = Instant::now() - Duration::from_secs(60);

    loop {
        // 2. Attendre un nouvel échantillon (aucune scrutation active).
        let sample = match wait_for_sample(&context.shared, &mut last_seen) {
            Some(sample) => sample,
            None => break,
        };
        let now_ms = sample.at_ms;

        // 3. Un cycle complet par ventilateur du groupe.
        for (slot, &fan) in context.group.fans.iter().enumerate() {
            let policy = &context.policies[fan];
            let backend = &mut backends[slot];
            let runtime = &mut runtimes[slot];

            let raw = match controller::fuse(policy, &sample.temps) {
                Some(value) => value,
                None => {
                    context.tel[fan].errors.fetch_add(1, Ordering::Relaxed);
                    warn!(
                        "« {} » : aucun capteur lisible sur ce cycle, consigne conservée",
                        policy.fan_name
                    );
                    continue;
                }
            };

            let rpm = match backend.read_rpm() {
                Ok(rpm) => rpm,
                Err(err) => {
                    debug!("« {} » : tachymètre illisible ({err:#})", policy.fan_name);
                    None
                }
            };

            // La courbe est toujours évaluée, même quand l'API impose une
            // consigne : le lissage, l'hystérésis et les temps de résidence
            // restent ainsi à jour, et la reprise est propre à l'expiration.
            let mut target = controller::evaluate(policy, runtime, raw, now_ms, sample.load, rpm);

            // Consigne imposée par l'API (`POST /mode`) : elle remplace la
            // consigne calculée — c'est le but — mais jamais au-delà du seuil de
            // panique, où la sécurité reprend la main.
            if let Some(command) = manual_for(&context.shared, fan) {
                if raw < policy.panic_c {
                    target.pwm = command.pwm;
                    target.index = usize::from(crate::curve::pwm_to_thinkpad_level(command.pwm));
                    target.reason = controller::Reason::Manual;
                }
            }
            publish(&context.tel[fan], &target, rpm);

            runtime
                .swing
                .observe(target.pwm, target.temp_effective, now_ms);
            let osc = runtime
                .oscillation
                .observe(target.pwm, target.temp_effective, now_ms);
            if let Some(osc) = osc {
                warn!(
                    "« {} » : {} changements de sens en {} s entre PWM {} et {}, de {:.0} à \
                     {:.0} °C — la bande de la courbe est plus étroite que l'inertie \
                     thermique : élargir `down` des crans concernés (bande >= 7 °C) ou \
                     augmenter `min_dwell_ms`",
                    policy.fan_name,
                    osc.reversals,
                    osc.window_s,
                    osc.pwm_a,
                    osc.pwm_b,
                    osc.temp_min,
                    osc.temp_max
                );
            }

            let changed = runtime.last_written_pwm != Some(target.pwm);
            let due = last_refresh.elapsed() >= context.refresh;
            if !changed && !due {
                continue;
            }

            if context.dry_run.load(Ordering::Relaxed) {
                // Un dry-run n'écrit rien mais journalise comme une écriture
                // réelle : `info` au changement, `debug` au rappel — sans le
                // rafraîchissement ci-dessous, une ligne toutes les 750 ms.
                let level = if changed {
                    log::Level::Info
                } else {
                    log::Level::Debug
                };
                log::log!(
                    level,
                    "[dry-run] « {} » → PWM {} (niveau {}, {:.1} °C, {})",
                    policy.fan_name,
                    target.pwm,
                    target.index,
                    target.temp_effective,
                    target.reason.label()
                );
                runtime.last_written_pwm = Some(target.pwm);
                last_refresh = Instant::now();
                continue;
            }

            match backend.set_pwm(target.pwm) {
                Ok(()) => {
                    runtime.last_written_pwm = Some(target.pwm);
                    runtime.consecutive_errors = 0;
                    context.tel[fan].writes.fetch_add(1, Ordering::Relaxed);
                    last_refresh = Instant::now();
                    debug!(
                        "« {} » → PWM {} (niveau {}/{}, {:.1} °C effectif / {:.1} °C brut, {})",
                        policy.fan_name,
                        target.pwm,
                        target.index,
                        policy.curve.len().saturating_sub(1),
                        target.temp_effective,
                        target.temp_raw,
                        target.reason.label()
                    );
                }
                Err(err) => {
                    runtime.consecutive_errors = runtime.consecutive_errors.saturating_add(1);
                    context.tel[fan].errors.fetch_add(1, Ordering::Relaxed);
                    warn!(
                        "« {} » : écriture PWM impossible ({:#}) — tentative {}/3",
                        policy.fan_name, err, runtime.consecutive_errors
                    );
                    if runtime.consecutive_errors >= 3 {
                        let _ = backend.set_auto();
                        bail!(
                            "3 écritures consécutives refusées sur « {} » (droits ? fan_control ?)",
                            policy.fan_name
                        );
                    }
                }
            }
        }

        // 4. Rafraîchissement périodique du mode (auto/manuel) : affichage et
        //    détection d'une reprise en main par le firmware.
        if last_mode_poll.elapsed() >= Duration::from_secs(5) {
            for (slot, &fan) in context.group.fans.iter().enumerate() {
                let mode = backends[slot].read_mode().unwrap_or(FanMode::Unknown);
                context.tel[fan].mode.store(mode.code(), Ordering::Relaxed);
                if !context.dry_run.load(Ordering::Relaxed) && mode == FanMode::Auto {
                    // Le BIOS/EC a repris la main : cela arrive après une reprise
                    // de veille (le module réinitialise le ventilateur). On
                    // invalide le cache de consigne pour réécrire au cycle suivant.
                    if runtimes[slot].last_written_pwm.take().is_some() {
                        warn!(
                            "« {} » : le firmware a repris la main (mode auto, reprise de veille ?) — contrôle réappliqué",
                            context.policies[fan].fan_name
                        );
                    }
                }
            }
            last_mode_poll = Instant::now();
        }
    }

    debug!("actionneur {} : arrêt demandé", context.group.index);
    telemetry::log_curve_suggestions(&context.group.fans, &context.policies, &runtimes);
    Ok(())
}
