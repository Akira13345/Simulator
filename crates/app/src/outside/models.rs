//! Simple ships made of a hull and a few blocks.
//!
//! Lengths are in metres. x points to starboard and y ahead from the middle
//! of the ship, z up from the water.

use sim::signals::ShapeKind;
use sim::{MarkKind, ShipModel, VesselKind};

use super::gpu::Vertex;

/// Red, green, blue, then 255; or 0 to take the paint of each ship instead.
type Colour = [u8; 4];

const PAINT: Colour = [0; 4];
const UNDERWATER: Colour = [122, 44, 38, 255];
const BLACK: Colour = [14, 14, 16, 255];
const WHITE: Colour = [232, 232, 226, 255];
const GLASS: Colour = [28, 36, 44, 255];
const STEEL: Colour = [120, 124, 126, 255];
const BUFF: Colour = [214, 178, 98, 255];
const GREEN_DECK: Colour = [66, 96, 80, 255];
const RED_DECK: Colour = [126, 62, 50, 255];
const ORANGE: Colour = [226, 104, 34, 255];
const RED: Colour = [204, 34, 34, 255];
const GREEN: Colour = [22, 138, 72, 255];
const YELLOW: Colour = [242, 202, 34, 255];
const SAIL: Colour = [240, 238, 230, 255];
const CONTAINERS: [Colour; 7] = [
    [150, 52, 40, 255],
    [36, 78, 128, 255],
    [70, 122, 88, 255],
    [206, 122, 46, 255],
    [176, 180, 182, 255],
    [98, 44, 66, 255],
    [54, 112, 142, 255],
];

/// How far the hull goes below the water, so that no gap shows in the swell.
const KEEL: f32 = -3.0;

/// What can be drawn: each type of vessel, then own ship without the
/// wheelhouse she is seen from, then the day shapes, one metre wide, then the
/// marks. Lighthouses and posts are one metre high.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Model {
    Vessel(VesselKind),
    Own(ShipModel),
    Shape(ShapeKind),
    Mark(MarkKind),
}

impl Model {
    pub const ALL: [Self; 27] = [
        Self::Vessel(VesselKind::Container),
        Self::Vessel(VesselKind::Bulk),
        Self::Vessel(VesselKind::Tanker),
        Self::Vessel(VesselKind::Ferry),
        Self::Vessel(VesselKind::Fishing),
        Self::Vessel(VesselKind::Sailing),
        Self::Vessel(VesselKind::Tug),
        Self::Own(ShipModel::Container),
        Self::Own(ShipModel::Bulk),
        Self::Own(ShipModel::Ferry),
        Self::Shape(ShapeKind::Ball),
        Self::Shape(ShapeKind::Diamond),
        Self::Shape(ShapeKind::Cylinder),
        Self::Shape(ShapeKind::ConeUp),
        Self::Shape(ShapeKind::ConeDown),
        Self::Mark(MarkKind::ALL[0]),
        Self::Mark(MarkKind::ALL[1]),
        Self::Mark(MarkKind::ALL[2]),
        Self::Mark(MarkKind::ALL[3]),
        Self::Mark(MarkKind::ALL[4]),
        Self::Mark(MarkKind::ALL[5]),
        Self::Mark(MarkKind::ALL[6]),
        Self::Mark(MarkKind::ALL[7]),
        Self::Mark(MarkKind::ALL[8]),
        Self::Mark(MarkKind::ALL[9]),
        Self::Mark(MarkKind::ALL[10]),
        Self::Mark(MarkKind::ALL[11]),
    ];

    /// Rank in `ALL`.
    pub fn index(self) -> usize {
        Self::ALL.iter().position(|&m| m == self).unwrap_or(0)
    }

