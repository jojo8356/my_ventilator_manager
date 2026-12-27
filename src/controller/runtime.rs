//! État mutable d'un ventilateur entre deux cycles, et consigne calculée.
use super::*;
use crate::curve::CurveState;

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
    /// Guetteur de yo-yo : la consigne change-t-elle de sens plus vite que
    /// l'inertie thermique ne peut répondre ?
    pub oscillation: OscillationWatch,
    /// Mesure de l'amplitude du yo-yo, pour proposer une bande plus large.
    pub swing: SwingWatch,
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
            oscillation: OscillationWatch::new(),
            swing: SwingWatch::new(),
        }
    }
}
