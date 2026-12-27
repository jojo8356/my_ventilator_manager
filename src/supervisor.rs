//! Supervision : orchestration des threads, tolérance aux pannes, arrêt propre.
//!
//! # Architecture des threads
//!
//! ```text
//!                ┌──────────────────────────────────────────┐
//!                │  superviseur (thread principal)          │
//!                │  - vérifie les battements de cœur        │
//!                │  - redémarre (backoff exponentiel)       │
//!                │  - met en quarantaine après N échecs     │
//!                │  - arrêt propre + retour au BIOS         │
//!                └───────────────┬──────────────────────────┘
//!                                │ Arc<(Mutex<SharedState>, Condvar)>
//!          ┌─────────────────────┴─────────────────────┐
//!          ▼                                           ▼
//!   ┌──────────────┐                          ┌──────────────────────┐
//!   │ échantillonneur │  seq + 1, notify_all  │ actionneur (1/groupe) │
//!   │ 1 thread      │ ────────────────────► │ n threads             │
//!   │ capteurs+charge│                        │ courbe → write(2)     │
//!   └──────────────┘                          └──────────────────────┘
//! ```
//!
//! Choix de conception, et pourquoi :
//!
//! * **Un seul échantillonneur.** Tous les actionneurs voient le *même* numéro de
//!   séquence et le même horodatage : pas de dérive, pas de lecture de capteur
//!   incohérente entre deux ventilateurs.
//! * **Un thread par *groupe de politiques*, pas par ventilateur.** Deux
//!   ventilateurs qui partagent courbe, capteurs et garde-fous sont pilotés par le
//!   même thread : moitié moins de réveils, et impossible de les désynchroniser.
//!   Deux politiques différentes → deux threads, chacun bloqué sur son propre
//!   `write(2)` (un EC lent ne retarde pas l'autre ventilateur).
//! * **Réveil par `Condvar`, jamais par scrutation.** Chaque thread dort jusqu'à
//!   l'échantillon suivant ; le CPU consommé est négligeable (quelques réveils
//!   par seconde) et l'arrêt est immédiat (`notify_all`).
//! * **Un thread qui meurt ne tue pas le démon.** Le superviseur voit
//!   `JoinHandle::is_finished()`, journalise, recrée le backend (les
//!   [`DeviceSpec`] sont réouvrables) et relance, avec backoff exponentiel.
//! * **Trois niveaux de sécurité** : bornes `emergency_c`/`panic_c` dans le
//!   contrôleur, watchdog matériel `thinkpad_acpi` (retour à un niveau sûr même si
//!   le processus est tué), et remise en `auto` sur toute sortie propre.

use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU32, AtomicU64, AtomicU8, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use anyhow::{bail, Context, Result};
use log::{debug, error, info, warn};

use crate::backend::{FanBackend, FanMode};
use crate::config::Config;
use crate::controller::{self, Policy, Runtime, Target};
use crate::devices::DeviceSpec;
use crate::sensors::{CpuLoadSampler, SensorSet};
use crate::signals;
use crate::util;
use crate::mock;

/// Échantillon de capteurs partagé entre threads.
#[derive(Clone, Debug)]
pub struct Sample {
    /// Numéro de séquence, strictement croissant.
    pub seq: u64,
    /// Horodatage (ms depuis le démarrage du processus).
    pub at_ms: u64,
    /// Une valeur par capteur, dans l'ordre de [`SensorSet::all`].
    pub temps: Vec<Option<f32>>,
    /// Charge CPU 0..=1 si connue.
    pub load: Option<f32>,
}

/// État partagé protégé par le couple mutex/condition.
#[derive(Debug)]
pub struct SharedState {
    pub sample: Option<Sample>,
    pub stop: bool,
    pub sampler_alive: bool,
    pub sampler_hb: Instant,
    pub sampler_errors: u64,
}

impl SharedState {
    fn new() -> Self {
        Self {
            sample: None,
            stop: false,
            sampler_alive: true,
            sampler_hb: Instant::now(),
            sampler_errors: 0,
        }
    }
}

pub type Shared = Arc<(Mutex<SharedState>, Condvar)>;

fn new_shared() -> Shared {
    Arc::new((Mutex::new(SharedState::new()), Condvar::new()))
}