    /// Triangles of the model, three corners each.
    pub fn build(self) -> Vec<Vertex> {
        let (kind, own) = match self {
            Self::Vessel(kind) => (kind, false),
            Self::Own(ShipModel::Container) => (VesselKind::Container, true),
            Self::Own(ShipModel::Bulk) => (VesselKind::Bulk, true),
            Self::Own(ShipModel::Ferry) => (VesselKind::Ferry, true),
            Self::Shape(kind) => return day_shape(kind),
            Self::Mark(kind) => return mark(kind),
        };
        let mut shape = Shape::default();
        match kind {
            VesselKind::Container => container(&mut shape, own),
            VesselKind::Bulk => bulk(&mut shape, own),
            VesselKind::Tanker => tanker(&mut shape),
            VesselKind::Ferry => ferry(&mut shape, own),
            VesselKind::Fishing => fishing(&mut shape),
            VesselKind::Sailing => sailing(&mut shape),
            VesselKind::Tug => tug(&mut shape),
        }
        shape.0
    }
}

struct Hull {
    length: f32,
    beam: f32,
    /// Height of the main deck, then of the deck at the bow.
    deck: [f32; 2],
    /// Length of the raised deck, or zero to climb gently to the bow.
    forecastle: f32,
    /// Part of the length taken by the rounded bow.
    bow: f32,
    /// How far the bow leans forward.
    rake: f32,
    colour: Colour,
}

#[derive(Default)]
struct Shape(Vec<Vertex>);

impl Shape {
    /// Flat face with four corners in order around it.
    fn face(&mut self, corners: [[f32; 3]; 4], colour: Colour) {
        let sub = |a: [f32; 3], b: [f32; 3]| [0, 1, 2].map(|i| a[i] - b[i]);
        let a = sub(corners[2], corners[0]);
        let b = sub(corners[3], corners[1]);
        let cross = [
            a[1] * b[2] - a[2] * b[1],
            a[2] * b[0] - a[0] * b[2],
            a[0] * b[1] - a[1] * b[0],
        ];
        let size = cross.iter().map(|v| v * v).sum::<f32>().sqrt();
        if size < 1e-6 {
            return;
        }
        let normal = cross.map(|v| v / size);
        self.0.extend([0, 1, 2, 0, 2, 3].map(|i: usize| Vertex {
            position: corners[i],
            normal,
            colour,
        }));
    }

