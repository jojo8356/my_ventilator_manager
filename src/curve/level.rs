//! Niveaux d'une courbe et conversions cran ThinkPad ↔ PWM.
#![allow(unused_imports)]

use super::*;
use anyhow::{bail, Result};

/// Un cran ThinkPad ≈ 255/7 = 36,4 unités PWM.
pub const PWM_PER_LEVEL: u8 = 36;

/// Convertit une consigne PWM 0..=255 en cran firmware ThinkPad 0..=7.
pub fn pwm_to_thinkpad_level(pwm: u8) -> u8 {
    let level = (u32::from(pwm) * 7 + 127) / 255;
    level.min(7) as u8
}

/// Convertit un cran firmware ThinkPad 0..=7 en consigne PWM 0..=255.
pub fn thinkpad_level_to_pwm(level: u8) -> u8 {
    let l = u32::from(level.min(7));
    ((l * 255 + 3) / 7) as u8
}

/// Un point de la courbe.
#[derive(Clone, Debug, PartialEq)]
pub struct Level {
    pub pwm: u8,
    pub up: f32,
    pub down: f32,
}

impl Level {
    pub fn new(pwm: u8, up: f32, down: f32) -> Self {
        Self { pwm, up, down }
    }
}
