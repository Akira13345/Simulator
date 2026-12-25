//! Wind, current and rain.

use crate::geo::Vec2;

/// Uniform sailing conditions over the whole exercise area.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Environment {
    /// Direction the wind blows *from*, true.
    pub wind_from: f64,
    pub wind_speed: f64,
    /// Direction the current sets *towards*, true.
    pub current_set: f64,
    pub current_drift: f64,
}

/// Round patch of rain, heaviest in the middle, carried by the wind.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Shower {
    pub position: Vec2,
    pub radius: f64,
    /// Rainfall in the middle, in millimetres per hour.
    pub rate: f64,
}

impl Environment {
    /// Velocity of the air over the ground.
    pub fn wind(&self) -> Vec2 {
        -Vec2::from_bearing(self.wind_from, self.wind_speed)
    }

    /// Velocity of the water over the ground.
    pub fn current(&self) -> Vec2 {
        Vec2::from_bearing(self.current_set, self.current_drift)
    }
}
