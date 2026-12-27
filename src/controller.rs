//! Cœur de la régulation : fusion de capteurs → lissage → courbe → consigne.
//!
//! Ce module est **pur** (aucune E/S, aucun thread) : il transforme un échantillon
//! de températures en une consigne PWM, et il est donc entièrement testable.
//! C'est une décision de conception importante : toute la logique délicate
//! (hystérésis, pentes, garde-fous) est vérifiée par des tests unitaires, tandis
//! que les threads ne font qu'orchestrer des E/S.
//!
//! Chaîne de traitement appliquée à chaque cycle :
//! ```text
//!  capteurs ──► fusion (max) ──► offset ──► lissage exponentiel ──► anticipation
//!            ──► hystérésis/pente (curve::advance) ──► bornes min/max
//!            ──► coup de fouet éventuel ──► garde tachymétrique ──► PWM
//! ```

use crate::config::ResolvedFan;
use crate::curve::{self, Curve, CurveState, StepLimits};

/// Températures aberrantes rejetées (capteur non initialisé, valeur sentinelle).
pub const TEMP_MIN_VALID: f32 = -10.0;
pub const TEMP_MAX_VALID: f32 = 150.0;

/// Pourquoi une consigne a été choisie (utile dans les logs et le moniteur).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reason {
    /// Aucun changement.
    Steady,
    /// Montée de la courbe.
    Up,
    /// Descente de la courbe.
    Down,
    /// Surchauffe modérée : dernier cran forcé.
    Emergency,
    /// Surchauffe critique : plein régime.
    Panic,
    /// Coup de fouet de démarrage.
    Kick,
    /// Le tachymètre ne répond pas : on monte d'un cran.
    RpmGuard,
    /// Consigne ramenée dans `[min_pwm, max_pwm]`.
    Clamp,
    /// Montée préventive liée à la charge CPU.
    Anticipation,
}

impl Reason {
    /// Code stable, utilisé dans la télémétrie atomique (affichage/moniteur).
    pub fn code(&self) -> u8 {
        match self {
            Reason::Steady => 0,
            Reason::Up => 1,
            Reason::Down => 2,
            Reason::Emergency => 3,
            Reason::Panic => 4,
            Reason::Kick => 5,
            Reason::RpmGuard => 6,
            Reason::Clamp => 7,
            Reason::Anticipation => 8,
        }
    }

    pub fn label(&self) -> &'static str {
        match self {
            Reason::Steady => "stable",
            Reason::Up => "montée",
            Reason::Down => "descente",
            Reason::Emergency => "urgence",
            Reason::Panic => "panique",
            Reason::Kick => "démarrage",
            Reason::RpmGuard => "tachy-muet",
            Reason::Clamp => "borné",
            Reason::Anticipation => "anticipation",
        }
    }
}

/// Décode un code de [`Reason`] (symétrique de [`Reason::code`]).
pub fn reason_from_code(code: u8) -> Reason {
    match code {
        1 => Reason::Up,
        2 => Reason::Down,
        3 => Reason::Emergency,
        4 => Reason::Panic,
        5 => Reason::Kick,
        6 => Reason::RpmGuard,
        7 => Reason::Clamp,
        8 => Reason::Anticipation,
        _ => Reason::Steady,
    }
}

/// Politique de régulation d'un ventilateur (immuable pendant l'exécution).
#[derive(Clone, Debug)]
pub struct Policy {
    pub fan_name: String,
    pub curve: Curve,
    /// Indices des capteurs retenus (dans [`crate::sensors::SensorSet::all`]).
    pub sensors: Vec<usize>,
    pub smoothing_s: f32,
    pub anticipation_s: f32,
    pub offset_c: f32,
    pub min_pwm: u8,
    pub max_pwm: u8,
    pub emergency_c: f32,
    pub panic_c: f32,
    pub kick_pwm: u8,
    pub kick_ms: u64,
    pub limits: StepLimits,
    pub rpm_guard: bool,
    pub load_anticipation: bool,
}