    /// Box without a bottom, between two limits along each axis.
    fn block(&mut self, x: [f32; 2], y: [f32; 2], z: [f32; 2], colour: Colour) {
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
            self.face(corners, colour);
        }
        let top = [
            corner(0, 0, 1),
            corner(1, 0, 1),
            corner(1, 1, 1),
            corner(0, 1, 1),
        ];
        self.face(top, colour);
    }

    /// Outline turned around the vertical axis, from radii and heights above
    /// `base`. The two colours alternate around it.
    fn turned(&mut self, outline: &[[f32; 2]], base: f32, colours: [Colour; 2]) {
        const SIDES: usize = 12;
        let around = |[radius, height]: [f32; 2], side: usize| {
            let (sin, cos) = (std::f32::consts::TAU * side as f32 / SIDES as f32).sin_cos();
            [radius * sin, radius * cos, base + height]
        };
        for pair in outline.windows(2) {
            for side in 0..SIDES {
                let [low, high] = [pair[0], pair[1]];
                let corners = [
                    around(low, side),
                    around(low, side + 1),
                    around(high, side + 1),
                    around(high, side),
                ];
                self.face(corners, colours[side / 3 % 2]);
            }
        }
    }

    /// Box in the middle of the ship.
    fn centred(&mut self, width: f32, y: [f32; 2], z: [f32; 2], colour: Colour) {
        self.block([-width / 2.0, width / 2.0], y, z, colour);
    }

    /// The same box on both sides, given for starboard.
    fn both(&mut self, x: [f32; 2], y: [f32; 2], z: [f32; 2], colour: Colour) {
        self.block(x, y, z, colour);
        self.block([-x[1], -x[0]], y, z, colour);
    }

    fn mast(&mut self, y: f32, z: [f32; 2], width: f32) {
        self.centred(width, [y - width / 2.0, y + width / 2.0], z, BUFF);
    }

    /// Accommodation with a row of windows and bridge wings.
    fn accommodation(&mut self, width: f32, beam: f32, y: [f32; 2], z: [f32; 2]) {
        let roof = z[1];
        self.centred(width, y, [z[0], roof - 3.6], WHITE);
        // The wings reach both sides of the ship.
        self.centred(beam, [y[1] - 5.0, y[1]], [roof - 3.6, roof - 2.6], WHITE);
        let front = [y[1] - 8.0, y[1]];
        self.centred(width * 0.8, front, [roof - 3.6, roof], WHITE);
        let glass = [front[0] - 0.1, front[1] + 0.1];
        self.centred(width * 0.8 + 0.2, glass, [roof - 2.3, roof - 0.9], GLASS);
        let mut level = z[0] + 2.0;
        while level < roof - 5.5 {
            let line = [y[0] + 1.0, y[1] - 1.0];
            self.centred(width + 0.2, line, [level, level + 1.0], GLASS);
            level += 3.0;
        }
    }

    fn hull(&mut self, hull: &Hull) {
        let Hull {
            length, beam, deck, ..
        } = *hull;
        let half = length / 2.0;
        // Height of the deck at some distance ahead of the middle.
        let height = |y: f32, forward: bool| {
            if hull.forecastle > 0.0 {
                let step = half - hull.forecastle;
                let raised = y > step + 0.01 || (forward && y > step - 0.01);
                if raised { deck[1] } else { deck[0] }
            } else {
                let climb = ((y / half + 0.2) / 1.2).max(0.0);
                deck[0] + (deck[1] - deck[0]) * climb * climb
            }
        };
        let round = |y: f32, start: f32| {
            let part = ((y - start) / (half - start)).clamp(0.0, 1.0);
            (1.0 - part.powf(2.4)).max(0.0)
        };
        let start = half - hull.bow * length;
        // Outline at the deck, at the edge of the red paint, then below.
        let section = |y: f32, forward: bool| {
            let lean = hull.rake * ((y - start) / (half - start)).clamp(0.0, 1.0);
            let stern = 1.0 - 0.35 * ((-y - half * 0.7) / (half * 0.3)).clamp(0.0, 1.0);
            let wide = beam / 2.0 * round(y, start) * (0.7 + 0.3 * stern);
            let low = beam / 2.0 * round(y, start - 0.1 * length) * stern;
            let top = height(y, forward);
            // The raised bow carries on the slope of the sides.
            let raised = (top - KEEL) / (deck[0] - KEEL);
            let wide = if hull.forecastle > 0.0 {
                (low + (wide - low) * raised).min(beam / 2.0)
            } else {
                wide
            };
            let red = top * 0.12;
            [
                [wide, y, top],
                [low + (wide - low) * 0.12, y - lean * 0.88, red],
                [low, y - lean, KEEL],
            ]
        };
        let mut stations = vec![-half, -half * 0.85, -half * 0.7, start];
        if hull.forecastle > 0.0 {
            stations.push(half - hull.forecastle);
        }
        let ahead = |part: f32| start + (half - start) * part;
        stations.extend([0.2, 0.4, 0.55, 0.7, 0.8, 0.88, 0.94, 0.98, 1.0].map(ahead));
        stations.sort_by(f32::total_cmp);
        let mirror = |p: [f32; 3]| [-p[0], p[1], p[2]];
        let deck_colour = if hull.colour == WHITE {
            STEEL
        } else {
            GREEN_DECK
        };
        for pair in stations.windows(2) {
            let (aft, fore) = (section(pair[0], true), section(pair[1], false));
            for (i, colour) in [(0, hull.colour), (1, UNDERWATER)] {
                let side = [aft[i], fore[i], fore[i + 1], aft[i + 1]];
                self.face(side, colour);
                self.face(side.map(mirror), colour);
            }
            self.face(
                [aft[0], fore[0], mirror(fore[0]), mirror(aft[0])],
                deck_colour,
            );
        }
        let stern = section(-half, true);
        for (i, colour) in [(0, hull.colour), (1, UNDERWATER)] {
            let transom = [
                stern[i],
                mirror(stern[i]),
                mirror(stern[i + 1]),
                stern[i + 1],
            ];
            self.face(transom, colour);
        }
        if hull.forecastle > 0.0 {
            let y = half - hull.forecastle;
            let [low, high] = [section(y, false)[0], section(y, true)[0]];
            self.face([low, high, mirror(high), mirror(low)], WHITE);
        }
    }
}

