//! Manoeuvring model of the ship under command.
//!
//! The model is deliberately small: a quadratic surge equation, a yaw equation
//! of the Nomoto family with quadratic damping, and a sway speed that follows
//! the turn. Its coefficients are derived from figures found on a wheelhouse
//! poster (speed, turning diameter, stopping distance), so a ship can be
//! described without hydrodynamic data.
//!
//! Known limits: no shallow water or bank effect, no wind-induced yaw, and twin
//! screws always work together, turned by the same angle on ships with
//! azimuth drives.

use std::f64::consts::{FRAC_PI_2, PI};

use crate::autopilot::{Autopilot, Helm};
use crate::environment::Environment;
use crate::faults::Faults;
use crate::geo::{Vec2, wrap_pi, wrap_tau};
use crate::particulars::{Particulars, ShipModel};
use crate::signals::OwnSignals;
use crate::target::VesselKind;

/// Hard-over rudder angle. Azimuth drives turn further, but only by hand.
pub const MAX_RUDDER: f64 = 35.0 * std::f64::consts::PI / 180.0;
/// Pumps that must run to move the rudder at full speed.
const FULL_PUMPS: usize = 2;
/// How much faster the engine stops when its fuel is cut.
const FUEL_CUT: f64 = 4.0;
/// Astern thrust compared with ahead thrust at the same revolutions.
const ASTERN_EFFICIENCY: f64 = 0.45;
/// Sideways speed at the centre of the ship, per unit of `rate * length`.
const SWAY_PER_TURN: f64 = 0.33;
/// Air drag along the ship compared with water drag, at equal speeds.
const HEAD_WIND_DRAG: f64 = 0.002;
/// Speed above which a bow thruster quickly becomes useless.
const THRUSTER_FADE_SPEED: f64 = 2.5;
/// Sideways speed given by a bow thruster, per unit of `rate * length`.
const THRUSTER_SWAY: f64 = 0.19;
/// Speed above which azimuth drives no longer push the ship sideways.
const DRIVE_FADE_SPEED: f64 = 4.0;

/// Coefficients worked out once from the particulars.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Coefficients {
    /// Quadratic water drag, per metre.
    drag: f64,
    /// Extra drag caused by turning.
    turn_drag: f64,
    /// Quadratic yaw damping.
    yaw_damping: f64,
    /// Yaw acceleration of the bow thruster at rest.
    thruster: f64,
}

impl Coefficients {
    fn new(p: &Particulars) -> Self {
        // Everything here is written for the steady hard-over turn, where the
        // yaw rate made dimensionless by `speed / length` is `2 / diameter`.
        let rate = 2.0 / p.turning_diameter;
        let speed_squared = p.turning_speed_ratio.powi(2);
        // Drives turned to one side push the ship ahead a little less.
        let ahead = if p.azimuth.is_some() {
            MAX_RUDDER.cos()
        } else {
            1.0
        };
        let turn_drag = (ahead / speed_squared - 1.0) / rate.powi(2);
        let wash = p.wash();
        let rudder_flow = (1.0 - wash) + wash / speed_squared;
        let yaw_damping = (p.yaw_gain * MAX_RUDDER * rudder_flow - rate) / rate.powi(2);
        Self {
            drag: 1.0 / (p.coasting * p.length),
            turn_drag,
            yaw_damping,
            thruster: yaw_damping * p.thruster_rate.powi(2) / p.yaw_inertia,
        }
    }
}

/// Engine telegraph positions.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum EngineOrder {
    FullAstern,
    HalfAstern,
    SlowAstern,
    DeadSlowAstern,
    Stop,
    DeadSlowAhead,
    SlowAhead,
    HalfAhead,
    FullAhead,
}

impl EngineOrder {
    pub const ALL: [Self; 9] = [
        Self::FullAstern,
        Self::HalfAstern,
        Self::SlowAstern,
        Self::DeadSlowAstern,
        Self::Stop,
        Self::DeadSlowAhead,
        Self::SlowAhead,
        Self::HalfAhead,
        Self::FullAhead,
    ];