impl Policy {
    /// Construit la politique d'un ventilateur.
    pub fn build(fan: &ResolvedFan, sensors: Vec<usize>, load_anticipation: bool) -> Self {
        let cfg = &fan.cfg;
        Self {
            fan_name: cfg.name.clone(),
            curve: fan.curve.clone(),
            sensors,
            smoothing_s: cfg.smoothing_s,
            anticipation_s: cfg.anticipation_s,
            offset_c: cfg.temp_offset_c,
            min_pwm: cfg.min_pwm,
            max_pwm: cfg.max_pwm,
            emergency_c: cfg.emergency_c,
            panic_c: cfg.panic_c,
            kick_pwm: cfg.kick_pwm,
            kick_ms: cfg.kick_ms,
            limits: StepLimits {
                max_step_up: cfg.max_step_up,
                max_step_down: cfg.max_step_down,
                min_dwell_ms: cfg.min_dwell_ms,
            },
            rpm_guard: cfg.rpm_guard,
            load_anticipation,
        }
    }

    /// Empreinte de la politique : deux ventilateurs qui partagent la même
    /// empreinte peuvent être pilotés par un seul thread (moins de réveils, moins
    /// de dérives entre actionneurs).
    pub fn group_key(&self) -> String {
        format!(
            "{}|{:?}|{:?}|{}|{}|{}|{}|{}|{}|{}|{:?}|{}|{}",
            self.curve.name,
            self.sensors,
            self.curve.levels,
            self.smoothing_s,
            self.anticipation_s,
            self.offset_c,
            self.min_pwm,
            self.max_pwm,
            self.emergency_c,
            self.panic_c,
            self.limits,
            self.rpm_guard,
            self.load_anticipation
        )
    }
}

/// Lissage exponentiel + estimation de pente, avec anticipation.
///
/// `tau_s` est la constante de temps du filtre (plus grand = plus doux).
/// L'anticipation ajoute `pente * anticipation_s` (bornée) quand la température
/// monte : on compense le délai de réaction de l'EC et de l'inertie thermique.
/// La descente n'est jamais anticipée (on ne refroidit pas « en avance »).
#[derive(Clone, Debug, Default)]
pub struct TempTracker {
    value: Option<f32>,
    slope: f32,
    tau_s: f32,
    anticipation_s: f32,
}

impl TempTracker {
    pub fn new(tau_s: f32, anticipation_s: f32) -> Self {
        Self {
            value: None,
            slope: 0.0,
            tau_s: tau_s.max(0.0),
            anticipation_s: anticipation_s.max(0.0),
        }
    }

    pub fn smoothed(&self) -> Option<f32> {
        self.value
    }

    pub fn slope(&self) -> f32 {
        self.slope
    }

    /// Met à jour le filtre et renvoie la température « effective » (°C) utilisée
    /// pour lire la courbe.
    pub fn update(&mut self, raw: f32, dt_s: f32) -> f32 {
        let dt = dt_s.clamp(0.05, 15.0);
        let previous = self.value;
        let value = match previous {
            None => raw,
            Some(prev) => {
                if self.tau_s <= 0.01 {
                    raw
                } else {
                    // Constante de temps indépendante de la période d'échantillonnage.
                    let alpha = 1.0 - (-dt / self.tau_s).exp();
                    prev + alpha * (raw - prev)
                }
            }
        };
        let instant_slope = previous.map(|p| (value - p) / dt).unwrap_or(0.0);
        // Moyenne glissante de la pente : évite les pics d'anticipation.
        self.slope = 0.6 * self.slope + 0.4 * instant_slope;
        self.value = Some(value);
        let anticipation = (self.slope.max(0.0) * self.anticipation_s).clamp(0.0, 6.0);
        value + anticipation
    }
}

/// Consigne calculée pour un cycle.
#[derive(Clone, Copy, Debug)]
pub struct Target {
    pub pwm: u8,
    pub index: usize,
    pub temp_effective: f32,
    pub temp_raw: f32,
    pub reason: Reason,
}

