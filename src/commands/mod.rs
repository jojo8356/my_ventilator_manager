//! Implémentation des sous-commandes (une par fichier).
//!
//! Chaque commande suit le même contrat : elle reçoit `&Cli`, ne fait que ce que
//! son nom annonce, et renvoie un [`std::process::ExitCode`] — `0` succès,
//! `1` échec, `2` avertissement (matériel présent mais partiellement
//! utilisable). Toute erreur remonte en `anyhow::Result` et est journalisée une
//! seule fois par `main`.
//!
//! Découpage : `dispatch` (aiguillage + helpers communs), `common`
//! (`discover_sensors`, `load_config`), puis une commande par fichier : `list`,
//! `check`, `monitor`, `run`, `calibrate`, `restore`, `gen_config`.

mod calibrate;
mod check;
mod common;
mod dispatch;
mod gen_config;
mod list;
mod monitor;
mod restore;
mod run;

// Modules du crate utilisés par les sous-commandes (accessibles via `use super::*`).
pub(crate) use crate::{devices, signals, util};

pub(crate) use calibrate::cmd_calibrate;
pub(crate) use check::cmd_check;
pub(crate) use common::{discover_sensors, load_config};
pub(crate) use dispatch::dispatch;
pub(crate) use gen_config::cmd_gen_config;
pub(crate) use list::cmd_list;
pub(crate) use monitor::cmd_monitor;
pub(crate) use restore::cmd_restore;
pub(crate) use run::cmd_run;
