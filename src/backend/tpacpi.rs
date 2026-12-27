//! `thinkpad_acpi` via `/proc/acpi/ibm/fan` (crans 0..7 + watchdog).
#![allow(unused_imports)]

use super::*;
use std::path::{Path, PathBuf};
use anyhow::{bail, Context, Result};
use crate::curve;
use crate::mock;
use crate::util;

#[derive(Clone, Debug, Default)]
pub struct TpacpiState {
    pub status: String,
    pub speed: Option<u32>,
    pub level: String,
}

impl TpacpiState {
    pub fn mode(&self) -> FanMode {
        match self.level.as_str() {
            "auto" => FanMode::Auto,
            "disengaged" | "full-speed" => FanMode::FullSpeed,
            "" => FanMode::Unknown,
            _ => FanMode::Manual,
        }
    }
}

/// Ventilateur piloté par `thinkpad_acpi` via son interface procfs.
pub struct TpacpiFan {
    pub(crate) id: String,
    pub(crate) path: PathBuf,
}

impl TpacpiFan {
    pub fn new(path: PathBuf) -> Self {
        Self {
            id: "thinkpad:tpacpi".to_string(),
            path,
        }
    }

    pub fn state(&self) -> Result<TpacpiState> {
        let raw = util::read_trimmed(&self.path)?;
        Ok(parse_tpacpi_state(&raw))
    }

    fn write_cmd(&mut self, cmd: &str) -> Result<()> {
        util::write_value(&self.path, cmd)
            .with_context(|| format!("commande « {cmd} » refusée par thinkpad_acpi (fan_control=1 ?)"))
    }
}

/// Décode le contenu de `/proc/acpi/ibm/fan` :
/// ```text
/// status:	enabled
/// speed:	2436
/// level:	auto
/// ```
pub fn parse_tpacpi_state(raw: &str) -> TpacpiState {
    let mut state = TpacpiState::default();
    for line in raw.lines() {
        let Some((key, value)) = line.split_once(':') else {
            continue;
        };
        let key = key.trim();
        let value = value.trim();
        match key {
            "status" => state.status = value.to_string(),
            "speed" => state.speed = value.parse::<u32>().ok(),
            "level" => state.level = value.to_string(),
            _ => {}
        }
    }
    state
}

impl FanBackend for TpacpiFan {
    fn id(&self) -> &str {
        &self.id
    }

    fn chip(&self) -> &'static str {
        "thinkpad"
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
        Ok(self.state()?.speed)
    }

    fn read_mode(&mut self) -> Result<FanMode> {
        Ok(self.state()?.mode())
    }

    fn set_pwm(&mut self, pwm: u8) -> Result<()> {
        let level = curve::pwm_to_thinkpad_level(pwm);
        self.write_cmd(&format!("level {level}"))
    }

    fn set_auto(&mut self) -> Result<()> {
        self.write_cmd("level auto")
    }

    fn set_full_speed(&mut self) -> Result<()> {
        self.write_cmd("level full-speed")
    }

    fn arm_watchdog(&mut self, secs: u32) -> Result<()> {
        self.write_cmd(&format!("watchdog {}", secs.min(120)))
    }

    fn describe(&self) -> String {
        format!("{} [thinkpad_acpi, 8 crans, watchdog]", self.id)
    }
}
