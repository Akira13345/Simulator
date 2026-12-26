//! The land as a model: fields and dunes on top, cliffs and beaches along the
//! shore, breakwaters around the harbours.

use sim::{Area, Vec2};

use super::gpu::Vertex;
use crate::land;

type Colour = [u8; 4];

const FIELDS: [Colour; 6] = [
    [92, 116, 58, 255],
    [112, 128, 66, 255],
    [138, 134, 80, 255],
    [78, 102, 54, 255],
    [150, 138, 92, 255],
    [84, 98, 60, 255],
];
const DUNES: Colour = [176, 164, 118, 255];
const BEACH: Colour = [206, 190, 148, 255];
const CHALK: [Colour; 3] = [
    [226, 223, 210, 255],
    [214, 210, 194, 255],
    [200, 197, 178, 255],
];
const STONE: Colour = [128, 126, 120, 255];

/// Shores higher than this are cliffs, in metres.
const CLIFF: f64 = 18.0;
/// Size of the fields, in metres.
const FIELD: f64 = 420.0;
/// How far the shore goes below the water, in metres.
const FOOT: f32 = -4.0;
/// Half-width and height of the breakwaters, in metres.
const WALL: (f64, f32) = (7.0, 6.0);

pub fn build(area: &Area) -> Vec<Vertex> {
    let mut out = Vec::new();
    for triangle in land::triangles(area, 0) {
        let middle = (triangle[0] + triangle[1] + triangle[2]) * (1.0 / 3.0);
        let colour = soil(area, middle);
        out.extend(triangle.map(|p| Vertex {
            position: raised(p, area.ground(p) as f32),
            normal: slope(area, p),
            colour,
        }));
    }
    for outline in &area.land {
        for (&a, &b) in outline.iter().zip(outline.iter().cycle().skip(1)) {
            if !area.is_limit(a, b) {
                shore(area, a, b, &mut out);
            }
        }
    }
    for wall in &area.walls {
        for side in wall.windows(2) {
            breakwater(side[0], side[1], &mut out);
        }
    }
    out
}

fn raised(p: Vec2, height: f32) -> [f32; 3] {
    [p.x as f32, p.y as f32, height]
}

/// Direction the ground faces.
fn slope(area: &Area, p: Vec2) -> [f32; 3] {
    let reach = area.relief_step() / 2.0;
    let rise = |away: Vec2| (area.ground(p + away) - area.ground(p - away)) / (2.0 * reach);
    let east = rise(Vec2::new(reach, 0.0));
    let north = rise(Vec2::new(0.0, reach));
    let size = (east * east + north * north + 1.0).sqrt();
    [-east / size, -north / size, 1.0 / size].map(|v| v as f32)
}

/// Colour of the ground: dunes near low shores, a patchwork of fields inland.
fn soil(area: &Area, p: Vec2) -> Colour {
    if area.ground(p) < 9.0 && !is_inland(area, p) {
        return DUNES;
    }
    FIELDS[scattered(p, FIELD) % FIELDS.len()]
}

fn is_inland(area: &Area, p: Vec2) -> bool {
    (0..8).all(|i| {
        let bearing = f64::from(i) * std::f64::consts::FRAC_PI_4;
        area.height(p + Vec2::from_bearing(bearing, 350.0)) > 0.0
    })
}

/// Number that changes from one square to the next without any pattern.
fn scattered(p: Vec2, size: f64) -> usize {
    let (x, y) = ((p.x / size).floor() as i64, (p.y / size).floor() as i64);
    let mixed = x.wrapping_mul(73_856_093) ^ y.wrapping_mul(19_349_663);
    (mixed.unsigned_abs() >> 3) as usize
}

fn shore(area: &Area, a: Vec2, b: Vec2, out: &mut Vec<Vertex>) {
    // Short faces follow the ground.
    let count = ((b - a).length() / 150.0).ceil().max(1.0);
    for i in 0..count as usize {
        let at = |part: f64| a + (b - a) * (part / count);
        let (from, to) = (at(i as f64), at(i as f64 + 1.0));
        let height = area.ground((from + to) * 0.5);
        let colour = match height {
            h if h < CLIFF => BEACH,
            _ => CHALK[scattered(from, 130.0) % CHALK.len()],
        };
        let top = [from, to].map(|p| area.ground(p) as f32);
        face(from, to, top, colour, out);
    }
}

/// Upright face from under the water up to the given heights.
fn face(a: Vec2, b: Vec2, top: [f32; 2], colour: Colour, out: &mut Vec<Vertex>) {
    let along = (b - a) * (1.0 / (b - a).length().max(1e-6));
    let normal = [along.y as f32, -along.x as f32, 0.0];
    let corners = [
        raised(a, FOOT),
        raised(b, FOOT),
        raised(b, top[1]),
        raised(a, top[0]),
    ];
    out.extend([0, 1, 2, 0, 2, 3].map(|i: usize| Vertex {
        position: corners[i],
        normal,
        colour,
    }));
}

fn breakwater(a: Vec2, b: Vec2, out: &mut Vec<Vertex>) {
    let (half, height) = WALL;
    let along = (b - a) * (1.0 / (b - a).length().max(1e-6));
    let right = Vec2::new(along.y, -along.x) * half;
    let corners = [a + right, b + right, b - right, a - right];
    for i in 0..4 {
        face(corners[i], corners[(i + 1) % 4], [height; 2], STONE, out);
    }
    out.extend([0, 1, 2, 0, 2, 3].map(|i: usize| Vertex {
        position: raised(corners[i], height),
        normal: [0.0, 0.0, 1.0],
        colour: STONE,
    }));
}
