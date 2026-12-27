//! Accès à la liste des capteurs retenus.
use super::*;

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