    /// Ordered revolutions as a fraction of full ahead.
    pub fn revolutions(self) -> f64 {
        match self {
            Self::FullAstern => -0.9,
            Self::HalfAstern => -0.65,
            Self::SlowAstern => -0.45,
            Self::DeadSlowAstern => -0.3,
            Self::Stop => 0.0,
            Self::DeadSlowAhead => 0.3,
            Self::SlowAhead => 0.45,
            Self::HalfAhead => 0.65,
            Self::FullAhead => 1.0,
        }
    }

    /// Next position towards full ahead (`+1`) or full astern (`-1`).
    pub fn shifted(self, steps: isize) -> Self {
        let last = Self::ALL.len() as isize - 1;
        Self::ALL[(self as isize + steps).clamp(0, last) as usize]
    }
}

/// Who moves the rudder.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum SteeringMode {
    /// The rudder goes to the ordered angle; starboard is positive.
    Manual { rudder: f64 },
    /// The rudder moves as long as the tiller is held: to port at -1, to
    /// starboard at 1. It stays where it is at 0.
    NonFollowUp { tiller: f64 },
    /// The autopilot keeps a true heading, or a course over the ground.
    Autopilot { heading: f64 },
}

/// The ship under command: orders given and resulting motion.
#[derive(Debug, Clone)]
pub struct OwnShip {
    model: ShipModel,
    particulars: Particulars,
    coefficients: Coefficients,

    pub engine: EngineOrder,
    pub steering: SteeringMode,
    /// Bow thruster order from -1 (port) to 1 (starboard).
    pub thruster: f64,
    pub autopilot: Autopilot,
    /// Steering gear pumps running: two main ones, then the standby.
    pub pumps: [bool; 3],
    /// Fuel cut, whatever the telegraph says.
    pub emergency_stop: bool,
    pub faults: Faults,
    pub signals: OwnSignals,

    position: Vec2,
    heading: f64,
    /// Speed through the water, ahead and to starboard.
    surge: f64,
    sway: f64,
    rate_of_turn: f64,
    rudder: f64,
    /// Actual revolutions as a fraction of full ahead.
    revolutions: f64,
    ground_velocity: Vec2,
    /// Distance run through the water.
    distance: f64,
}

impl OwnShip {
    /// Ship already steady on its heading at the speed of the engine order.
    pub fn new(model: ShipModel, position: Vec2, heading: f64, engine: EngineOrder) -> Self {
        let particulars = model.particulars();
        let revolutions = engine.revolutions();
        let speed = if revolutions >= 0.0 {
            revolutions
        } else {
            revolutions * ASTERN_EFFICIENCY.sqrt()
        } * particulars.full_speed;
        Self {
            model,
            particulars,
            coefficients: Coefficients::new(&particulars),
            engine,
            steering: SteeringMode::Manual { rudder: 0.0 },
            thruster: 0.0,
            autopilot: Autopilot::default(),
            pumps: [true, true, false],
            emergency_stop: false,
            faults: Faults::default(),
            signals: OwnSignals::default(),
            position,
            heading: wrap_tau(heading),
            surge: speed,
            sway: 0.0,
            rate_of_turn: 0.0,
            rudder: 0.0,
            revolutions,
            ground_velocity: Vec2::from_bearing(heading, speed),
            distance: 0.0,
        }
    }

    pub fn model(&self) -> ShipModel {
        self.model
    }

    pub fn particulars(&self) -> &Particulars {
        &self.particulars
    }

    /// Goes on for less than a step without any change of speed.
    pub(crate) fn glide(&mut self, dt: f64) {
        self.position += self.ground_velocity * dt;
        self.heading = wrap_tau(self.heading + self.rate_of_turn * dt);
    }

    pub fn position(&self) -> Vec2 {
        self.position
    }