/// Shape turned around its vertical axis, from a list of radii and heights.
fn day_shape(kind: ShapeKind) -> Vec<Vertex> {
    let outline: &[[f32; 2]] = match kind {
        ShapeKind::Ball => &[
            [0.0, -0.5],
            [0.35, -0.35],
            [0.5, 0.0],
            [0.35, 0.35],
            [0.0, 0.5],
        ],
        ShapeKind::Diamond => &[[0.0, -1.0], [0.5, 0.0], [0.0, 1.0]],
        ShapeKind::Cylinder => &[[0.0, -1.0], [0.5, -1.0], [0.5, 1.0], [0.0, 1.0]],
        ShapeKind::ConeUp => &[[0.0, -0.5], [0.5, -0.5], [0.0, 0.5]],
        ShapeKind::ConeDown => &[[0.0, -0.5], [0.5, 0.5], [0.0, 0.5]],
    };
    let mut shape = Shape::default();
    shape.turned(outline, 0.0, [BLACK; 2]);
    shape.0
}

/// Buoy of the IALA system with her topmark, or lighthouse.
fn mark(kind: MarkKind) -> Vec<Vertex> {
    const CONE_UP: [[f32; 2]; 3] = [[0.0, -0.45], [0.5, -0.45], [0.0, 0.45]];
    const CONE_DOWN: [[f32; 2]; 3] = [[0.0, -0.45], [0.5, 0.45], [0.0, 0.45]];
    const BALL: [[f32; 2]; 5] = [
        [0.0, -0.5],
        [0.35, -0.35],
        [0.5, 0.0],
        [0.35, 0.35],
        [0.0, 0.5],
    ];
    let mut shape = Shape::default();
    // Float, then tower that carries bands of colour from the bottom up.
    let pillar = |shape: &mut Shape, colours: &[Colour]| {
        let [first, .., last] = colours else { return };
        shape.turned(
            &[[0.0, -1.0], [1.5, -1.0], [1.5, 0.7], [0.0, 0.9]],
            0.0,
            [*first; 2],
        );
        let band = 3.4 / colours.len() as f32;
        for (i, &colour) in colours.iter().enumerate() {
            let low = 0.8 + band * i as f32;
            let wide = |z: f32| 0.85 - 0.13 * (z - 0.8);
            shape.turned(
                &[[wide(low), low], [wide(low + band), low + band]],
                0.0,
                [colour; 2],
            );
        }
        shape.turned(&[[0.42, 0.0], [0.0, 0.05]], 4.2, [*last; 2]);
        shape.turned(&[[0.06, 0.0], [0.06, 2.0]], 4.2, [BLACK; 2]);
    };
    match kind {
        MarkKind::Port => {
            shape.turned(&[[1.5, -1.0], [1.5, 2.8], [0.0, 2.8]], 0.0, [RED; 2]);
            shape.turned(&[[0.06, 2.8], [0.06, 3.6]], 0.0, [RED; 2]);
            shape.turned(
                &[[0.0, 3.6], [0.4, 3.6], [0.4, 4.6], [0.0, 4.6]],
                0.0,
                [RED; 2],
            );
        }
        MarkKind::Starboard => {
            shape.turned(
                &[[1.6, -1.0], [1.6, 0.5], [0.12, 3.3], [0.06, 3.6]],
                0.0,
                [GREEN; 2],
            );
            shape.turned(&CONE_UP, 4.1, [GREEN; 2]);
        }
        MarkKind::North => {
            pillar(&mut shape, &[YELLOW, BLACK]);
            shape.turned(&CONE_UP, 5.0, [BLACK; 2]);
            shape.turned(&CONE_UP, 6.0, [BLACK; 2]);
        }
        MarkKind::East => {
            pillar(&mut shape, &[BLACK, YELLOW, BLACK]);
            shape.turned(&CONE_DOWN, 5.0, [BLACK; 2]);
            shape.turned(&CONE_UP, 6.0, [BLACK; 2]);
        }
        MarkKind::South => {
            pillar(&mut shape, &[BLACK, YELLOW]);
            shape.turned(&CONE_DOWN, 5.0, [BLACK; 2]);
            shape.turned(&CONE_DOWN, 6.0, [BLACK; 2]);
        }
        MarkKind::West => {
            pillar(&mut shape, &[YELLOW, BLACK, YELLOW]);
            shape.turned(&CONE_UP, 5.0, [BLACK; 2]);
            shape.turned(&CONE_DOWN, 6.0, [BLACK; 2]);
        }
        MarkKind::IsolatedDanger => {
            pillar(&mut shape, &[BLACK, RED, BLACK]);
            shape.turned(&BALL, 5.0, [BLACK; 2]);
            shape.turned(&BALL, 6.1, [BLACK; 2]);
        }
        MarkKind::SafeWater => {
            let body = [[1.5, -1.0], [1.5, 0.7], [0.8, 0.9], [0.45, 4.2], [0.0, 4.2]];
            shape.turned(&body, 0.0, [RED, WHITE]);
            shape.turned(&[[0.06, 4.2], [0.06, 4.8]], 0.0, [RED; 2]);
            shape.turned(&BALL, 5.2, [RED; 2]);
        }
        MarkKind::Special => {
            shape.turned(
                &[[1.5, -1.0], [1.5, 0.7], [0.3, 3.4], [0.06, 4.2]],
                0.0,
                [YELLOW; 2],
            );
            for (from, to) in [(-0.6f32, 0.6f32), (0.6, -0.6)] {
                let corner = |x: f32, z: f32| [x, 0.0, 4.7 + z];
                let bar = [
                    corner(from - 0.12, -0.6),
                    corner(from + 0.12, -0.6),
                    corner(to + 0.12, 0.6),
                    corner(to - 0.12, 0.6),
                ];
                shape.face(bar, YELLOW);
                shape.face(bar.map(|[x, _, z]| [0.0, x, z]), YELLOW);
            }
        }
        MarkKind::LightVessel => {
            shape.hull(&Hull {
                length: 32.0,
                beam: 7.6,
                deck: [2.6, 3.6],
                forecastle: 0.0,
                bow: 0.3,
                rake: 1.0,
                colour: RED,
            });
            shape.centred(4.0, [-10.0, -4.0], [2.6, 5.2], RED);
            shape.turned(
                &[
                    [1.1, 2.6],
                    [0.7, 11.0],
                    [1.2, 11.0],
                    [1.2, 12.6],
                    [0.0, 13.2],
                ],
                0.0,
                [RED; 2],
            );
        }
        MarkKind::Lighthouse => {
            shape.turned(&[[3.4, 0.0], [2.4, 0.86]], 0.0, [WHITE; 2]);
            shape.turned(
                &[[3.2, 0.86], [3.2, 0.89], [1.6, 0.89], [1.6, 0.97]],
                0.0,
                [GLASS; 2],
            );
            shape.turned(&[[1.9, 0.97], [0.0, 1.04]], 0.0, [RED; 2]);
        }
        MarkKind::Beacon => {
            shape.turned(
                &[[0.7, 0.0], [0.5, 0.9], [0.9, 0.9], [0.9, 1.0], [0.0, 1.02]],
                0.0,
                [WHITE; 2],
            );
        }
    }
    shape.0
}

