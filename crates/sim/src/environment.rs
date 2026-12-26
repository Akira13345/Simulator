//! Wind, current and rain.

use crate::geo::{NM, Vec2};

/// Gravity, in metres per second squared.
const GRAVITY: f64 = 9.81;

/// Uniform sailing conditions over the whole exercise area.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Environment {
    /// Direction the wind blows *from*, true.
    pub wind_from: f64,
    pub wind_speed: f64,
    /// Direction the current sets *towards*, true.
    pub current_set: f64,
    pub current_drift: f64,
    /// Distance at which a large dark object disappears in the haze.
    pub visibility: f64,
    /// Part of the sky covered by clouds, from 0 to 1.
    pub clouds: f64,
    /// Angle from true to magnetic north, positive to the east.
    pub variation: f64,
}

impl Default for Environment {
    /// Clear weather without wind or current.
    fn default() -> Self {
        Self {
            wind_from: 0.0,
            wind_speed: 0.0,
            current_set: 0.0,
            current_drift: 0.0,
            visibility: 20.0 * NM,
            clouds: 0.4,
            variation: 0.0,
        }
    }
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

    /// Significant height of the waves raised by the wind, once the sea has
    /// had time to build up.
    pub fn wave_height(&self) -> f64 {
        0.21 * self.wind_speed.powi(2) / GRAVITY
    }

    /// Velocity of the water over the ground.
    pub fn current(&self) -> Vec2 {
        Vec2::from_bearing(self.current_set, self.current_drift)
    }
}
