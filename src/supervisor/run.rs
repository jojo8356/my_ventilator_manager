//! Boucle principale : surveillance, redémarrages et sortie propre.
use super::*;
use crate::api::{serve, ApiState};
use crate::signals;
use crate::util;
use anyhow::Result;
use log::{info, warn};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Lance la régulation jusqu'à l'arrêt demandé (durée, `--once`, signal).
pub fn run(plan: Plan, options: RunOptions) -> Result<()> {
    let start = Instant::now();
    signals::install();

    let interval = Duration::from_millis(plan.config.general.poll_interval_ms);
    let refresh = Duration::from_millis(plan.config.general.refresh_ms);
    let stale = Duration::from_millis(plan.config.general.sensor_stale_ms);

    log_startup(&plan);

    // `--dry-run` promet de n'écrire nulle part : ni watchdog, ni remise au BIOS.
    if plan.dry_run {
        info!(
            "[dry-run] aucune écriture matérielle : watchdog non armé, \
             rien à rendre au BIOS"
        );
    }

    // Watchdog matériel : s'il est armé, même un `kill -9` rend la main à l'EC.
    if let Some(seconds) = watchdog_seconds(&plan, options.arm_watchdog_s) {
        for note in arm_watchdog(&plan.specs, seconds) {
            info!("{note}");
        }
    }

    let shared = new_shared(plan.policies.len());
    let tel: Arc<Vec<FanTel>> = Arc::new(
        (0..plan.policies.len())
            .map(|_| FanTel::new())
            .collect::<Vec<_>>(),
    );
    let dry_run = Arc::new(AtomicBool::new(plan.dry_run));
    let restorer = Restorer::new(plan.specs.clone(), restore_on_exit(&plan));
    let sampler = spawn_sampler(
        plan.sensors.clone(),
        shared.clone(),
        interval,
        plan.simulate,
    )?;

    let mut session = Session::new(plan, options, shared, tel, refresh, stale, start, dry_run);
    // --- API interne HTTP/JSON (facultative) -----------------------------
    // Elle expose la même télémétrie et le même état partagé que les threads :
    // aucun second chemin de décision, donc rien à synchroniser de plus.
    //
    // Elle démarre *avant* les actionneurs : une adresse invalide ou un jeton
    // manquant doit faire échouer le lancement sans qu'aucun ventilateur ait été
    // mis en mode manuel (le `Restorer` rendrait la main, mais autant ne pas y
    // toucher du tout).
    let api = match session.options.listen {
        Some(addr) => {
            let state = Arc::new(ApiState::from_plan(
                session.shared.clone(),
                session.tel.clone(),
                &session.plan,
                session.dry_run.clone(),
                session.start,
                session.options.api_token.clone(),
            ));
            Some(serve(state, addr)?)
        }
        None => None,
    };

    let mut handles = session.spawn_all()?;
    let mut last_stats = Instant::now();
    let mut watchdog_reported = false;

    let result = loop {
        std::thread::sleep(Duration::from_millis(200));

        if signals::stop_requested() {
            info!("signal d'arrêt reçu : sortie propre");
            break Ok(());
        }
        if let Some(duration) = session.options.duration {
            if session.start.elapsed() >= duration {
                info!(
                    "durée demandée atteinte ({})",
                    util::human_ms(duration.as_millis() as u64)
                );
                break Ok(());
            }
        }

        // --- liveness de l'échantillonneur -------------------------------
        let (sampler_alive, sampler_age) = {
            let (m, _cv) = &*session.shared;
            let state = util::lock(m);
            (state.sampler_alive, state.sampler_hb.elapsed())
        };
        if !sampler_alive {
            break Err(anyhow::anyhow!(
                "le thread d'échantillonnage s'est arrêté : arrêt de sécurité"
            ));
        }
        if sampler_age > session.stale.saturating_mul(3) && !watchdog_reported {
            warn!(
                "capteurs figés depuis {} ms — le contrôle continue sur la dernière valeur connue",
                sampler_age.as_millis()
            );
            watchdog_reported = true;
        }

        // --- redémarrage des actionneurs morts ---------------------------
        session.restart_dead(&mut handles);

        // --- mode --once : on s'arrête après un cycle complet ------------
        if session.options.once {
            let done = (0..session.tel.len())
                .all(|fan| session.tel[fan].cycles.load(Ordering::Relaxed) > 0);
            if done {
                break Ok(());
            }
            if session.start.elapsed() > Duration::from_secs(10) {
                break Err(anyhow::anyhow!(
                    "aucun cycle de contrôle effectué en 10 s (capteurs muets ?)"
                ));
            }
        }

        // --- résumé périodique -------------------------------------------
        if let Some(stats) = session.options.stats_interval {
            if !stats.is_zero() && last_stats.elapsed() >= stats {
                log_stats(&session.plan, session.tel.as_slice());
                last_stats = Instant::now();
            }
        }
    };

    // --- arrêt propre ----------------------------------------------------
    session.stop();
    for (_, handle) in handles {
        let _ = handle.join();
    }
    let _ = sampler.join();
    if let Some(api) = api {
        api.join();
        info!("API interne : arrêtée");
    }
    drop(restorer);

    result
}

/// Secondes de watchdog à armer, ou `None` si l'on ne doit pas y toucher.
///
/// `--dry-run` promet de n'écrire nulle part : armer le watchdog est une
/// écriture (dans `/proc/acpi/ibm/watchdog`), donc le mode le plus sûr ne doit
/// pas modifier l'état de l'EC.
pub(crate) fn watchdog_seconds(plan: &Plan, requested: u32) -> Option<u32> {
    if plan.dry_run || requested == 0 {
        None
    } else {
        Some(requested)
    }
}

/// La sortie doit-elle rendre les ventilateurs au BIOS/EC ?
///
/// Jamais en `--dry-run` : ce mode n'écrit rien, il n'y a donc rien à défaire,
/// et rendre la main « pour de vrai » contredirait la promesse.
pub(crate) fn restore_on_exit(plan: &Plan) -> bool {
    plan.config.general.restore_on_exit && !plan.dry_run
}
