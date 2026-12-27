//! État exposé à l'API : uniquement des `Arc` partagés avec le superviseur.
//!
//! Aucune donnée n'est recopiée : l'API lit la même télémétrie que le moniteur
//! et écrit dans le même état partagé que les actionneurs. Elle ne peut donc pas
//! afficher autre chose que ce que la régulation fait réellement — et il n'y a
//! pas de second état à garder cohérent.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Instant;

use anyhow::{Result, bail};

use crate::config::Config;
use crate::controller::Policy;
use crate::devices::DeviceSpec;
use crate::sensors::SensorSet;
use crate::supervisor::{FanTel, Group, Plan, Shared};

/// Contexte partagé entre le serveur HTTP et le reste du programme.
pub struct ApiState {
    pub shared: Shared,
    pub tel: Arc<Vec<FanTel>>,
    pub policies: Arc<Vec<Policy>>,
    pub specs: Arc<Vec<DeviceSpec>>,
    pub config: Arc<Config>,
    pub sensors: Arc<SensorSet>,
    /// Groupes de threads décidés par `Plan::build`.
    pub groups: Arc<Vec<Group>>,
    /// `--dry-run`, modifiable à chaud par `POST /dry-run`.
    pub dry_run: Arc<AtomicBool>,
    pub simulate: bool,
    pub start: Instant,
    pub version: &'static str,
    /// Jeton exigé dès qu'un jeton est configuré (voir [`super::auth`]).
    pub token: Option<String>,
}

impl ApiState {
    /// Construit le contexte à partir du plan déjà validé : aucune donnée n'est
    /// recalculée, l'API montre exactement ce que la régulation utilise.
    pub fn from_plan(
        shared: Shared,
        tel: Arc<Vec<FanTel>>,
        plan: &Plan,
        dry_run: Arc<AtomicBool>,
        start: Instant,
        token: Option<String>,
    ) -> Self {
        Self {
            shared,
            tel,
            policies: Arc::new(plan.policies.clone()),
            specs: Arc::new(plan.specs.clone()),
            config: Arc::new(plan.config.clone()),
            sensors: plan.sensors.clone(),
            groups: Arc::new(plan.groups.clone()),
            dry_run,
            simulate: plan.simulate,
            start,
            version: env!("CARGO_PKG_VERSION"),
            token,
        }
    }

    /// Millisecondes écoulées depuis le démarrage (même base que `Sample::at_ms`).
    pub fn uptime_ms(&self) -> u64 {
        self.start.elapsed().as_millis() as u64
    }

    pub fn fan_count(&self) -> usize {
        self.policies.len()
    }

    pub fn dry_run(&self) -> bool {
        self.dry_run.load(Ordering::Relaxed)
    }

    pub fn set_dry_run(&self, value: bool) -> bool {
        self.dry_run.store(value, Ordering::Relaxed);
        self.dry_run()
    }

    /// Traduit `all`, un indice (`0`) ou un nom (`cpu`, `thinkpad:pwm1`) en
    /// indices de ventilateurs.
    ///
    /// Le sélecteur vient de l'extérieur : il ne sert **jamais** à construire un
    /// chemin de fichier, seulement à comparer des noms connus. Une entrée
    /// hostile (`../../etc/passwd`, `%00`, 10 000 caractères) ne peut donc que
    /// produire une erreur 404.
    pub fn resolve_fans(&self, selector: &str) -> Result<Vec<usize>> {
        let selector = selector.trim();
        if selector.is_empty() || selector.eq_ignore_ascii_case("all") || selector == "*" {
            return Ok((0..self.fan_count()).collect());
        }
        if let Ok(index) = selector.parse::<usize>() {
            if index < self.fan_count() {
                return Ok(vec![index]);
            }
            bail!(
                "ventilateur {index} inexistant (0..{})",
                self.fan_count().saturating_sub(1)
            );
        }
        let mut matched = Vec::new();
        for index in 0..self.fan_count() {
            let name = &self.policies[index].fan_name;
            let id = self.specs[index].id();
            if name.eq_ignore_ascii_case(selector) || id.eq_ignore_ascii_case(selector) {
                matched.push(index);
            }
        }
        if matched.is_empty() {
            let names: Vec<String> = (0..self.fan_count())
                .map(|index| self.policies[index].fan_name.clone())
                .collect();
            bail!(
                "ventilateur « {} » inconnu (disponibles : {})",
                super::limits::clipped(selector),
                names.join(", ")
            );
        }
        Ok(matched)
    }
}
