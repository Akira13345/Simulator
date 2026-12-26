//! Simple solids put together to make the models.
//!
//! Lengths are in metres. x points to starboard and y ahead from the middle
//! of the ship, z up from the water.

use std::f32::consts::TAU;

use crate::outside::gpu::Vertex;

pub type Point = [f32; 3];

/// How a surface looks. Same numbers as in `ships.wgsl`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum Material {
    Paint = 0,
    Hull = 1,
    Container = 2,
    Glass = 3,
    Deck = 4,
    Rail = 5,
    /// White walls with small windows.
    Cabin = 6,
    Ground = 7,
    Cloth = 8,
}

/// Red, green, blue, then 255; or 0 to take the paint of each ship instead.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Skin(pub [u8; 4], pub Material);

impl Skin {
    pub const fn paint(red: u8, green: u8, blue: u8) -> Self {
        Self([red, green, blue, 255], Material::Paint)
    }

    pub const fn made_of(self, material: Material) -> Self {
        Self(self.0, material)
    }
}

pub fn add(a: Point, b: Point) -> Point {
    [0, 1, 2].map(|i| a[i] + b[i])
}

pub fn sub(a: Point, b: Point) -> Point {
    [0, 1, 2].map(|i| a[i] - b[i])
}

pub fn scaled(a: Point, by: f32) -> Point {
    a.map(|v| v * by)
}

