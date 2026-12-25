//! Own ship's speed as the radar knows it.

use sim::{Vec2, World};

/// Where the speed comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SpeedSource {
    /// Typed in by the operator.
    Manual,
    /// Log measuring the speed through the water.
    LogWater,
    /// Log measuring the speed over the ground.
    LogGround,
    /// Satellite receiver.
    Navigation,
}

/// Speed input selected by the operator.
#[derive(Debug, Clone, PartialEq)]
pub struct SpeedInput {
    pub source: SpeedSource,
    /// Speed used by [`SpeedSource::Manual`], in metres per second.
    pub manual: f64,
    /// Direction the water moves to, in radians.
    pub set: Option<f64>,
    /// Speed of the water, in metres per second.
    pub drift: Option<f64>,
}

impl Default for SpeedInput {
    fn default() -> Self {
        Self {
            source: SpeedSource::LogWater,
            manual: 0.0,
            set: None,
            drift: None,
        }
    }
}

impl SpeedInput {
    /// Selects a source. Ground speeds already include set and drift.
    pub fn select(&mut self, source: SpeedSource) {
        self.source = source;
        if matches!(source, SpeedSource::LogGround | SpeedSource::Navigation) {
            self.set = None;
            self.drift = None;
        }
    }

    /// Movement of the water typed in by the operator.
    pub fn applied_drift(&self) -> Option<Vec2> {
        match self.source {
            SpeedSource::Manual | SpeedSource::LogWater => {
                Some(Vec2::from_bearing(self.set?, self.drift?))
            }
            SpeedSource::LogGround | SpeedSource::Navigation => None,
        }
    }

    /// Whether the speed is over the ground rather than through the water.
    pub fn is_ground(&self) -> bool {
        matches!(
            self.source,
            SpeedSource::LogGround | SpeedSource::Navigation
        ) || self.applied_drift().is_some()
    }

    /// Own ship's velocity as given by this input.
    pub fn velocity(&self, world: &World) -> Vec2 {
        let own = &world.own;
        let ahead = |speed| Vec2::from_bearing(own.heading(), speed);
        let drift = self.applied_drift().unwrap_or(Vec2::ZERO);
        match self.source {
            SpeedSource::Manual => ahead(self.manual) + drift,
            SpeedSource::LogWater => ahead(own.speed_through_water()) + drift,
            SpeedSource::LogGround | SpeedSource::Navigation => own.velocity(),
        }
    }
}
