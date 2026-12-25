//! Built-in exercise, until the instructor screen can create others.

use std::collections::VecDeque;

use sim::geo::{KNOT, LatLon, LocalFrame, NM};
use sim::{EngineOrder, OwnShip, Plan, ShipModel, Target, Vec2, VesselKind, World};

/// Open sea west of Brittany, with one target for each kind of encounter.
pub fn open_sea(model: ShipModel) -> World {
    let frame = LocalFrame::new(LatLon {
        lat: 48.0,
        lon: -8.0,
    });
    let own = OwnShip::new(model, Vec2::ZERO, 0.0, EngineOrder::HalfAhead);
    let mut world = World::new(frame, own);

    let heading = |degrees: f64| Plan::Heading(degrees.to_radians());
    let at = |east: f64, north: f64| Vec2::new(east * NM, north * NM);
    world.targets = vec![
        Target::new(
            "Opposé",
            VesselKind::Tanker,
            at(0.2, 9.0),
            heading(180.0),
            13.0 * KNOT,
        ),
        Target::new(
            "Traversier",
            VesselKind::Bulk,
            at(5.0, 5.5),
            heading(270.0),
            12.0 * KNOT,
        ),
        Target::new(
            "Rattrapé",
            VesselKind::Tug,
            at(-0.6, 3.0),
            heading(5.0),
            6.0 * KNOT,
        ),
        Target::new(
            "Pêcheur",
            VesselKind::Fishing,
            at(-3.0, 4.0),
            Plan::Route(VecDeque::from([
                at(-1.5, 5.0),
                at(-3.0, 6.0),
                at(-4.0, 4.0),
            ])),
            4.0 * KNOT,
        ),
    ];
    world
}
