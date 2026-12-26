//! Where the officer of the watch stands and looks.

use std::f64::consts::{PI, TAU};

use sim::geo::{wrap_pi, wrap_tau};
use sim::{OwnShip, ShipModel, Vec2, World};

/// Vertical angle seen with the naked eye.
const NAKED_EYE: f64 = 42.0 * PI / 180.0;
/// Vertical angle seen through binoculars that magnify once.
const BINOCULARS: f64 = 50.0 * PI / 180.0;
/// Magnifications of the binoculars.
pub const ZOOMS: std::ops::RangeInclusive<f64> = 4.0..=20.0;
/// Usual angle of the look, just below the horizon.
const LEVEL: f64 = -3.0 * PI / 180.0;
const PITCHES: (f64, f64) = (-60.0 * PI / 180.0, 40.0 * PI / 180.0);

/// Radius of the earth as seen, the same as in `common.wgsl`.
const EARTH: f64 = 7.4e6;

/// Direction or place in space: east, north, up.
pub type Vec3 = [f64; 3];

pub fn dot(a: Vec3, b: Vec3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

pub fn combine(parts: [(Vec3, f64); 3]) -> Vec3 {
    [0, 1, 2].map(|i| parts.iter().map(|(v, k)| v[i] * k).sum())
}

/// Places to stand on the bridge.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Place {
    PortWing,
    Centre,
    StarboardWing,
}

/// Position of the wheelhouse on board, in metres.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Bridge {
    /// Forward of the middle of the ship.
    pub ahead: f64,
    /// Height of the eyes above the water.
    pub height: f64,
}

pub fn bridge(model: ShipModel) -> Bridge {
    let (ahead, height) = match model {
        ShipModel::Container => (-70.0, 46.0),
        ShipModel::Bulk => (-88.0, 31.0),
        ShipModel::Ferry => (47.0, 29.0),
        ShipModel::Coaster => (-29.0, 17.7),
        ShipModel::Vlcc => (-123.0, 40.0),
        ShipModel::Gas => (-107.0, 42.5),
        ShipModel::Cruise => (122.0, 32.5),
        ShipModel::CarCarrier => (84.0, 36.5),
        ShipModel::Tug => (6.0, 9.4),
        ShipModel::Supply => (24.0, 18.4),
    };
    Bridge { ahead, height }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Camera {
    pub place: Place,
    /// Direction from the bow, positive to starboard.
    yaw: f64,
    /// Angle above the horizon.
    pitch: f64,
    binoculars: bool,
    zoom: f64,
    /// Width of the view compared with its height.
    pub aspect: f64,
}

impl Default for Camera {
    fn default() -> Self {
        Self {
            place: Place::Centre,
            yaw: 0.0,
            pitch: LEVEL,
            binoculars: false,
            zoom: 7.0,
            aspect: 1.6,
        }
    }
}

/// Everything needed to draw what is seen.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Eye {
    /// Place on the water below the eyes.
    pub position: Vec2,
    pub height: f64,
    pub right: Vec3,
    pub up: Vec3,
    pub forward: Vec3,
    /// Tangents of half the angles seen, across then up.
    pub tangents: [f64; 2],
    /// Directions fixed to own ship.
    pub deck: Axes,
}

impl Eye {
    /// Projection of a direction: from -1 to 1 across and up when in sight.
    pub fn project(&self, direction: Vec3) -> Option<[f64; 2]> {
        let depth = dot(direction, self.forward);
        (depth > 1e-6).then(|| {
            [
                dot(direction, self.right) / depth / self.tangents[0],
                dot(direction, self.up) / depth / self.tangents[1],
            ]
        })
    }
}

impl Eye {
    /// Bearing of the middle of the water in sight and half its width, then
    /// lowest and highest angles below the horizontal, a little wider than
    /// what is seen since waves move the water.
    pub fn fan(&self) -> [f64; 4] {
        let middle = Vec2::new(self.forward[0], self.forward[1]).bearing();
        let mut half = 0f64;
        let mut dips = [PI / 2.0, 0.0];
        for (across, up) in [
            (-1.0, -1.0),
            (0.0, -1.0),
            (1.0, -1.0),
            (-1.0, 1.0),
            (1.0, 1.0),
        ] {
            let [x, y, z] = combine([
                (self.forward, 1.0),
                (self.right, across * self.tangents[0]),
                (self.up, up * self.tangents[1]),
            ]);
            half = half.max(wrap_pi(Vec2::new(x, y).bearing() - middle).abs());
            let dip = (-z).atan2(x.hypot(y));
            dips = [dips[0].min(dip), dips[1].max(dip)];
        }
        let horizon = (2.0 * self.height / EARTH).sqrt();
        let lowest = (dips[0] * 0.9).max(horizon);
        let highest = (dips[1] * 1.1 + 0.01).clamp(lowest + 0.01, 1.55);
        [middle, (half * 1.08 + 0.02).min(PI), lowest, highest]
    }
}

