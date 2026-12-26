//! Parts found on many ships: houses, masts, boats and deck gear.

use super::hull::Hull;
use super::shape::{Material, Point, Shape, Skin};
use super::{BLACK, BUFF, GLASS, ORANGE, PAINT, STEEL, WHITE};

pub const HULL: Skin = PAINT.made_of(Material::Hull);
pub const CABIN: Skin = WHITE.made_of(Material::Cabin);
pub const ROOF: Skin = Skin([150, 156, 154, 255], Material::Deck);
pub const RED_DECK: Skin = Skin([118, 58, 47, 255], Material::Deck);
pub const HATCH: Skin = Skin([132, 70, 56, 255], Material::Deck);
pub const DARK: Skin = Skin::paint(46, 48, 52);
pub const PIPE: Skin = Skin::paint(150, 74, 58);
pub const SAIL: Skin = Skin([238, 236, 228, 255], Material::Cloth);
pub const NET: Skin = Skin([42, 92, 84, 255], Material::Cloth);
pub const CONTAINERS: [Skin; 10] = [
    container_paint(142, 46, 36),
    container_paint(30, 66, 116),
    container_paint(58, 104, 76),
    container_paint(196, 108, 40),
    container_paint(170, 172, 170),
    container_paint(92, 38, 52),
    container_paint(44, 100, 132),
    container_paint(122, 60, 44),
    container_paint(204, 200, 188),
    container_paint(26, 46, 78),
];

const fn container_paint(red: u8, green: u8, blue: u8) -> Skin {
    Skin([red, green, blue, 255], Material::Container)
}

/// Number that looks random, the same for each place.
pub fn pick(a: usize, b: usize, c: usize) -> usize {
    let mixed =
        a.wrapping_mul(73_856_093) ^ b.wrapping_mul(19_349_663) ^ c.wrapping_mul(83_492_791);
    (mixed ^ (mixed >> 13)).wrapping_mul(1_274_126_177) >> 16
}

/// Height of the floor of the wheelhouse, and its front.
pub struct Bridge {
    /// Back and front of the wheelhouse.
    pub y: [f32; 2],
    pub floor: f32,
    /// From one wing to the other.
    pub wings: f32,
    pub width: f32,
}

impl Shape {
    pub fn mast(&mut self, y: f32, z: [f32; 2], width: f32) {
        self.centred(width, [y - width / 2.0, y + width / 2.0], z, BUFF);
    }

    /// Mast with a radar, yards and aerials, up to a light.
    pub fn signal_mast(&mut self, y: f32, z: [f32; 2]) {
        let tall = z[1] - z[0];
        self.bar([0.0, y, z[0]], [0.0, y, z[1]], 0.6, WHITE);
        for side in [-1.0, 1.0] {
            self.bar(
                [side * 1.6, y - 1.4, z[0]],
                [0.0, y, z[0] + tall * 0.7],
                0.25,
                WHITE,
            );
        }
        let yard = z[0] + tall * 0.72;
        self.bar([-3.4, y, yard], [3.4, y, yard], 0.2, WHITE);
        for (part, wide) in [(0.38, 3.6), (0.56, 2.6)] {
            let level = z[0] + tall * part;
            self.centred(1.4, [y, y + 1.8], [level - 0.12, level], WHITE);
            self.centred(0.5, [y + 0.9, y + 1.4], [level, level + 0.5], WHITE);
            self.centred(wide, [y + 1.0, y + 1.3], [level + 0.5, level + 0.8], WHITE);
        }
        for side in [-2.9, 2.6] {
            self.bar([side, y, yard], [side, y, yard + tall * 0.35], 0.07, WHITE);
        }
    }

