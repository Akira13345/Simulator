//! The exercise being played, advanced with a fixed time step.

use crate::area::Area;
use crate::collision::{Collision, Hull};
use crate::conduct::Seen;
use crate::cpa::Approach;
use crate::environment::{Environment, Shower};
use crate::geo::{LocalFrame, Vec2};
use crate::route::Route;
use crate::ship::OwnShip;
use crate::signals::{self, Condition};
use crate::sun::{DAY, Sun};
use crate::target::Target;

/// Duration of one simulation step, in seconds.
pub const STEP: f64 = 0.1;
/// Most steps run in one call, so that a long freeze does not snowball.
const MAX_STEPS: u32 = 200;
/// Steps between two looks around by the officers of the other ships.
const LOOK_EVERY: u64 = 50;
/// Steps between two points of the tracks.
const TRACK_EVERY: u64 = 300;

/// Everything that moves, and the conditions it moves in.
#[derive(Debug, Clone)]
pub struct World {
    pub frame: LocalFrame,
    /// Land around, or nothing in the open sea. It must share the frame.
    pub area: Option<&'static Area>,
    pub environment: Environment,
    pub own: OwnShip,
    pub targets: Vec<Target>,
    pub showers: Vec<Shower>,
    /// Route own ship is asked to follow.
    pub route: Option<Route>,
    /// Day of the exercise, counted from the 1st of January.
    pub day: f64,
    /// Time at the start, in seconds after midnight UTC.
    pub start_time: f64,
    /// First time own ship touched another one.
    collision: Option<Collision>,
    /// First time own ship touched the shore.
    aground: Option<f64>,
    /// Positions passed by own ship.
    own_track: Vec<Vec2>,
    /// Steps already run; counting them keeps the clock free of rounding drift.
    steps: u64,
    /// Time received but not yet simulated.
    pending: f64,
    /// Time added by `between_steps`, zero otherwise.
    glided: f64,
}

impl World {
    pub fn new(frame: LocalFrame, own: OwnShip) -> Self {
        Self {
            frame,
            area: None,
            environment: Environment::default(),
            own,
            targets: Vec::new(),
            showers: Vec::new(),
            route: None,
            day: 100.0,
            start_time: 10.0 * 3600.0,
            collision: None,
            aground: None,
            own_track: Vec::new(),
            steps: 0,
            pending: 0.0,
            glided: 0.0,
        }
    }

    /// Same, in real waters.
    pub fn within(area: &'static Area, own: OwnShip) -> Self {
        Self {
            area: Some(area),
            ..Self::new(area.frame, own)
        }
    }

