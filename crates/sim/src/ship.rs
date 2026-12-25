//! Manoeuvring model of the ship under command.
//!
//! The model is deliberately small: a quadratic surge equation, a yaw equation
//! of the Nomoto family with quadratic damping, and a sway speed that follows
//! the turn. Its coefficients are derived from figures found on a wheelhouse
//! poster (speed, turning diameter, stopping distance), so a ship can be
//! described without hydrodynamic data.
//!
//! Known limits: no shallow water or bank effect, no wind-induced yaw, and twin
//! screws always work together.

use crate::environment::Environment;
use crate::geo::{KNOT, Vec2, wrap_pi, wrap_tau};

/// Hard-over rudder angle.
pub const MAX_RUDDER: f64 = 35.0 * std::f64::consts::PI / 180.0;
/// Largest rudder angle the autopilot may use.
const AUTOPILOT_RUDDER_LIMIT: f64 = 20.0 * std::f64::consts::PI / 180.0;
/// Astern thrust compared with ahead thrust at the same revolutions.
const ASTERN_EFFICIENCY: f64 = 0.45;
/// Share of the flow over the rudder that comes from the propeller.
const PROPELLER_WASH: f64 = 0.3;
/// Sideways speed at the centre of the ship, per unit of `rate * length`.
const SWAY_PER_TURN: f64 = 0.33;
/// Air drag along the ship compared with water drag, at equal speeds.
const HEAD_WIND_DRAG: f64 = 0.002;
/// Speed above which a bow thruster quickly becomes useless.
const THRUSTER_FADE_SPEED: f64 = 2.5;
/// Sideways speed given by a bow thruster at full power.
const THRUSTER_SWAY: f64 = 0.25;

/// Ships that can be commanded.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShipModel {
    Container,
    Bulk,
    Ferry,
}

/// Particulars of a ship, as on its pilot card.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Particulars {
    pub length: f64,
    pub beam: f64,
    pub draught: f64,
    /// Height of the radar antenna above the water.
    pub antenna_height: f64,
    /// Speed at full ahead in calm water.
    pub full_speed: f64,
    pub full_rpm: f64,
    /// Steady turning diameter with hard-over rudder, in ship lengths.
    pub turning_diameter: f64,
    /// Speed kept in that steady turn, as a fraction of the approach speed.
    pub turning_speed_ratio: f64,
    /// Distance run while drag alone divides the speed by e, in ship lengths.
    pub coasting: f64,
    /// Yaw response to small rudder angles.
    pub yaw_gain: f64,
    /// Yaw inertia; larger values answer the helm later.
    pub yaw_inertia: f64,
    /// Seconds from stop to full ahead revolutions.
    pub engine_time: f64,
    /// Rudder speed in radians per second.
    pub rudder_rate: f64,
    /// Rate of turn at rest with full bow thruster, or zero without one.
    pub thruster_rate: f64,
    /// Leeway at rest per unit of beam wind.
    pub leeway: f64,
}

impl ShipModel {
    pub const ALL: [Self; 3] = [Self::Container, Self::Bulk, Self::Ferry];

