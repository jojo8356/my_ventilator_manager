//! Chargement, validation et résolution de la configuration TOML.
//!
//! La configuration par défaut est le fichier `config/ventilator-manager.toml`
//! embarqué dans le binaire (`include_str!`) : une seule source de vérité, et
//! `gen-config` réécrit exactement ce que le binaire utilise.
//!
//! Ordre de recherche, sans `--config` :
//! 1. `/etc/ventilator-manager/config.toml`
//! 2. `./config/ventilator-manager.toml` (utile en développement)
//! 3. configuration embarquée

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use anyhow::{bail, Context, Result};
use serde::{Deserialize, Deserializer};

use crate::curve::{builtin, Curve, Level};
use crate::util;

/// Configuration embarquée (identique au fichier d'exemple du dépôt).
pub const BUILTIN_TOML: &str = include_str!("../config/ventilator-manager.toml");

/// Emplacement système attendu.
pub const SYSTEM_CONFIG: &str = "/etc/ventilator-manager/config.toml";

/// Backend à utiliser.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "lowercase")]
pub enum BackendKind {
    /// Détection automatique (tpacpi puis hwmon).
    #[default]
    Auto,
    /// N'attributs `pwmN` hwmon.
    Hwmon,
    /// `/proc/acpi/ibm/fan` uniquement.
    Tpacpi,
    /// Simulation, sans matériel.
    Mock,
}

/// Nombre TOML (entier ou flottant) : permet d'écrire `92` ou `92.0` dans les
/// fichiers de configuration sans erreur de désérialisation.
#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(untagged)]
pub enum RawNum {
    Int(i64),
    Float(f64),
}

impl RawNum {
    pub fn as_f32(self) -> f32 {
        match self {
            RawNum::Int(v) => v as f32,
            RawNum::Float(v) => v as f32,
        }
    }

    pub fn as_u8(self) -> Result<u8> {
        let v = match self {
            RawNum::Int(v) => v as f64,
            RawNum::Float(v) => v,
        };
        if !(0.0..=255.0).contains(&v) {
            bail!("valeur PWM {v} hors de l'intervalle 0..=255");
        }
        Ok(v.round() as u8)
    }
}

/// Désérialise un `f32` depuis un entier ou un flottant TOML.
fn de_f32<'de, D>(deserializer: D) -> Result<f32, D::Error>
where
    D: Deserializer<'de>,
{
    let raw = RawNum::deserialize(deserializer)?;
    Ok(raw.as_f32())
}

/// Réglages globaux.
#[derive(Clone, Debug, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct General {
    pub poll_interval_ms: u64,
    pub refresh_ms: u64,
    pub sensor_stale_ms: u64,
    pub arm_watchdog_s: u32,
    pub restore_on_exit: bool,
    pub max_restarts: u32,
    pub restart_backoff_ms: u64,
    pub stats_interval_s: u64,
    pub cpu_load_anticipation: bool,
}

impl Default for General {
    fn default() -> Self {
        Self {
            poll_interval_ms: 750,
            refresh_ms: 10_000,
            sensor_stale_ms: 5_000,
            arm_watchdog_s: 120,
            restore_on_exit: true,
            max_restarts: 5,
            restart_backoff_ms: 750,
            stats_interval_s: 60,
            cpu_load_anticipation: false,
        }
    }
}

/// Réglages du backend.
#[derive(Clone, Copy, Debug, Deserialize, Default)]
#[serde(default, deny_unknown_fields)]
pub struct BackendCfg {
    pub kind: BackendKind,
}

/// Courbe telle qu'écrite dans le TOML (triplets `[pwm, up, down]`).
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CurveCfg {
    pub levels: Vec<Vec<RawNum>>,
}