    /// Simulated seconds since the start of the exercise.
    pub fn time(&self) -> f64 {
        self.steps as f64 * STEP + self.glided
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

    /// The same world with everything carried on until this very moment, to
    /// draw smooth pictures: steps alone would only give ten each second.
    pub fn between_steps(&self) -> Self {
        let mut world = self.clone();
        let ahead = self.pending.clamp(0.0, STEP);
        world.own.glide(ahead);
        for target in &mut world.targets {
            target.glide(ahead);
        }
        for shower in &mut world.showers {
            shower.position += self.environment.wind() * ahead;
        }
        world.glided = ahead;
        world
    }

    /// First collision of own ship since the start.
    pub fn collision(&self) -> Option<&Collision> {
        self.collision.as_ref()
    }

    /// First time own ship touched the shore, in seconds since the start.
    pub fn aground(&self) -> Option<f64> {
        self.aground
    }

    /// Positions passed by own ship, at regular intervals.
    pub fn own_track(&self) -> &[Vec2] {
        &self.own_track
    }

    fn step(&mut self) {
        if self.steps.is_multiple_of(LOOK_EVERY) {
            self.look_out();
        }
        if self.steps.is_multiple_of(TRACK_EVERY) {
            self.own_track.push(self.own.position());
            for target in &mut self.targets {
                target.track.push(target.position());
            }
        }
        self.own.step(STEP, &self.environment);
        for target in &mut self.targets {
            target.step(STEP, &self.environment);
        }
        for shower in &mut self.showers {
            shower.position += self.environment.wind() * STEP;
        }
        self.steps += 1;
        self.watch_distances();
        let time = self.time();
        if let Some(route) = &mut self.route {
            route.follow(self.own.position(), time);
        }
    }

    /// Lets each target decide what to do about the others.
    fn look_out(&mut self) {
        let own = Seen {
            position: self.own.position(),
            velocity: self.own.velocity(),
            heading: self.own.heading(),
            condition: Condition::UnderWay,
        };
        let mut ships: Vec<Seen> = self.targets.iter().map(Target::seen).collect();
        for (i, target) in self.targets.iter_mut().enumerate() {
            // Own ship takes the place of the one who looks.
            let me = std::mem::replace(&mut ships[i], own);
            target.look_out(&ships, i, &self.environment);
            if let Some(area) = self.area
                && area.height(target.stem()) > 0.0
            {
                target.stop();
            }
            ships[i] = me;
        }
    }

    fn watch_distances(&mut self) {
        let time = self.time();
        let p = self.own.particulars();
        let hull = Hull {
            position: self.own.position(),
            heading: self.own.heading(),
            length: p.length,
            beam: p.beam,
        };
        if self.aground.is_none() && self.area.is_some_and(|a| a.touches(&hull)) {
            self.aground = Some(time);
        }
        for target in &mut self.targets {
            let range = (target.position() - hull.position).length();
            if target.closest.is_none_or(|(closest, _)| range < closest) {
                target.closest = Some((range, time));
            }
            let other = target.hull();
            if self.collision.is_none()
                && range < hull.length + other.length
                && hull.touches(&other)
            {
                let name = target.name.clone();
                self.collision = Some(Collision { name, time });
            }
        }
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
    use crate::particulars::ShipModel;
    use crate::ship::{EngineOrder, SteeringMode};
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

    /// Plays until everything is over, without touching the controls.
    fn play(w: &mut World, minutes: f64) {
        while w.time() < minutes * 60.0 {
            w.advance(10.0);
        }
    }

    fn closest(w: &World, target: usize) -> f64 {
        w.targets[target].closest().unwrap().0 / NM
    }

    #[test]
    fn a_passive_target_ends_in_a_collision() {
        let mut w = world();
        play(&mut w, 20.0);
        let collision = w.collision().expect("the ships meet");
        assert_eq!(collision.name, "A");
        let expected = 6.0 / (12.0 + w.own.velocity().length() / KNOT) * 3600.0;
        assert!((collision.time - expected).abs() < 60.0);
    }

    #[test]
    fn a_target_following_the_rules_keeps_clear() {
        use crate::conduct::Conduct;
        let mut w = world();
        w.targets[0].conduct = Conduct::Rules;
        w.advance(20.0);
        assert!(!w.targets[0].is_avoiding(), "too early");
        play(&mut w, 40.0);
        assert!(closest(&w, 0) > 0.7, "{}", closest(&w, 0));
        assert!(!w.targets[0].is_avoiding(), "back to the plan");
        let heading = w.targets[0].heading().to_degrees();
        assert!((heading - 180.0).abs() < 1.0, "{heading}");
        assert_eq!(w.collision(), None);
    }

    #[test]
    fn a_careless_target_only_forgets_own_ship() {
        use crate::conduct::Conduct;
        let mut w = world();
        w.targets[0].conduct = Conduct::Careless;
        // Crosses her bow from port to starboard, after own ship is met.
        let mut other = w.targets[0].clone();
        other.name = "B".to_owned();
        other.place(Vec2::new(-13.0 * NM, -7.0 * NM));
        other.plan = Plan::Heading(90f64.to_radians());
        other.conduct = Conduct::Passive;
        other.settle();
        w.targets.push(other);
        play(&mut w, 14.0);
        assert!(!w.targets[0].is_avoiding(), "own ship is still ahead");
        play(&mut w, 20.0);
        assert_eq!(w.collision().map(|c| c.name.as_str()), Some("A"));
        let mut avoided = false;
        while w.time() < 5400.0 {
            w.advance(20.0);
            avoided |= w.targets[0].is_avoiding();
        }
        assert!(avoided, "she keeps clear of the other");
    }

    #[test]
    fn targets_avoid_each_other() {
        use crate::conduct::Conduct;
        let mut w = world();
        let power = |east: f64, north: f64, heading: f64| {
            let place = Vec2::new(east * NM, north * NM);
            let plan = Plan::Heading(heading.to_radians());
            Target::new("T", VesselKind::Bulk, place, plan, 12.0 * KNOT)
                .with_conduct(Conduct::Rules)
        };
        // Far from own ship, on courses that cross.
        w.targets = vec![power(20.0, 0.0, 0.0), power(23.0, 3.0, 270.0)];
        let mut nearest = f64::INFINITY;
        while w.time() < 2400.0 {
            w.advance(5.0);
            let between = w.targets[0].position() - w.targets[1].position();
            nearest = nearest.min(between.length() / NM);
        }
        assert!(nearest > 0.7, "{nearest}");
    }

    #[test]
    fn the_collision_heading_leads_to_own_ship() {
        let mut w = world();
        w.environment.current_drift = 2.0 * KNOT;
        w.targets[0].place(Vec2::new(4.0 * NM, 3.0 * NM));
        let own = &w.own;
        let heading = w.targets[0].collision_heading(own.position(), own.water_velocity());
        w.targets[0].plan = Plan::Heading(heading.expect("she is fast enough"));
        w.targets[0].settle();
        play(&mut w, 25.0);
        assert!(closest(&w, 0) < 0.2, "{}", closest(&w, 0));
    }

    #[test]
    fn faults_stop_the_engine_and_the_rudder() {
        let mut w = world();
        w.own.faults.engine = true;
        w.own.faults.steering = true;
        w.own.steering = SteeringMode::Manual { rudder: 0.3 };
        play(&mut w, 5.0);
        assert_eq!(w.own.rudder(), 0.0);
        assert_eq!(w.own.rpm(), 0.0);
    }

    #[test]
    fn pictures_are_smooth_between_two_steps() {
        let mut world = world();
        world.advance(1.05);
        let shown = world.between_steps();
        assert!((world.time() - 1.0).abs() < 1e-9);
        assert!((shown.time() - 1.05).abs() < 1e-9);
        for (steady, moved) in [
            (world.own.position(), shown.own.position()),
            (world.targets[0].position(), shown.targets[0].position()),
        ] {
            let gone = (moved - steady).length();
            assert!((0.2..0.6).contains(&gone), "{gone} m in half a step");
        }
    }
}
