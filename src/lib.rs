//! `ventilator-manager` — gestion intelligente des ventilateurs sous Linux
//! (ThinkPad et matériel `hwmon`).
//!
//! Le crate expose deux choses :
//! * le **binaire** `ventilator-manager` (régulation, diagnostic, calibration) ;
//! * une **bibliothèque** (`ventilator_manager`) documentée, qui permet
//!   d'embarquer la régulation, de relire une configuration ou de piloter l'API
//!   interne depuis un autre programme Rust, et de tester le tout de l'extérieur
//!   (voir `tests/`).
//!
//! | module | rôle |
//! |---|---|
//! | [`cli`] | définition des arguments (clap) |
//! | [`api`] | API interne HTTP/JSON (axum) : pilotage et lecture sans Rust |
//! | [`json`] | encodage/décodage JSON minimal (logs, API) |
//! | [`logging`] | journal texte ou JSON, tampon circulaire pour `GET /logs` |
//! | [`commands`] | implémentation des sous-commandes |
//! | [`config`] | lecture/validation du TOML, courbes, profils |
//! | [`sensors`] | découverte et lecture des capteurs de température |
//! | [`devices`] | détection des ventilateurs, descripteurs réouvrables |
//! | [`backend`] | E/S matérielles (`thinkpad_acpi`, `hwmon`, simulation) |
//! | [`curve`] | courbes, hystérésis, pentes |
//! | [`controller`] | fusion/lissage/anticipation → consigne PWM (logique pure) |
//! | [`supervisor`] | threads, supervision, arrêt propre, watchdog |
//! | [`monitor`] | affichage temps réel en lecture seule |
//! | [`calibrate`] | mesure consigne → régime |
//! | [`mock`] | monde simulé (tests et `--simulate`) |
//! | [`signals`] | SIGINT/SIGTERM → arrêt propre |
//! | [`util`] | sysfs/procfs, verrous tolérants, conversions |
//!
//! Tout ce qui touche au matériel est dans `backend` + `util` ; tout ce qui décide
//! est dans `curve` + `controller` (sans E/S, donc testable).
//!
//! # Invariants de sûreté
//!
//! * `unsafe` est interdit à l'échelle du crate ; les deux appels système
//!   nécessaires (`geteuid`, `signal`) portent une dérogation explicite et
//!   localisée : [`util::is_root`] et [`signals::install`].
//! * Aucun `unwrap()` dans un thread de régulation : une erreur d'écriture est
//!   comptabilisée puis rejouée au cycle suivant.
//! * Le ventilateur est rendu au BIOS/EC à l'arrêt, y compris sur panique
//!   (`supervisor::Restorer`) ; en dernier recours le watchdog `thinkpad_acpi`
//!   reprend la main.

// Quelques accesseurs publics forment une API volontairement complète (tests,
// extensions futures) sans être tous utilisés par le binaire.
#![allow(dead_code)]
#![deny(unsafe_code)]

pub mod api;
pub mod backend;
pub mod calibrate;
pub mod cli;
pub mod commands;
pub mod config;
pub mod controller;
pub mod curve;
pub mod devices;
pub mod json;
pub mod logging;
pub mod mock;
pub mod monitor;
pub mod sensors;
pub mod signals;
pub mod supervisor;
pub mod util;
