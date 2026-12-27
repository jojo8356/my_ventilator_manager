//! Tampon circulaire des dernières lignes de journal.
//!
//! Le démon tourne sous systemd : les logs partent dans le journal, pas dans un
//! fichier. Pour qu'un autre programme puisse les lire sans `journalctl` ni
//! privilège particulier, les dernières lignes sont conservées en mémoire et
//! servies par `GET /logs` (JSON). Le tampon ne bloque jamais l'écriture : si le
//! verrou est pris, la ligne est simplement perdue pour l'API.

use std::collections::VecDeque;
use std::sync::{Mutex, OnceLock};
use std::time::SystemTime;

use log::Level;

use super::format::{self, level_name, level_rank};

/// Nombre de lignes conservées (≈ 300 Kio au pire).
pub const CAPACITY: usize = 2000;

/// Une ligne de journal, telle que servie par l'API.
#[derive(Clone, Debug)]
pub struct LogLine {
    /// Rang du niveau : 1 = erreur … 5 = trace.
    pub level: u8,
    /// Nom du niveau (`error`, `warn`, `info`, `debug`, `trace`).
    pub level_name: &'static str,
    /// Horodatage ISO-8601 UTC.
    pub ts: String,
    /// Millisecondes depuis le démarrage du processus.
    pub uptime_ms: u64,
    /// Module émetteur, sans le préfixe de crate.
    pub target: String,
    /// Message déjà formaté.
    pub message: String,
}

static BUFFER: OnceLock<Mutex<VecDeque<LogLine>>> = OnceLock::new();

fn buffer() -> &'static Mutex<VecDeque<LogLine>> {
    BUFFER.get_or_init(|| Mutex::new(VecDeque::with_capacity(CAPACITY)))
}

/// Ajoute une ligne (les plus anciennes sont écrasées au-delà de [`CAPACITY`]).
pub fn push(level: Level, target: &str, message: &str, at: SystemTime, uptime_ms: u64) {
    let line = LogLine {
        level: level_rank(level),
        level_name: level_name(level),
        ts: format::iso8601(at),
        uptime_ms,
        target: format::short_target(target).to_string(),
        message: message.to_string(),
    };
    if let Ok(mut queue) = buffer().lock() {
        while queue.len() >= CAPACITY {
            queue.pop_front();
        }
        queue.push_back(line);
    }
}

/// Les `limit` dernières lignes dont le niveau est au moins aussi grave que
/// `min_level` (1 = erreur … 5 = trace). Les plus récentes sont en tête.
pub fn recent(limit: usize, min_level: u8) -> Vec<LogLine> {
    let mut out = Vec::new();
    if let Ok(queue) = buffer().lock() {
        for line in queue.iter().rev() {
            if line.level > min_level {
                continue;
            }
            out.push(line.clone());
            if out.len() >= limit {
                break;
            }
        }
    }
    out
}

/// Nombre de lignes actuellement conservées.
pub fn len() -> usize {
    buffer().lock().map(|queue| queue.len()).unwrap_or(0)
}

/// Vide le tampon (tests, ou après un changement de configuration).
pub fn clear() {
    if let Ok(mut queue) = buffer().lock() {
        queue.clear();
    }
}
