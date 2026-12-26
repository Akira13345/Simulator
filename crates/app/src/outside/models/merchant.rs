//! More merchant ships: each function makes one type. `own` leaves out the
//! wheelhouse she is seen from.

use super::hull::Hull;
use super::parts::*;
use super::shape::{Material, Shape, Skin};
use super::{BLACK, BUFF, GLASS, PAINT, STEEL, WHITE};

const WOOD: Skin = Skin([132, 104, 72, 255], Material::Deck);
const POOL: Skin = Skin::paint(56, 150, 184);
const PLATED: Skin = WHITE.made_of(Material::Hull);

/// House with its wheelhouse on top. Own ship keeps a lower one, with the
/// wings she is seen from.
fn house(shape: &mut Shape, own: bool, (width, y, deck): (f32, [f32; 2], f32), bridge: &Bridge) {
    let terrace = (y[1] - y[0]) * 0.25;
    if own {
        shape.cabins(width, y, [deck, bridge.floor - 2.4], terrace);
        shape.wings(&Bridge {
            y: [bridge.y[1] - 1.0, bridge.y[1] + 4.6],
            floor: bridge.floor - 1.0,
            ..*bridge
        });
    } else {
        shape.cabins(width, y, [deck, bridge.floor - 0.35], terrace);
        shape.wheelhouse(bridge);
    }
}

pub fn coaster(shape: &mut Shape, own: bool) {
    let hull = Hull {
        length: 90.0,
        beam: 14.0,
        deck: [5.0, 8.0],
        forecastle: 10.0,
        bow: 0.2,
        rake: 3.0,
        bulwark: 1.0,
        skin: HULL,
    };
    hull.build(shape);
    shape.bow_gear([36.5, 42.0], 8.0, 9.0, 0.7);
    shape.mast(39.0, [8.0, 17.4], 0.45);
    let bridge = Bridge {
        y: [-38.0, -32.0],
        floor: 15.7,
        wings: 14.0,
        width: 9.5,
    };
    house(shape, own, (12.0, [-41.0, -32.5], 5.0), &bridge);
    if !own {
        shape.signal_mast(-36.0, [18.5, 27.5]);
    }
    shape.side_lights([6.8, -31.5, 12.0], 5.0);
    shape.funnel(2.8, [-44.0, -41.4], [5.0, 14.0]);
    shape.free_fall_boat([4.0, -42.6, 5.0], 4.6);
    for hold in [-28.0, 2.5] {
        shape.centred(10.4, [hold, hold + 29.0], [5.0, 6.9], RED_DECK);
        for piece in 0..5 {
            let start = hold - 0.3 + 5.9 * piece as f32;
            shape.centred(11.2, [start, start + 5.7], [6.9, 7.6], HATCH);
        }
    }
    // Boxes on the forward hatch, and the gantry that lifts the covers.
    for row in 0..2 {
        for column in 0..4 {
            let x = -5.0 + 2.52 * column as f32;
            let y = 5.0 + 12.6 * row as f32;
            for tier in 0..1 + pick(row, column, 5) % 2 {
                let z = 7.6 + 2.6 * tier as f32;
                let skin = CONTAINERS[pick(row, column, tier) % CONTAINERS.len()];
                shape.block([x, x + 2.44], [y, y + 12.2], [z, z + 2.54], skin);
            }
        }
    }
    shape.both([5.9, 6.4], [-1.6, -1.0], [5.0, 10.2], BUFF);
    shape.both([5.9, 6.4], [0.6, 1.2], [5.0, 10.2], BUFF);
    shape.centred(12.8, [-1.6, 1.2], [10.2, 10.9], BUFF);
    shape.deck_rails(&hull, -44.8, 34.8);
    shape.ladder_and_flag(45.0, 5.0, 7.5);
}

