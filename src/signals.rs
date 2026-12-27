//! Gestion minimale de SIGINT/SIGTERM sans dépendance externe.
//!
//! Pourquoi ne pas utiliser `ctrlc`/`signal-hook` ? Parce que 20 lignes suffisent
//! et que cela évite une dépendance de plus à auditer pour un démon qui tourne en
//! root. Le handler ne fait *que* positionner un `AtomicBool` (opération
//! async-signal-safe), la boucle principale s'occupe du reste : arrêt propre des
//! threads puis remise du ventilateur en mode automatique BIOS/EC.

use std::sync::atomic::{AtomicBool, Ordering};

const SIGINT: i32 = 2;
const SIGTERM: i32 = 15;

static STOP: AtomicBool = AtomicBool::new(false);

extern "C" {
    fn signal(sig: i32, handler: extern "C" fn(i32)) -> usize;
}

extern "C" fn on_signal(_sig: i32) {
    STOP.store(true, Ordering::SeqCst);
}

/// Installe les handlers SIGINT et SIGTERM. Idempotent.
///
/// Seule dérogation à `#![deny(unsafe_code)]` avec [`crate::util::is_root`] : le
/// handler ne fait que `store` d'un `AtomicBool`, opération async-signal-safe,
/// sans allocation ni verrou (un verrou dans un handler de signal provoquerait un
/// interblocage).
#[allow(unsafe_code)]
pub fn install() {
    // Les erreurs de `signal(2)` sont improbables ; on ignore volontairement le
    // code retour, l'arrêt restant possible par SIGKILL (le watchdog du noyau
    // reprend alors la main, voir docs/architecture.md).
    unsafe {
        signal(SIGINT, on_signal);
        signal(SIGTERM, on_signal);
    }
}

/// Demande un arrêt propre (utilisé par l'API, `POST /stop`).
pub fn request_stop() {
    STOP.store(true, Ordering::SeqCst);
}

/// Vrai si un signal d'arrêt a été reçu.
pub fn stop_requested() -> bool {
    STOP.load(Ordering::SeqCst)
}

/// Réinitialise le drapeau (utile pour les tests et pour un redémarrage interne).
pub fn reset() {
    STOP.store(false, Ordering::SeqCst);
}