/// Télémétrie sans verrou d'un ventilateur (lue par le moniteur, `SIGUSR`-libre).
#[derive(Debug)]
pub struct FanTel {
    pub pwm: AtomicU8,
    pub index: AtomicU8,
    pub rpm: AtomicU32,
    pub mode: AtomicU8,
    pub temp_milli: AtomicI32,
    pub raw_milli: AtomicI32,
    pub reason: AtomicU8,
    pub writes: AtomicU64,
    pub errors: AtomicU64,
    pub cycles: AtomicU64,
    pub alive: AtomicBool,
    pub degraded: AtomicBool,
    pub restarts: AtomicU32,
}

impl FanTel {
    pub fn new() -> Self {
        Self {
            pwm: AtomicU8::new(0),
            index: AtomicU8::new(0),
            rpm: AtomicU32::new(0),
            mode: AtomicU8::new(FanMode::Unknown.code()),
            temp_milli: AtomicI32::new(0),
            raw_milli: AtomicI32::new(0),
            reason: AtomicU8::new(0),
            writes: AtomicU64::new(0),
            errors: AtomicU64::new(0),
            cycles: AtomicU64::new(0),
            alive: AtomicBool::new(false),
            degraded: AtomicBool::new(false),
            restarts: AtomicU32::new(0),
        }
    }

    pub fn temp_c(&self) -> f32 {
        self.temp_milli.load(Ordering::Relaxed) as f32 / 1000.0
    }

    pub fn raw_c(&self) -> f32 {
        self.raw_milli.load(Ordering::Relaxed) as f32 / 1000.0
    }

    pub fn mode(&self) -> FanMode {
        match self.mode.load(Ordering::Relaxed) {
            0 => FanMode::Auto,
            1 => FanMode::Manual,
            2 => FanMode::FullSpeed,
            _ => FanMode::Unknown,
        }
    }

    pub fn reason_label(&self) -> &'static str {
        controller::reason_from_code(self.reason.load(Ordering::Relaxed)).label()
    }
}

impl Default for FanTel {
    fn default() -> Self {
        Self::new()
    }
}

/// Groupe d'actionneurs : des ventilateurs pilotés par un seul thread.
#[derive(Clone, Debug)]
pub struct Group {
    pub index: usize,
    pub fans: Vec<usize>,
    pub key: String,
}

/// Plan d'exécution prêt à tourner.
#[derive(Clone)]
pub struct Plan {
    pub config: Config,
    pub policies: Vec<Policy>,
    pub specs: Vec<DeviceSpec>,
    pub groups: Vec<Group>,
    pub sensors: Arc<SensorSet>,
    pub simulate: bool,
    pub dry_run: bool,
}

impl Plan {
    /// Construit le plan : résolution des capteurs, des backends et des groupes.
    pub fn build(
        mut config: Config,
        specs: Vec<DeviceSpec>,
        sensors: Arc<SensorSet>,
        simulate: bool,
        dry_run: bool,
        profile: Option<&str>,
    ) -> Result<Self> {
        if let Some(profile) = profile {
            config
                .apply_profile(profile)
                .with_context(|| format!("application du profil « {profile} »"))?;
        }
        config.validate()?;
        let resolved = config.resolve()?;
        let fan_specs = map_devices(&config, &specs)?;

        let mut policies = Vec::with_capacity(resolved.len());
        for fan in &resolved {
            let (indices, missing) = sensors.resolve(&fan.cfg.sensors);
            for m in &missing {
                warn!(
                    "fan « {} » : motif de capteur « {} » sans correspondance (voir `list`)",
                    fan.cfg.name, m
                );
            }
            let selection = if indices.is_empty() {
                let fallback = sensors.default_selection();
                warn!(
                    "fan « {} » : aucun capteur ne correspond, utilisation de {} capteur(s) par défaut",
                    fan.cfg.name,
                    fallback.len()
                );
                fallback
            } else {
                indices
            };
            if selection.is_empty() {
                bail!(
                    "fan « {} » : aucun capteur de température disponible",
                    fan.cfg.name
                );
            }
            policies.push(Policy::build(
                fan,
                selection,
                config.general.cpu_load_anticipation,
            ));
        }

        let mut groups: Vec<Group> = Vec::new();
        for (index, policy) in policies.iter().enumerate() {
            let key = policy.group_key();
            let mut existing: Option<usize> = None;
            for (gi, group) in groups.iter().enumerate() {
                if group.key == key {
                    existing = Some(gi);
                    break;
                }
            }
            match existing {
                Some(gi) => groups[gi].fans.push(index),
                None => {
                    let group_index = groups.len();
                    groups.push(Group {
                        index: group_index,
                        fans: vec![index],
                        key,
                    });
                }
            }
        }

        Ok(Self {
            config,
            policies,
            specs: fan_specs,
            groups,
            sensors,
            simulate,
            dry_run,
        })
    }
}

