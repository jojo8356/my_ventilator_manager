//! Lecture du fichier TOML : emplacements, parsing, fallback intégré.
#![allow(unused_imports)]

use super::*;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use anyhow::{bail, Context, Result};
use serde::{Deserialize, Deserializer};
use crate::curve::{builtin, Curve, Level};
use crate::util;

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
}
