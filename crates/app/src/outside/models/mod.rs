//! Everything that can be seen on the water, made by the code.
//!
//! Lengths are in metres. x points to starboard and y ahead from the middle
//! of the ship, z up from the water.

mod hull;
mod shape;
mod vessels;

use sim::signals::ShapeKind;
use sim::{MarkKind, ShipModel, VesselKind};

use super::gpu::Vertex;
use hull::Hull;
use shape::{Shape, Skin};

pub use shape::Material;

const PAINT: Skin = Skin([0; 4], Material::Paint);
const BLACK: Skin = Skin::paint(14, 14, 16);
const WHITE: Skin = Skin::paint(226, 226, 220);
const GLASS: Skin = Skin([22, 30, 38, 255], Material::Glass);
const STEEL: Skin = Skin::paint(112, 117, 120);
const BUFF: Skin = Skin::paint(206, 168, 88);
const DECK_GREEN: Skin = Skin([62, 88, 76, 255], Material::Deck);
const ORANGE: Skin = Skin::paint(222, 92, 26);
const RED: Skin = Skin::paint(200, 30, 28);
const GREEN: Skin = Skin::paint(18, 128, 66);
const YELLOW: Skin = Skin::paint(240, 192, 26);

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
            VesselKind::Container => vessels::container(&mut shape, own),
            VesselKind::Bulk => vessels::bulk(&mut shape, own),
            VesselKind::Tanker => vessels::tanker(&mut shape),
            VesselKind::Ferry => vessels::ferry(&mut shape, own),
            VesselKind::Fishing => vessels::fishing(&mut shape),
            VesselKind::Sailing => vessels::sailing(&mut shape),
            VesselKind::Tug => vessels::tug(&mut shape),
        }
        shape.shade_corners();
        shape.0
    }
}

/// Middle of the thing, on the water.
const FOOT: [f32; 3] = [0.0; 3];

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
    shape.turned(outline, FOOT, [BLACK; 2]);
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
    let pillar = |shape: &mut Shape, colours: &[Skin]| {
        let [first, .., last] = colours else { return };
        shape.turned(
            &[[0.0, -1.0], [1.5, -1.0], [1.5, 0.7], [0.0, 0.9]],
            FOOT,
            [*first; 2],
        );
        let band = 3.4 / colours.len() as f32;
        for (i, &colour) in colours.iter().enumerate() {
            let low = 0.8 + band * i as f32;
            let wide = |z: f32| 0.85 - 0.13 * (z - 0.8);
            shape.turned(
                &[[wide(low), low], [wide(low + band), low + band]],
                FOOT,
                [colour; 2],
            );
        }
        shape.turned(&[[0.42, 0.0], [0.0, 0.05]], [0.0, 0.0, 4.2], [*last; 2]);
        shape.turned(&[[0.06, 0.0], [0.06, 2.0]], [0.0, 0.0, 4.2], [BLACK; 2]);
    };
    match kind {
        MarkKind::Port => {
            shape.turned(&[[1.5, -1.0], [1.5, 2.8], [0.0, 2.8]], FOOT, [RED; 2]);
            shape.turned(&[[0.06, 2.8], [0.06, 3.6]], FOOT, [RED; 2]);
            shape.turned(
                &[[0.0, 3.6], [0.4, 3.6], [0.4, 4.6], [0.0, 4.6]],
                FOOT,
                [RED; 2],
            );
        }
        MarkKind::Starboard => {
            shape.turned(
                &[[1.6, -1.0], [1.6, 0.5], [0.12, 3.3], [0.06, 3.6]],
                FOOT,
                [GREEN; 2],
            );
            shape.turned(&CONE_UP, [0.0, 0.0, 4.1], [GREEN; 2]);
        }
        MarkKind::North => {
            pillar(&mut shape, &[YELLOW, BLACK]);
            shape.turned(&CONE_UP, [0.0, 0.0, 5.0], [BLACK; 2]);
            shape.turned(&CONE_UP, [0.0, 0.0, 6.0], [BLACK; 2]);
        }
        MarkKind::East => {
            pillar(&mut shape, &[BLACK, YELLOW, BLACK]);
            shape.turned(&CONE_DOWN, [0.0, 0.0, 5.0], [BLACK; 2]);
            shape.turned(&CONE_UP, [0.0, 0.0, 6.0], [BLACK; 2]);
        }
        MarkKind::South => {
            pillar(&mut shape, &[BLACK, YELLOW]);
            shape.turned(&CONE_DOWN, [0.0, 0.0, 5.0], [BLACK; 2]);
            shape.turned(&CONE_DOWN, [0.0, 0.0, 6.0], [BLACK; 2]);
        }
        MarkKind::West => {
            pillar(&mut shape, &[YELLOW, BLACK, YELLOW]);
            shape.turned(&CONE_UP, [0.0, 0.0, 5.0], [BLACK; 2]);
            shape.turned(&CONE_DOWN, [0.0, 0.0, 6.0], [BLACK; 2]);
        }
        MarkKind::IsolatedDanger => {
            pillar(&mut shape, &[BLACK, RED, BLACK]);
            shape.turned(&BALL, [0.0, 0.0, 5.0], [BLACK; 2]);
            shape.turned(&BALL, [0.0, 0.0, 6.1], [BLACK; 2]);
        }
        MarkKind::SafeWater => {
            let body = [[1.5, -1.0], [1.5, 0.7], [0.8, 0.9], [0.45, 4.2], [0.0, 4.2]];
            shape.turned(&body, FOOT, [RED, WHITE]);
            shape.turned(&[[0.06, 4.2], [0.06, 4.8]], FOOT, [RED; 2]);
            shape.turned(&BALL, [0.0, 0.0, 5.2], [RED; 2]);
        }
        MarkKind::Special => {
            shape.turned(
                &[[1.5, -1.0], [1.5, 0.7], [0.3, 3.4], [0.06, 4.2]],
                FOOT,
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
            Hull {
                length: 32.0,
                beam: 7.6,
                deck: [2.6, 3.6],
                forecastle: 0.0,
                bow: 0.3,
                rake: 1.0,
                bulwark: 0.6,
                skin: RED.made_of(Material::Hull),
            }
            .build(&mut shape);
            shape.centred(4.0, [-10.0, -4.0], [2.6, 5.2], RED);
            shape.turned(
                &[
                    [1.1, 2.6],
                    [0.7, 11.0],
                    [1.2, 11.0],
                    [1.2, 12.6],
                    [0.0, 13.2],
                ],
                FOOT,
                [RED; 2],
            );
        }
        MarkKind::Lighthouse => {
            shape.turned(&[[3.4, 0.0], [2.4, 0.86]], FOOT, [WHITE; 2]);
            shape.turned(
                &[[3.2, 0.86], [3.2, 0.89], [1.6, 0.89], [1.6, 0.97]],
                FOOT,
                [GLASS; 2],
            );
            shape.turned(&[[1.9, 0.97], [0.0, 1.04]], FOOT, [RED; 2]);
        }
        MarkKind::Beacon => {
            shape.turned(
                &[[0.7, 0.0], [0.5, 0.9], [0.9, 0.9], [0.9, 1.0], [0.0, 1.02]],
                FOOT,
                [WHITE; 2],
            );
        }
    }
    shape.0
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
            assert!(
                corners % 3 == 0 && corners < 120_000,
                "{model:?}: {corners}"
            );
        }
    }
}