/// Associe chaque ventilateur de la configuration à un backend détecté.
fn map_devices(config: &Config, specs: &[DeviceSpec]) -> Result<Vec<DeviceSpec>> {
    if specs.is_empty() {
        bail!("aucun backend de ventilation détecté");
    }
    let mut mapping = Vec::with_capacity(config.fans.len());
    for (index, fan) in config.fans.iter().enumerate() {
        let selector = fan.device.trim();
        let spec = if selector.is_empty() || selector == "auto" {
            if config.fans.len() == specs.len() {
                specs[index].clone()
            } else if config.fans.len() == 1 {
                specs[0].clone()
            } else {
                specs[index % specs.len()].clone()
            }
        } else {
            match specs.iter().find(|s| s.id() == selector) {
                Some(spec) => spec.clone(),
                None => bail!(
                    "fan « {} » : backend « {} » inconnu (disponibles : {})",
                    fan.name,
                    selector,
                    specs
                        .iter()
                        .map(|s| s.id())
                        .collect::<Vec<_>>()
                        .join(", ")
                ),
            }
        };
        mapping.push(spec);
    }
    // Un même backend physique ne doit pas être piloté par deux politiques.
    for i in 0..mapping.len() {
        for j in (i + 1)..mapping.len() {
            if mapping[i] == mapping[j] {
                bail!(
                    "les ventilateurs « {} » et « {} » pointent sur le même backend {}",
                    config.fans[i].name,
                    config.fans[j].name,
                    mapping[i].id()
                );
            }
        }
    }
    Ok(mapping)
}

/// Options d'exécution.
#[derive(Clone, Debug)]
pub struct RunOptions {
    pub dry_run: bool,
    pub duration: Option<Duration>,
    pub once: bool,
    pub stats_interval: Option<Duration>,
    pub arm_watchdog_s: u32,
    pub max_restarts: u32,
    pub restart_backoff: Duration,
}

impl Default for RunOptions {
    fn default() -> Self {
        Self {
            dry_run: false,
            duration: None,
            once: false,
            stats_interval: Some(Duration::from_secs(60)),
            arm_watchdog_s: 120,
            max_restarts: 5,
            restart_backoff: Duration::from_millis(750),
        }
    }
}

/// Garde-fou RAII : rend les ventilateurs au BIOS/EC, quoi qu'il arrive (retour
/// normal, erreur, `SIGINT`, `SIGTERM`).
pub struct Restorer {
    specs: Vec<DeviceSpec>,
    enabled: bool,
}

impl Restorer {
    /// `enabled = false` (via `general.restore_on_exit = false`) laisse les
    /// ventilateurs dans leur dernier état : à ne faire que si un autre
    /// gestionnaire (BIOS, `thinkfan`) reprend la main.
    pub fn new(specs: Vec<DeviceSpec>, enabled: bool) -> Self {
        Self { specs, enabled }
    }

    fn restore(&self) {
        if !self.enabled {
            debug!(
                "restore_on_exit=false : {} ventilateur(s) laissé(s) au dernier état connu",
                self.specs.len()
            );
            return;
        }
        for spec in &self.specs {
            match spec.open() {
                Ok(mut backend) => {
                    if backend.caps().supports_watchdog {
                        let _ = backend.arm_watchdog(0);
                    }
                    match backend.set_auto() {
                        Ok(()) => info!("{} : remis en mode automatique", spec.id()),
                        Err(err) => warn!(
                            "{} : impossible de rendre la main au BIOS ({err:#}) — \
                             utilisez `ventilator-manager restore` en root",
                            spec.id()
                        ),
                    }
                }
                Err(err) => warn!("{} : réouverture impossible ({err:#})", spec.id()),
            }
        }
    }
}

