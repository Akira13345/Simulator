//! The exercise being played, advanced with a fixed time step.

use crate::cpa::Approach;
use crate::environment::{Environment, Shower};
use crate::geo::LocalFrame;
use crate::ship::OwnShip;
use crate::signals;
use crate::sun::{DAY, Sun};
use crate::target::Target;

/// Duration of one simulation step, in seconds.
pub const STEP: f64 = 0.1;
/// Most steps run in one call, so that a long freeze does not snowball.
const MAX_STEPS: u32 = 200;

/// Everything that moves, and the conditions it moves in.
#[derive(Debug, Clone)]
pub struct World {
    pub frame: LocalFrame,
    pub environment: Environment,
    pub own: OwnShip,
    pub targets: Vec<Target>,
    pub showers: Vec<Shower>,
    /// Day of the exercise, counted from the 1st of January.
    pub day: f64,
    /// Time at the start, in seconds after midnight UTC.
    pub start_time: f64,
    /// Steps already run; counting them keeps the clock free of rounding drift.
    steps: u64,
    /// Time received but not yet simulated.
    pending: f64,
}

impl World {
    pub fn new(frame: LocalFrame, own: OwnShip) -> Self {
        Self {
            frame,
            environment: Environment::default(),
            own,
            targets: Vec::new(),
            showers: Vec::new(),
            day: 100.0,
            start_time: 10.0 * 3600.0,
            steps: 0,
            pending: 0.0,
        }
    }

    /// Simulated seconds since the start of the exercise.
    pub fn time(&self) -> f64 {
        self.steps as f64 * STEP
    }

    /// Time of day in seconds after midnight UTC.
    pub fn time_of_day(&self) -> f64 {
        (self.start_time + self.time()).rem_euclid(DAY)
    }

    /// Sun above own ship.
    pub fn sun(&self) -> Sun {
        let place = self.frame.to_geo(self.own.position());
        Sun::new(place, self.day, self.time_of_day())
    }

    /// Whether vessels show their navigation lights.
    pub fn lights_are_on(&self) -> bool {
        signals::lights_are_on(self.sun().altitude, self.environment.visibility)
    }

    /// Advances by `seconds` of exercise time.
    ///
    /// The result only depends on the total time, not on how it is cut into
    /// calls, so the frame rate cannot change what happens at sea.
    pub fn advance(&mut self, seconds: f64) {
        self.pending += seconds;
        let mut steps = 0;
        // The tolerance absorbs rounding, so that ten seconds make 100 steps.
        while self.pending >= STEP - 1e-9 {
            if steps == MAX_STEPS {
                self.pending = 0.0;
                break;
            }
            self.step();
            self.pending -= STEP;
            steps += 1;
        }
    }

    fn step(&mut self) {
        self.own.step(STEP, &self.environment);
        for target in &mut self.targets {
            target.step(STEP, &self.environment);
        }
        for shower in &mut self.showers {
            shower.position += self.environment.wind() * STEP;
        }
        self.steps += 1;
    }

    /// True closest approach between own ship and a target.
    pub fn approach(&self, target: &Target) -> Approach {
        Approach::new(
            target.position() - self.own.position(),
            target.velocity() - self.own.velocity(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geo::{KNOT, LatLon, NM, Vec2};
    use crate::ship::{EngineOrder, ShipModel, SteeringMode};
    use crate::target::{Plan, VesselKind};

    fn world() -> World {
        let frame = LocalFrame::new(LatLon {
            lat: 48.0,
            lon: -8.0,
        });
        let own = OwnShip::new(
            ShipModel::Container,
            Vec2::ZERO,
            0.0,
            EngineOrder::HalfAhead,
        );
        let mut world = World::new(frame, own);
        world.targets.push(Target::new(
            "A",
            VesselKind::Tanker,
            Vec2::new(0.0, 6.0 * NM),
            Plan::Heading(std::f64::consts::PI),
            12.0 * KNOT,
        ));
        world
    }

    #[test]
    fn frame_rate_does_not_change_the_result() {
        let (mut smooth, mut jerky) = (world(), world());
        for w in [&mut smooth, &mut jerky] {
            w.own.steering = SteeringMode::Manual { rudder: 0.2 };
        }
        // Powers of two add up exactly, so both receive the same 64 seconds.
        for _ in 0..64 * 128 {
            smooth.advance(1.0 / 128.0);
        }
        for _ in 0..64 * 4 {
            jerky.advance(0.25);
        }
        assert_eq!(smooth.time(), jerky.time());
        assert_eq!(smooth.own.position(), jerky.own.position());
    }

    #[test]
    fn clock_does_not_drift() {
        let mut w = world();
        for _ in 0..60 {
            w.advance(2.5);
        }
        assert!(w.time() >= 150.0 && w.time() < 150.0 + 1e-6, "{}", w.time());
    }

    #[test]
    fn a_long_freeze_is_not_caught_up() {
        let mut w = world();
        w.advance(3600.0);
        assert!((w.time() - f64::from(MAX_STEPS) * STEP).abs() < 1e-6);
    }

    #[test]
    fn predicted_approach_happens() {
        let mut w = world();
        let predicted = w.approach(&w.targets[0]);
        let mut closest = f64::INFINITY;
        let mut when = 0.0;
        while w.time() < 2.0 * predicted.tcpa {
            w.advance(1.0);
            let range = (w.targets[0].position() - w.own.position()).length();
            if range < closest {
                (closest, when) = (range, w.time());
            }
        }
        assert!((when - predicted.tcpa).abs() < 3.0);
        assert!(closest < 20.0, "{closest}");
    }
}
