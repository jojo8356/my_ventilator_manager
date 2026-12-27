//! Superviseur : le seul module qui possède des threads.
//!
//! Architecture (un thread par groupe de ventilateurs qui partagent la même
//! politique, plus un thread d'échantillonnage) :
//!
//! ```text
//!  sampler ──► SharedState { températures, charge CPU, horodatage }
//!                      ▲                    │
//!                      │ (Condvar)          ▼
//!  actuator(fan A) ─────┴──────────────► controller::evaluate ──► backend (écriture)
//!  actuator(fan B) ─────┘
//! ```
//!
//! Garanties :
//! - **jamais de `unwrap()` dans un thread** : une erreur d'écriture est
//!   comptabilisée, journalisée avec parcimonie, et le thread continue ;
//! - **liveness** : le superviseur surveille l'échantillonneur (battement de
//!   cœur) et relance les actionneurs qui meurent (backoff exponentiel borné) ;
//! - **sortie propre** : `SIGINT`/`SIGTERM` posent un drapeau, les threads
//!   rendent la main au BIOS/EC, le watchdog matériel est désarmé ;
//! - **quarantaine** : trop d'échecs consécutifs → on ne pilote plus et on
//!   rend la main au firmware (le ventilo tourne « comme avant »).
//!
//! Découpage : `shared` (état partagé), `telemetry` (métriques), `plan`
//! (construction du plan), `devices_map`
//! (résolution des descripteurs), `options` (CLI), `restorer` (sortie),
//! `health` (watchdog/quarantaine), `startup` (journal), `sampler`
//! (échantillonnage), `actuator` + `actuator_loop` (régulation), `session`
//! (état d'une exécution), `run` (boucle principale).

mod actuator;
mod actuator_loop;
mod devices_map;
mod health;
mod options;
mod plan;
mod restorer;
mod run;
mod sampler;
mod session;
mod shared;
mod startup;
mod telemetry;

pub use options::RunOptions;
pub use plan::{Group, Plan};
pub use run::run;
pub(crate) use run::{restore_on_exit, watchdog_seconds};
/// État partagé et consigne manuelle : exposés publiquement pour que la
/// bibliothèque (et ses tests d'intégration) puissent construire un superviseur
/// simulé et vérifier ce que l'API a réellement écrit.
pub use shared::{manual_for, new_shared, set_manual, Manual, Sample, Shared, SharedState};
pub use telemetry::FanTel;

pub(crate) use actuator::{publish, wait_for_sample};
pub(crate) use actuator::{spawn_actuator, ActuatorContext};
pub(crate) use actuator_loop::actuator_main;
pub(crate) use devices_map::map_devices;
pub(crate) use health::{arm_watchdog, quarantaine};
pub(crate) use restorer::Restorer;
pub(crate) use sampler::spawn_sampler;
pub(crate) use session::Session;
pub(crate) use startup::log_startup;
pub(crate) use telemetry::log_stats;

#[cfg(test)]
mod manual_tests;
#[cfg(test)]
mod tests;