pub fn vlcc(shape: &mut Shape, own: bool) {
    let hull = Hull {
        length: 333.0,
        beam: 60.0,
        deck: [10.0, 12.5],
        forecastle: 18.0,
        bow: 0.12,
        rake: 2.0,
        bulwark: 1.2,
        skin: HULL,
    };
    hull.build(shape);
    shape.bow_gear([150.0, 162.0], 12.5, 32.0, 1.4);
    shape.mast(156.0, [12.5, 27.0], 0.9);
    let bridge = Bridge {
        y: [-138.0, -127.0],
        floor: 38.0,
        wings: 60.0,
        width: 30.0,
    };
    house(shape, own, (40.0, [-146.0, -127.5], 10.0), &bridge);
    if !own {
        shape.signal_mast(-136.0, [40.8, 52.0]);
    }
    shape.side_lights([29.8, -125.0, 20.0], 20.0);
    shape.funnel(11.0, [-162.0, -148.0], [10.0, 38.0]);
    shape.free_fall_boat([14.0, -160.0, 10.0], 9.0);
    shape.tank_deck([-120.0, 146.0], 10.0, 60.0, 6);
    shape.deck_rails(&hull, -166.2, 148.2);
    shape.ladder_and_flag(166.5, 10.0, 13.0);
}

/// Gas carrier with spherical tanks.
pub fn gas(shape: &mut Shape, own: bool) {
    let hull = Hull {
        length: 295.0,
        beam: 46.0,
        deck: [15.0, 18.0],
        forecastle: 17.0,
        bow: 0.16,
        rake: 6.0,
        bulwark: 1.2,
        skin: HULL,
    };
    hull.build(shape);
    shape.bow_gear([132.0, 144.0], 18.0, 24.0, 1.3);
    shape.mast(138.0, [18.0, 33.0], 0.8);
    let bridge = Bridge {
        y: [-122.0, -111.0],
        floor: 40.4,
        wings: 46.0,
        width: 28.0,
    };
    house(shape, own, (34.0, [-128.0, -111.5], 15.0), &bridge);
    if !own {
        shape.signal_mast(-118.0, [43.2, 54.0]);
    }
    shape.side_lights([22.8, -108.0, 26.0], 17.0);
    shape.block([-17.0, 17.0], [-111.5, -106.0], [15.0, 24.5], WHITE);
    shape.funnel(10.0, [-142.0, -130.0], [15.0, 41.0]);
    shape.lifeboat([19.5, -122.0, 20.0], [0.0, 1.0, 0.0], 8.0);
    shape.lifeboat([-19.5, -122.0, 20.0], [0.0, 1.0, 0.0], 8.0);
    for tank in 0..4 {
        let middle = [0.0, 96.0 - 50.0 * tank as f32, 20.0];
        shape.turned(
            &[[20.2, -5.0], [20.2, 0.0], [19.5, 0.4]],
            middle,
            [PAINT; 2],
        );
        shape.dome(middle, 19.5, true, BUFF);
        // Tower of the pipes, on top.
        let top = [0.0, middle[1], 39.0];
        shape.turned(&[[2.2, 0.0], [2.2, 0.9], [0.0, 1.0]], top, [WHITE; 2]);
        for side in [-1.0, 1.0] {
            let x = side * 21.6;
            let y = middle[1] - 25.0;
            shape.tube([x, y - 2.0, 15.0], [x, y - 2.0, 22.0], 0.35, WHITE);
        }
    }
    // Walkway over the tanks, down to the house.
    shape.centred(2.4, [-104.0, 98.0], [40.0, 40.25], STEEL);
    for side in [-1.2, 1.2] {
        shape.rail(&[[side, -104.0, 40.25], [side, 98.0, 40.25]], 1.1, WHITE);
    }
    for i in 0..5 {
        let y = [121.0, 71.0, 21.0, -29.0, -79.0][i];
        for side in [-1.0, 1.0] {
            shape.bar([side * 5.0, y, 15.0], [side * 1.0, y, 40.0], 0.5, WHITE);
        }
        shape.bar([-3.0, y, 27.5], [3.0, y, 27.5], 0.35, WHITE);
    }
    shape.centred(1.6, [-104.5, -79.0], [39.4, 40.0], WHITE);
    for x in [-2.0, 2.0] {
        shape.bar([x, -104.0, 15.0], [x, -104.0, 40.0], 0.6, WHITE);
    }
    // Manifold between two tanks.
    for i in 0..4 {
        let y = 18.0 + 2.0 * i as f32;
        shape.tube([-21.5, y, 17.5], [21.5, y, 17.5], 0.5, STEEL);
    }
    shape.crane([15.0, -79.0, 15.0], 27.0, [15.0, -62.0, 39.0]);
    shape.deck_rails(&hull, -147.2, 130.0);
    shape.ladder_and_flag(147.5, 15.0, 18.0);
}

