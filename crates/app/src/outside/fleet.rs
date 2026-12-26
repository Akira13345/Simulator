//! Ships, day shapes and lights around the observer.

use sim::geo::wrap_pi;
use sim::signals::{self, Colour, FAINTEST, Light, Shape};
use sim::{Target, Vec2, World};

use super::camera::{Axes, Camera, Eye, Vec3, combine};
use super::gpu::{Fleet, Lamp, Ship};
use super::light::{self, Rgb};
use super::models::Model;
use super::{narrow, with};

/// Colours of the hulls, picked from the name of each ship.
const PAINTS: [Rgb; 6] = [
    [0.10, 0.16, 0.30],
    [0.12, 0.12, 0.13],
    [0.42, 0.12, 0.10],
    [0.10, 0.30, 0.26],
    [0.16, 0.34, 0.52],
    [0.36, 0.36, 0.38],
];

/// Own ship then the others, as seen by the eyes.
pub fn fleet(world: &World, eye: &Eye, camera: &Camera) -> Fleet {
    let own = &world.own;
    let size = (own.particulars().length, own.particulars().beam);
    let wake = wake(size, own.speed_through_water(), own.rate_of_turn());
    let place = from_eye(eye, own.position());
    let mine = solid(place, eye.deck, PAINTS[0], wake);
    let mut fleet = Fleet {
        solids: vec![(Model::Own(own.model()), mine)],
        land: world.area.map(|area| {
            let place = from_eye(eye, Vec2::ZERO);
            (area, solid(place, Axes::level(0.0), PAINTS[0], [0.0; 4]))
        }),
        ..Fleet::default()
    };
    for target in &world.targets {
        let letters = target.name.bytes().map(usize::from).sum::<usize>();
        let wake = self::wake(target.kind.dimensions(), target.speed(), target.turn_rate());
        let place = from_eye(eye, target.position());
        let axes = Axes::level(target.heading());
        let ship = solid(place, axes, PAINTS[letters % PAINTS.len()], wake);
        fleet.solids.push((Model::Vessel(target.kind), ship));
    }
    fleet.vessels = fleet.solids.len();

    // Binoculars gather more light, and bright skies hide weak ones.
    let gathered = if camera.binoculars() {
        camera.zoom().powi(2) / 2.0
    } else {
        1.0
    };
    let faintest = FAINTEST * light::glare(world.sun().altitude) / gathered;
    let is_lit = world.lights_are_on();
    let is_day = signals::is_day(world.sun().altitude);
    own_signals(world, eye, (is_day, faintest), &mut fleet);
    for target in &world.targets {
        let rig = target.kind.rig();
        let place = from_eye(eye, target.position());
        let axes = Axes::level(target.heading());
        if is_day {
            for shape in rig.shapes(target.condition()) {
                let ship = hoisted(place, axes, &shape);
                fleet.solids.push((Model::Shape(shape.kind), ship));
            }
        }
        if is_lit {
            let bearing = wrap_pi(bearing_of_observer(target, eye));
            for light in rig.lights(target.condition(), target.speed()) {
                let strength = light.strength_towards(bearing);
                if strength > 0.0 {
                    let at = on_board(place, axes, light.place);
                    fleet.lamps.push(lamp(at, &light, strength / faintest));
                }
            }
        }
    }
    fleet
}

/// Lights and shapes of own ship that can be seen from her bridge.
fn own_signals(world: &World, eye: &Eye, (is_day, faintest): (bool, f64), fleet: &mut Fleet) {
    let own = &world.own;
    let rig = own.kind().rig();
    let place = from_eye(eye, own.position());
    if is_day {
        for shape in rig.hoisted(&own.signals.shapes) {
            let ship = hoisted(place, eye.deck, &shape);
            fleet.solids.push((Model::Shape(shape.kind), ship));
        }
    }
    for light in rig.switched(&own.signals.lamps) {
        let at = on_board(place, eye.deck, light.place);
        let bearing = Vec2::new(-at[0], -at[1]).bearing() - own.heading();
        let strength = light.strength_towards(wrap_pi(bearing));
        if strength > 0.0 {
            fleet.lamps.push(lamp(at, &light, strength / faintest));
        }
    }
}

/// Place on the water, from the eyes.
fn from_eye(eye: &Eye, position: Vec2) -> Vec3 {
    let away = position - eye.position;
    [away.x, away.y, -eye.height]
}

fn on_board(ship: Vec3, axes: Axes, [x, y, z]: Vec3) -> Vec3 {
    let along = combine([(axes.right, x), (axes.ahead, y), (axes.up, z)]);
    [0, 1, 2].map(|i| ship[i] + along[i])
}

/// Bearing of the observer from the bow of a target.
fn bearing_of_observer(target: &Target, eye: &Eye) -> f64 {
    (eye.position - target.position()).bearing() - target.heading()
}

fn solid(place: Vec3, axes: Axes, paint: Rgb, wake: [f64; 4]) -> Ship {
    Ship {
        right: narrow(axes.right, place[0]),
        ahead: narrow(axes.ahead, place[1]),
        up: narrow(axes.up, place[2]),
        paint: with(paint, 1.0),
        wake: wake.map(|v| v as f32),
    }
}

fn wake((length, beam): (f64, f64), speed: f64, turn_rate: f64) -> [f64; 4] {
    let strength = (speed.abs() / 9.0).min(1.0);
    let bend = turn_rate / speed.abs().max(1.0);
    [beam / 2.0, length, strength, bend.clamp(-0.01, 0.01)]
}

/// Shape beside a mast. The models are one metre wide.
fn hoisted(ship: Vec3, axes: Axes, shape: &Shape) -> Ship {
    let grown = |axis: Vec3| axis.map(|v| v * shape.size);
    let axes_grown = Axes {
        right: grown(axes.right),
        ahead: grown(axes.ahead),
        up: grown(axes.up),
    };
    let place = on_board(ship, axes, shape.place);
    solid(place, axes_grown, PAINTS[0], [0.0; 4])
}

fn lamp(at: Vec3, light: &Light, gain: f64) -> Lamp {
    let colour = match light.colour {
        Colour::White => [1.0, 0.98, 0.90],
        Colour::Red => [1.0, 0.13, 0.08],
        Colour::Green => [0.08, 1.0, 0.42],
        Colour::Yellow => [1.0, 0.70, 0.05],
    };
    Lamp {
        at: narrow(at, light.intensity() * gain),
        colour: with(colour, 1.0),
    }
}
