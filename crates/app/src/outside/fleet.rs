//! Ships, day shapes and lights around the observer.

use sim::geo::{NM, wrap_pi};
use sim::signals::{self, Colour, FAINTEST, Light, Shape};
use sim::{Area, Target, Vec2, World};

use super::camera::{Axes, Camera, Eye, Vec3, combine};
use super::gpu::{Fleet, Lamp, Ship};
use super::light::{self, Rgb};
use super::models::Model;
use super::waves::Sea;
use super::{narrow, with};

/// Colours of the hulls, picked from the name of each ship.
const PAINTS: [Rgb; 6] = [
    [0.13, 0.20, 0.32],
    [0.12, 0.12, 0.13],
    [0.42, 0.15, 0.12],
    [0.13, 0.30, 0.27],
    [0.20, 0.36, 0.50],
    [0.36, 0.36, 0.38],
];

/// Marks are not drawn further than this with the naked eye, in metres.
const MARKS_SIGHT: f64 = 6.0 * NM;
/// Nor their lights, compared with their nominal range.
const LIGHTS_SIGHT: f64 = 1.5;

/// Own ship then the others, as seen by the eyes.
pub fn fleet(world: &World, eye: &Eye, camera: &Camera, sea: &Sea) -> Fleet {
    let own = &world.own;
    let size = (own.particulars().length, own.particulars().beam);
    let wake = wake(size, own.speed_through_water(), own.rate_of_turn());
    let place = from_eye(eye, own.position());
    let mut mine = solid(place, eye.deck, PAINTS[0], wake);
    mine.pace[0] = own.speed_through_water().abs() as f32;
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
        let (place, axes) = afloat(target, eye, sea);
        let mut ship = solid(place, axes, PAINTS[letters % PAINTS.len()], wake);
        ship.pace[0] = target.speed().abs() as f32;
        ship.paint[3] = (letters % 64) as f32 / 64.0;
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
    if let Some(area) = world.area {
        let sight = MARKS_SIGHT * camera.zoom().max(1.0);
        let shining = is_lit.then_some((world.time(), faintest));
        marks(area, eye, sight, shining, sea, &mut fleet);
    }
    for target in &world.targets {
        let rig = target.kind.rig();
        let (place, axes) = afloat(target, eye, sea);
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

/// Marks closer than `sight`, and their lights when they shine: `shining` gives
/// the time and the weakest light seen.
fn marks(
    area: &Area,
    eye: &Eye,
    sight: f64,
    shining: Option<(f64, f64)>,
    sea: &Sea,
    fleet: &mut Fleet,
) {
    for mark in &area.marks {
        let range = (mark.position - eye.position).length();
        let mut place = from_eye(eye, mark.position);
        let floats = mark.kind.floats();
        let ground = if floats {
            0.0
        } else {
            area.height(mark.position)
        };
        if range < sight {
            // They all lie the same way, turned by the tide.
            let mut axes = Axes::level(0.7);
            if floats {
                let (height, slope) = sea.lift(mark.position, 5.0);
                place[2] += height;
                axes = axes.tilted(slope);
            } else {
                let light = mark.light.as_ref().map_or(0.0, |l| l.height);
                axes.up = axes.up.map(|v| v * (light - ground).max(8.0));
                place[2] += ground;
            }
            let model = Model::Mark(mark.kind);
            fleet
                .solids
                .push((model, solid(place, axes, PAINTS[0], [0.0; 4])));
        }
        let Some((time, faintest)) = shining else {
            continue;
        };
        if let Some(light) = mark.light_at(time)
            && range < light.range * LIGHTS_SIGHT
        {
            let mut at = from_eye(eye, mark.position);
            at[2] += light.place[2].max(ground + 8.0);
            fleet.lamps.push(lamp(at, &light, 1.0 / faintest));
        }
    }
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

/// Place and axes of a vessel carried by the waves.
fn afloat(target: &Target, eye: &Eye, sea: &Sea) -> (Vec3, Axes) {
    let (height, slope) = sea.lift(target.position(), target.kind.dimensions().0);
    let mut place = from_eye(eye, target.position());
    place[2] += height;
    (place, Axes::level(target.heading()).tilted(slope))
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
        pace: [0.0; 4],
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
