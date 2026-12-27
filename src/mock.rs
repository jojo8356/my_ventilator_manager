//! Monde simulé : capteurs + ventilateur virtuels régis par un modèle thermique
//! du premier ordre.
//!
//! But : pouvoir essayer le démon, les courbes, l'hystérésis et la supervision
//! **sans root et sans toucher au matériel** (`--simulate`), et disposer d'un
//! banc d'essai reproductible pour les tests.
//!
//! Modèle :
//! - la charge suit une sinusoïde lente + des pics périodiques (simulation d'une
//!   compilation qui démarre toutes les 60 s) ;
//! - la température monte vers une cible qui dépend de la charge et du
//!   refroidissement effectif (donc du PWM) avec une constante de temps ~8 s ;
//! - le régime suit le PWM avec une constante de temps ~2,5 s et un seuil de
//!   décrochage (le ventilateur ne tourne pas sous PWM 16/255).

use std::sync::{Mutex, OnceLock};

use crate::sensors::MockKind;

#[derive(Debug)]
struct MockWorld {
    pwm: f32,
    rpm: f32,
    temp_c: f32,
    load: f32,
    ambient_c: f32,
    auto: bool,
}

fn world() -> &'static Mutex<MockWorld> {
    static WORLD: OnceLock<Mutex<MockWorld>> = OnceLock::new();
    WORLD.get_or_init(|| {
        Mutex::new(MockWorld {
            pwm: 90.0,
            rpm: 2_400.0,
            temp_c: 46.0,
            load: 0.15,
            ambient_c: 24.0,
            auto: true,
        })
    })
}

fn lock() -> std::sync::MutexGuard<'static, MockWorld> {
    match world().lock() {
        Ok(g) => g,
        Err(poisoned) => poisoned.into_inner(),
    }
}

/// Consigne PWM appliquée au ventilateur virtuel.
pub fn set_pwm(pwm: u8) {
    let mut w = lock();
    w.pwm = f32::from(pwm);
    w.auto = false;
}

/// Repasse le ventilateur virtuel en mode automatique (température → régime).
pub fn set_auto() {
    let mut w = lock();
    w.auto = true;
    w.pwm = 73.0;
}

/// Mode « plein régime » (équivalent `level full-speed`).
pub fn set_full_speed() {
    let mut w = lock();
    w.auto = false;
    w.pwm = 255.0;
}

/// Régime instantané du ventilateur virtuel.
pub fn rpm() -> u32 {
    lock().rpm.round() as u32
}

/// Température CPU simulée en °C.
pub fn temp_c(kind: MockKind) -> f32 {
    let w = lock();
    match kind {
        MockKind::Cpu => w.temp_c,
        // La carte chauffe moins et a sa propre dynamique.
        MockKind::Board => w.temp_c - 7.0,
    }
}

/// Charge CPU simulée 0.0..=1.0.
pub fn load() -> f32 {
    lock().load
}

/// Mode automatique ou manuel.
pub fn is_auto() -> bool {
    lock().auto
}

/// Avance le modèle physique de `dt` secondes. `t` est le temps écoulé depuis le
/// début de la simulation (secondes) et sert à scénariser la charge.
pub fn advance(dt: f32, t: f32) {
    if dt <= 0.0 {
        return;
    }
    let dt = dt.min(5.0);
    let mut w = lock();

    // Scénario de charge : sinusoïde + créneau « compilation » toutes les 60 s.
    let wave = 0.18 + 0.22 * (0.4 * t).sin().abs();
    let burst = if (t % 60.0) < 12.0 { 0.55 } else { 0.0 };
    let target_load = (wave + burst).min(1.0);
    w.load += (target_load - w.load) * (dt / 3.0).min(1.0);

    if w.auto {
        // Le BIOS/EC viserait ~50-75 % de PWM à ces températures : on l'imite
        // grossièrement pour que le mode « auto » ne soit pas caricatural.
        let target_pwm = 40.0 + (w.temp_c - 45.0) * 6.0;
        w.pwm += (target_pwm.clamp(0.0, 255.0) - w.pwm) * (dt / 6.0).min(1.0);
    }

    // Régime : seuil de décrochage sous PWM ~16.
    let target_rpm = if w.pwm < 16.0 {
        0.0
    } else {
        900.0 + w.pwm * 12.6
    };
    w.rpm += (target_rpm - w.rpm) * (dt / 2.5).min(1.0);

    // Bilan thermique : apport proportionnel à la charge, refroidissement
    // proportionnel au régime, fuite passive vers l'ambiante.
    let heat_in = 6.0 + w.load * 62.0;
    let cooling = 0.35 + (w.rpm / 4200.0) * 0.95;
    let target_temp = w.ambient_c + heat_in * (1.0 - cooling.min(0.92));
    w.temp_c += (target_temp - w.temp_c) * (dt / 8.0).min(1.0);
    w.temp_c = w.temp_c.clamp(w.ambient_c, 99.0);
}

/// Remet le monde simulé dans son état initial.
pub fn reset() {
    let mut w = lock();
    w.pwm = 90.0;
    w.rpm = 2_400.0;
    w.temp_c = 46.0;
    w.load = 0.15;
    w.auto = true;
}

/// Verrou de test : le monde simulé est **global au processus**, donc tout test
/// qui le pilote doit le tenir — sinon l'un met `PWM 255` pendant que l'autre
/// attend l'arrêt du ventilateur. Exposé au crate pour que les tests des
/// backends le partagent, comme `BUFFER_LOCK` pour le tampon de journal.
#[cfg(test)]
pub(crate) fn test_guard() -> std::sync::MutexGuard<'static, ()> {
    static LOCK: Mutex<()> = Mutex::new(());
    match LOCK.lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fan_spins_with_pwm_and_cools() {
        let _guard = test_guard();
        reset();
        set_pwm(255);
        for step in 0..40 {
            advance(0.5, step as f32 * 0.5);
        }
        let hot_fan_rpm = rpm();
        assert!(hot_fan_rpm > 3_000, "rpm={hot_fan_rpm}");
        let cold = temp_c(MockKind::Cpu);

        set_pwm(20);
        for step in 0..200 {
            advance(0.5, 20.0 + step as f32 * 0.5);
        }
        assert!(
            temp_c(MockKind::Cpu) > cold,
            "le ventilateur lent doit chauffer"
        );
    }

    #[test]
    fn fan_stops_below_stall_pwm() {
        let _guard = test_guard();
        reset();
        set_pwm(0);
        for step in 0..40 {
            advance(0.5, step as f32 * 0.5);
        }
        assert_eq!(rpm(), 0);
    }
}