/// État mutable d'un ventilateur entre deux cycles.
#[derive(Clone, Debug)]
pub struct Runtime {
    pub tracker: TempTracker,
    pub state: CurveState,
    /// Dernière consigne décidée (sert à détecter un redémarrage depuis l'arrêt).
    pub last_target_pwm: Option<u8>,
    /// Dernière consigne réellement écrite dans le matériel (anti-écriture inutile).
    pub last_written_pwm: Option<u8>,
    pub kick_until_ms: u64,
    pub zero_rpm_streak: u32,
    pub consecutive_errors: u32,
    pub last_sample_ms: Option<u64>,
}

impl Runtime {
    pub fn new(policy: &Policy) -> Self {
        Self {
            tracker: TempTracker::new(policy.smoothing_s, policy.anticipation_s),
            state: CurveState::new(),
            last_target_pwm: None,
            last_written_pwm: None,
            kick_until_ms: 0,
            zero_rpm_streak: 0,
            consecutive_errors: 0,
            last_sample_ms: None,
        }
    }
}

/// Fusionne les capteurs d'une politique : **maximum** des valeurs valides.
///
/// Le maximum est le choix sûr : on refroidit pour le composant le plus chaud.
/// Les valeurs aberrantes (hors `[-10, 150] °C`, NaN) sont ignorées, ce qui évite
/// qu'un capteur non initialisé à 0 °C ne coupe la ventilation.
pub fn fuse(policy: &Policy, temps: &[Option<f32>]) -> Option<f32> {
    let mut best: Option<f32> = None;
    for &index in &policy.sensors {
        let Some(Some(value)) = temps.get(index) else {
            continue;
        };
        if !value.is_finite() || *value < TEMP_MIN_VALID || *value > TEMP_MAX_VALID {
            continue;
        }
        best = Some(match best {
            Some(current) => current.max(*value),
            None => *value,
        });
    }
    best
}