impl Drop for Restorer {
    fn drop(&mut self) {
        self.restore();
    }
}

/// Lance la régulation jusqu'à l'arrêt demandé (durée, `--once`, signal).
pub fn run(plan: Plan, options: RunOptions) -> Result<()> {
    let start = Instant::now();
    signals::install();

    let interval = Duration::from_millis(plan.config.general.poll_interval_ms);
    let refresh = Duration::from_millis(plan.config.general.refresh_ms);
    let stale = Duration::from_millis(plan.config.general.sensor_stale_ms);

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

    // Watchdog matériel : s'il est armé, même un `kill -9` rend la main à l'EC.
    if options.arm_watchdog_s > 0 {
        for note in arm_watchdog(&plan.specs, options.arm_watchdog_s) {
            info!("{note}");
        }
    }

    let shared = new_shared();
    let tel: Arc<Vec<FanTel>> = Arc::new(
        (0..plan.policies.len())
            .map(|_| FanTel::new())
            .collect::<Vec<_>>(),
    );
    let policies = Arc::new(plan.policies.clone());
    let specs = Arc::new(plan.specs.clone());

    let restorer = Restorer::new(
        plan.specs.clone(),
        plan.config.general.restore_on_exit,
    );

    let sampler = spawn_sampler(
        plan.sensors.clone(),
        shared.clone(),
        interval,
        plan.simulate,
    )?;

    let mut handles: Vec<(Group, JoinHandle<()>)> = Vec::new();
    for group in &plan.groups {
        let context = ActuatorContext {
            group: group.clone(),
            policies: policies.clone(),
            specs: specs.clone(),
            tel: tel.clone(),
            shared: shared.clone(),
            dry_run: plan.dry_run,
            refresh,
        };
        handles.push((group.clone(), spawn_actuator(context)?));
    }

    let mut restarts: Vec<u32> = vec![0; plan.groups.len()];
    let mut last_stats = Instant::now();
    let mut watchdog_reported = false;

    let result = loop {
        std::thread::sleep(Duration::from_millis(200));

        if signals::stop_requested() {
            info!("signal d'arrêt reçu : sortie propre");
            break Ok(());
        }
        if let Some(duration) = options.duration {
            if start.elapsed() >= duration {
                info!("durée demandée atteinte ({})", util::human_ms(duration.as_millis() as u64));
                break Ok(());
            }
        }

        // --- liveness de l'échantillonneur -------------------------------
        {
            let (m, _cv) = &*shared;
            let state = util::lock(m);
            if !state.sampler_alive {
                break Err(anyhow::anyhow!(
                    "le thread d'échantillonnage s'est arrêté : arrêt de sécurité"
                ));
            }
            if state.sampler_hb.elapsed() > stale.saturating_mul(3) && !watchdog_reported {
                warn!(
                    "capteurs figés depuis {} ms — le contrôle continue sur la dernière valeur connue",
                    state.sampler_hb.elapsed().as_millis()
                );
                watchdog_reported = true;
            }
        }

        // --- redémarrage des actionneurs morts ---------------------------
        let mut index = 0;
        while index < handles.len() {
            if !handles[index].1.is_finished() {
                index += 1;
                continue;
            }
            let (group, handle) = handles.remove(index);
            let panicked = handle.join().is_err();
            let group_index = group.index;
            restarts[group_index] = restarts[group_index].saturating_add(1);
            let attempt = restarts[group_index];
            for &fan in &group.fans {
                tel[fan].restarts.store(attempt, Ordering::Relaxed);
            }
            if panicked {
                error!(
                    "actionneur {} : panique d'un thread (tentative {attempt}/{})",
                    group_index, options.max_restarts
                );
            } else {
                warn!(
                    "actionneur {} terminé prématurément (tentative {attempt}/{})",
                    group_index, options.max_restarts
                );
            }

            if attempt > options.max_restarts {
                quarantaine(&plan, &group, "trop d'échecs consécutifs");
                index += 1;
                continue;
            }

            // Backoff exponentiel borné, interruptible par un signal d'arrêt.
            let factor = 1u64 << attempt.min(4);
            let delay = options
                .restart_backoff
                .saturating_mul(factor as u32)
                .min(Duration::from_secs(5));
            info!("redémarrage de l'actionneur {group_index} dans {} ms", delay.as_millis());
            let deadline = Instant::now() + delay;
            while Instant::now() < deadline && !signals::stop_requested() {
                std::thread::sleep(Duration::from_millis(100));
            }
            let context = ActuatorContext {
                group: group.clone(),
                policies: policies.clone(),
                specs: specs.clone(),
                tel: tel.clone(),
                shared: shared.clone(),
                dry_run: plan.dry_run,
                refresh,
            };
            match spawn_actuator(context) {
                Ok(handle) => handles.push((group, handle)),
                Err(err) => {
                    error!("actionneur {group_index} : relance impossible ({err:#})");
                    index += 1;
                }
            }
        }

        // --- mode --once : on s'arrête après un cycle complet -------------
        if options.once {
            let done = (0..plan.policies.len())
                .all(|fan| tel[fan].cycles.load(Ordering::Relaxed) > 0);
            if done {
                break Ok(());
            }
            if start.elapsed() > Duration::from_secs(10) {
                break Err(anyhow::anyhow!(
                    "aucun cycle de contrôle effectué en 10 s (capteurs muets ?)"
                ));
            }
        }

        // --- résumé périodique ------------------------------------------
        if let Some(stats) = options.stats_interval {
            if !stats.is_zero() && last_stats.elapsed() >= stats {
                log_stats(&plan, tel.as_slice());
                last_stats = Instant::now();
            }
        }
    };

    // --- arrêt propre ---------------------------------------------------
    {
        let (m, cv) = &*shared;
        let mut state = util::lock(m);
        state.stop = true;
        cv.notify_all();
    }
    for (_, handle) in handles {
        let _ = handle.join();
    }
    let _ = sampler.join();
    drop(restorer);

    result
}

