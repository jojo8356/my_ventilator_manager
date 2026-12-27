//! Accès à la liste des capteurs retenus.
#![allow(unused_imports)]

use super::*;
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use crate::util;

impl SensorSet {
    pub fn all(&self) -> &[TempSensor] {
        &self.sensors
    }

    pub fn len(&self) -> usize {
        self.sensors.len()
    }

    pub fn is_empty(&self) -> bool {
        self.sensors.is_empty()
    }
}