/// Calcule la consigne PWM pour un cycle.
///
/// `raw_c` est la température fusionnée brute (°C), `rpm` le régime mesuré.
pub fn evaluate(
    policy: &Policy,
    runtime: &mut Runtime,
    raw_c: f32,
    now_ms: u64,
    load: Option<f32>,
    rpm: Option<u32>,
) -> Target {
    let dt = match runtime.last_sample_ms {
        Some(previous) => (now_ms.saturating_sub(previous) as f32 / 1000.0).clamp(0.05, 15.0),
        None => 1.0,
    };
    runtime.last_sample_ms = Some(now_ms);

    let temp = runtime.tracker.update(raw_c + policy.offset_c, dt);
    let max_index = policy.curve.len().saturating_sub(1);

    // 1. Garde-fous absolus : ils écrasent la courbe et les pentes.
    if temp >= policy.panic_c {
        runtime.state.index = max_index;
        runtime.state.changed_at_ms = now_ms;
        runtime.last_target_pwm = Some(policy.max_pwm);
        return Target {
            pwm: policy.max_pwm,
            index: max_index,
            temp_effective: temp,
            temp_raw: raw_c,
            reason: Reason::Panic,
        };
    }
    if temp >= policy.emergency_c {
        runtime.state.index = max_index;
        runtime.state.changed_at_ms = now_ms;
        runtime.last_target_pwm = Some(policy.max_pwm);
        return Target {
            pwm: policy.max_pwm,
            index: max_index,
            temp_effective: temp,
            temp_raw: raw_c,
            reason: Reason::Emergency,
        };
    }

    // 2. Courbe avec hystérésis, temps de résidence minimal et pentes bornées.
    let before = runtime.state.index;
    let changed = curve::advance(&policy.curve, &mut runtime.state, temp, now_ms, &policy.limits);
    let mut reason = if !changed {
        Reason::Steady
    } else if runtime.state.index > before {
        Reason::Up
    } else {
        Reason::Down
    };

    // 3. Anticipation par la charge : un cran d'avance si le CPU « pousse ».
    if policy.load_anticipation && runtime.state.index < max_index {
        if let Some(load) = load {
            if load > 0.70 && temp > 45.0 {
                runtime.state.index += 1;
                reason = Reason::Anticipation;
            }
        }
    }

    // 4. Bornes matérielles/logicielles.
    let mut pwm = policy.curve.pwm_at(runtime.state.index);
    let clamped = pwm.clamp(policy.min_pwm, policy.max_pwm);
    if clamped != pwm {
        pwm = clamped;
        if reason == Reason::Steady {
            reason = Reason::Clamp;
        }
    }

    // 5. Coup de fouet : uniquement si l'on repart d'un arrêt complet.
    if policy.kick_pwm > 0 && pwm < policy.kick_pwm {
        let was_stopped = runtime.last_target_pwm.map(|p| p == 0).unwrap_or(false);
        if was_stopped && now_ms >= runtime.kick_until_ms {
            runtime.kick_until_ms = now_ms.saturating_add(policy.kick_ms);
        }
        if now_ms < runtime.kick_until_ms {
            pwm = pwm.max(policy.kick_pwm).min(policy.max_pwm);
            reason = Reason::Kick;
        }
    }

    // 6. Garde tachymétrique : consigne haute mais ventilateur à l'arrêt.
    if policy.rpm_guard {
        match rpm {
            Some(0) if pwm >= 40 => runtime.zero_rpm_streak += 1,
            Some(_) => runtime.zero_rpm_streak = 0,
            None => {}
        }
        if runtime.zero_rpm_streak >= 3 {
            runtime.zero_rpm_streak = 0;
            runtime.state.index = (runtime.state.index + 1).min(max_index);
            pwm = pwm.saturating_add(curve::PWM_PER_LEVEL).min(policy.max_pwm);
            reason = Reason::RpmGuard;
        }
    }

    runtime.last_target_pwm = Some(pwm);
    Target {
        pwm,
        index: runtime.state.index,
        temp_effective: temp,
        temp_raw: raw_c,
        reason,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::FanCfg;
    use crate::curve::builtin;

    fn policy() -> Policy {
        let fan = ResolvedFan {
            cfg: FanCfg {
                name: "cpu".to_string(),
                smoothing_s: 0.0,      // pas de lissage : tests déterministes
                anticipation_s: 0.0,
                min_dwell_ms: 0,
                max_step_up: 0,
                max_step_down: 0,
                rpm_guard: false,
                kick_pwm: 0,
                ..FanCfg::default()
            },
            curve: builtin("balanced").expect("courbe"),
        };
        Policy::build(&fan, vec![0, 1], false)
    }

    #[test]
    fn fuse_takes_max_and_ignores_garbage() {
        let p = policy();
        let temps = vec![Some(50.0), Some(60.0)];
        assert_eq!(fuse(&p, &temps), Some(60.0));

        let temps = vec![Some(50.0), Some(0.0)];
        assert_eq!(fuse(&p, &temps), Some(50.0));

        let temps = vec![Some(50.0), Some(f32::NAN)];
        assert_eq!(fuse(&p, &temps), Some(50.0));

        let temps = vec![Some(50.0), None];
        assert_eq!(fuse(&p, &temps), Some(50.0));

        let temps = vec![None, None];
        assert_eq!(fuse(&p, &temps), None);
    }

    #[test]
    fn tracker_smooths_and_anticipates_rise() {
        let mut tracker = TempTracker::new(4.0, 3.0);
        let first = tracker.update(50.0, 1.0);
        assert_eq!(first, 50.0);
        // Un bond à 70 °C n'est suivi que partiellement...
        let second = tracker.update(70.0, 1.0);
        assert!(second > 50.0 && second < 70.0, "second={second}");
        // ...mais la pente positive ajoute de l'anticipation.
        assert!(tracker.slope() > 0.0);
    }

    #[test]
    fn evaluate_follows_curve() {
        let p = policy();
        let mut rt = Runtime::new(&p);
        let t = evaluate(&p, &mut rt, 40.0, 0, None, Some(1_000));
        assert_eq!(t.index, 0);
        assert_eq!(t.pwm, 0);
        assert_eq!(t.reason, Reason::Steady);

        let t = evaluate(&p, &mut rt, 63.0, 1_000, None, Some(4_000));
        assert_eq!(t.index, 3);
        assert_eq!(t.pwm, p.curve.pwm_at(3));
        assert_eq!(t.reason, Reason::Up);
    }

    #[test]
    fn panic_overrides_everything() {
        let p = policy();
        let mut rt = Runtime::new(&p);
        let t = evaluate(&p, &mut rt, 99.0, 0, None, Some(5_000));
        assert_eq!(t.reason, Reason::Panic);
        assert_eq!(t.pwm, p.max_pwm);
        assert_eq!(t.index, p.curve.len() - 1);
    }

    #[test]
    fn emergency_then_panic_ordering() {
        let mut p = policy();
        p.emergency_c = 92.0;
        p.panic_c = 97.0;
        let mut rt = Runtime::new(&p);
        let t = evaluate(&p, &mut rt, 93.0, 0, None, Some(5_000));
        assert_eq!(t.reason, Reason::Emergency);
        assert_eq!(t.pwm, p.max_pwm);
    }

    #[test]
    fn kick_only_from_stopped_state() {
        let mut p = policy();
        p.kick_pwm = 90;
        p.kick_ms = 4_000;
        let mut rt = Runtime::new(&p);
        // Démarrage : last_target_pwm est inconnu → pas de coup de fouet.
        let t = evaluate(&p, &mut rt, 40.0, 0, None, Some(1_000));
        assert_eq!(t.pwm, 0);
        // Cycle suivant, on était bien à l'arrêt → coup de fouet.
        let t = evaluate(&p, &mut rt, 40.0, 1_000, None, Some(1_000));
        assert_eq!(t.pwm, 90);
        assert_eq!(t.reason, Reason::Kick);
        // Après la fenêtre, retour à la consigne de courbe.
        let t = evaluate(&p, &mut rt, 40.0, 6_000, None, Some(1_000));
        assert_eq!(t.pwm, 0);
    }

    #[test]
    fn rpm_guard_bumps_duty_when_tachometer_is_silent() {
        let mut p = policy();
        p.rpm_guard = true;
        let mut rt = Runtime::new(&p);
        let mut last = None;
        // Il faut 3 cycles consécutifs muets pour déclencher le garde-fou.
        for cycle in 0..3u64 {
            let t = evaluate(&p, &mut rt, 70.0, cycle * 1_000, None, Some(0));
            last = Some(t);
        }
        let t = last.expect("un cycle");
        assert_eq!(t.reason, Reason::RpmGuard);
        assert!(t.pwm >= 40 + curve::PWM_PER_LEVEL);
    }

    #[test]
    fn min_and_max_pwm_are_respected() {
        let mut p = policy();
        p.min_pwm = 60;
        p.max_pwm = 120;
        let mut rt = Runtime::new(&p);
        let t = evaluate(&p, &mut rt, 30.0, 0, None, Some(900));
        assert_eq!(t.pwm, 60);
        let t = evaluate(&p, &mut rt, 95.0, 2_000, None, Some(5_000));
        assert_eq!(t.pwm, 120);
    }

    #[test]
    fn load_anticipation_adds_a_step() {
        let mut p = policy();
        p.load_anticipation = true;
        p.emergency_c = 200.0;
        p.panic_c = 210.0;
        let mut rt = Runtime::new(&p);
        let without = evaluate(&p, &mut rt, 57.0, 0, Some(0.1), Some(3_000));
        let mut rt2 = Runtime::new(&p);
        let with = evaluate(&p, &mut rt2, 57.0, 0, Some(0.95), Some(3_000));
        assert!(with.index > without.index);
        assert_eq!(with.reason, Reason::Anticipation);
    }

    #[test]
    fn group_key_is_stable_and_discriminating() {
        let a = policy();
        let b = policy();
        assert_eq!(a.group_key(), b.group_key());
        let mut c = policy();
        c.max_pwm = 200;
        assert_ne!(a.group_key(), c.group_key());
    }
}