impl Camera {
    pub fn yaw(&self) -> f64 {
        self.yaw
    }

    /// Angle above the horizon.
    pub fn pitch(&self) -> f64 {
        self.pitch
    }

    /// Angle from the middle of the view to its sides.
    pub fn half_width(&self) -> f64 {
        ((self.angle() / 2.0).tan() * self.aspect).atan()
    }

    pub fn zoom(&self) -> f64 {
        self.zoom
    }

    /// Multiplies the magnification of the binoculars.
    pub fn change_zoom(&mut self, factor: f64) {
        self.zoom = (self.zoom * factor).clamp(*ZOOMS.start(), *ZOOMS.end());
    }

    /// Looks in a direction given from the bow, level with the horizon.
    pub fn face(&mut self, yaw: f64) {
        self.yaw = wrap_pi(yaw);
        self.level();
    }

    /// Brings the horizon back near the middle.
    fn level(&mut self) {
        self.pitch = if self.binoculars {
            -0.12 * self.angle()
        } else {
            LEVEL
        };
    }

    pub fn binoculars(&self) -> bool {
        self.binoculars
    }

    pub fn take_binoculars(&mut self, taken: bool) {
        self.binoculars = taken;
        self.level();
    }

    pub fn turn(&mut self, right: f64, up: f64) {
        self.yaw = wrap_pi(self.yaw + right);
        self.pitch = (self.pitch + up).clamp(PITCHES.0, PITCHES.1);
    }

    /// Vertical angle in sight.
    pub fn angle(&self) -> f64 {
        if self.binoculars {
            BINOCULARS / self.zoom
        } else {
            NAKED_EYE
        }
    }

    /// Eyes of the observer in a window `aspect` times wider than high. The
    /// ship moves less when the exercise is played faster, or the horizon
    /// would shake.
    pub fn eye(&self, world: &World, aspect: f64, rate: f64) -> Eye {
        let own = &world.own;
        let bridge = bridge(own.model());
        let axes = Axes::new(own, Motion::of(world, rate));
        let side = match self.place {
            Place::PortWing => -0.5,
            Place::Centre => 0.0,
            Place::StarboardWing => 0.5,
        } * own.particulars().beam;
        let stand = combine([
            (axes.ahead, bridge.ahead),
            (axes.right, side),
            (axes.up, bridge.height),
        ]);

        let (sin_yaw, cos_yaw) = self.yaw.sin_cos();
        let level = combine([(axes.ahead, cos_yaw), (axes.right, sin_yaw), (axes.up, 0.0)]);
        let right = combine([
            (axes.right, cos_yaw),
            (axes.ahead, -sin_yaw),
            (axes.up, 0.0),
        ]);
        let (sin_pitch, cos_pitch) = self.pitch.sin_cos();
        let half = (self.angle() / 2.0).tan();
        Eye {
            position: own.position() + Vec2::new(stand[0], stand[1]),
            height: stand[2],
            right,
            up: combine([(axes.up, cos_pitch), (level, -sin_pitch), (right, 0.0)]),
            forward: combine([(level, cos_pitch), (axes.up, sin_pitch), (right, 0.0)]),
            tangents: [half * aspect, half],
            deck: axes,
        }
    }
}

/// List of the ship, positive when leaning to starboard.
pub fn roll(world: &World, rate: f64) -> f64 {
    Motion::of(world, rate).roll
}

/// Angles given to the ship by the waves.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Motion {
    /// Positive when the bow rises.
    pitch: f64,
    /// Positive when leaning to starboard.
    roll: f64,
}

impl Motion {
    fn of(world: &World, rate: f64) -> Self {
        let own = &world.own;
        let height = world.environment.wave_height().min(8.0) / rate.max(1.0);
        // Long ships hardly answer to short waves.
        let length = own.particulars().length;
        let answer = height * 100.0 / length;
        let from_bow = world.environment.wind_from - own.heading();
        let time = world.time();
        // Two close periods make groups of larger and smaller movements.
        let swing = |period: f64| {
            let first = (TAU * time / period).sin();
            0.65 * first + 0.35 * (TAU * time / (period * 1.23) + 1.0).sin()
        };
        Self {
            pitch: (0.6 * answer * (0.4 + 0.6 * from_bow.cos().abs()) * swing(length / 26.0))
                .to_radians(),
            roll: (1.1 * answer * (0.3 + 0.7 * from_bow.sin().abs()) * swing(14.0)).to_radians(),
        }
    }
}