fn container(shape: &mut Shape, own: bool) {
    shape.hull(&Hull {
        length: 300.0,
        beam: 40.0,
        deck: [12.0, 16.0],
        forecastle: 22.0,
        bow: 0.26,
        rake: 9.0,
        colour: PAINT,
    });
    shape.mast(141.0, [16.0, 31.0], 0.8);
    if !own {
        shape.accommodation(32.0, 40.0, [-86.0, -72.0], [12.0, 48.0]);
        shape.mast(-80.0, [48.0, 57.0], 0.8);
    }
    shape.both([19.5, 20.0], [-76.0, -74.0], [12.0, 22.4], WHITE);
    shape.centred(9.0, [-108.0, -97.0], [12.0, 42.0], PAINT);
    shape.centred(9.2, [-108.2, -96.8], [36.0, 39.0], WHITE);

    // Each hold carries stacks of many colours, lower towards the bow.
    let ahead = (0..13).map(|i| 112.0 - 14.4 * i as f32);
    let behind = [-110.0, -124.4];
    for (hold, front) in ahead.chain(behind).enumerate() {
        let y = [front - 12.8, front];
        let narrow = (front - 90.0).max(0.0) * 0.42;
        let column = (38.4 - 2.0 * narrow) / 6.0;
        for side in 0..6 {
            let left = -19.2 + narrow + column * side as f32;
            let mut low = 12.6;
            let stack = 3 + (hold * 5 + side * 3) % 2 + usize::from(hold > 1);
            for tier in 0..stack.div_ceil(2) {
                let colour = CONTAINERS[(hold * 11 + side * 5 + tier * 3 + hold * side) % 7];
                let tiers = (stack - 2 * tier).min(2) as f32;
                let high = low + 2.8 * tiers;
                shape.block([left, left + column - 0.15], y, [low, high], colour);
                low = high;
            }
        }
    }
}

