//! hwmon : implémentation du contrat `FanBackend` pour un canal `pwmN`.
#![allow(unused_imports)]

use super::*;
use std::path::{Path, PathBuf};
use anyhow::{bail, Context, Result};
use crate::curve;
use crate::mock;
use crate::util;


impl FanBackend for HwmonFan {
    fn id(&self) -> &str {
        &self.id
    }

    fn chip(&self) -> &'static str {
        if self.is_thinkpad {
            "thinkpad"
        } else {
            "hwmon"
        }
    }

    fn caps(&self) -> Caps {
        Caps {
            max_pwm: self.max_pwm,
            level_count: if self.is_thinkpad { Some(8) } else { None },
            supports_auto: self.enable_path.is_some(),
            supports_watchdog: self.watchdog_path.is_some(),
            supports_full_speed: self.is_thinkpad,
        }
    }

    fn read_rpm(&mut self) -> Result<Option<u32>> {
        match &self.rpm_path {
            Some(p) => Ok(util::read_i64_opt(p).map(|v| v.max(0) as u32)),
            None => Ok(None),
        }
    }

    fn read_mode(&mut self) -> Result<FanMode> {
        let Some(path) = &self.enable_path else {
            return Ok(FanMode::Manual);
        };
        let raw = util::read_trimmed(path)?;
        Ok(match raw.as_str() {
            "0" => FanMode::FullSpeed,
            "1" => FanMode::Manual,
            "2" => FanMode::Auto,
            _ => FanMode::Unknown,
        })
    }

    fn set_pwm(&mut self, pwm: u8) -> Result<()> {
        // 1 = « manual » : le firmware cesse de moduler le PWM.
        self.set_enable("1")?;
        let clamped = pwm.min(self.max_pwm);
        util::write_value(&self.pwm_path, &clamped.to_string())
            .with_context(|| format!("écriture PWM dans {}", self.pwm_path.display()))
    }

    fn set_auto(&mut self) -> Result<()> {
        if self.enable_path.is_some() {
            self.set_enable("2")
        } else {
            // Pas de pwmN_enable : on ne peut pas rendre la main, on met une
            // consigne prudente plutôt que de laisser un état arbitraire.
            util::write_value(&self.pwm_path, &(self.max_pwm).to_string())
        }
    }

    fn set_full_speed(&mut self) -> Result<()> {
        if self.is_thinkpad && self.enable_path.is_some() {
            // Sur thinkpad-acpi, pwm1_enable=0 == « pwm offline », c'est-à-dire
            // le mode disengaged/full-speed du firmware.
            self.set_enable("0")
        } else {
            self.set_enable("1")?;
            util::write_value(&self.pwm_path, &self.max_pwm.to_string())
        }
    }

    fn arm_watchdog(&mut self, secs: u32) -> Result<()> {
        match &self.watchdog_path {
            Some(p) => util::write_value(p, &secs.min(120).to_string()),
            None => Ok(()),
        }
    }

    fn describe(&self) -> String {
        let mut extra = Vec::new();
        if self.caps().level_count.is_some() {
            extra.push("8 crans".to_string());
        }
        if self.caps().supports_watchdog {
            extra.push("watchdog".to_string());
        }
        if self.rpm_path.is_none() {
            extra.push("pas de tachymètre".to_string());
        }
        if extra.is_empty() {
            format!("{} [hwmon]", self.id)
        } else {
            format!("{} [hwmon, {}]", self.id, extra.join(", "))
        }
    }
}
