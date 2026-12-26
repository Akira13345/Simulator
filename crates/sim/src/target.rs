//! Target ships. Their motion is simplified: they turn on a fixed radius and
//! change speed steadily, which is all an observer on the bridge can notice.

use std::collections::VecDeque;

use crate::ais::Identity;
use crate::collision::Hull;
use crate::conduct::{self, Conduct, Seen};
use crate::environment::Environment;
use crate::geo::{NM, Vec2, wrap_pi, wrap_tau};
use crate::signals::Condition;

/// Radius of a target's turns, in ship lengths.
const TURN_RADIUS: f64 = 2.5;
/// Speed gained or lost per second.
const ACCELERATION: f64 = 0.02;
/// A waypoint counts as reached at least this close.
const WAYPOINT_RADIUS: f64 = 0.1 * NM;

/// Types of vessel met at sea.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VesselKind {
    Container,
    Bulk,
    Tanker,
    Ferry,
    Fishing,
    Sailing,
    Tug,
    Coaster,
    /// Very large crude carrier.
    Vlcc,
    /// Liquefied natural gas carrier.
    Gas,
    Cruise,
    CarCarrier,
    /// Offshore supply vessel.
    Supply,
}

impl VesselKind {
    pub const ALL: [Self; 13] = [
        Self::Container,
        Self::Bulk,
        Self::Tanker,
        Self::Ferry,
        Self::Fishing,
        Self::Sailing,
        Self::Tug,
        Self::Coaster,
        Self::Vlcc,
        Self::Gas,
        Self::Cruise,
        Self::CarCarrier,
        Self::Supply,
    ];

    /// Length and beam in metres.
    pub fn dimensions(self) -> (f64, f64) {
        match self {
            Self::Container => (300.0, 40.0),
            Self::Bulk => (225.0, 32.0),
            Self::Tanker => (250.0, 44.0),
            Self::Ferry => (185.0, 28.0),
            Self::Fishing => (24.0, 7.0),
            Self::Sailing => (12.0, 4.0),
            Self::Tug => (32.0, 12.0),
            Self::Coaster => (90.0, 14.0),
            Self::Vlcc => (333.0, 60.0),
            Self::Gas => (295.0, 46.0),
            Self::Cruise => (330.0, 40.0),
            Self::CarCarrier => (200.0, 32.0),
            Self::Supply => (85.0, 18.0),
        }
    }

    /// Height of the hull and superstructure above the water, in metres.
    pub fn height(self) -> f64 {
        match self {
            Self::Container => 45.0,
            Self::Bulk => 30.0,
            Self::Tanker => 32.0,
            Self::Ferry => 34.0,
            Self::Fishing => 7.0,
            Self::Sailing => 14.0,
            Self::Tug => 12.0,
            Self::Coaster => 17.0,
            Self::Vlcc => 40.0,
            Self::Gas => 42.0,
            Self::Cruise => 52.0,
            Self::CarCarrier => 35.0,
            Self::Supply => 20.0,
        }
    }
}

/// What a target intends to do.
#[derive(Debug, Clone, PartialEq)]
pub enum Plan {
    /// Keep a true heading.
    Heading(f64),
    /// Sail through the waypoints, then keep the last heading.
    Route(VecDeque<Vec2>),
}

/// A ship moved by the simulator.
#[derive(Debug, Clone)]
pub struct Target {
    pub name: String,
    pub kind: VesselKind,
    pub plan: Plan,
    /// Speed through the water the target is aiming for.
    pub ordered_speed: f64,
    /// What its transponder says; `None` without a transponder.
    pub ais: Option<Identity>,
    pub conduct: Conduct,
    /// Heading steered to keep clear of another ship, instead of the plan.
    avoiding: Option<f64>,
    /// Closest she has been to own ship: distance and time.
    pub(crate) closest: Option<(f64, f64)>,
    /// Positions already passed.
    pub(crate) track: Vec<Vec2>,
    condition: Condition,
    position: Vec2,
    heading: f64,
    turn_rate: f64,
    speed: f64,
    ground_velocity: Vec2,
}