    pub fn heading(&self) -> f64 {
        self.heading
    }

    /// Radians per second, positive to starboard.
    pub fn rate_of_turn(&self) -> f64 {
        self.rate_of_turn
    }

    /// Largest angle that can be ordered by hand.
    pub fn largest_angle(&self) -> f64 {
        if self.particulars.azimuth.is_some() {
            PI
        } else {
            MAX_RUDDER
        }
    }

    /// Actual rudder angle, or angle of the drives. It is positive when it
    /// turns the ship to starboard.
    pub fn rudder(&self) -> f64 {
        self.rudder
    }

    pub fn rpm(&self) -> f64 {
        self.revolutions * self.particulars.full_rpm
    }

    /// Speed through the water along the keel, as a log would show it.
    pub fn speed_through_water(&self) -> f64 {
        self.surge
    }

    /// Velocity over the ground.
    pub fn velocity(&self) -> Vec2 {
        self.ground_velocity
    }

    /// Velocity through the water, side slip included.
    pub fn water_velocity(&self) -> Vec2 {
        let ahead = Vec2::from_bearing(self.heading, 1.0);
        ahead * self.surge + Vec2::new(ahead.y, -ahead.x) * self.sway
    }

    /// Velocity over the ground of a point of the keel, along the ship then to
    /// starboard. `ahead` is counted from the middle of the ship.
    pub fn velocity_at(&self, ahead: f64) -> [f64; 2] {
        let bow = Vec2::from_bearing(self.heading, 1.0);
        let starboard = Vec2::new(bow.y, -bow.x);
        let across = self.ground_velocity.dot(starboard) + self.rate_of_turn * ahead;
        [self.ground_velocity.dot(bow), across]
    }

    /// Part of the velocity over the ground the log does not see: current,
    /// leeway and side slip.
    pub fn drift(&self) -> Vec2 {
        self.ground_velocity - Vec2::from_bearing(self.heading, self.surge)
    }

    /// Distance run through the water since the start.
    pub fn distance(&self) -> f64 {
        self.distance
    }

    /// Type of vessel seen by the others.
    pub fn kind(&self) -> VesselKind {
        self.model.kind()
    }

    /// Whether this ship has a bow thruster.
    pub fn has_thruster(&self) -> bool {
        self.particulars.thruster_rate > 0.0
    }

    /// Steering gear pumps that really run.
    pub fn working_pumps(&self) -> [bool; 3] {
        self.pumps.map(|on| on && !self.faults.steering)
    }

    /// Puts the ship somewhere else, as she is.
    pub fn place(&mut self, position: Vec2) {
        self.position = position;
    }