fn bulk(shape: &mut Shape, own: bool) {
    shape.hull(&Hull {
        length: 225.0,
        beam: 32.0,
        deck: [8.0, 11.0],
        forecastle: 14.0,
        bow: 0.14,
        rake: 4.0,
        colour: PAINT,
    });
    shape.mast(104.0, [11.0, 24.0], 0.7);
    if !own {
        shape.accommodation(26.0, 32.0, [-103.0, -90.0], [8.0, 33.0]);
        shape.mast(-97.0, [33.0, 41.0], 0.7);
    }
    shape.both([15.2, 15.7], [-93.0, -91.0], [8.0, 17.4], WHITE);
    shape.centred(6.0, [-110.0, -104.5], [8.0, 30.0], PAINT);
    for hold in 0..7 {
        let front = 90.0 - 25.0 * hold as f32;
        shape.centred(17.0, [front - 18.0, front], [8.0, 10.4], RED_DECK);
        // Cranes stand between the hatches and rest their jib on the next.
        if hold % 2 == 0 && hold < 6 {
            let y = front - 21.5;
            shape.centred(3.0, [y - 1.5, y + 1.5], [8.0, 22.0], BUFF);
            shape.centred(1.4, [y + 1.5, y + 23.0], [18.0, 19.2], BUFF);
        }
    }
}