/// Met un groupe en quarantaine : on ne pilote plus, on rend la main au BIOS.
fn quarantaine(plan: &Plan, group: &Group, cause: &str) {
    for &fan in &group.fans {
        let name = &plan.policies[fan].fan_name;
        error!("ventilateur « {name} » en quarantaine ({cause}) : retour au BIOS/EC");
        match plan.specs[fan].open() {
            Ok(mut backend) => {
                if let Err(err) = backend.set_auto() {
                    warn!("« {name} » : mise en auto impossible ({err:#})");
                }
            }
            Err(err) => warn!("« {name} » : réouverture impossible ({err:#})"),
        }
    }
}

fn log_stats(plan: &Plan, tel: &[FanTel]) {
    for (index, policy) in plan.policies.iter().enumerate() {
        let t = &tel[index];
        info!(
            "{} : PWM {}/255 (niveau {}/{}), {} tr/min, {:.1} °C (brut {:.1}), {}, mode {}, {} écriture(s), {} erreur(s)",
            policy.fan_name,
            t.pwm.load(Ordering::Relaxed),
            t.index.load(Ordering::Relaxed),
            policy.curve.len().saturating_sub(1),
            t.rpm.load(Ordering::Relaxed),
            t.temp_c(),
            t.raw_c(),
            t.reason_label(),
            t.mode().label(),
            t.writes.load(Ordering::Relaxed),
            t.errors.load(Ordering::Relaxed),
        );
    }
}

/// Arme le watchdog matériel de chaque backend qui le supporte.
fn arm_watchdog(specs: &[DeviceSpec], seconds: u32) -> Vec<String> {
    let mut notes = Vec::new();
    for spec in specs {
        match spec.open() {
            Ok(mut backend) => {
                if backend.caps().supports_watchdog {
                    match backend.arm_watchdog(seconds) {
                        Ok(()) => notes.push(format!(
                            "watchdog matériel armé à {seconds} s sur {}",
                            spec.id()
                        )),
                        Err(err) => notes.push(format!(
                            "watchdog impossible sur {} : {err:#}",
                            spec.id()
                        )),
                    }
                }
            }
            Err(err) => notes.push(format!("{} : ouverture impossible ({err:#})", spec.id())),
        }
    }
    notes
}

// ---------------------------------------------------------------------------
// Échantillonneur
// ---------------------------------------------------------------------------

