//! Courbes effectives, profils de refroidissement et garde-fou thermique.
#![allow(unused_imports)]

use super::*;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use anyhow::{bail, Context, Result};
use serde::{Deserialize, Deserializer};
use crate::curve::{builtin, Curve, Level};
use crate::util;

impl Config {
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