    /// Moves the ship forward by `dt` seconds.
    pub fn step(&mut self, dt: f64, env: &Environment) {
        let ordered = self.ordered_rudder(dt);
        let p = &self.particulars;
        let c = &self.coefficients;
        let pumps = self.working_pumps().iter().filter(|&&runs| runs).count();
        let strength = pumps.min(FULL_PUMPS) as f64 / FULL_PUMPS as f64;
        let step = p.rudder_rate * strength * dt;
        self.rudder = if p.azimuth.is_some() {
            // The drives take the shortest way, astern as well as ahead.
            let ordered = self.rudder + wrap_pi(ordered - self.rudder);
            wrap_pi(approach(self.rudder, ordered, step))
        } else {
            approach(self.rudder, ordered.clamp(-MAX_RUDDER, MAX_RUDDER), step)
        };
        let (revolutions, haste) = if self.emergency_stop || self.faults.engine {
            (0.0, FUEL_CUT)
        } else {
            (self.engine.revolutions(), 1.0)
        };
        self.revolutions = approach(self.revolutions, revolutions, haste * dt / p.engine_time);

        // Wind seen from the ship, split along and across the keel.
        let ahead = Vec2::from_bearing(self.heading, 1.0);
        let starboard = Vec2::new(ahead.y, -ahead.x);
        let wind = env.wind() - self.ground_velocity;
        let (wind_ahead, wind_across) = (wind.dot(ahead), wind.dot(starboard));

        // Surge: thrust against drag. At full ahead both balance at full speed.
        let n = self.revolutions;
        let efficiency = if n >= 0.0 { 1.0 } else { ASTERN_EFFICIENCY };
        let (push_across, push_ahead) = match p.azimuth {
            Some(_) => self.rudder.sin_cos(),
            None => (0.0, 1.0),
        };
        let thrust = n * n.abs() * efficiency * push_ahead * p.full_speed.powi(2);
        let u = self.surge;
        let turn_drag = c.turn_drag * (self.rate_of_turn * p.length).powi(2) * u.signum();
        let wind_drag = HEAD_WIND_DRAG * wind_ahead * wind_ahead.abs();
        let surge_acceleration = c.drag * (thrust - u * u.abs() - turn_drag + wind_drag);

        // Yaw: rudder and thruster against damping.
        let r = self.rate_of_turn;
        let rudder_yaw = p.yaw_gain * self.steering_force() / p.length.powi(2);
        let damping = u.abs() * r / p.length + c.yaw_damping * r * r.abs();
        let thruster_fade = (-(u / THRUSTER_FADE_SPEED).powi(2)).exp();
        let thruster = self.thruster.clamp(-1.0, 1.0) * thruster_fade;
        let yaw_acceleration = (rudder_yaw - damping) / p.yaw_inertia + thruster * c.thruster;

        // Sway: the hull slides outwards in a turn and downwind.
        let leeway = p.leeway * wind_across / (1.0 + u.abs() / 2.0);
        let thruster_sway = thruster * THRUSTER_SWAY * p.thruster_rate * p.length;
        // Drives at the stern push it the other way than the bow turns.
        let drive_sway = p.azimuth.map_or(0.0, |drives| {
            let fade = (-(u / DRIVE_FADE_SPEED).powi(2)).exp();
            -drives.side_speed * n * n.abs() * push_across * fade
        });
        let settled_sway = -SWAY_PER_TURN * r * p.length + leeway + thruster_sway + drive_sway;
        let settling_time = 0.5 * p.length / u.abs().max(2.0);

        self.surge += surge_acceleration * dt;
        self.rate_of_turn += yaw_acceleration * dt;
        self.sway += (settled_sway - self.sway) * (dt / settling_time).min(1.0);
        self.heading = wrap_tau(self.heading + self.rate_of_turn * dt);

        let ahead = Vec2::from_bearing(self.heading, 1.0);
        let starboard = Vec2::new(ahead.y, -ahead.x);
        self.ground_velocity = ahead * self.surge + starboard * self.sway + env.current();
        self.position += self.ground_velocity * dt;
        self.distance += self.surge.abs() * dt;
    }

    fn ordered_rudder(&mut self, dt: f64) -> f64 {
        match self.steering {
            SteeringMode::Autopilot { heading } => self.steer(heading, dt),
            SteeringMode::Manual { rudder } => {
                self.autopilot.rest();
                rudder
            }
            SteeringMode::NonFollowUp { tiller } => {
                self.autopilot.rest();
                self.rudder + tiller * MAX_RUDDER
            }
        }
    }

    /// Rudder angle asked by the autopilot.
    fn steer(&mut self, course: f64, dt: f64) -> f64 {
        let p = &self.particulars;
        let flow = self.rudder_flow().max(1.0);
        let extra = self.coefficients.yaw_damping * p.length.powi(2) / (p.yaw_gain * flow);
        let helm = Helm {
            heading: self.heading,
            rate_of_turn: self.rate_of_turn,
            speed: self.surge,
            length: p.length,
            ground_velocity: self.ground_velocity,
            yaw_gain: p.yaw_gain,
            extra_rudder: extra,
        };
        self.autopilot.rudder(course, &helm, dt)
    }