pub fn cruise(shape: &mut Shape, own: bool) {
    let hull = Hull {
        length: 330.0,
        beam: 40.0,
        deck: [14.0, 16.0],
        forecastle: 0.0,
        bow: 0.24,
        rake: 10.0,
        bulwark: 1.3,
        skin: PLATED,
    };
    hull.build(shape);
    // Band of colour along the straight part of the sides.
    shape.both([19.95, 20.06], [-100.0, 84.0], [6.2, 7.4], PAINT);
    for level in [9.4, 11.8] {
        shape.both([19.95, 20.04], [-100.0, 84.0], [level, level + 0.8], GLASS);
    }
    shape.bow_gear([128.0, 144.0], 15.4, 18.0, 1.2);
    shape.mast(150.0, [15.6, 30.0], 0.6);

    // Boats hang along a gallery, under the cabins with balconies.
    shape.cabins(33.0, [-154.0, 112.0], [14.0, 20.0], 0.0);
    for i in 0..8 {
        let y = -112.0 + 26.0 * i as f32;
        for side in [-1.0, 1.0] {
            shape.lifeboat([side * 18.4, y, 17.6], [0.0, 1.0, 0.0], 9.4);
            for end in [-3.4, 3.4] {
                shape.bar(
                    [side * 16.6, y + end, 19.8],
                    [side * 18.6, y + end, 19.0],
                    0.3,
                    WHITE,
                );
            }
        }
    }
    balconies(shape);
    // The front goes down to the bow in steps.
    let front = |back: f32, end: f32| {
        [
            [18.6, back],
            [18.6, end - 12.0],
            [14.0, end - 3.0],
            [6.0, end],
        ]
    };
    shape.prism(&front(100.0, 117.0), [14.0, 30.0], WHITE, ROOF);
    for level in 0..5 {
        let z = 15.6 + 2.9 * level as f32;
        shape.centred(11.0, [117.0, 117.06], [z, z + 1.0], GLASS);
        for side in [-1.0, 1.0] {
            let at = |part: f32| {
                [
                    side * (6.5 + 7.0 * part),
                    117.05 - 3.0 * (0.06 + 0.875 * part),
                ]
            };
            let mut ends = [at(1.0), at(0.0)];
            if side < 0.0 {
                ends.reverse();
            }
            let [a, b] = ends;
            shape.face(
                [
                    [a[0], a[1], z],
                    [b[0], b[1], z],
                    [b[0], b[1], z + 1.0],
                    [a[0], a[1], z + 1.0],
                ],
                GLASS,
            );
        }
    }
    let bridge = Bridge {
        y: [109.0, 118.5],
        floor: 30.6,
        wings: 42.0,
        width: 35.0,
    };
    if !own {
        shape.wheelhouse(&bridge);
    }
    shape.prism(&front(96.0, 109.0), [30.0, 46.0], WHITE, ROOF);
    for level in 0..4 {
        let z = 34.4 + 2.9 * level as f32;
        shape.centred(11.0, [109.0, 109.06], [z, z + 1.2], GLASS);
    }
    shape.side_lights([19.8, 118.0, 25.0], 14.0);

    // Open decks: pools, glass screens, lounge, mast and funnel.
    shape.top([-18.4, 18.4], [-150.0, 98.0], 46.05, WOOD);
    shape.rail_around([-19.4, 19.4], [-153.0, 99.0], 46.0, WHITE);
    shape.block([-15.0, 15.0], [52.0, 90.0], [46.0, 49.6], CABIN);
    shape.centred(26.0, [90.0, 90.1], [46.8, 49.0], GLASS);
    shape.centred(31.0, [51.0, 91.0], [49.6, 49.9], WHITE);
    for y in [[2.0, 24.0], [-44.0, -26.0], [-140.0, -128.0]] {
        shape.centred(14.0, [y[0] - 1.0, y[1] + 1.0], [46.0, 46.5], WHITE);
        shape.top([-5.5, 5.5], y, 46.55, POOL);
    }
    shape.both([18.0, 18.1], [-60.0, 48.0], [46.0, 48.4], GLASS);
    shape.block([-9.0, 9.0], [-112.0, -62.0], [46.0, 50.0], CABIN);
    shape.funnel(13.0, [-104.0, -78.0], [50.0, 63.0]);
    shape.centred(8.0, [36.0, 45.0], [49.9, 53.0], WHITE);
    shape.signal_mast(40.0, [50.0, 64.0]);
    for side in [-1.0, 1.0] {
        shape.dome([side * 9.0, 58.0, 52.4], 2.6, false, WHITE);
        shape.dome([side * 9.0, 72.0, 52.0], 2.1, false, WHITE);
    }
    shape.ladder_and_flag(165.0, 14.0, 17.0);
}