pub fn cross(a: Point, b: Point) -> Point {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

pub fn length(a: Point) -> f32 {
    a.iter().map(|v| v * v).sum::<f32>().sqrt()
}

pub fn unit(a: Point) -> Point {
    scaled(a, 1.0 / length(a).max(1e-9))
}

fn between(a: Point, b: Point, part: f32) -> Point {
    [0, 1, 2].map(|i| a[i] + (b[i] - a[i]) * part)
}

/// Longest side of the pieces of large faces: corners in the shade are drawn
/// from one piece to the next.
const PIECE: f32 = 7.0;

#[derive(Default)]
pub struct Shape(pub Vec<Vertex>);

impl Shape {
    /// Face with four corners in order around it, each with its normal and its
    /// place on the face.
    pub fn patch(
        &mut self,
        corners: [Point; 4],
        normals: [Point; 4],
        places: [[f32; 2]; 4],
        skin: Skin,
    ) {
        for i in [0, 1, 2, 0, 2, 3] {
            self.0.push(Vertex {
                position: corners[i],
                normal: normals[i],
                colour: skin.0,
                details: [skin.1 as u8, 255, 0, 0],
                place: places[i],
            });
        }
    }

    /// Flat face. The first side is its base.
    pub fn face(&mut self, corners: [Point; 4], skin: Skin) {
        let across = cross(sub(corners[2], corners[0]), sub(corners[3], corners[1]));
        if length(across) < 1e-6 {
            return;
        }
        let normal = unit(across);
        let [wide, tall] = [
            length(sub(corners[1], corners[0])).max(length(sub(corners[2], corners[3]))),
            length(sub(corners[3], corners[0])).max(length(sub(corners[2], corners[1]))),
        ];
        let pieces = |size: f32| match skin.1 {
            Material::Container | Material::Rail => 1,
            _ => (size / PIECE).ceil().max(1.0) as usize,
        };
        let (columns, rows) = (pieces(wide), pieces(tall));
        let at = |column: usize, row: usize| {
            let (u, v) = (column as f32 / columns as f32, row as f32 / rows as f32);
            let low = between(corners[0], corners[1], u);
            let high = between(corners[3], corners[2], u);
            (between(low, high, v), [u * wide, v * tall])
        };
        let start = self.0.len();
        for row in 0..rows {
            for column in 0..columns {
                let four = [
                    at(column, row),
                    at(column + 1, row),
                    at(column + 1, row + 1),
                    at(column, row + 1),
                ];
                self.patch(four.map(|p| p.0), [normal; 4], four.map(|p| p.1), skin);
            }
        }
        // Sizes in the units that `ships.wgsl` expects.
        let unit = if skin.1 == Material::Container {
            0.1
        } else {
            0.5
        };
        let size = [(wide / unit).round() as u8, (tall / 0.1).round() as u8];
        for vertex in &mut self.0[start..] {
            vertex.details[2..].copy_from_slice(&size);
        }
    }

    /// Box without a bottom, between two limits along each axis.
    pub fn block(&mut self, x: [f32; 2], y: [f32; 2], z: [f32; 2], skin: Skin) {
        self.walls(x, y, z, skin);
        self.top(x, y, z[1], skin);
    }

    pub fn walls(&mut self, x: [f32; 2], y: [f32; 2], z: [f32; 2], skin: Skin) {
        let corner = |i: usize, j: usize, k: usize| [x[i], y[j], z[k]];
        for [a, b] in [
            [(0, 0), (1, 0)],
            [(1, 0), (1, 1)],
            [(1, 1), (0, 1)],
            [(0, 1), (0, 0)],
        ] {
            let corners = [
                corner(a.0, a.1, 0),
                corner(b.0, b.1, 0),
                corner(b.0, b.1, 1),
                corner(a.0, a.1, 1),
            ];
            self.face(corners, skin);
        }
    }

    pub fn top(&mut self, x: [f32; 2], y: [f32; 2], z: f32, skin: Skin) {
        self.face(
            [
                [x[0], y[0], z],
                [x[1], y[0], z],
                [x[1], y[1], z],
                [x[0], y[1], z],
            ],
            skin,
        );
    }

    /// Box in the middle of the ship.
    pub fn centred(&mut self, width: f32, y: [f32; 2], z: [f32; 2], skin: Skin) {
        self.block([-width / 2.0, width / 2.0], y, z, skin);
    }

    /// The same box on both sides, given for starboard.
    pub fn both(&mut self, x: [f32; 2], y: [f32; 2], z: [f32; 2], skin: Skin) {
        self.block(x, y, z, skin);
        self.block([-x[1], -x[0]], y, z, skin);
    }

    /// Square bar from one point to another.
    pub fn bar(&mut self, from: Point, to: Point, width: f32, skin: Skin) {
        let along = unit(sub(to, from));
        let aside = if along[2].abs() > 0.9 {
            [1.0, 0.0, 0.0]
        } else {
            unit(cross(along, [0.0, 0.0, 1.0]))
        };
        let above = cross(aside, along);
        let half = width / 2.0;
        let corner = |end: Point, (a, b): (f32, f32)| {
            add(end, add(scaled(aside, a * half), scaled(above, b * half)))
        };
        let ring = [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)];
        for i in 0..4 {
            let (a, b) = (ring[i], ring[(i + 1) % 4]);
            self.face(
                [
                    corner(from, a),
                    corner(from, b),
                    corner(to, b),
                    corner(to, a),
                ],
                skin,
            );
        }
        for end in [from, to] {
            self.face(ring.map(|c| corner(end, c)), skin);
        }
    }

    /// Girder made of thin bars, for the jibs of the cranes.
    pub fn girder(&mut self, from: Point, to: Point, width: f32, skin: Skin) {
        let along = sub(to, from);
        let aside = unit(cross(unit(along), [0.0, 0.0, 1.0]));
        let above = cross(aside, unit(along));
        let edge = |part: f32, i: usize| {
            let (a, b) = [(-0.5, -0.5), (0.5, -0.5), (0.5, 0.5), (-0.5, 0.5)][i % 4];
            // Thinner at both ends.
            let size = width * (1.0 - 0.6 * (2.0 * part - 1.0).abs().powi(3));
            let middle = add(from, scaled(along, part));
            add(
                middle,
                add(scaled(aside, a * size), scaled(above, b * size)),
            )
        };
        let bays = (length(along) / width / 1.3).ceil().max(1.0) as usize;
        let thin = width * 0.13;
        for bay in 0..bays {
            let (a, b) = (bay as f32 / bays as f32, (bay + 1) as f32 / bays as f32);
            for i in 0..4 {
                self.bar(edge(a, i), edge(b, i), thin, skin);
                let next = if bay % 2 == 0 { i + 1 } else { i + 3 };
                self.bar(edge(a, i), edge(b, next), thin * 0.7, skin);
            }
        }
    }

    /// Round bar.
    pub fn tube(&mut self, from: Point, to: Point, radius: f32, skin: Skin) {
        const SIDES: usize = 10;
        let along = unit(sub(to, from));
        let aside = if along[2].abs() > 0.9 {
            [1.0, 0.0, 0.0]
        } else {
            unit(cross(along, [0.0, 0.0, 1.0]))
        };
        let above = cross(aside, along);
        let out = |side: usize| {
            let (sin, cos) = (TAU * side as f32 / SIDES as f32).sin_cos();
            add(scaled(aside, cos), scaled(above, sin))
        };
        for side in 0..SIDES {
            let (a, b) = (out(side), out(side + 1));
            let at = |end: Point, out: Point| add(end, scaled(out, radius));
            self.patch(
                [at(from, a), at(from, b), at(to, b), at(to, a)],
                [a, b, b, a],
                [[0.0; 2]; 4],
                skin,
            );
            for (end, normal) in [(from, scaled(along, -1.0)), (to, along)] {
                self.patch(
                    [end, at(end, a), at(end, b), end],
                    [normal; 4],
                    [[0.0; 2]; 4],
                    skin,
                );
            }
        }
    }

    /// Outline turned around a vertical axis, from radii and heights above
    /// `base`. The two skins alternate around it.
    pub fn turned(&mut self, outline: &[[f32; 2]], base: Point, skins: [Skin; 2]) {
        // Large round tanks need more sides to look round.
        let widest = outline.iter().map(|p| p[0]).fold(0.0, f32::max);
        let sides = if widest > 5.0 { 48 } else { 16 };
        let around = |side: usize| (TAU * side as f32 / sides as f32).sin_cos();
        for pair in outline.windows(2) {
            let [low, high] = [pair[0], pair[1]];
            let (rise, run) = (high[1] - low[1], high[0] - low[0]);
            if rise.abs() + run.abs() < 1e-6 {
                continue;
            }
            for side in 0..sides {
                let at = |[radius, height]: [f32; 2], side: usize| {
                    let (sin, cos) = around(side);
                    add(base, [radius * sin, radius * cos, height])
                };
                let normal = |side: usize| {
                    let (sin, cos) = around(side);
                    unit([rise * sin, rise * cos, -run])
                };
                self.patch(
                    [
                        at(low, side),
                        at(low, side + 1),
                        at(high, side + 1),
                        at(high, side),
                    ],
                    [
                        normal(side),
                        normal(side + 1),
                        normal(side + 1),
                        normal(side),
                    ],
                    [[0.0; 2]; 4],
                    skins[side * 4 / sides % 2],
                );
            }
        }
    }

    /// Ball, or half of one above the base.
    pub fn dome(&mut self, middle: Point, radius: f32, half: bool, skin: Skin) {
        let rings = if radius > 5.0 { 18 } else { 8 };
        let first = if half { 0.0 } else { -TAU / 4.0 };
        let outline: Vec<[f32; 2]> = (0..=rings)
            .map(|i| {
                let (sin, cos) = (first + (TAU / 4.0 - first) * i as f32 / rings as f32).sin_cos();
                [radius * cos, radius * sin]
            })
            .collect();
        self.turned(&outline, middle, [skin; 2]);
    }

    /// Railing along a line of points.
    pub fn rail(&mut self, line: &[Point], height: f32, skin: Skin) {
        let mut done = 0.0;
        for pair in line.windows(2) {
            let size = length(sub(pair[1], pair[0]));
            if size < 1e-3 {
                continue;
            }
            let up = [0.0, 0.0, height];
            let corners = [pair[0], pair[1], add(pair[1], up), add(pair[0], up)];
            let normal = unit(cross(sub(pair[1], pair[0]), up));
            let places = [
                [done, 0.0],
                [done + size, 0.0],
                [done + size, height],
                [done, height],
            ];
            self.patch(corners, [normal; 4], places, skin.made_of(Material::Rail));
            done += size;
        }
    }

    /// Railing around a flat roof.
    pub fn rail_around(&mut self, x: [f32; 2], y: [f32; 2], z: f32, skin: Skin) {
        let line = [
            [x[0], y[0], z],
            [x[1], y[0], z],
            [x[1], y[1], z],
            [x[0], y[1], z],
            [x[0], y[0], z],
        ];
        self.rail(&line, 1.1, skin);
    }

    /// Darkens the corners that see little of the sky. Works on a map of the
    /// highest points, which suits ships: few of their parts overhang.
    pub fn shade_corners(&mut self) {
        let map = HeightMap::new(&self.0);
        for vertex in &mut self.0 {
            // The map only holds the top of the flared sides, not their foot.
            if vertex.details[0] == Material::Hull as u8 {
                continue;
            }
            let open = map.openness(vertex.position, vertex.normal);
            vertex.details[1] = (open * 255.0) as u8;
        }
    }
}

