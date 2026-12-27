//! Configuration TOML, valeurs par défaut et validation.
//!
//! Le fichier est lu dans `--config`, sinon `/etc/ventilator-manager/config.toml`,
//! sinon `$XDG_CONFIG_HOME/ventilator-manager/config.toml`, sinon les valeurs par
//! défaut intégrées. `--config baked` force la configuration compilée.
//!
//! Principe : **tout ce qui peut être vérifié sans matériel l'est ici**, une
//! fois, au démarrage, avec un message d'erreur précis. Le reste du programme
//! manipule ensuite des structures supposées cohérentes (`Config::validate`),
//! ce qui évite de disperser des `unwrap()` dans les threads.
//!
//! Découpage : `types` (types désérialisés et nombres tolérants), `fan`
//! (configuration d'un ventilateur et de sa courbe), `model` (vue agrégée),
//! `load` (lecture/parsing), `validate` (cohérence), `curves` (courbes
//! effectives, profils, résolution).

mod curves;
mod fan;
mod load;
mod model;
mod types;
mod validate;

pub use curves::balanced_levels;
pub use fan::{CurveCfg, FanCfg};
pub use model::{Config, ResolvedFan};
pub(crate) use types::de_f32;
pub use types::{BackendCfg, BackendKind, General, RawNum};

/// Configuration compilée dans le binaire (`--config baked`).
pub const BUILTIN_TOML: &str = include_str!("../../config/ventilator-manager.toml");

/// Emplacement du fichier de configuration système.
pub const SYSTEM_CONFIG: &str = "/etc/ventilator-manager/config.toml";

#[cfg(test)]
mod tests;