    /// Decks of cabins, one above the other, each with a thin edge. `terrace`
    /// is how much shorter the upper half is, aft.
    pub fn cabins(&mut self, width: f32, y: [f32; 2], z: [f32; 2], terrace: f32) {
        let count = ((z[1] - z[0]) / 2.9).round().max(1.0);
        let height = (z[1] - z[0]) / count;
        let sides = [-width / 2.0, width / 2.0];
        let step = (count / 2.0).ceil();
        for deck in 1..=count as usize {
            let level = z[0] + height * deck as f32;
            let is_upper = deck as f32 > step;
            let stern = y[0] + if is_upper { terrace } else { 0.0 };
            self.walls(sides, [stern, y[1]], [level - height, level], CABIN);
            let out = 0.45;
            self.centred(
                width + 2.0 * out,
                [stern - out, y[1] + out],
                [level - 0.18, level],
                WHITE,
            );
        }
        if terrace > 0.0 {
            let level = z[0] + height * step;
            self.top(sides, [y[0], y[0] + terrace], level + 0.02, ROOF);
            let [port, starboard] = sides;
            let line = [
                [port, y[0] + terrace, level],
                [port, y[0], level],
                [starboard, y[0], level],
                [starboard, y[0] + terrace, level],
            ];
            self.rail(&line, 1.1, WHITE);
        }
    }

    /// Wheelhouse with leaning windows and open wings.
    pub fn wheelhouse(&mut self, bridge: &Bridge) {
        let Bridge {
            y, floor, width, ..
        } = *bridge;
        let half = width / 2.0;
        self.wings(bridge);
        self.centred(width, y, [floor, floor + 1.1], WHITE);
        // Windows all around, leaning forward.
        let (sill, head) = (floor + 1.1, floor + 2.4);
        let lean = 0.35;
        let low = [[-half, y[0]], [half, y[0]], [half, y[1]], [-half, y[1]]];
        let high = [
            [-half - lean * 0.5, y[0]],
            [half + lean * 0.5, y[0]],
            [half + lean * 0.5, y[1] + lean],
            [-half - lean * 0.5, y[1] + lean],
        ];
        for i in 0..4 {
            let j = (i + 1) % 4;
            let raise = |p: [f32; 2], z: f32| [p[0], p[1], z];
            self.face(
                [
                    raise(low[i], sill),
                    raise(low[j], sill),
                    raise(high[j], head),
                    raise(high[i], head),
                ],
                GLASS,
            );
        }
        let roof = [y[0] - 0.4, y[1] + 0.9];
        self.centred(width + 1.2, roof, [head, head + 0.45], WHITE);
        self.top([-half, half], y, head + 0.47, ROOF);
        self.rail_around([-half, half], y, head + 0.45, WHITE);
        // Aerials under their domes.
        let ball = (0.2 + width * 0.05).min(1.0);
        for (x, size) in [(half * 0.62, ball), (-half * 0.7, ball * 0.55)] {
            let foot = [x, y[0] + 1.5 * ball, head + 0.4];
            self.tube(foot, [foot[0], foot[1], foot[2] + size], size * 0.3, WHITE);
            self.dome([foot[0], foot[1], foot[2] + size * 1.6], size, false, WHITE);
        }
    }

    /// Platforms on both sides of the wheelhouse.
    pub fn wings(&mut self, bridge: &Bridge) {
        let Bridge {
            y, floor, wings, ..
        } = *bridge;
        let depth = [(y[1] - 4.2).max(y[0]), y[1] - 0.4];
        self.centred(wings, depth, [floor - 0.35, floor], WHITE);
        let half = wings / 2.0;
        for side in [-1.0, 1.0] {
            let edge = side * half;
            let [low, high] = [edge.min(edge - side * 0.12), edge.max(edge - side * 0.12)];
            self.block([low, high], depth, [floor, floor + 1.15], WHITE);
            let inner = side * bridge.width / 2.0;
            let front = [edge.min(inner), edge.max(inner)];
            self.block(
                front,
                [depth[1] - 0.12, depth[1]],
                [floor, floor + 1.15],
                WHITE,
            );
            // Bracket under the wing.
            self.bar(
                [edge - side * 0.8, (depth[0] + depth[1]) / 2.0, floor - 0.3],
                [inner, (depth[0] + depth[1]) / 2.0, floor - 4.5],
                0.35,
                WHITE,
            );
        }
    }

