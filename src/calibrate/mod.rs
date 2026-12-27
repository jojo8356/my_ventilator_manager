//! Calibration automatique : trouver, pour cette machine, la courbe crans → tr/min.
//!
//! Méthode (inspirée de `thinkfan -c` mais non destructive) :
//! 1. on force successivement `level 0..7` via `/proc/acpi/ibm/fan` ;
//! 2. on attend `--dwell` secondes (l'EC est lent : plusieurs secondes à deux
//!    minutes selon la machine) ;
//! 3. on relève le tr/min **trois fois** et on garde le maximum : l'EC arrondit
//!    vers le bas, et un ventilo qui démarre doucement donne une fausse lecture ;
//! 4. on rend la main au firmware (`level auto`) à la fin.
//!
//! Attention : certains crans voisins sont **identiques** (0/1, 4/5) — c'est
//! normal, l'EC n'expose que 8 paliers.
//!
//! Découpage : `run` (déroulé), `suggest` (analyse).

mod run;
mod suggest;

pub use run::{run, CalibrateOptions};
pub(crate) use run::cpu_temp;
pub(crate) use suggest::{sanitize, suggest_levels};

#[cfg(test)]
mod tests;