fn spawn_sampler(
    sensors: Arc<SensorSet>,
    shared: Shared,
    interval: Duration,
    simulate: bool,
) -> Result<JoinHandle<()>> {
    let builder = std::thread::Builder::new()
        .name("vm-sampler".to_string())
        .stack_size(256 * 1024);
    let handle = builder
        .spawn(move || sampler_main(sensors, shared, interval, simulate))
        .context("création du thread d'échantillonnage")?;
    Ok(handle)
}

fn sampler_main(sensors: Arc<SensorSet>, shared: Shared, interval: Duration, simulate: bool) {
    let start = Instant::now();
    let mut cpu = CpuLoadSampler::new();
    let mut seq: u64 = 0;
    let mut next = Instant::now() + interval;
    let mut previous = Instant::now();

    loop {
        let now = Instant::now();
        let dt = (now.saturating_duration_since(previous)).as_secs_f32();
        previous = now;

        if simulate {
            mock::advance(dt, start.elapsed().as_secs_f32());
        }
        let temps = sensors.read_all();
        if temps.iter().all(|t| t.is_none()) {
            let (m, _cv) = &*shared;
            let mut state = util::lock(m);
            state.sampler_errors = state.sampler_errors.saturating_add(1);
        }
        let load = if simulate { Some(mock::load()) } else { cpu.sample() };

        seq += 1;
        {
            let (m, cv) = &*shared;
            let mut state = util::lock(m);
            if state.stop {
                break;
            }
            state.sample = Some(Sample {
                seq,
                at_ms: util::now_ms(start),
                temps,
                load,
            });
            state.sampler_hb = Instant::now();
            cv.notify_all();
        }

        // Attente jusqu'à l'échéance suivante, interruptible par `stop`.
        {
            let (m, cv) = &*shared;
            let mut state = util::lock(m);
            while !state.stop {
                let now = Instant::now();
                if now >= next {
                    break;
                }
                let remaining = next.saturating_duration_since(now);
                state = util::wait_timeout(cv, state, remaining);
            }
            if state.stop {
                break;
            }
        }

        next += interval;
        if next <= Instant::now() {
            // On a pris du retard (machine saturée) : on recale sans rattraper.
            next = Instant::now() + interval;
        }
    }

    let (m, _cv) = &*shared;
    let mut state = util::lock(m);
    state.sampler_alive = false;
}

// ---------------------------------------------------------------------------
// Actionneur
// ---------------------------------------------------------------------------

struct ActuatorContext {
    group: Group,
    policies: Arc<Vec<Policy>>,
    specs: Arc<Vec<DeviceSpec>>,
    tel: Arc<Vec<FanTel>>,
    shared: Shared,
    dry_run: bool,
    refresh: Duration,
}

fn spawn_actuator(context: ActuatorContext) -> Result<JoinHandle<()>> {
    let name = format!("vm-fan-{}", context.group.index);
    let builder = std::thread::Builder::new()
        .name(name)
        .stack_size(256 * 1024);
    let handle = builder
        .spawn(move || {
            if let Err(err) = actuator_main(&context) {
                error!("actionneur {} : {err:#}", context.group.index);
                for &fan in &context.group.fans {
                    context.tel[fan].alive.store(false, Ordering::Relaxed);
                    context.tel[fan].degraded.store(true, Ordering::Relaxed);
                    if let Ok(mut backend) = context.specs[fan].open() {
                        let _ = backend.set_auto();
                    }
                }
            }
        })
        .context("création d'un thread d'actionneur")?;
    Ok(handle)
}