impl Target {
    /// Target already steady on its heading, or on its way to the first
    /// waypoint of its route.
    pub fn new(
        name: impl Into<String>,
        kind: VesselKind,
        position: Vec2,
        plan: Plan,
        speed: f64,
    ) -> Self {
        let heading = match &plan {
            Plan::Heading(heading) => *heading,
            Plan::Route(points) => points
                .front()
                .map_or(0.0, |&point| (point - position).bearing()),
        };
        Self {
            name: name.into(),
            kind,
            plan,
            ordered_speed: speed,
            ais: None,
            conduct: Conduct::default(),
            avoiding: None,
            closest: None,
            track: Vec::new(),
            condition: Condition::usual(kind),
            position,
            heading: wrap_tau(heading),
            turn_rate: 0.0,
            speed,
            ground_velocity: Vec2::from_bearing(heading, speed),
        }
    }

    /// Fits the target with a transponder.
    pub fn with_ais(mut self, mut identity: Identity) -> Self {
        identity.status = self.condition.nav_status();
        self.ais = Some(identity);
        self
    }

    pub fn with_conduct(mut self, conduct: Conduct) -> Self {
        self.conduct = conduct;
        self
    }

    /// Whether she left her plan to keep clear of another ship.
    pub fn is_avoiding(&self) -> bool {
        self.avoiding.is_some()
    }

    /// Closest she has been to own ship: distance and time.
    pub fn closest(&self) -> Option<(f64, f64)> {
        self.closest
    }

    /// Positions passed since the start, at regular intervals.
    pub fn track(&self) -> &[Vec2] {
        &self.track
    }

    pub fn hull(&self) -> Hull {
        let (length, beam) = self.kind.dimensions();
        Hull {
            position: self.position,
            heading: self.heading,
            length,
            beam,
        }
    }

    /// Puts the target somewhere else. Her route does not move.
    pub fn place(&mut self, position: Vec2) {
        self.position = position;
        self.track.clear();
        self.closest = None;
    }

    /// Carries out the orders at once: only makes sense before the start.
    pub fn settle(&mut self) {
        self.avoiding = None;
        let is_fixed = self.condition.is_fixed();
        self.speed = if is_fixed { 0.0 } else { self.ordered_speed };
        self.turn_rate = 0.0;
        self.heading = match &self.plan {
            Plan::Heading(heading) => wrap_tau(*heading),
            Plan::Route(points) => points
                .front()
                .map_or(self.heading, |&point| (point - self.position).bearing()),
        };
        self.ground_velocity = Vec2::from_bearing(self.heading, self.speed);
    }

    /// Heading that leads to `position`, which moves at `velocity` through the
    /// water, with the speed ordered. None if the target is too slow.
    pub fn collision_heading(&self, position: Vec2, velocity: Vec2) -> Option<f64> {
        let line = (position - self.position).bearing();
        let along = Vec2::from_bearing(line, 1.0);
        let across = velocity.dot(Vec2::new(along.y, -along.x));
        if across.abs() >= self.ordered_speed {
            return None;
        }
        let lead = (across / self.ordered_speed).asin();
        let closes = self.ordered_speed * lead.cos() > velocity.dot(along);
        closes.then(|| wrap_tau(line + lead))
    }

    /// Just ahead of her bow.
    pub(crate) fn stem(&self) -> Vec2 {
        let reach = self.kind.dimensions().0 / 2.0 + 60.0;
        self.position + Vec2::from_bearing(self.heading, reach)
    }

    /// Ends her voyage: she has reached her port.
    pub(crate) fn stop(&mut self) {
        self.plan = Plan::Heading(self.heading);
        self.avoiding = None;
        self.set_condition(Condition::AtAnchor);
    }