impl CurveCfg {
    fn to_curve(&self, name: &str) -> Result<Curve> {
        let mut levels = Vec::with_capacity(self.levels.len());
        for (i, row) in self.levels.iter().enumerate() {
            if row.len() != 3 {
                bail!(
                    "courbe « {name} » ligne {} : attendu [pwm, up, down], trouvé {} valeur(s)",
                    i + 1,
                    row.len()
                );
            }
            levels.push(Level::new(
                row[0].as_u8().with_context(|| format!("courbe « {name} » ligne {}", i + 1))?,
                row[1].as_f32(),
                row[2].as_f32(),
            ));
        }
        Curve::new(name, levels)
    }
}

/// Politique d'un ventilateur.
#[derive(Clone, Debug, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct FanCfg {
    pub name: String,
    pub device: String,
    pub curve: String,
    pub sensors: Vec<String>,
    #[serde(deserialize_with = "de_f32")]
    pub smoothing_s: f32,
    #[serde(deserialize_with = "de_f32")]
    pub anticipation_s: f32,
    #[serde(deserialize_with = "de_f32")]
    pub temp_offset_c: f32,
    pub min_pwm: u8,
    pub max_pwm: u8,
    #[serde(deserialize_with = "de_f32")]
    pub emergency_c: f32,
    #[serde(deserialize_with = "de_f32")]
    pub panic_c: f32,
    pub kick_pwm: u8,
    pub kick_ms: u64,
    pub min_dwell_ms: u64,
    pub max_step_up: u8,
    pub max_step_down: u8,
    pub rpm_guard: bool,
}

impl Default for FanCfg {
    fn default() -> Self {
        Self {
            name: "ventilateur".to_string(),
            device: "auto".to_string(),
            curve: "balanced".to_string(),
            sensors: vec!["cpu".to_string()],
            smoothing_s: 4.0,
            anticipation_s: 3.0,
            temp_offset_c: 0.0,
            min_pwm: 0,
            max_pwm: 255,
            emergency_c: 92.0,
            panic_c: 97.0,
            kick_pwm: 0,
            kick_ms: 4_000,
            min_dwell_ms: 6_000,
            max_step_up: 0,
            max_step_down: 36,
            rpm_guard: true,
        }
    }
}

/// Configuration complète.
#[derive(Clone, Debug, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Config {
    pub general: General,
    pub backend: BackendCfg,
    pub curves: BTreeMap<String, CurveCfg>,
    #[serde(rename = "fan")]
    pub fans: Vec<FanCfg>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            general: General::default(),
            backend: BackendCfg::default(),
            curves: BTreeMap::new(),
            fans: Vec::new(),
        }
    }
}

/// Ventilateur résolu : configuration + courbe validée.
#[derive(Clone, Debug)]
pub struct ResolvedFan {
    pub cfg: FanCfg,
    pub curve: Curve,
}

impl Config {
    /// Analyse une configuration depuis une chaîne TOML.
    pub fn parse(text: &str) -> Result<Self> {
        let cfg: Config = toml::from_str(text).context("analyse du fichier TOML")?;
        cfg.validate()?;
        Ok(cfg)
    }

    /// Configuration embarquée (celle qui sert par défaut).
    pub fn builtin() -> Result<Self> {
        Self::parse(BUILTIN_TOML)
    }

    /// Charge la configuration : chemin explicite, sinon système, sinon locale,
    /// sinon embarquée. Renvoie aussi l'origine (utile aux logs).
    pub fn load(explicit: Option<&Path>) -> Result<(Self, String)> {
        if let Some(path) = explicit {
            let path = util::expand_tilde(path);
            let text = std::fs::read_to_string(&path)
                .with_context(|| format!("lecture de la configuration {}", path.display()))?;
            let cfg = Self::parse(&text)
                .with_context(|| format!("configuration invalide : {}", path.display()))?;
            return Ok((cfg, path.display().to_string()));
        }

        let candidates = [
            PathBuf::from(SYSTEM_CONFIG),
            PathBuf::from("config/ventilator-manager.toml"),
        ];
        for candidate in candidates {
            if candidate.exists() {
                let text = std::fs::read_to_string(&candidate)
                    .with_context(|| format!("lecture de {}", candidate.display()))?;
                let cfg = Self::parse(&text)
                    .with_context(|| format!("configuration invalide : {}", candidate.display()))?;
                return Ok((cfg, candidate.display().to_string()));
            }
        }

        let cfg = Self::builtin()?;
        Ok((cfg, "configuration embarquée".to_string()))
    }