    /// Funnel in the colours of the ship, with its pipes.
    pub fn funnel(&mut self, width: f32, y: [f32; 2], z: [f32; 2]) {
        let tall = z[1] - z[0];
        let slope = (y[1] - y[0]) * 0.18;
        let half = width / 2.0;
        let band = [z[0] + tall * 0.68, z[0] + tall * 0.84];
        let front = |z_at: f32| y[1] - slope * (z_at - z[0]) / tall;
        for (low, high, skin) in [
            (z[0], band[0], PAINT),
            (band[0], band[1], WHITE),
            (band[1], z[1], DARK),
        ] {
            let ring = |z_at: f32| {
                [
                    [-half, y[0], z_at],
                    [half, y[0], z_at],
                    [half, front(z_at) - half * 0.4, z_at],
                    [half * 0.5, front(z_at), z_at],
                    [-half * 0.5, front(z_at), z_at],
                    [-half, front(z_at) - half * 0.4, z_at],
                ]
            };
            let (a, b) = (ring(low), ring(high));
            for i in 0..6 {
                let j = (i + 1) % 6;
                self.face([a[i], a[j], b[j], b[i]], skin);
            }
            if high == z[1] {
                self.face([b[0], b[1], b[2], b[5]], DARK);
                self.face([b[5], b[2], b[3], b[4]], DARK);
            }
        }
        for (x, along) in [(-0.22, 0.3), (0.2, 0.32), (0.0, 0.55), (-0.18, 0.7)] {
            let at = [x * width, y[0] + (y[1] - slope - y[0]) * along, z[1] - 0.2];
            self.tube(at, [at[0], at[1] - 0.5, z[1] + 1.8], width * 0.07, BLACK);
        }
    }

    /// Closed lifeboat.
    pub fn lifeboat(&mut self, middle: Point, along: Point, size: f32) {
        let end = |part: f32| [0, 1, 2].map(|i| middle[i] + along[i] * size * part);
        self.tube(end(-0.36), end(0.36), size * 0.17, ORANGE);
        self.dome(end(0.36), size * 0.17, false, ORANGE);
        self.dome(end(-0.36), size * 0.17, false, ORANGE);
        let top = end(-0.12);
        self.dome(
            [top[0], top[1], top[2] + size * 0.12],
            size * 0.11,
            false,
            ORANGE,
        );
    }

    /// Winches, bollards and vents near the bow, between two distances.
    pub fn bow_gear(&mut self, y: [f32; 2], deck: f32, width: f32, size: f32) {
        let middle = (y[0] + y[1]) / 2.0;
        for side in [-1.0, 1.0] {
            let x = side * width * 0.22;
            let axle = deck + 1.0 * size;
            self.tube(
                [x - 1.6 * size, middle, axle],
                [x + 1.6 * size, middle, axle],
                0.35 * size,
                STEEL,
            );
            for (from, to, radius) in [(-1.3, -0.3, 0.85), (0.1, 0.9, 0.75)] {
                self.tube(
                    [x + from * size, middle, axle],
                    [x + to * size, middle, axle],
                    radius * size,
                    DARK,
                );
            }
            self.block(
                [x + 1.0 * size, x + 1.9 * size],
                [middle - 0.7 * size, middle + 0.7 * size],
                [deck, deck + 1.5 * size],
                BUFF,
            );
            // Chain that goes down to the anchor.
            self.bar(
                [x - 0.8 * size, middle + 0.6 * size, axle],
                [x * 0.85, y[1] - 0.12 * (y[1] - y[0]), deck + 0.3 * size],
                0.28 * size,
                BLACK,
            );
            for (part, away) in [(0.05, 0.40), (0.42, 0.42), (0.85, 0.28)] {
                let at = [side * width * away, y[0] + (y[1] - y[0]) * part, deck];
                for shift in [-0.45, 0.45] {
                    let foot = [at[0], at[1] + shift * size, deck];
                    self.tube(
                        foot,
                        [foot[0], foot[1], deck + 0.9 * size],
                        0.22 * size,
                        BLACK,
                    );
                }
            }
            let vent = [side * width * 0.10, y[0] + 1.0 * size, deck];
            self.turned(
                &[
                    [0.3 * size, 0.0],
                    [0.3 * size, 1.2 * size],
                    [0.6 * size, 1.3 * size],
                    [0.6 * size, 1.7 * size],
                    [0.0, 1.9 * size],
                ],
                vent,
                [WHITE; 2],
            );
        }
    }