    /// Squared speeds of the water along the rudder: that of the ship,
    /// negative going astern, then that of the propeller.
    fn flows(&self) -> [f64; 2] {
        let p = &self.particulars;
        let n = self.revolutions;
        let pushed = match p.azimuth {
            // A drive also steers with its propeller going astern.
            Some(_) if n < 0.0 => -ASTERN_EFFICIENCY * n * n,
            _ => n.max(0.0).powi(2),
        };
        let wash = p.wash();
        [
            (1.0 - wash) * self.surge * self.surge.abs(),
            wash * pushed * p.full_speed.powi(2),
        ]
    }

    /// Same, for small angles.
    fn rudder_flow(&self) -> f64 {
        self.flows().iter().sum()
    }

    /// Rudder angle multiplied by the squared speed of the water.
    fn steering_force(&self) -> f64 {
        let angle = self.rudder;
        let [along, pushed] = self.flows();
        if self.particulars.azimuth.is_none() || angle.abs() <= MAX_RUDDER {
            return angle * (along + pushed);
        }
        // Further round, the body of a drive no longer works as a rudder and
        // the propeller pushes across.
        let left = (1.0 - (angle.abs() - MAX_RUDDER) / (FRAC_PI_2 - MAX_RUDDER)).max(0.0);
        let across = angle.sin() / MAX_RUDDER.sin();
        MAX_RUDDER * (angle.signum() * left * along + across * pushed)
    }
}