    /// Vérifie la cohérence de la configuration et renvoie une erreur explicite
    /// (plutôt que de laisser un démon faire n'importe quoi).
    pub fn validate(&self) -> Result<()> {
        if self.fans.is_empty() {
            bail!("aucun [[fan]] défini dans la configuration");
        }
        if self.general.poll_interval_ms < 100 {
            bail!(
                "general.poll_interval_ms = {} : trop court (minimum 100 ms)",
                self.general.poll_interval_ms
            );
        }
        if self.general.refresh_ms < self.general.poll_interval_ms {
            bail!("general.refresh_ms doit être >= general.poll_interval_ms");
        }

        let mut seen = Vec::new();
        for (i, fan) in self.fans.iter().enumerate() {
            if fan.name.trim().is_empty() {
                bail!("[[fan]] #{} : nom vide", i + 1);
            }
            if seen.contains(&fan.name) {
                bail!("[[fan]] « {} » : nom dupliqué (les identifiants doivent être uniques)", fan.name);
            }
            seen.push(fan.name.clone());

            if fan.min_pwm > fan.max_pwm {
                bail!(
                    "fan « {} » : min_pwm ({}) > max_pwm ({})",
                    fan.name,
                    fan.min_pwm,
                    fan.max_pwm
                );
            }
            if fan.emergency_c >= fan.panic_c {
                bail!(
                    "fan « {} » : emergency_c ({}) doit être strictement inférieur à panic_c ({})",
                    fan.name,
                    fan.emergency_c,
                    fan.panic_c
                );
            }
            if fan.smoothing_s < 0.0 || fan.anticipation_s < 0.0 {
                bail!("fan « {} » : smoothing_s et anticipation_s doivent être >= 0", fan.name);
            }
            if fan.panic_c > 110.0 {
                bail!(
                    "fan « {} » : panic_c = {} °C est au-delà de la Tjmax du matériel",
                    fan.name,
                    fan.panic_c
                );
            }
            if fan.sensors.is_empty() {
                bail!("fan « {} » : aucun capteur sélectionné", fan.name);
            }
        }

        // Toutes les courbes référencées doivent exister (fichier ou intégrée).
        let curves = self.curves()?;
        for fan in &self.fans {
            if !curves.contains_key(&fan.curve) {
                bail!(
                    "fan « {} » : courbe « {} » inconnue (disponibles : {})",
                    fan.name,
                    fan.curve,
                    curves.keys().cloned().collect::<Vec<_>>().join(", ")
                );
            }
        }
        Ok(())
    }

    /// Table des courbes : intégrées puis surchargées par le fichier.
    pub fn curves(&self) -> Result<BTreeMap<String, Curve>> {
        let mut curves: BTreeMap<String, Curve> = BTreeMap::new();
        for name in crate::curve::builtin_names() {
            if let Some(c) = builtin(*name) {
                curves.insert(c.name.clone(), c);
            }
        }
        for (name, cfg) in &self.curves {
            let curve = cfg.to_curve(name)?;
            curves.insert(name.clone(), curve);
        }
        Ok(curves)
    }

    /// Applique un profil prédéfini : toutes les courbes deviennent `profile`.
    pub fn apply_profile(&mut self, profile: &str) -> Result<()> {
        let curves = self.curves()?;
        if !curves.contains_key(profile) {
            bail!(
                "profil « {profile} » inconnu (disponibles : {})",
                curves.keys().cloned().collect::<Vec<_>>().join(", ")
            );
        }
        for fan in &mut self.fans {
            fan.curve = profile.to_string();
        }
        Ok(())
    }