    /// How the other ships see her.
    pub(crate) fn seen(&self) -> Seen {
        Seen {
            position: self.position,
            velocity: self.ground_velocity,
            heading: self.heading,
            condition: self.condition,
        }
    }

    /// Looks at the other ships and decides whether to leave the plan. `own`
    /// is the rank of own ship among them.
    pub(crate) fn look_out(&mut self, others: &[Seen], own: usize, env: &Environment) {
        let without_own;
        let watched = match self.conduct {
            Conduct::Passive => {
                self.avoiding = None;
                return;
            }
            Conduct::Rules => others,
            Conduct::Careless => {
                without_own = [&others[..own], &others[own + 1..]].concat();
                &without_own
            }
        };
        let planned = self.planned_heading(env);
        let (me, speed) = (self.seen(), self.ordered_speed);
        self.avoiding = conduct::avoid(&me, planned, speed, self.avoiding, watched, env);
    }

    /// What the target is doing, shown by her lights and shapes.
    pub fn condition(&self) -> Condition {
        self.condition
    }

    /// Changes what the target is doing, and what her transponder says.
    pub fn set_condition(&mut self, condition: Condition) {
        self.condition = condition;
        if let Some(identity) = &mut self.ais {
            identity.status = condition.nav_status();
        }
        if condition.is_fixed() {
            self.speed = 0.0;
            self.turn_rate = 0.0;
            self.ground_velocity = Vec2::ZERO;
        }
    }

    /// Goes on for less than a step without any change of speed.
    pub(crate) fn glide(&mut self, dt: f64) {
        self.position += self.ground_velocity * dt;
        self.heading = wrap_tau(self.heading + self.turn_rate * dt);
    }

    pub fn position(&self) -> Vec2 {
        self.position
    }

    pub fn heading(&self) -> f64 {
        self.heading
    }

    /// Radians per second, positive to starboard.
    pub fn turn_rate(&self) -> f64 {
        self.turn_rate
    }

    /// Speed through the water.
    pub fn speed(&self) -> f64 {
        self.speed
    }

    /// Velocity over the ground.
    pub fn velocity(&self) -> Vec2 {
        self.ground_velocity
    }

    /// Moves the target forward by `dt` seconds.
    pub fn step(&mut self, dt: f64, env: &Environment) {
        if self.condition.is_fixed() {
            return;
        }
        let planned = self.planned_heading(env);
        let ordered = self.avoiding.unwrap_or(planned);
        let radius = TURN_RADIUS * self.kind.dimensions().0;
        let turn = self.speed.abs() / radius * dt;
        let error = wrap_pi(ordered - self.heading);
        let turned = error.clamp(-turn, turn);
        self.heading = wrap_tau(self.heading + turned);
        self.turn_rate = turned / dt;

        let change = ACCELERATION * dt;
        self.speed += (self.ordered_speed - self.speed).clamp(-change, change);

        self.ground_velocity = Vec2::from_bearing(self.heading, self.speed) + env.current();
        self.position += self.ground_velocity * dt;
    }

    fn planned_heading(&mut self, env: &Environment) -> f64 {
        let left_plan = self.avoiding.is_some();
        let points = match &mut self.plan {
            Plan::Heading(heading) => return *heading,
            Plan::Route(points) => points,
        };
        // Start the turn early enough to come out on the next leg.
        let radius = TURN_RADIUS * self.kind.dimensions().0;
        while let Some(&point) = points.front() {
            let lead = points.get(1).map_or(0.0, |&next| {
                let change = wrap_pi((next - point).bearing() - (point - self.position).bearing());
                radius * (change.abs() / 2.0).tan().min(2.0)
            });
            let to_point = point - self.position;
            // A point passed at a distance during a manoeuvre is behind.
            let next = points.get(1).copied().unwrap_or(point);
            let leg = next - point;
            let is_passed = left_plan && leg.dot(to_point) < 0.0;
            if !is_passed && to_point.length() > lead.max(WAYPOINT_RADIUS) {
                return heading_made_good(to_point.bearing(), self.speed, env.current());
            }
            points.pop_front();
        }
        self.plan = Plan::Heading(self.heading);
        self.heading
    }
}