    /// Crane that turns on a post, with its jib laid towards a point.
    pub fn crane(&mut self, foot: Point, top: f32, jib: Point) {
        self.turned(&[[1.5, 0.0], [1.35, top - foot[2] - 3.0]], foot, [BUFF; 2]);
        let [x, y, _] = foot;
        self.block(
            [x - 1.9, x + 1.9],
            [y - 2.2, y + 1.8],
            [top - 3.0, top],
            BUFF,
        );
        self.block(
            [x + 1.9, x + 3.0],
            [y + 0.2, y + 1.9],
            [top - 2.6, top - 0.6],
            GLASS,
        );
        self.bar([x, y - 1.2, top], [x, y - 0.2, top + 3.4], 0.7, BUFF);
        let start = [x, y + 1.6, top - 2.3];
        self.girder(start, jib, 1.3, BUFF);
        for side in [-0.4, 0.4] {
            self.bar(
                [x + side, y - 0.2, top + 3.3],
                [jib[0] + side, jib[1] - 1.0, jib[2] + 0.4],
                0.09,
                BLACK,
            );
        }
        self.bar(jib, [jib[0], jib[1], jib[2] - 4.0], 0.10, BLACK);
        self.block(
            [jib[0] - 0.4, jib[0] + 0.4],
            [jib[1] - 0.4, jib[1] + 0.4],
            [jib[2] - 5.0, jib[2] - 4.0],
            BLACK,
        );
    }

    pub fn ladder_and_flag(&mut self, half: f32, deck: f32, light: f32) {
        self.bar(
            [0.0, -half + 0.3, deck],
            [0.0, -half + 0.3, light],
            0.14,
            WHITE,
        );
    }

    /// Screens of the side lights, on a shelf that comes out of a house.
    /// `light` is the starboard one.
    pub fn side_lights(&mut self, light: Point, house: f32) {
        let [x, y, z] = light;
        self.both(
            [x - 0.5, x + 0.2],
            [y - 1.4, y + 1.0],
            [z - 1.1, z + 0.7],
            WHITE,
        );
        self.both([house, x], [y - 1.4, y + 1.0], [z - 1.35, z - 1.1], WHITE);
        for side in [-1.0, 1.0] {
            self.bar(
                [side * (x - 0.4), y, z - 1.3],
                [side * house, y, z - 1.3 - (x - house) * 0.7],
                0.25,
                WHITE,
            );
        }
    }

    /// Railing along the edge of the deck, on both sides.
    pub fn deck_rails(&mut self, hull: &Hull, from: f32, to: f32) {
        for side in [-1.0, 1.0] {
            let mut edge = hull.edge(from, to, 0.2);
            for point in &mut edge {
                point[0] *= side;
            }
            self.rail(&edge, 1.1, WHITE);
        }
    }

    /// Walls that follow an outline, then their roof. The outline is the
    /// starboard half, from the stern to the bow.
    pub fn prism(&mut self, half: &[[f32; 2]], z: [f32; 2], walls: Skin, roof: Skin) {
        // Walls face the right of the way from their first foot to the second.
        let mut wall = |[a, b]: [[f32; 2]; 2]| {
            let feet = [[a[0], a[1], z[0]], [b[0], b[1], z[0]]];
            let tops = [[b[0], b[1], z[1]], [a[0], a[1], z[1]]];
            self.face([feet[0], feet[1], tops[0], tops[1]], walls);
        };
        let port = |[x, y]: [f32; 2]| [-x, y];
        for pair in half.windows(2) {
            wall([pair[0], pair[1]]);
            wall([port(pair[1]), port(pair[0])]);
        }
        if let (Some(&stern), Some(&bow)) = (half.first(), half.last()) {
            wall([port(stern), stern]);
            wall([bow, port(bow)]);
        }
        for pair in half.windows(2) {
            let [a, b] = [pair[0], pair[1]];
            let corners = [port(a), a, b, port(b)].map(|[x, y]| [x, y, z[1]]);
            self.face(corners, roof);
        }
    }