fn tanker(shape: &mut Shape) {
    shape.hull(&Hull {
        length: 250.0,
        beam: 44.0,
        deck: [8.0, 11.0],
        forecastle: 15.0,
        bow: 0.13,
        rake: 3.0,
        colour: PAINT,
    });
    shape.mast(116.0, [11.0, 24.0], 0.7);
    shape.accommodation(34.0, 44.0, [-108.0, -94.0], [8.0, 34.0]);
    shape.mast(-101.0, [34.0, 42.0], 0.7);
    shape.both([21.2, 21.7], [-97.0, -95.0], [8.0, 17.4], WHITE);
    shape.centred(8.0, [-120.0, -111.0], [8.0, 31.0], PAINT);
    shape.centred(5.0, [-90.0, 100.0], [9.0, 10.6], RED_DECK);
    shape.centred(38.0, [-3.0, 3.0], [9.0, 10.8], RED_DECK);
    shape.both([5.0, 6.4], [6.0, 7.4], [8.0, 20.0], BUFF);
    shape.both([5.3, 6.1], [7.4, 19.0], [17.5, 18.5], BUFF);
}

fn ferry(shape: &mut Shape, own: bool) {
    shape.hull(&Hull {
        length: 185.0,
        beam: 28.0,
        deck: [13.0, 14.0],
        forecastle: 0.0,
        bow: 0.24,
        rake: 8.0,
        colour: PAINT,
    });
    shape.centred(27.0, [-84.0, 30.0], [13.0, 24.0], WHITE);
    shape.centred(22.0, [30.0, 42.0], [13.0, 24.0], WHITE);
    shape.centred(16.0, [42.0, 49.0], [13.0, 24.0], WHITE);
    shape.centred(25.0, [-83.0, 29.0], [24.0, 24.1], GREEN_DECK);
    for level in [15.0, 18.2, 21.4] {
        shape.centred(27.2, [-78.0, 28.0], [level, level + 1.2], GLASS);
        shape.centred(16.2, [42.0, 49.1], [level, level + 1.2], GLASS);
    }
    shape.both([13.6, 15.0], [-50.0, -38.0], [18.6, 21.0], ORANGE);
    shape.both([13.6, 15.0], [-30.0, -18.0], [18.6, 21.0], ORANGE);
    shape.both([13.6, 15.0], [4.0, 16.0], [18.6, 21.0], ORANGE);
    shape.both([5.0, 9.0], [-62.0, -50.0], [24.0, 35.0], PAINT);
    if !own {
        shape.centred(20.0, [34.0, 46.0], [24.0, 30.5], WHITE);
        shape.centred(29.0, [41.0, 45.0], [25.5, 28.5], WHITE);
        shape.centred(29.2, [41.0, 46.1], [27.6, 29.4], GLASS);
        shape.mast(38.0, [30.5, 34.0], 0.8);
    }
    shape.both([10.5, 14.2], [39.0, 41.0], [20.6, 21.4], WHITE);
    shape.mast(-10.0, [24.0, 40.0], 0.8);
    shape.mast(86.0, [14.0, 26.0], 0.4);
}

fn fishing(shape: &mut Shape) {
    shape.hull(&Hull {
        length: 24.0,
        beam: 7.0,
        deck: [2.2, 4.4],
        forecastle: 0.0,
        bow: 0.42,
        rake: 2.0,
        colour: PAINT,
    });
    shape.centred(4.6, [0.0, 5.5], [2.2, 6.6], WHITE);
    shape.centred(4.8, [1.5, 5.6], [5.0, 6.1], GLASS);
    shape.mast(2.0, [6.6, 11.0], 0.25);
    // Gantry that lifts the trawl.
    shape.both([2.5, 2.9], [-11.0, -10.6], [2.2, 7.0], ORANGE);
    shape.centred(5.8, [-11.0, -10.6], [6.6, 7.0], ORANGE);
    shape.centred(4.0, [-7.0, -5.4], [2.2, 3.8], STEEL);
}