/// Moves `value` towards `target` by at most `step`.
fn approach(value: f64, target: f64, step: f64) -> f64 {
    value + (target - value).clamp(-step, step)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::autopilot::{Control, TurnMode};
    use crate::geo::KNOT;

    const DT: f64 = 0.1;

    fn run(ship: &mut OwnShip, seconds: f64, env: &Environment) {
        for _ in 0..(seconds / DT) as usize {
            ship.step(DT, env);
        }
    }

    fn ship(model: ShipModel, engine: EngineOrder) -> OwnShip {
        OwnShip::new(model, Vec2::ZERO, 0.0, engine)
    }

    #[test]
    fn reaches_and_keeps_full_speed() {
        for model in ShipModel::ALL {
            let mut s = ship(model, EngineOrder::Stop);
            s.engine = EngineOrder::FullAhead;
            run(&mut s, 3600.0, &Environment::default());
            let ratio = s.speed_through_water() / s.particulars().full_speed;
            assert!((0.98..=1.0).contains(&ratio), "{model:?}: {ratio}");
            assert!(s.position().x.abs() < 1e-6, "{model:?} left its heading");
        }
    }

    #[test]
    fn hard_over_turn_matches_the_particulars() {
        for model in ShipModel::ALL {
            let mut s = ship(model, EngineOrder::FullAhead);
            s.steering = SteeringMode::Manual { rudder: MAX_RUDDER };
            run(&mut s, 3000.0, &Environment::default());
            let p = *s.particulars();
            let diameter = 2.0 * s.speed_through_water() / s.rate_of_turn() / p.length;
            let speed = s.speed_through_water() / p.full_speed;
            assert!(
                s.rate_of_turn() > 0.0,
                "starboard rudder turns to starboard"
            );
            assert!(
                (diameter - p.turning_diameter).abs() < 0.05,
                "{model:?}: {diameter}"
            );
            assert!(
                (speed - p.turning_speed_ratio).abs() < 0.02,
                "{model:?}: {speed}"
            );
        }
    }

    #[test]
    fn advance_and_tactical_diameter_meet_imo_criteria() {
        // IMO resolution MSC.137(76): advance under 4.5 lengths, tactical
        // diameter under 5 lengths.
        for model in ShipModel::ALL {
            let mut s = ship(model, EngineOrder::FullAhead);
            s.steering = SteeringMode::Manual { rudder: MAX_RUDDER };
            let length = s.particulars().length;
            while s.heading().to_degrees() < 90.0 {
                s.step(DT, &Environment::default());
            }
            let advance = s.position().y / length;
            while s.heading().to_degrees() < 180.0 {
                s.step(DT, &Environment::default());
            }
            let tactical = s.position().x / length;
            assert!((1.0..4.5).contains(&advance), "{model:?} advance {advance}");
            assert!(
                (1.0..5.0).contains(&tactical),
                "{model:?} tactical {tactical}"
            );
        }
    }

    #[test]
    fn crash_stop_takes_a_realistic_distance() {
        // The same resolution asks for at most 15 lengths.
        for model in ShipModel::ALL {
            let mut s = ship(model, EngineOrder::FullAhead);
            s.engine = EngineOrder::FullAstern;
            while s.speed_through_water() > 0.0 {
                s.step(DT, &Environment::default());
            }
            let distance = s.position().length() / s.particulars().length;
            // Small ships with powerful engines stop at once.
            let least = if model.particulars().length > 100.0 {
                5.0
            } else {
                1.5
            };
            assert!((least..15.0).contains(&distance), "{model:?}: {distance}");
        }
    }

    #[test]
    fn autopilot_settles_without_large_overshoot() {
        for model in ShipModel::ALL {
            for engine in [EngineOrder::SlowAhead, EngineOrder::FullAhead] {
                let mut s = ship(model, engine);
                let target = 60f64.to_radians();
                s.steering = SteeringMode::Autopilot { heading: target };
                let mut highest: f64 = 0.0;
                for _ in 0..(1800.0 / DT) as usize {
                    s.step(DT, &Environment::default());
                    highest = highest.max(wrap_pi(s.heading()));
                }
                let overshoot = (highest - target).to_degrees();
                let error = wrap_pi(s.heading() - target).to_degrees().abs();
                assert!(overshoot < 5.0, "{model:?} {engine:?}: {overshoot}");
                assert!(error < 0.5, "{model:?} {engine:?}: {error}");
            }
        }
    }

    #[test]
    fn autopilot_keeps_its_rate_of_turn_and_its_radius() {
        for model in ShipModel::ALL {
            let mut s = ship(model, EngineOrder::HalfAhead);
            s.steering = SteeringMode::Autopilot { heading: 3.0 };
            s.autopilot.rate = 12f64.to_radians() / 60.0;
            run(&mut s, 400.0, &Environment::default());
            let rate = s.rate_of_turn().to_degrees() * 60.0;
            assert!((11.0..12.5).contains(&rate), "{model:?}: {rate}");

            s.autopilot.turn = TurnMode::Radius;
            s.autopilot.radius = 2500.0;
            run(&mut s, 200.0, &Environment::default());
            let radius = s.speed_through_water() / s.rate_of_turn();
            assert!((2300.0..2700.0).contains(&radius), "{model:?}: {radius}");
        }
    }

    #[test]
    fn autopilot_can_keep_a_course_over_the_ground() {
        let current = Environment {
            current_set: 90f64.to_radians(),
            current_drift: 3.0 * KNOT,
            ..Default::default()
        };
        let mut s = ship(ShipModel::Bulk, EngineOrder::HalfAhead);
        s.steering = SteeringMode::Autopilot { heading: 0.0 };
        run(&mut s, 1200.0, &current);
        assert!(s.velocity().bearing().to_degrees() > 10.0);
        s.autopilot.control = Control::CourseOverGround;
        run(&mut s, 1800.0, &current);
        let course = wrap_pi(s.velocity().bearing()).to_degrees();
        assert!(course.abs() < 0.5, "{course}");
        assert!(
            wrap_pi(s.heading()) < -0.1,
            "she steers up into the current"
        );
    }

    #[test]
    fn the_off_course_alarm_waits_for_the_end_of_a_turn() {
        let calm = Environment::default();
        let mut s = ship(ShipModel::Ferry, EngineOrder::HalfAhead);
        s.steering = SteeringMode::Autopilot { heading: 1.5 };
        for _ in 0..6000 {
            s.step(DT, &calm);
            assert!(!s.autopilot.is_off_course());
        }
        // The rudder is stuck and the bow pushed away.
        s.pumps = [false; 3];
        s.rate_of_turn = 0.02;
        run(&mut s, 60.0, &calm);
        assert!(s.autopilot.is_off_course());
        s.steering = SteeringMode::Manual { rudder: 0.0 };
        s.step(DT, &calm);
        assert!(!s.autopilot.is_off_course());
    }

    #[test]
    fn the_tiller_moves_the_rudder_while_it_is_held() {
        let calm = Environment::default();
        let mut s = ship(ShipModel::Container, EngineOrder::HalfAhead);
        s.steering = SteeringMode::NonFollowUp { tiller: 1.0 };
        run(&mut s, 4.0, &calm);
        s.steering = SteeringMode::NonFollowUp { tiller: 0.0 };
        run(&mut s, 10.0, &calm);
        assert!((s.rudder().to_degrees() - 10.0).abs() < 0.1);
        s.steering = SteeringMode::NonFollowUp { tiller: -1.0 };
        run(&mut s, 60.0, &calm);
        assert!((s.rudder() + MAX_RUDDER).abs() < 1e-9);
    }

    #[test]
    fn pumps_set_the_speed_of_the_rudder() {
        let angle = |pumps| {
            let mut s = ship(ShipModel::Bulk, EngineOrder::Stop);
            s.pumps = pumps;
            s.steering = SteeringMode::Manual { rudder: MAX_RUDDER };
            run(&mut s, 5.0, &Environment::default());
            s.rudder()
        };
        let both = angle([true, true, false]);
        assert!((angle([true, false, false]) - both / 2.0).abs() < 1e-9);
        assert_eq!(angle([true, true, true]), both);
        assert_eq!(angle([false; 3]), 0.0);
    }

    #[test]
    fn an_emergency_stop_ignores_the_telegraph() {
        let mut s = ship(ShipModel::Container, EngineOrder::FullAhead);
        s.emergency_stop = true;
        run(&mut s, 30.0, &Environment::default());
        assert_eq!(s.rpm(), 0.0);
        s.emergency_stop = false;
        run(&mut s, 30.0, &Environment::default());
        assert!(s.rpm() > 30.0);
    }

    #[test]
    fn the_bow_swings_and_the_log_counts() {
        let mut s = ship(ShipModel::Container, EngineOrder::HalfAhead);
        s.steering = SteeringMode::Manual { rudder: 0.3 };
        run(&mut s, 200.0, &Environment::default());
        let half = s.particulars().length / 2.0;
        assert!(s.velocity_at(half)[1] > 0.0 && s.velocity_at(-half)[1] < 0.0);
        assert!(s.distance() > s.position().length());
        assert!(s.drift().length() > 0.1);
    }

    #[test]
    fn autopilot_turns_the_short_way() {
        let mut s = OwnShip::new(
            ShipModel::Ferry,
            Vec2::ZERO,
            10f64.to_radians(),
            EngineOrder::HalfAhead,
        );
        s.steering = SteeringMode::Autopilot {
            heading: 350f64.to_radians(),
        };
        run(&mut s, 30.0, &Environment::default());
        assert!(s.rate_of_turn() < 0.0);
    }

    #[test]
    fn current_and_wind_carry_a_stopped_ship() {
        let current = Environment {
            current_set: 90f64.to_radians(),
            current_drift: 2.0 * KNOT,
            ..Default::default()
        };
        let mut s = ship(ShipModel::Bulk, EngineOrder::Stop);
        run(&mut s, 60.0, &current);
        // Still air pushes back slightly on a ship carried by the current.
        assert!((0.95..=1.0).contains(&(s.velocity().x / (2.0 * KNOT))));
        assert!(s.speed_through_water().abs() < 0.01);

        let west_wind = Environment {
            wind_from: 270f64.to_radians(),
            wind_speed: 15.0,
            ..Default::default()
        };
        let mut s = ship(ShipModel::Ferry, EngineOrder::Stop);
        run(&mut s, 600.0, &west_wind);
        assert!((0.3..1.2).contains(&s.velocity().x), "{:?}", s.velocity());
    }

    #[test]
    fn bow_thruster_only_works_at_low_speed() {
        let turn = |engine| {
            let mut s = ship(ShipModel::Ferry, engine);
            s.thruster = 1.0;
            run(&mut s, 300.0, &Environment::default());
            s.rate_of_turn().to_degrees() * 60.0
        };
        assert!((20.0..26.0).contains(&turn(EngineOrder::Stop)));
        assert!(turn(EngineOrder::FullAhead).abs() < 0.5);
        assert!(!ship(ShipModel::Bulk, EngineOrder::Stop).has_thruster());
    }

    #[test]
    fn azimuth_drives_turn_a_ship_on_the_spot() {
        for (model, least) in [(ShipModel::Tug, 300.0), (ShipModel::Supply, 60.0)] {
            let mut s = ship(model, EngineOrder::Stop);
            s.engine = EngineOrder::FullAhead;
            s.steering = SteeringMode::Manual { rudder: FRAC_PI_2 };
            // The drives are first turned, or she would leave.
            s.emergency_stop = true;
            run(&mut s, 20.0, &Environment::default());
            s.emergency_stop = false;
            run(&mut s, 120.0, &Environment::default());
            let rate = s.rate_of_turn().to_degrees() * 60.0;
            assert!(rate > least, "{model:?}: {rate} degrees per minute");
            assert!(s.speed_through_water().abs() < 0.5 * KNOT);
            let gone = s.position().length() / s.particulars().length;
            assert!(gone < 1.5, "{model:?} went {gone} lengths away");
        }
    }

    #[test]
    fn drives_turned_astern_stop_the_ship_sooner() {
        let stop = |rudder: f64, engine| {
            let mut s = ship(ShipModel::Tug, EngineOrder::FullAhead);
            s.engine = engine;
            s.steering = SteeringMode::Manual { rudder };
            let mut time = 0.0;
            while s.speed_through_water() > 0.0 {
                s.step(DT, &Environment::default());
                time += DT;
            }
            time
        };
        assert!(stop(PI, EngineOrder::FullAhead) < stop(0.0, EngineOrder::FullAstern));
    }

    #[test]
    fn a_supply_vessel_can_move_sideways() {
        let mut s = ship(ShipModel::Supply, EngineOrder::Stop);
        // The drives push the stern to starboard, the thruster the bow.
        s.steering = SteeringMode::Manual { rudder: -FRAC_PI_2 };
        run(&mut s, 20.0, &Environment::default());
        s.engine = EngineOrder::DeadSlowAhead;
        let mut turned: f64 = 0.0;
        for _ in 0..3000 {
            // The officer gives the thruster what keeps the heading.
            let error = -wrap_pi(s.heading()) - 20.0 * s.rate_of_turn();
            s.thruster = (10.0 * error).clamp(-1.0, 1.0);
            s.step(DT, &Environment::default());
            turned = turned.max(wrap_pi(s.heading()).abs());
        }
        let at = s.position();
        assert!(at.x > 60.0 && at.x > 4.0 * at.y.abs(), "{at:?}");
        assert!(turned < 0.2, "{turned}");
    }

    #[test]
    fn telegraph_stops_at_both_ends() {
        assert_eq!(EngineOrder::FullAhead.shifted(1), EngineOrder::FullAhead);
        assert_eq!(EngineOrder::Stop.shifted(-1), EngineOrder::DeadSlowAstern);
        assert_eq!(EngineOrder::Stop.shifted(-9), EngineOrder::FullAstern);
    }
}
