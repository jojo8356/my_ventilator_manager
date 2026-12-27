//! Vue agrégée de la configuration et politique résolue d'un ventilateur.
#![allow(unused_imports)]

use super::*;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use anyhow::{bail, Context, Result};
use serde::{Deserialize, Deserializer};
use crate::curve::{builtin, Curve, Level};
use crate::util;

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