    /// Résout les courbes de chaque ventilateur.
    pub fn resolve(&self) -> Result<Vec<ResolvedFan>> {
        let curves = self.curves()?;
        let mut resolved = Vec::with_capacity(self.fans.len());
        for (i, fan) in self.fans.iter().enumerate() {
            let curve = curves.get(&fan.curve).cloned().with_context(|| {
                format!(
                    "[[fan]] #{} (« {} ») : courbe « {} » introuvable",
                    i + 1,
                    fan.name,
                    fan.curve
                )
            })?;
            resolved.push(ResolvedFan {
                cfg: fan.clone(),
                curve,
            });
        }
        Ok(resolved)
    }
}

/// Points de la courbe intégrée `balanced`, exposés pour les tests.
pub fn balanced_levels() -> Vec<Level> {
    builtin("balanced").map(|c| c.levels).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builtin_config_is_valid() {
        let cfg = Config::builtin().expect("la configuration embarquée doit être valide");
        assert_eq!(cfg.backend.kind, BackendKind::Auto);
        assert_eq!(cfg.fans.len(), 1);
        assert_eq!(cfg.fans[0].name, "cpu");
        assert_eq!(cfg.general.poll_interval_ms, 750);
        let resolved = cfg.resolve().expect("courbes résolues");
        assert_eq!(resolved[0].curve.name, "balanced");
        assert_eq!(resolved[0].curve.len(), 8);
    }

    #[test]
    fn accepts_integers_or_floats_for_temperatures() {
        let toml = r#"
[general]
poll_interval_ms = 500

[[fan]]
name = "cpu"
curve = "balanced"
emergency_c = 90
panic_c = 96.5
smoothing_s = 3
"#;
        let cfg = Config::parse(toml).expect("valide");
        assert_eq!(cfg.fans[0].emergency_c, 90.0);
        assert_eq!(cfg.fans[0].panic_c, 96.5);
        assert_eq!(cfg.fans[0].smoothing_s, 3.0);
        // Valeurs par défaut conservées pour les champs absents.
        assert_eq!(cfg.fans[0].anticipation_s, 3.0);
        assert_eq!(cfg.backend.kind, BackendKind::Auto);
    }

    #[test]
    fn custom_curve_overrides_builtin() {
        let toml = r#"
[curves.balanced]
levels = [[0, 0, 40], [128, 50, 45], [255, 70, 65]]

[[fan]]
name = "cpu"
curve = "balanced"
"#;
        let cfg = Config::parse(toml).expect("valide");
        let resolved = cfg.resolve().expect("résolu");
        assert_eq!(resolved[0].curve.len(), 3);
        assert_eq!(resolved[0].curve.pwm_at(1), 128);
    }

    #[test]
    fn rejects_unknown_field() {
        let toml = r#"
[[fan]]
name = "cpu"
curvee = "balanced"
"#;
        assert!(Config::parse(toml).is_err());
    }

    #[test]
    fn rejects_bad_curve_reference() {
        let toml = r#"
[[fan]]
name = "cpu"
curve = "turbo-du-futur"
"#;
        assert!(Config::parse(toml).is_err());
    }

    #[test]
    fn rejects_malformed_levels() {
        let toml = r#"
[curves.balanced]
levels = [[0, 0]]

[[fan]]
name = "cpu"
curve = "balanced"
"#;
        assert!(Config::parse(toml).is_err());
    }

    #[test]
    fn rejects_duplicate_fan_names() {
        let toml = r#"
[[fan]]
name = "cpu"
curve = "balanced"

[[fan]]
name = "cpu"
curve = "silent"
"#;
        assert!(Config::parse(toml).is_err());
    }

    #[test]
    fn apply_profile_switches_every_fan() {
        let mut cfg = Config::builtin().expect("valide");
        cfg.apply_profile("silent").expect("profil connu");
        assert_eq!(cfg.fans[0].curve, "silent");
        assert!(cfg.apply_profile("inexistant").is_err());
    }

    #[test]
    fn default_is_balanced() {
        assert_eq!(balanced_levels().len(), 8);
    }
}