fn actuator_main(context: &ActuatorContext) -> Result<()> {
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

            let target = controller::evaluate(policy, runtime, raw, now_ms, sample.load, rpm);
            publish(&context.tel[fan], &target, rpm);

            let changed = runtime.last_written_pwm != Some(target.pwm);
            let due = last_refresh.elapsed() >= context.refresh;
            if !changed && !due {
                continue;
            }

            if context.dry_run {
                info!(
                    "[dry-run] « {} » → PWM {} (niveau {}, {:.1} °C, {})",
                    policy.fan_name,
                    target.pwm,
                    target.index,
                    target.temp_effective,
                    target.reason.label()
                );
                runtime.last_written_pwm = Some(target.pwm);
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
                if !context.dry_run && mode == FanMode::Auto {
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
    Ok(())
}

/// Attend le prochain échantillon ; `None` si un arrêt a été demandé.
fn wait_for_sample(shared: &Shared, last_seen: &mut u64) -> Option<Sample> {
    let (m, cv) = &**shared;
    let mut state = util::lock(m);
    loop {
        if state.stop {
            return None;
        }
        if let Some(sample) = &state.sample {
            if sample.seq > *last_seen {
                *last_seen = sample.seq;
                return Some(sample.clone());
            }
        }
        state = util::wait_timeout(cv, state, Duration::from_millis(500));
    }
}

fn publish(tel: &FanTel, target: &Target, rpm: Option<u32>) {
    tel.pwm.store(target.pwm, Ordering::Relaxed);
    tel.index
        .store(target.index.min(u8::MAX as usize) as u8, Ordering::Relaxed);
    tel.temp_milli
        .store((target.temp_effective * 1000.0) as i32, Ordering::Relaxed);
    tel.raw_milli
        .store((target.temp_raw * 1000.0) as i32, Ordering::Relaxed);
    tel.reason.store(target.reason.code(), Ordering::Relaxed);
    if let Some(rpm) = rpm {
        tel.rpm.store(rpm, Ordering::Relaxed);
    }
    tel.cycles.fetch_add(1, Ordering::Relaxed);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Config;

    fn simulate_plan(dry_run: bool) -> Plan {
        let config = Config::builtin().expect("config");
        let specs = vec![DeviceSpec::Mock { channel: 1 }];
        let sensors = Arc::new(SensorSet::mock());
        Plan::build(config, specs, sensors, true, dry_run, None).expect("plan")
    }

    #[test]
    fn plan_single_fan_single_group() {
        let plan = simulate_plan(true);
        assert_eq!(plan.policies.len(), 1);
        assert_eq!(plan.groups.len(), 1);
        assert_eq!(plan.groups[0].fans, vec![0]);
        assert!(!plan.policies[0].sensors.is_empty());
    }

    #[test]
    fn identical_policies_share_a_group() {
        let mut config = Config::builtin().expect("config");
        let mut twin = config.fans[0].clone();
        twin.name = "cpu2".to_string();
        // Deux ventilateurs simulés distincts mais politiques identiques.
        config.fans.push(twin);
        config.fans[0].name = "cpu".to_string();
        let specs = vec![
            DeviceSpec::Mock { channel: 1 },
            DeviceSpec::Mock { channel: 2 },
        ];
        let plan = Plan::build(
            config,
            specs,
            Arc::new(SensorSet::mock()),
            true,
            true,
            None,
        )
        .expect("plan");
        assert_eq!(plan.policies.len(), 2);
        assert_eq!(plan.groups.len(), 1, "politiques identiques → un seul thread");
        assert_eq!(plan.groups[0].fans, vec![0, 1]);
    }

    #[test]
    fn different_curves_use_separate_threads() {
        let mut config = Config::builtin().expect("config");
        let mut quiet = config.fans[0].clone();
        quiet.name = "cpu-silencieux".to_string();
        quiet.curve = "silent".to_string();
        config.fans.push(quiet);
        let specs = vec![
            DeviceSpec::Mock { channel: 1 },
            DeviceSpec::Mock { channel: 2 },
        ];
        let plan = Plan::build(
            config,
            specs,
            Arc::new(SensorSet::mock()),
            true,
            true,
            None,
        )
        .expect("plan");
        assert_eq!(plan.groups.len(), 2);
    }

    #[test]
    fn duplicate_backend_is_rejected() {
        let mut config = Config::builtin().expect("config");
        let mut twin = config.fans[0].clone();
        twin.name = "cpu2".to_string();
        config.fans.push(twin);
        let specs = vec![DeviceSpec::Mock { channel: 1 }];
        let result = Plan::build(
            config,
            specs,
            Arc::new(SensorSet::mock()),
            true,
            true,
            None,
        );
        assert!(result.is_err());
    }

    #[test]
    fn profile_override_is_applied() {
        let config = Config::builtin().expect("config");
        let specs = vec![DeviceSpec::Mock { channel: 1 }];
        let plan = Plan::build(
            config,
            specs,
            Arc::new(SensorSet::mock()),
            true,
            true,
            Some("performance"),
        )
        .expect("plan");
        assert_eq!(plan.policies[0].curve.name, "performance");
    }
}
