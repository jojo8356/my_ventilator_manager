//! Le contrat commun à tous les ventilateurs.
#![allow(unused_imports)]

use super::*;
use std::path::{Path, PathBuf};
use anyhow::{bail, Context, Result};
use crate::curve;
use crate::mock;
use crate::util;

pub trait FanBackend: Send {
    /// Identifiant stable (`thinkpad:tpacpi`, `thinkpad:pwm1`, `mock:cpu`, …).
    fn id(&self) -> &str;

    /// Pilote noyau d'origine (`thinkpad`, `nct6775`, `mock`, …).
    fn chip(&self) -> &'static str;

    fn caps(&self) -> Caps;

    fn read_rpm(&mut self) -> Result<Option<u32>>;

    fn read_mode(&mut self) -> Result<FanMode>;

    /// Applique une consigne PWM 0..=255 (le backend quantifie si nécessaire).
    fn set_pwm(&mut self, pwm: u8) -> Result<()>;

    /// Rend la main au firmware.
    fn set_auto(&mut self) -> Result<()>;

    /// Plein régime (dernier recours en cas de surchauffe).
    fn set_full_speed(&mut self) -> Result<()> {
        let max = self.caps().max_pwm;
        self.set_pwm(max)
    }

    /// Arme le watchdog matériel (`0` = désarmé). Sans effet si non supporté.
    fn arm_watchdog(&mut self, _secs: u32) -> Result<()> {
        Ok(())
    }

    /// Description lisible pour `list`.
    fn describe(&self) -> String {
        format!("{} [{}]", self.id(), self.chip())
    }
}