/// Decks of cabins that each have their balcony.
fn balconies(shape: &mut Shape) {
    const DECKS: usize = 9;
    let height = 26.0 / DECKS as f32;
    let y = [-152.0, 101.0];
    for deck in 0..DECKS {
        let low = 20.0 + height * deck as f32;
        shape.walls([-17.9, 17.9], y, [low, low + height], CABIN);
        shape.centred(39.4, [y[0] - 1.6, y[1]], [low - 0.15, low + 0.1], WHITE);
        // Glass that closes the balconies.
        shape.both([19.6, 19.66], y, [low + 0.1, low + 1.15], GLASS);
        shape.centred(
            39.2,
            [y[0] - 1.6, y[0] - 1.54],
            [low + 0.1, low + 1.15],
            GLASS,
        );
        let count = 32;
        for i in 0..=count {
            let at = y[0] + (y[1] - y[0]) * i as f32 / count as f32;
            let (foot, top) = (low + 0.1, low + height);
            for x in [[17.9, 19.6], [-19.6, -17.9]] {
                shape.face(
                    [
                        [x[0], at, foot],
                        [x[1], at, foot],
                        [x[1], at, top],
                        [x[0], at, top],
                    ],
                    WHITE,
                );
            }
        }
    }
    shape.centred(39.4, [y[0] - 1.6, y[1]], [45.85, 46.0], WHITE);
}

pub fn car_carrier(shape: &mut Shape, own: bool) {
    let hull = Hull {
        length: 200.0,
        beam: 32.0,
        deck: [14.0, 15.0],
        forecastle: 0.0,
        bow: 0.17,
        rake: 6.0,
        bulwark: 1.1,
        skin: HULL,
    };
    hull.build(shape);
    shape.bow_gear([88.5, 96.0], 14.8, 13.0, 0.9);
    shape.mast(94.0, [14.8, 31.0], 0.5);
    // The garage is a closed box as wide as the ship.
    let outline = [
        [14.6, -98.0],
        [15.9, -90.0],
        [15.9, 62.0],
        [13.4, 76.0],
        [8.5, 87.0],
    ];
    shape.prism(&outline, [14.0, 32.6], PLATED, ROOF);
    shape.both([15.85, 15.96], [-80.0, 58.0], [14.0, 15.4], PAINT);
    for i in 0..9 {
        let y = -78.0 + 16.0 * i as f32;
        shape.both([15.86, 15.95], [y, y + 3.0], [27.6, 29.4], DARK);
    }
    let bridge = Bridge {
        y: [70.0, 80.0],
        floor: 34.4,
        wings: 32.0,
        width: 20.0,
    };
    if !own {
        shape.block([-10.0, 10.0], [54.0, 79.6], [32.6, 34.1], WHITE);
        shape.wheelhouse(&bridge);
    }
    shape.cabins(21.0, [40.0, 68.0], [32.6, 35.5], 0.0);
    shape.side_lights([15.8, 78.0, 25.0], 12.4);
    shape.signal_mast(-10.0, [32.6, 45.0]);
    shape.funnel(8.0, [-90.0, -79.0], [32.6, 44.0]);
    for side in [-1.0, 1.0] {
        shape.lifeboat([side * 15.0, 46.0, 34.6], [0.0, 1.0, 0.0], 7.0);
        for i in 0..8 {
            // Fans that clear the fumes of the cars.
            let y = -70.0 + 13.5 * i as f32;
            let foot = [side * 12.6, y, 32.6];
            shape.turned(
                &[[0.9, 0.0], [0.9, 1.3], [1.5, 1.4], [1.5, 2.0], [0.0, 2.4]],
                foot,
                [WHITE; 2],
            );
        }
    }
    shape.rail(
        &[[15.7, -90.0, 32.6], [15.7, 61.0, 32.6], [13.2, 75.0, 32.6]],
        1.1,
        WHITE,
    );
    shape.rail(
        &[
            [-15.7, -90.0, 32.6],
            [-15.7, 61.0, 32.6],
            [-13.2, 75.0, 32.6],
        ],
        1.1,
        WHITE,
    );
    // Ramp folded against the stern, on the starboard quarter.
    shape.block([1.0, 12.5], [-100.4, -99.4], [5.0, 27.0], STEEL);
    for i in 0..8 {
        let z = 6.5 + 2.7 * i as f32;
        shape.block([1.0, 12.5], [-100.6, -100.4], [z, z + 0.35], DARK);
    }
    for x in [1.6, 11.9] {
        shape.bar([x, -99.9, 27.0], [x, -97.0, 31.5], 0.3, BLACK);
    }
    shape.deck_rails(&hull, 80.0, 88.0);
    shape.ladder_and_flag(100.0, 14.0, 17.0);
}

