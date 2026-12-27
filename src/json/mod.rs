//! JSON minimal : écriture (logs, API) et lecture de corps de requête plats.
//!
//! Deux usages, un seul module :
//! * **écriture** — [`Json`] construit des documents ordonnés, encodés en une
//!   ligne compacte : c'est le format de `--log-format json` et des réponses de
//!   l'API HTTP interne ;
//! * **lecture** — [`Fields`] analyse un objet plat (`{"mode":"manual"}`) ou un
//!   formulaire (`mode=manual`) reçu par l'API.
//!
//! Aucune dépendance externe : le binaire reste auditable et se compile avec la
//! même liste de crates qu'avant (`serde`/`toml` restent réservés au fichier de
//! configuration, où l'imbrication est réelle).
//!
//! Découpage : `value` (valeurs et encodage), `convert` (conversions `From`),
//! `fields` (accès typé aux champs), `parse` (analyseur), `form` (formulaires et
//! `%XX`).

mod convert;
mod fields;
mod form;
mod parse;
mod value;

pub use fields::{Fields, Scalar};
pub use form::{from_body, parse_form, percent_decode};
pub use value::{quoted, Json};

#[cfg(test)]
mod security_tests;
#[cfg(test)]
mod tests;