struct HeightMap {
    corner: [f32; 2],
    cell: f32,
    size: [usize; 2],
    heights: Vec<f32>,
}

impl HeightMap {
    fn new(vertices: &[Vertex]) -> Self {
        let limit = |axis: usize, start: f32, pick: fn(f32, f32) -> f32| {
            vertices.iter().map(|v| v.position[axis]).fold(start, pick)
        };
        let corner = [0, 1].map(|axis| limit(axis, f32::MAX, f32::min));
        let far = [0, 1].map(|axis| limit(axis, f32::MIN, f32::max));
        let cell = ((far[1] - corner[1]) / 450.0).max(0.08);
        let size = [0, 1].map(|axis| ((far[axis] - corner[axis]) / cell) as usize + 1);
        let mut map = Self {
            corner,
            cell,
            size,
            heights: vec![f32::MIN; size[0] * size[1]],
        };
        for triangle in vertices.as_chunks::<3>().0 {
            // Rails let the light through, and walls only count by their top.
            if triangle[0].details[0] != Material::Rail as u8 {
                map.raise(triangle.map(|v| v.position));
            }
        }
        map
    }

    fn raise(&mut self, [a, b, c]: [Point; 3]) {
        let area = (b[0] - a[0]) * (c[1] - a[1]) - (c[0] - a[0]) * (b[1] - a[1]);
        if area.abs() < 1e-4 {
            return;
        }
        let range = |axis: usize| {
            let low = a[axis].min(b[axis]).min(c[axis]) - self.corner[axis];
            let high = a[axis].max(b[axis]).max(c[axis]) - self.corner[axis];
            let last = self.size[axis] - 1;
            ((low / self.cell) as usize).min(last)..=((high / self.cell) as usize).min(last)
        };
        for row in range(1) {
            for column in range(0) {
                let x = self.corner[0] + (column as f32 + 0.5) * self.cell;
                let y = self.corner[1] + (row as f32 + 0.5) * self.cell;
                let u = ((x - a[0]) * (c[1] - a[1]) - (c[0] - a[0]) * (y - a[1])) / area;
                let v = ((b[0] - a[0]) * (y - a[1]) - (x - a[0]) * (b[1] - a[1])) / area;
                if u >= 0.0 && v >= 0.0 && u + v <= 1.0 {
                    let z = a[2] + (b[2] - a[2]) * u + (c[2] - a[2]) * v;
                    let place = &mut self.heights[row * self.size[0] + column];
                    *place = place.max(z);
                }
            }
        }
    }