pub fn supply(shape: &mut Shape, own: bool) {
    let hull = Hull {
        length: 85.0,
        beam: 18.0,
        deck: [3.6, 8.0],
        forecastle: 50.0,
        bow: 0.3,
        rake: 3.5,
        bulwark: 1.0,
        skin: HULL,
    };
    hull.build(shape);
    shape.bow_gear([33.0, 39.0], 8.0, 9.0, 0.7);
    shape.mast(38.0, [8.0, 16.5], 0.4);
    let bridge = Bridge {
        y: [11.0, 21.0],
        floor: 16.4,
        wings: 17.4,
        width: 12.0,
    };
    shape.cabins(15.0, [0.0, 26.0], [8.0, 13.6], 0.0);
    house(shape, own, (12.5, [6.0, 21.0], 13.6), &bridge);
    shape.side_lights([8.8, 20.0, 12.0], 7.5);
    shape.signal_mast(-6.0, [8.0, 26.0]);
    for side in [-1.0, 1.0] {
        let mut funnel = Shape::default();
        funnel.funnel(2.4, [-4.4, -0.6], [8.0, 16.5]);
        for mut vertex in funnel.0 {
            vertex.position[0] += side * 6.2;
            shape.0.push(vertex);
        }
    }
    shape.lifeboat([8.0, 4.0, 11.4], [0.0, 1.0, 0.0], 5.0);
    shape.lifeboat([-8.0, 4.0, 11.4], [0.0, 1.0, 0.0], 5.0);
    // Long working deck in wood, between high rails, with her cargo.
    shape.top([-7.6, 7.6], [-41.5, -8.0], 3.65, WOOD);
    shape.both([7.9, 8.4], [-41.0, -7.6], [3.6, 6.2], STEEL);
    shape.tube([-7.0, -42.2, 3.4], [7.0, -42.2, 3.4], 0.7, STEEL);
    for (i, (x, y)) in [(-6.4, -20.5), (-3.8, -20.5), (3.6, -21.0), (-6.4, -34.0)]
        .into_iter()
        .enumerate()
    {
        let skin = CONTAINERS[[3, 1, 6, 4][i]];
        shape.block([x, x + 2.44], [y, y + 12.2], [3.65, 6.2], skin);
    }
    for i in 0..5 {
        let x = 1.0 + 0.95 * i as f32;
        shape.tube([x, -38.0, 4.2], [x, -24.0, 4.2], 0.42, PIPE);
    }
    shape.turned(
        &[[1.6, 0.0], [1.6, 3.4], [0.0, 3.8]],
        [-1.4, -31.0, 3.65],
        [WHITE; 2],
    );
    shape.crane([6.0, -8.8, 8.0], 14.0, [6.0, -8.8 + 8.0, 17.5]);
    shape.ladder_and_flag(42.5, 3.6, 6.2);
}