fn sailing(shape: &mut Shape) {
    shape.hull(&Hull {
        length: 12.0,
        beam: 4.0,
        deck: [1.1, 1.4],
        forecastle: 0.0,
        bow: 0.6,
        rake: 1.0,
        colour: WHITE,
    });
    shape.centred(2.0, [-1.5, 2.2], [1.1, 1.8], WHITE);
    shape.centred(0.18, [1.2, 1.38], [1.1, 15.5], STEEL);
    // Sails set on one side, so that they show from ahead too.
    let main = [
        [0.0, 1.1, 2.4],
        [0.0, 1.1, 15.2],
        [0.4, 0.8, 15.2],
        [1.6, -3.9, 2.4],
    ];
    let jib = [
        [0.0, 5.7, 1.6],
        [0.0, 1.4, 14.0],
        [0.1, 1.4, 14.0],
        [1.3, 0.8, 2.2],
    ];
    shape.face(main, SAIL);
    shape.face(jib, SAIL);
}

fn tug(shape: &mut Shape) {
    shape.hull(&Hull {
        length: 32.0,
        beam: 12.0,
        deck: [2.6, 5.0],
        forecastle: 0.0,
        bow: 0.35,
        rake: 1.5,
        colour: PAINT,
    });
    shape.centred(8.0, [-3.0, 9.0], [2.6, 7.0], WHITE);
    shape.centred(5.6, [1.0, 7.0], [7.0, 10.4], WHITE);
    shape.centred(5.8, [0.9, 7.1], [8.4, 9.8], GLASS);
    shape.mast(2.5, [10.4, 16.5], 0.35);
    shape.both([2.2, 3.6], [-3.0, -1.0], [7.0, 9.8], BUFF);
    // Post of the stern and towing lights.
    shape.mast(-15.7, [2.6, 5.8], 0.2);
    shape.centred(3.0, [-8.0, -5.5], [2.6, 4.2], STEEL);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Lowest and highest corner along one axis.
    fn limits(model: Model, axis: usize) -> [f32; 2] {
        let start = [f32::MAX, f32::MIN];
        model.build().iter().fold(start, |[low, high], v| {
            [low.min(v.position[axis]), high.max(v.position[axis])]
        })
    }

    #[test]
    fn models_have_the_size_the_radar_uses() {
        for model in Model::ALL {
            let Model::Vessel(kind) = model else { continue };
            let (length, beam) = kind.dimensions();
            let [stern, bow] = limits(model, 1);
            assert!((f64::from(bow - stern) - length).abs() < 1.0, "{kind:?}");
            let [port, starboard] = limits(model, 0);
            let width = f64::from(starboard - port);
            assert!((width - beam).abs() < 0.1 * beam, "{kind:?}: {width}");
            let top = f64::from(limits(model, 2)[1]);
            assert!(
                top > kind.height() && top < 1.8 * kind.height(),
                "{kind:?}: {top}"
            );
        }
    }

    #[test]
    fn nothing_stands_in_front_of_the_officer() {
        for own in [ShipModel::Container, ShipModel::Bulk, ShipModel::Ferry] {
            let bridge = super::super::camera::bridge(own);
            let model = Model::Own(own);
            let hidden = model.build().iter().any(|v| {
                let ahead = f64::from(v.position[1]) - bridge.ahead;
                ahead > 0.0 && f64::from(v.position[2]) > bridge.height
            });
            assert!(!hidden, "{own:?}");
        }
    }

    #[test]
    fn lights_are_fixed_to_the_masts() {
        for model in Model::ALL {
            let Model::Vessel(kind) = model else { continue };
            let rig = kind.rig();
            let corners = model.build();
            for light in std::iter::once(rig.fore).chain(rig.main).chain([rig.side]) {
                let near = corners
                    .iter()
                    .any(|v| (0..3).all(|i| (f64::from(v.position[i]) - light[i]).abs() < 2.1));
                assert!(near, "{kind:?}: nothing holds {light:?}");
            }
        }
    }

    #[test]
    fn models_stay_light() {
        for model in Model::ALL {
            let corners = model.build().len();
            assert!(corners % 3 == 0 && corners < 12_000, "{model:?}: {corners}");
        }
    }
}
