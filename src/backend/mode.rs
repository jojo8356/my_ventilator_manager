//! Mode courant d'un ventilateur et capacités déclarées par un backend.
#![allow(unused_imports)]

use super::*;
use std::path::{Path, PathBuf};
use anyhow::{bail, Context, Result};
use crate::curve;
use crate::mock;
use crate::util;


/// Mode de fonctionnement courant d'un ventilateur.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FanMode {
    /// Piloté par le BIOS / l'EC.
    Auto,
    /// Piloté par logiciel (c'est nous).
    Manual,
    /// Plein régime non régulé (`level full-speed`).
    FullSpeed,
    Unknown,
}

impl FanMode {
    pub fn label(&self) -> &'static str {
        match self {
            FanMode::Auto => "auto",
            FanMode::Manual => "manuel",
            FanMode::FullSpeed => "plein-régime",
            FanMode::Unknown => "inconnu",
        }
    }

    /// Nom stable, ASCII, sans accent — destiné à l'API (`GET /status`) et aux
    /// logs machine-lisibles, contrairement à [`FanMode::label`] qui est destiné
    /// à l'affichage humain.
    pub fn name(&self) -> &'static str {
        match self {
            FanMode::Auto => "auto",
            FanMode::Manual => "manual",
            FanMode::FullSpeed => "full-speed",
            FanMode::Unknown => "unknown",
        }
    }

    pub fn code(&self) -> u8 {
        match self {
            FanMode::Auto => 0,
            FanMode::Manual => 1,
            FanMode::FullSpeed => 2,
            FanMode::Unknown => 3,
        }
    }
}

/// Capacités déclarées par un backend.
#[derive(Clone, Copy, Debug)]
pub struct Caps {
    /// Valeur PWM maximale réellement supportée.
    pub max_pwm: u8,
    /// Nombre de crans matériels (8 sur un ThinkPad), `None` si continu.
    pub level_count: Option<u8>,
    pub supports_auto: bool,
    pub supports_watchdog: bool,
    pub supports_full_speed: bool,
}

impl Default for Caps {
    fn default() -> Self {
        Self {
            max_pwm: 255,
            level_count: None,
            supports_auto: true,
            supports_watchdog: false,
            supports_full_speed: false,
        }
    }
}