    /// Lifeboat ready to slide off the stern, on its ramp.
    pub fn free_fall_boat(&mut self, [x, y, deck]: Point, size: f32) {
        self.lifeboat([x, y, deck + size * 0.95], [0.0, -0.85, -0.5], size);
        let half = size * 0.2;
        self.block(
            [x - half, x + half],
            [y - size * 0.1, y + size * 0.6],
            [deck, deck + size * 0.62],
            WHITE,
        );
    }

    /// Pipes, walkway, manifold and hatches of a tanker.
    pub fn tank_deck(&mut self, y: [f32; 2], deck: f32, beam: f32, tanks: usize) {
        // Everything grows with the ship.
        let size = beam / 44.0;
        for (i, x) in [-3.6f32, -2.6, -1.5, 0.6, 1.6, 2.7].into_iter().enumerate() {
            let radius = [0.42, 0.3, 0.42, 0.42, 0.3, 0.42][i] * size;
            let z = deck + 1.6;
            self.tube([x * size, y[0], z], [x * size, y[1] - 8.0, z], radius, PIPE);
        }
        let walk = deck + 3.2;
        self.centred(1.6, [y[0] - 2.0, y[1]], [walk, walk + 0.2], STEEL);
        for side in [-0.8, 0.8] {
            let line = [[side, y[0] - 2.0, walk + 0.2], [side, y[1], walk + 0.2]];
            self.rail(&line, 1.1, WHITE);
        }
        let supports = ((y[1] - y[0]) / 10.0) as usize;
        for i in 0..supports {
            let y = y[0] + 2.0 + 10.0 * i as f32;
            self.centred(
                8.6 * size,
                [y - 0.25, y + 0.25],
                [deck, deck + 1.1],
                RED_DECK,
            );
            self.both([0.6, 0.8], [y - 0.1, y + 0.1], [deck + 1.0, walk], STEEL);
        }
        // Manifold amidships, where the hoses are fixed.
        let half = beam / 2.0 - 3.5;
        for i in 0..5 {
            let y = -4.0 + 2.0 * i as f32;
            let z = deck + 1.9;
            self.tube([-half, y, z], [half, y, z], 0.45, PIPE);
            for x in [-half, half] {
                self.tube([x - 0.2, y, z], [x + 0.15, y, z], 0.75, STEEL);
            }
        }
        self.both(
            [half - 2.0, half + 1.5],
            [-6.0, 6.0],
            [deck, deck + 0.6],
            STEEL,
        );
        for side in [-1.0, 1.0] {
            let x = side * 6.0 * size;
            self.crane([x, 7.5, deck], deck + 12.0, [x, 23.0, deck + 6.5]);
        }
        let pitch = (y[1] - y[0]) / tanks as f32;
        for tank in 0..tanks {
            let y = y[0] + 12.0 + pitch * tank as f32;
            for side in [-1.0, 1.0] {
                let x = side * beam * 0.27;
                self.turned(
                    &[[1.1, 0.0], [1.1, 1.1], [0.0, 1.3]],
                    [x, y, deck],
                    [PIPE; 2],
                );
                let x = side * beam * 0.34;
                self.tube([x, y + 8.0, deck], [x, y + 8.0, deck + 3.2], 0.2, WHITE);
                // Edges of the frames that show through the plating.
                self.block(
                    if side > 0.0 {
                        [5.0, beam / 2.0 - 1.0]
                    } else {
                        [1.0 - beam / 2.0, -5.0]
                    },
                    [y + 15.4, y + 15.7],
                    [deck, deck + 0.5],
                    RED_DECK,
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn walls_of_a_prism_face_outwards() {
        let mut shape = Shape::default();
        let half = [[8.0, -20.0], [8.0, 10.0], [3.0, 20.0]];
        shape.prism(&half, [0.0, 5.0], WHITE, WHITE);
        for v in &shape.0 {
            let away: f32 = if v.normal[2].abs() > 0.5 {
                v.normal[2]
            } else {
                v.normal[0] * v.position[0] + v.normal[1] * v.position[1]
            };
            assert!(away > 0.0, "{:?} at {:?}", v.normal, v.position);
        }
    }
}
