//! Settings of the autopilot and what it asks from the rudder.

use crate::geo::{NM, Vec2, wrap_pi};

/// How strongly the rate of turn is held back.
const RATE_GAIN: f64 = 1.6;
/// Seconds over which the drift angle is averaged.
const DRIFT_TIME: f64 = 60.0;
/// Speed under which the course over the ground means nothing.
const SLOWEST: f64 = 0.5;

/// What the autopilot keeps on the set course.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Control {
    Heading,
    /// The course over the ground, by steering up into wind and current.
    CourseOverGround,
}

/// What limits the turns.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TurnMode {
    Rate,
    Radius,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Autopilot {
    pub control: Control,
    pub turn: TurnMode,
    /// Fastest turn, in radians per second.
    pub rate: f64,
    /// Tightest turn, in metres.
    pub radius: f64,
    /// Largest rudder angle.
    pub rudder_limit: f64,
    /// Difference with the set course that raises the alarm.
    pub off_course_limit: f64,
    /// Average angle from the heading to the course over the ground.
    drift: f64,
    /// Course the ship has been brought to: the alarm waits for that.
    reached: Option<f64>,
    off_course: bool,
}

impl Default for Autopilot {
    fn default() -> Self {
        Self {
            control: Control::Heading,
            turn: TurnMode::Rate,
            rate: 20f64.to_radians() / 60.0,
            radius: NM,
            rudder_limit: 20f64.to_radians(),
            off_course_limit: 10f64.to_radians(),
            drift: 0.0,
            reached: None,
            off_course: false,
        }
    }
}

/// Motion of the ship and how she answers her rudder.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Helm {
    pub heading: f64,
    pub rate_of_turn: f64,
    pub speed: f64,
    pub length: f64,
    pub ground_velocity: Vec2,
    /// Rate of turn per unit of rudder, without its dimensions.
    pub yaw_gain: f64,
    /// Rudder needed beyond the linear part, per squared rate of turn.
    pub extra_rudder: f64,
}

impl Autopilot {
    /// Whether the ship has left the course she was kept on.
    pub fn is_off_course(&self) -> bool {
        self.off_course
    }

    /// Forgets the course kept so far, when the autopilot is not steering.
    pub(crate) fn rest(&mut self) {
        self.reached = None;
        self.off_course = false;
        self.drift = 0.0;
    }

    /// Rudder angle that brings the ship to a course and keeps her there.
    pub(crate) fn rudder(&mut self, course: f64, helm: &Helm, dt: f64) -> f64 {
        let over_ground = helm.ground_velocity;
        let drift = if over_ground.length() > SLOWEST {
            wrap_pi(over_ground.bearing() - helm.heading)
        } else {
            0.0
        };
        self.drift += wrap_pi(drift - self.drift) * (dt / DRIFT_TIME).min(1.0);
        let correction = match self.control {
            Control::Heading => 0.0,
            // Going astern or carried by the current, steering up is useless.
            Control::CourseOverGround => self.drift.clamp(-0.5, 0.5),
        };
        let error = wrap_pi(course - helm.heading - correction);
        self.watch(course, error);

        // The wanted rate of turn shrinks as the course comes near. Without a
        // limit this is the usual sum of a course and a rate term.
        let ship_time = helm.length / helm.speed.abs().max(1.0);
        let rate_for = |rudder: f64| rudder / ship_time;
        let steady = 1.0 / helm.yaw_gain;
        let limit = match self.turn {
            TurnMode::Rate => self.rate,
            TurnMode::Radius => helm.speed.abs() / self.radius.max(1.0),
        };
        let wanted = (rate_for(error) / (RATE_GAIN + steady)).clamp(-limit, limit);
        let order = ship_time * (steady * wanted + RATE_GAIN * (wanted - helm.rate_of_turn))
            + helm.extra_rudder * wanted * wanted.abs();
        order.clamp(-self.rudder_limit, self.rudder_limit)
    }

    fn watch(&mut self, course: f64, error: f64) {
        let is_near = error.abs() <= self.off_course_limit;
        if is_near {
            self.reached = Some(course);
        } else if self.reached.is_some_and(|c| c != course) {
            // A new course was set: the ship is given time to turn.
            self.reached = None;
        }
        self.off_course = !is_near && self.reached.is_some();
    }
}