/// Directions fixed to the ship.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Axes {
    pub ahead: Vec3,
    pub right: Vec3,
    pub up: Vec3,
}

impl Axes {
    fn new(own: &OwnShip, motion: Motion) -> Self {
        let still = Self::level(own.heading());
        let (sin_pitch, cos_pitch) = motion.pitch.sin_cos();
        let mix = |a, ka, b, kb| combine([(a, ka), (b, kb), ([0.0; 3], 0.0)]);
        let ahead = mix(still.ahead, cos_pitch, still.up, sin_pitch);
        let upright = mix(still.up, cos_pitch, still.ahead, -sin_pitch);
        let (sin_roll, cos_roll) = motion.roll.sin_cos();
        Self {
            ahead,
            right: mix(still.right, cos_roll, upright, -sin_roll),
            up: mix(upright, cos_roll, still.right, sin_roll),
        }
    }

    /// The same, leaning with water that rises to the east and to the north.
    pub fn tilted(self, slope: Vec2) -> Self {
        let lean = |axis: Vec3| {
            let climb = axis[0] * slope.x + axis[1] * slope.y;
            let size = (1.0 + climb * climb).sqrt();
            [axis[0] / size, axis[1] / size, climb / size]
        };
        let (ahead, right) = (lean(self.ahead), lean(self.right));
        Self {
            ahead,
            right,
            up: [
                right[1] * ahead[2] - right[2] * ahead[1],
                right[2] * ahead[0] - right[0] * ahead[2],
                right[0] * ahead[1] - right[1] * ahead[0],
            ],
        }
    }

    /// Axes of a ship standing upright.
    pub fn level(heading: f64) -> Self {
        let (sin, cos) = wrap_tau(heading).sin_cos();
        Self {
            ahead: [sin, cos, 0.0],
            right: [cos, -sin, 0.0],
            up: [0.0, 0.0, 1.0],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::exercise;

    fn at_sea() -> World {
        let mut world = exercise::library::open_sea(ShipModel::Container).world;
        world.environment.wind_speed = 0.0;
        world
    }

    fn direction(bearing: f64) -> Vec3 {
        let (sin, cos) = bearing.to_radians().sin_cos();
        [sin, cos, 0.0]
    }

    #[test]
    fn looking_ahead_shows_the_bow_in_the_middle() {
        let eye = Camera::default().eye(&at_sea(), 1.6, 1.0);
        let [x, y] = eye.project(direction(0.0)).expect("it is in front");
        assert!(x.abs() < 1e-9);
        assert!(y > 0.0, "the horizon is above the middle");
        let [x, _] = eye.project(direction(10.0)).expect("it is in front");
        assert!(x > 0.0, "starboard is on the right");
        assert_eq!(eye.project(direction(180.0)), None);
    }

    #[test]
    fn turning_the_head_and_changing_place() {
        let world = at_sea();
        let mut camera = Camera::default();
        camera.face(90f64.to_radians());
        camera.place = Place::StarboardWing;
        let eye = camera.eye(&world, 1.6, 1.0);
        let [x, _] = eye.project(direction(90.0)).expect("it is in front");
        assert!(x.abs() < 1e-9);
        // The ship heads north: her starboard wing is to the east.
        assert!((eye.position.x - 20.0).abs() < 1e-6);
        assert!((eye.position.y + 70.0).abs() < 1e-6);
    }

    #[test]
    fn binoculars_enlarge() {
        let world = at_sea();
        let mut camera = Camera::default();
        let place = |camera: &Camera| {
            let eye = camera.eye(&world, 1.6, 1.0);
            eye.project(direction(2.0)).expect("it is in front")[0]
        };
        let naked = place(&camera);
        camera.take_binoculars(true);
        assert!(place(&camera) > 5.0 * naked);
        camera.change_zoom(100.0);
        assert_eq!(camera.zoom(), *ZOOMS.end());
    }

    #[test]
    fn axes_stay_perpendicular_in_a_storm() {
        let mut world = at_sea();
        world.environment.wind_speed = 25.0;
        world.advance(7.0);
        let axes = Axes::new(&world.own, Motion::of(&world, 1.0));
        assert!(dot(axes.ahead, axes.up).abs() < 1e-12);
        assert!(dot(axes.right, axes.up).abs() < 1e-12);
        assert!((dot(axes.right, axes.right) - 1.0).abs() < 1e-12);
        assert!(axes.up[2] < 1.0);
    }
}