    pub fn particulars(self) -> Particulars {
        match self {
            Self::Container => Particulars {
                length: 300.0,
                beam: 40.0,
                draught: 13.0,
                antenna_height: 50.0,
                full_speed: 22.0 * KNOT,
                full_rpm: 100.0,
                turning_diameter: 3.6,
                turning_speed_ratio: 0.62,
                coasting: 15.0,
                yaw_gain: 1.4,
                yaw_inertia: 1.6,
                engine_time: 90.0,
                rudder_rate: 2.5f64.to_radians(),
                thruster_rate: 0.0,
                leeway: 0.045,
            },
            Self::Bulk => Particulars {
                length: 225.0,
                beam: 32.0,
                draught: 14.0,
                antenna_height: 38.0,
                full_speed: 14.5 * KNOT,
                full_rpm: 90.0,
                turning_diameter: 2.9,
                turning_speed_ratio: 0.5,
                coasting: 18.0,
                yaw_gain: 1.7,
                yaw_inertia: 2.4,
                engine_time: 75.0,
                rudder_rate: 2.4f64.to_radians(),
                thruster_rate: 0.0,
                leeway: 0.025,
            },
            Self::Ferry => Particulars {
                length: 185.0,
                beam: 28.0,
                draught: 6.5,
                antenna_height: 35.0,
                full_speed: 24.0 * KNOT,
                full_rpm: 140.0,
                turning_diameter: 3.0,
                turning_speed_ratio: 0.62,
                coasting: 11.0,
                yaw_gain: 1.7,
                yaw_inertia: 1.1,
                engine_time: 35.0,
                rudder_rate: 4.0f64.to_radians(),
                thruster_rate: 25f64.to_radians() / 60.0,
                leeway: 0.06,
            },
        }
    }
}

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
        let turn_drag = (1.0 / speed_squared - 1.0) / rate.powi(2);
        let rudder_flow = (1.0 - PROPELLER_WASH) + PROPELLER_WASH / speed_squared;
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
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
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
    /// The autopilot keeps a true heading.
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
            position,
            heading: wrap_tau(heading),
            surge: speed,
            sway: 0.0,
            rate_of_turn: 0.0,
            rudder: 0.0,
            revolutions,
            ground_velocity: Vec2::from_bearing(heading, speed),
        }
    }

    pub fn model(&self) -> ShipModel {
        self.model
    }

    pub fn particulars(&self) -> &Particulars {
        &self.particulars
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

    /// Actual rudder angle, positive to starboard.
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

    /// Whether this ship has a bow thruster.
    pub fn has_thruster(&self) -> bool {
        self.particulars.thruster_rate > 0.0
    }

    /// Moves the ship forward by `dt` seconds.
    pub fn step(&mut self, dt: f64, env: &Environment) {
        let p = &self.particulars;
        let c = &self.coefficients;

        let ordered = self.ordered_rudder().clamp(-MAX_RUDDER, MAX_RUDDER);
        self.rudder = approach(self.rudder, ordered, p.rudder_rate * dt);
        self.revolutions = approach(
            self.revolutions,
            self.engine.revolutions(),
            dt / p.engine_time,
        );

        // Wind seen from the ship, split along and across the keel.
        let ahead = Vec2::from_bearing(self.heading, 1.0);
        let starboard = Vec2::new(ahead.y, -ahead.x);
        let wind = env.wind() - self.ground_velocity;
        let (wind_ahead, wind_across) = (wind.dot(ahead), wind.dot(starboard));

        // Surge: thrust against drag. At full ahead both balance at full speed.
        let n = self.revolutions;
        let efficiency = if n >= 0.0 { 1.0 } else { ASTERN_EFFICIENCY };
        let thrust = n * n.abs() * efficiency * p.full_speed.powi(2);
        let u = self.surge;
        let turn_drag = c.turn_drag * (self.rate_of_turn * p.length).powi(2) * u.signum();
        let wind_drag = HEAD_WIND_DRAG * wind_ahead * wind_ahead.abs();
        let surge_acceleration = c.drag * (thrust - u * u.abs() - turn_drag + wind_drag);

        // Yaw: rudder and thruster against damping.
        let wash = (n.max(0.0) * p.full_speed).powi(2);
        let rudder_flow = (1.0 - PROPELLER_WASH) * u * u.abs() + PROPELLER_WASH * wash;
        let r = self.rate_of_turn;
        let rudder_yaw = p.yaw_gain * self.rudder * rudder_flow / p.length.powi(2);
        let damping = u.abs() * r / p.length + c.yaw_damping * r * r.abs();
        let thruster_fade = (-(u / THRUSTER_FADE_SPEED).powi(2)).exp();
        let thruster = self.thruster.clamp(-1.0, 1.0) * thruster_fade;
        let yaw_acceleration = (rudder_yaw - damping) / p.yaw_inertia + thruster * c.thruster;

        // Sway: the hull slides outwards in a turn and downwind.
        let leeway = p.leeway * wind_across / (1.0 + u.abs() / 2.0);
        let thruster_sway = if self.has_thruster() {
            thruster * THRUSTER_SWAY
        } else {
            0.0
        };
        let settled_sway = -SWAY_PER_TURN * r * p.length + leeway + thruster_sway;
        let settling_time = 0.5 * p.length / u.abs().max(2.0);

        self.surge += surge_acceleration * dt;
        self.rate_of_turn += yaw_acceleration * dt;
        self.sway += (settled_sway - self.sway) * (dt / settling_time).min(1.0);
        self.heading = wrap_tau(self.heading + self.rate_of_turn * dt);

        let ahead = Vec2::from_bearing(self.heading, 1.0);
        let starboard = Vec2::new(ahead.y, -ahead.x);
        self.ground_velocity = ahead * self.surge + starboard * self.sway + env.current();
        self.position += self.ground_velocity * dt;
    }

    fn ordered_rudder(&self) -> f64 {
        match self.steering {
            SteeringMode::Manual { rudder } => rudder,
            SteeringMode::Autopilot { heading } => {
                // Proportional and rate terms, scaled so that the response
                // stays well damped at any speed.
                let error = wrap_pi(heading - self.heading);
                let ship_time = self.particulars.length / self.surge.abs().max(1.0);
                let order = error - 1.6 * ship_time * self.rate_of_turn;
                order.clamp(-AUTOPILOT_RUDDER_LIMIT, AUTOPILOT_RUDDER_LIMIT)
            }
        }
    }
}

/// Moves `value` towards `target` by at most `step`.
fn approach(value: f64, target: f64, step: f64) -> f64 {
    value + (target - value).clamp(-step, step)
}

#[cfg(test)]
mod tests {
    use super::*;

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
            run(&mut s, 1500.0, &Environment::default());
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
            assert!((2.0..4.5).contains(&advance), "{model:?} advance {advance}");
            assert!(
                (2.0..5.0).contains(&tactical),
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
            assert!((5.0..15.0).contains(&distance), "{model:?}: {distance}");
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
    fn telegraph_stops_at_both_ends() {
        assert_eq!(EngineOrder::FullAhead.shifted(1), EngineOrder::FullAhead);
        assert_eq!(EngineOrder::Stop.shifted(-1), EngineOrder::DeadSlowAstern);
        assert_eq!(EngineOrder::Stop.shifted(-9), EngineOrder::FullAstern);
    }
}
