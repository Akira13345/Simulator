//! Manoeuvres of the wheelhouse poster, played with the model of the ship.

use crate::environment::Environment;
use crate::geo::{KNOT, Vec2};
use crate::particulars::ShipModel;
use crate::ship::{EngineOrder, OwnShip, SteeringMode};

const STEP: f64 = 0.1;
/// Steps between two points of a track.
const STEPS_PER_POINT: u32 = 50;
/// Longest manoeuvre, in seconds.
const LONGEST: f64 = 5400.0;
/// A ship left to herself keeps a little way for very long: her stop is
/// followed down to this speed only.
pub const DEAD_SLOW: f64 = 4.0 * KNOT;

/// State of the ship at one moment of a manoeuvre. She starts at the origin,
/// heading north.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Point {
    pub time: f64,
    pub position: Vec2,
    /// Total change of heading, which may exceed a full circle.
    pub turned: f64,
    /// Speed through the water, negative going astern.
    pub speed: f64,
}

/// Plays a manoeuvre in calm deep water until `done`.
fn play(
    model: ShipModel,
    [from, to]: [EngineOrder; 2],
    rudder: f64,
    done: impl Fn(&Point) -> bool,
) -> Vec<Point> {
    let calm = Environment::default();
    let mut ship = OwnShip::new(model, Vec2::ZERO, 0.0, from);
    ship.engine = to;
    ship.steering = SteeringMode::Manual { rudder };
    let mut point = Point {
        time: 0.0,
        position: Vec2::ZERO,
        turned: 0.0,
        speed: ship.speed_through_water(),
    };
    let mut track = vec![point];
    let mut steps = 0u32;
    while !done(&point) && point.time < LONGEST {
        ship.step(STEP, &calm);
        steps += 1;
        point = Point {
            time: f64::from(steps) * STEP,
            position: ship.position(),
            turned: point.turned + ship.rate_of_turn() * STEP,
            speed: ship.speed_through_water(),
        };
        if steps.is_multiple_of(STEPS_PER_POINT) || done(&point) {
            track.push(point);
        }
    }
    track
}

/// Full circle with a fixed rudder, at the speed of an engine order.
pub fn turning_circle(model: ShipModel, engine: EngineOrder, rudder: f64) -> Vec<Point> {
    play(model, [engine, engine], rudder, |p| {
        p.turned.abs() >= std::f64::consts::TAU
    })
}

/// Loss of speed after a change of the telegraph, until the ship has almost
/// stopped. The rudder may be put over at the same time.
pub fn stopping(model: ShipModel, orders: [EngineOrder; 2], rudder: f64) -> Vec<Point> {
    let slowest = if orders[1] < EngineOrder::Stop {
        0.0
    } else {
        DEAD_SLOW
    };
    play(model, orders, rudder, |p| p.speed <= slowest)
}

/// Steady speed given by an engine order.
pub fn speed(model: ShipModel, engine: EngineOrder) -> f64 {
    OwnShip::new(model, Vec2::ZERO, 0.0, engine).speed_through_water()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ship::MAX_RUDDER;

    #[test]
    fn circles_are_closed_and_wider_with_less_rudder() {
        for model in ShipModel::ALL {
            let width = |rudder: f64| {
                let track = turning_circle(model, EngineOrder::FullAhead, rudder);
                let last = track.last().expect("the track has points");
                assert!(last.turned.abs() >= std::f64::consts::TAU, "{model:?}");
                track.iter().map(|p| p.position.x).fold(0.0, f64::max)
            };
            assert!(width(15f64.to_radians()) > 1.2 * width(MAX_RUDDER));
        }
    }

    #[test]
    fn astern_revolutions_shorten_the_stop() {
        for model in ShipModel::ALL {
            let run = |to| {
                let track = stopping(model, [EngineOrder::HalfAhead, to], 0.0);
                track.last().expect("the track has points").position.y
            };
            let last = stopping(model, [EngineOrder::FullAhead, EngineOrder::Stop], 0.0);
            let time = last.last().expect("the track has points").time;
            assert!(time < LONGEST, "{model:?} is still running after {time} s");
            assert!(run(EngineOrder::FullAstern) < 0.7 * run(EngineOrder::Stop));
        }
    }
}
