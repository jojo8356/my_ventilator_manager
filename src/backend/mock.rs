//! Ventilateur simulé, adossé au modèle thermique de `crate::mock`.
#![allow(unused_imports)]

use super::*;
use std::path::{Path, PathBuf};
use anyhow::{bail, Context, Result};
use crate::curve;
use crate::mock;
use crate::util;


// ---------------------------------------------------------------------------
// Backend simulé
// ---------------------------------------------------------------------------

/// Ventilateur simulé, adossé au modèle thermique de [`crate::mock`].
pub struct MockFan {
    id: String,
}

impl MockFan {
    pub fn new(channel: u8) -> Self {
        Self {
            id: format!("mock:fan{channel}"),
        }
    }
}

impl FanBackend for MockFan {
    fn id(&self) -> &str {
        &self.id
    }

    fn chip(&self) -> &'static str {
        "mock"
    }

    fn caps(&self) -> Caps {
        Caps {
            max_pwm: 255,
            level_count: Some(8),
            supports_auto: true,
            supports_watchdog: true,
            supports_full_speed: true,
        }
    }

    fn read_rpm(&mut self) -> Result<Option<u32>> {
        Ok(Some(mock::rpm()))
    }

    fn read_mode(&mut self) -> Result<FanMode> {
        Ok(if mock::is_auto() {
            FanMode::Auto
        } else {
            FanMode::Manual
        })
    }

    fn set_pwm(&mut self, pwm: u8) -> Result<()> {
        mock::set_pwm(pwm);
        Ok(())
    }

    fn set_auto(&mut self) -> Result<()> {
        mock::set_auto();
        Ok(())
    }

    fn set_full_speed(&mut self) -> Result<()> {
        mock::set_full_speed();
        Ok(())
    }

    fn arm_watchdog(&mut self, _secs: u32) -> Result<()> {
        Ok(())
    }

    fn describe(&self) -> String {
        format!("{} [simulation]", self.id)
    }
}
