//! Journalisation : texte ou JSON, filtrée par `RUST_LOG`, doublée d'un tampon.
//!
//! Le filtrage reste celui d'`env_logger` (`-q`, `-v`, `RUST_LOG=…`) : seul le
//! **format** change.
//!
//! * `--log-format text` (défaut) — une ligne compacte, lisible dans un
//!   terminal ou sous `journalctl` ;
//! * `--log-format json` — un objet JSON par ligne
//!   (`{"ts":…,"level":…,"target":…,"msg":…,"uptime_ms":…}`), directement
//!   exploitable par Loki, Elastic, Vector, `jq`, ou n'importe quel langage.
//!
//! Quelle que soit la sortie, chaque ligne qui passe le filtre est aussi
//! recopiée dans un tampon circulaire ([`buffer`]) exposé par `GET /logs` :
//! c'est ce qui permet à un autre programme de lire les logs **sans** accéder au
//! journal systemd ni aux privilèges root.
//!
//! Exemples :
//!
//! ```text
//! ventilator-manager run --log-format json 2>&1 | jq -r 'select(.level=="warn") | .msg'
//! RUST_LOG=debug ventilator-manager monitor --log-format json   # tout en JSON
//! ```

mod buffer;
mod format;

use std::io::Write;
use std::time::{Instant, SystemTime};

pub use buffer::{LogLine, CAPACITY};
pub use format::{
    iso8601, json_line, level_name, level_rank, rank_from_name, sanitise, short_target, text_line,
    LogFormat,
};

/// Installe le journal : niveau par défaut selon `-q`/`-v`, format demandé.
pub fn init(format: LogFormat, quiet: bool, verbose: u8) {
    let default_level = if quiet {
        "error"
    } else {
        match verbose {
            0 => "info",
            1 => "debug",
            _ => "trace",
        }
    };

    let start = Instant::now();
    // RUST_LOG reste prioritaire : pratique pour cibler un module.
    let env = env_logger::Env::default().default_filter_or(default_level);
    let mut builder = env_logger::Builder::from_env(env);
    builder.format(move |buf, record| {
        let at = SystemTime::now();
        let uptime_ms = start.elapsed().as_millis() as u64;
        let message = record.args().to_string();
        buffer::push(record.level(), record.target(), &message, at, uptime_ms);
        let line = match format {
            LogFormat::Json => {
                format::json_line(record.level(), record.target(), &message, at, uptime_ms)
            }
            LogFormat::Text => format::text_line(record.level(), record.target(), &message, at),
        };
        writeln!(buf, "{line}")
    });
    builder.init();
}

/// Ajoute une ligne au tampon circulaire sans passer par le logger.
///
/// Utile quand un autre composant (un test, une bibliothèque embarquée) veut
/// exposer une information dans `GET /logs` alors que le logger global n'est pas
/// installé : un seul point d'entrée, le même tampon.
pub fn push(level: log::Level, target: &str, message: &str) {
    buffer::push(level, target, message, SystemTime::now(), 0);
}

/// Les dernières lignes de journal, les plus récentes en tête.
pub fn recent(limit: usize, min_level: u8) -> Vec<LogLine> {
    buffer::recent(limit, min_level)
}

/// Nombre de lignes actuellement en tampon.
pub fn buffered() -> usize {
    buffer::len()
}

#[cfg(test)]
mod tests;