    fn height(&self, x: f32, y: f32) -> f32 {
        let column = (x - self.corner[0]) / self.cell;
        let row = (y - self.corner[1]) / self.cell;
        if column < 0.0 || row < 0.0 {
            return f32::MIN;
        }
        let (column, row) = (column as usize, row as usize);
        if column >= self.size[0] || row >= self.size[1] {
            return f32::MIN;
        }
        self.heights[row * self.size[0] + column]
    }

    /// Part of the sky seen from a place, from 0 to 1.
    fn openness(&self, at: Point, normal: Point) -> f32 {
        const WAYS: usize = 12;
        let start = [0, 1].map(|i| at[i] + normal[i] * self.cell * 1.5);
        let mut open = 0.0;
        let mut whole = 0.0;
        for way in 0..WAYS {
            let (sin, cos) = (TAU * (way as f32 + 0.5) / WAYS as f32).sin_cos();
            let weight = (normal[0] * sin + normal[1] * cos + normal[2].abs()).max(0.0);
            if weight == 0.0 {
                continue;
            }
            let mut steepest = 0f32;
            for step in 1..10 {
                let away = self.cell * 0.8 * 1.55f32.powi(step);
                let top = self.height(start[0] + sin * away, start[1] + cos * away);
                steepest = steepest.max((top - at[2] - 0.05) / away);
            }
            open += weight * (1.0 - steepest / (1.0 + steepest * steepest).sqrt());
            whole += weight;
        }
        if whole == 0.0 { 1.0 } else { open / whole }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const GREY: Skin = Skin::paint(128, 128, 128);

    #[test]
    fn the_foot_of_a_wall_is_darker_than_its_top() {
        let mut shape = Shape::default();
        shape.top([-20.0, 20.0], [-20.0, 20.0], 0.0, GREY);
        shape.block([0.0, 5.0], [-20.0, 20.0], [0.0, 12.0], GREY);
        shape.shade_corners();
        let open = |wanted: Point| {
            let close = |v: &&Vertex| length(sub(v.position, wanted)) < 4.0 && v.normal[2] > 0.5;
            let vertex = shape.0.iter().find(close).expect("there is a corner");
            vertex.details[1]
        };
        assert!(open([-2.0, 0.0, 0.0]) < 200);
        assert!(open([2.5, 0.0, 12.0]) > 240);
    }
}