/// Heading to steer so that the current does not push the ship off `course`.
fn heading_made_good(course: f64, speed: f64, current: Vec2) -> f64 {
    let along = Vec2::from_bearing(course, 1.0);
    let across = current.dot(Vec2::new(along.y, -along.x));
    if speed <= across.abs() {
        return course;
    }
    course - (across / speed).asin()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ais::NavStatus;
    use crate::geo::KNOT;

    const DT: f64 = 0.1;

    fn run(t: &mut Target, seconds: f64, env: &Environment) {
        for _ in 0..(seconds / DT) as usize {
            t.step(DT, env);
        }
    }

    #[test]
    fn keeps_heading_and_speed() {
        let mut t = Target::new(
            "A",
            VesselKind::Bulk,
            Vec2::ZERO,
            Plan::Heading(90f64.to_radians()),
            12.0 * KNOT,
        );
        run(&mut t, 3600.0, &Environment::default());
        assert!((t.position().x - 12.0 * NM).abs() < 1.0);
        assert!(t.position().y.abs() < 1e-6);
    }

    #[test]
    fn an_anchored_ship_stays_where_she_is() {
        let heading = Plan::Heading(0.0);
        let mut t = Target::new("A", VesselKind::Bulk, Vec2::ZERO, heading, 5.0)
            .with_ais(Identity::imaginary(1));
        t.set_condition(Condition::AtAnchor);
        let current = Environment {
            current_drift: 1.0,
            ..Environment::default()
        };
        run(&mut t, 60.0, &current);
        assert_eq!(t.position(), Vec2::ZERO);
        assert_eq!(t.velocity(), Vec2::ZERO);
        assert_eq!(t.ais.as_ref().map(|a| a.status), Some(NavStatus::AtAnchor));
        t.set_condition(Condition::UnderWay);
        run(&mut t, 600.0, &Environment::default());
        assert!((t.speed() - 5.0).abs() < 1e-9, "she sails again");
    }

    #[test]
    fn new_orders_are_followed_gradually() {
        let mut t = Target::new(
            "A",
            VesselKind::Container,
            Vec2::ZERO,
            Plan::Heading(0.0),
            20.0 * KNOT,
        );
        t.plan = Plan::Heading(270f64.to_radians());
        t.ordered_speed = 10.0 * KNOT;
        run(&mut t, 10.0, &Environment::default());
        assert!(wrap_pi(t.heading()) < 0.0, "turns to port, the short way");
        assert!(t.speed() > 19.0 * KNOT);
        run(&mut t, 600.0, &Environment::default());
        assert!((t.heading().to_degrees() - 270.0).abs() < 1e-6);
        assert!((t.speed() - 10.0 * KNOT).abs() < 1e-9);
    }

    #[test]
    fn follows_its_route_despite_the_current() {
        let env = Environment {
            current_set: 90f64.to_radians(),
            current_drift: 3.0 * KNOT,
            ..Default::default()
        };
        let route = VecDeque::from([Vec2::new(0.0, 5.0 * NM), Vec2::new(5.0 * NM, 5.0 * NM)]);
        let mut t = Target::new(
            "A",
            VesselKind::Ferry,
            Vec2::ZERO,
            Plan::Route(route),
            15.0 * KNOT,
        );
        let mut widest: f64 = 0.0;
        while t.position().y < 4.0 * NM {
            t.step(DT, &env);
            widest = widest.max(t.position().x.abs());
        }
        assert!(widest < 0.05 * NM, "left the first leg by {widest} m");
        run(&mut t, 1500.0, &env);
        assert!(matches!(t.plan, Plan::Heading(_)), "the route is over");
        assert!((t.position().y - 5.0 * NM).abs() < 0.2 * NM);
        assert!(t.position().x > 5.0 * NM);
    }
}
