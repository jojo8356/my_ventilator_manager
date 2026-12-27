//! État exposé à l'API : uniquement des `Arc` partagés avec le superviseur.
//!
//! Aucune donnée n'est recopiée : l'API lit la même télémétrie que le moniteur
//! et écrit dans le même état partagé que les actionneurs. Elle ne peut donc pas
//! afficher autre chose que ce que la régulation fait réellement.

use std::net::{IpAddr, SocketAddr};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Instant;

use anyhow::{bail, Result};

use super::http::Request;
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
    /// Jeton exigé dès que l'API écoute au-delà du loopback.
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
                "ventilateur « {selector} » inconnu (disponibles : {})",
                names.join(", ")
            );
        }
        Ok(matched)
    }

    /// Un jeton est-il requis, et la requête en fournit-elle un valide ?
    ///
    /// Sans jeton configuré, seules les connexions locales sont acceptées : le
    /// serveur refuse déjà de démarrer sur une adresse non locale dans ce cas,
    /// mais on revérifie ici (défense en profondeur, et cas du NAT/proxy).
    pub fn authorized(&self, request: &Request, remote: SocketAddr) -> bool {
        match &self.token {
            None => is_local(remote),
            Some(expected) => {
                let provided = request
                    .header("x-api-token")
                    .map(|value| value.to_string())
                    .or_else(|| {
                        request
                            .header("authorization")
                            .and_then(|value| value.strip_prefix("Bearer "))
                            .map(|value| value.trim().to_string())
                    });
                match provided {
                    Some(given) => constant_time_eq(given.as_bytes(), expected.as_bytes()),
                    None => false,
                }
            }
        }
    }
}

/// Vrai si la connexion vient de la machine elle-même.
///
/// On couvre `127.0.0.0/8`, `::1` et les adresses IPv4 mappées en IPv6
/// (`::ffff:127.0.0.1`), que le noyau peut renvoyer selon la famille écoutée.
pub fn is_local(addr: SocketAddr) -> bool {
    match addr.ip() {
        IpAddr::V4(ip) => ip.is_loopback(),
        IpAddr::V6(ip) => {
            ip.is_loopback()
                || ip
                    .to_ipv4_mapped()
                    .map(|mapped| mapped.is_loopback())
                    .unwrap_or(false)
        }
    }
}

/// Comparaison à durée constante : inutile de laisser fuir la longueur du préfixe
/// commun d'un jeton, même sur une socket locale.
fn constant_time_eq(left: &[u8], right: &[u8]) -> bool {
    if left.len() != right.len() {
        return false;
    }
    let mut diff = 0u8;
    for (a, b) in left.iter().zip(right.iter()) {
        diff |= a ^ b;
    }
    diff == 0
}

#[cfg(test)]
mod tests {
    use super::constant_time_eq;

    #[test]
    fn constant_time_comparison_is_exact() {
        assert!(constant_time_eq(b"secret", b"secret"));
        assert!(!constant_time_eq(b"secret", b"secreT"));
        assert!(!constant_time_eq(b"secret", b"secret "));
        assert!(!constant_time_eq(b"", b"x"));
        assert!(constant_time_eq(b"", b""));
    }
}
