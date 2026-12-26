//! The first vessels: each function makes one type.

use super::hull::Hull;
use super::parts::*;
use super::shape::{Material, Point, Shape, Skin};
use super::{BLACK, BUFF, GLASS, ORANGE, PAINT, RED, STEEL, WHITE};

pub fn container(shape: &mut Shape, own: bool) {
    let hull = Hull {
        length: 300.0,
        beam: 40.0,
        deck: [12.0, 16.0],
        forecastle: 22.0,
        bow: 0.26,
        rake: 9.0,
        bulwark: 1.3,
        skin: HULL,
    };
    hull.build(shape);
    shape.bow_gear([131.0, 145.0], 16.0, 20.0, 1.3);
    // Plating that breaks the waves before they reach the boxes.
    for side in [-1.0, 1.0] {
        shape.face(
            [
                [0.0, 129.6, 16.0],
                [side * 11.5, 126.8, 16.0],
                [side * 11.5, 126.2, 18.8],
                [0.0, 129.0, 18.8],
            ],
            WHITE,
        );
    }
    shape.mast(141.0, [16.0, 31.0], 0.8);
    shape.centred(3.0, [139.6, 140.6], [26.0, 26.2], BUFF);
    let bridge = Bridge {
        y: [-82.0, -72.0],
        floor: 43.6,
        wings: 40.0,
        width: 30.0,
    };
    if own {
        shape.cabins(32.0, [-86.0, -72.5], [12.0, 41.0], 3.0);
        shape.wings(&Bridge {
            y: [-74.0, -68.4],
            floor: 42.6,
            ..bridge
        });
    } else {
        shape.cabins(32.0, [-86.0, -72.5], [12.0, 43.2], 3.0);
        shape.wheelhouse(&bridge);
        shape.signal_mast(-80.0, [46.4, 57.0]);
    }
    shape.side_lights([20.2, -74.0, 22.0], 16.0);
    shape.funnel(11.0, [-109.0, -96.0], [12.0, 42.0]);
    shape.lifeboat([17.2, -91.0, 22.0], [0.0, 1.0, 0.0], 9.0);
    shape.lifeboat([-17.2, -91.0, 22.0], [0.0, 1.0, 0.0], 9.0);
    shape.both([15.5, 18.8], [-95.5, -86.5], [12.0, 20.2], WHITE);
    shape.deck_rails(&hull, -149.8, 128.0);
    shape.ladder_and_flag(150.0, 12.0, 15.5);
    // The officer of another ship does not need to see over them.
    boxes(shape, if own { 0 } else { 2 });
}

/// Bays of containers, with the frames that hold them.
fn boxes(shape: &mut Shape, more: usize) {
    const COLUMNS: usize = 15;
    const WIDE: f32 = 2.44;
    const PITCH: f32 = 2.52;
    const TALL: f32 = 2.6;
    let ahead = (0..13).map(|i| 112.0 - 14.4 * i as f32);
    let behind = [-112.0, -126.4];
    for (bay, front) in ahead.chain(behind).enumerate() {
        let y = [front - 12.2, front];
        // The hull is narrower near the bow, and the view needs low stacks.
        let missing = match bay {
            0 => 3,
            1 => 1,
            _ => 0,
        };
        let most = match bay {
            0 => 4,
            1 => 5,
            13 | 14 => 7 + more,
            _ => 6 + more,
        };
        let height = |column: usize| {
            if column < missing || column >= COLUMNS - missing {
                0
            } else {
                most - usize::from(pick(bay, column / 2, 7) % 4 == 0)
                    - usize::from(pick(bay, column, 3) % 7 == 0)
            }
        };
        let base = 13.2;
        let edge = |column: usize| (column as f32 - COLUMNS as f32 / 2.0) * PITCH;
        let half = -edge(missing);
        shape.centred(2.0 * half, y, [12.0, base], STEEL);
        for column in 0..COLUMNS {
            let x = [edge(column), edge(column) + WIDE];
            let tiers = height(column);
            for tier in 0..tiers {
                let z = [
                    base + TALL * tier as f32,
                    base + TALL * (tier + 1) as f32 - 0.06,
                ];
                let mut skin = CONTAINERS[pick(bay, column, tier + 11) % CONTAINERS.len()];
                // No two boxes have aged the same way.
                let age = 0.82 + 0.05 * (pick(column, tier, bay + 5) % 7) as f32;
                for colour in &mut skin.0[..3] {
                    *colour = (f32::from(*colour) * age).min(255.0) as u8;
                }
                let corner = |i: usize, j: usize, k: usize| [x[i], y[j], z[k]];
                let mut side = |a: (usize, usize), b: (usize, usize)| {
                    shape.face(
                        [
                            corner(a.0, a.1, 0),
                            corner(b.0, b.1, 0),
                            corner(b.0, b.1, 1),
                            corner(a.0, a.1, 1),
                        ],
                        skin,
                    );
                };
                side((0, 0), (1, 0));
                side((1, 1), (0, 1));
                // Sides against another box cannot be seen.
                if column == 0 || height(column - 1) <= tier {
                    side((0, 1), (0, 0));
                }
                if column + 1 == COLUMNS || height(column + 1) <= tier {
                    side((1, 0), (1, 1));
                }
                if tier + 1 == tiers {
                    shape.top(x, y, z[1], skin);
                }
            }
        }
        // Frame from which the lower boxes are lashed.
        let y = front - 13.3;
        let top = base + 2.0 * TALL + 1.0;
        for column in 0..=(COLUMNS - 2 * missing) / 2 {
            let x = -half + column as f32 * 2.0 * PITCH;
            shape.block(
                [x - 0.15, x + 0.15],
                [y - 0.35, y + 0.35],
                [12.0, top],
                STEEL,
            );
        }
        for level in [base + TALL, base + 2.0 * TALL] {
            shape.centred(
                2.0 * half,
                [y - 0.45, y + 0.45],
                [level - 0.15, level],
                STEEL,
            );
        }
        shape.rail(
            &[[-half, y, base + 2.0 * TALL], [half, y, base + 2.0 * TALL]],
            1.1,
            WHITE,
        );
    }
}

pub fn bulk(shape: &mut Shape, own: bool) {
    let hull = Hull {
        length: 225.0,
        beam: 32.0,
        deck: [8.0, 11.0],
        forecastle: 14.0,
        bow: 0.14,
        rake: 4.0,
        bulwark: 1.1,
        skin: HULL,
    };
    hull.build(shape);
    shape.bow_gear([99.5, 109.0], 11.0, 20.0, 1.1);
    shape.mast(104.0, [11.0, 24.0], 0.7);
    let bridge = Bridge {
        y: [-99.0, -90.0],
        floor: 29.0,
        wings: 32.0,
        width: 22.0,
    };
    if own {
        shape.cabins(25.0, [-103.0, -90.6], [8.0, 26.6], 3.5);
        shape.wings(&Bridge {
            y: [-92.0, -86.6],
            floor: 27.6,
            ..bridge
        });
    } else {
        shape.cabins(25.0, [-103.0, -90.6], [8.0, 28.7], 3.5);
        shape.wheelhouse(&bridge);
        shape.signal_mast(-97.0, [31.8, 41.0]);
    }
    shape.side_lights([15.8, -91.0, 17.0], 12.5);
    shape.funnel(7.0, [-111.0, -103.6], [8.0, 30.0]);
    // Lifeboat ready to slide off the stern.
    shape.lifeboat([7.5, -108.4, 15.0], [0.0, -0.85, -0.5], 7.0);
    shape.block([6.0, 9.0], [-110.5, -104.0], [8.0, 12.4], WHITE);
    for hold in 0..7 {
        let front = 90.0 - 25.0 * hold as f32;
        let y = [front - 18.0, front];
        shape.centred(16.4, y, [8.0, 9.7], RED_DECK);
        // The covers fold in four pieces.
        for piece in 0..4 {
            let start = y[0] - 0.3 + 4.65 * piece as f32;
            shape.centred(17.4, [start, start + 4.5], [9.7, 10.4], HATCH);
        }
        for side in [-1.0, 1.0] {
            shape.bar(
                [side * 11.0, y[0], 8.5],
                [side * 11.0, y[1], 8.5],
                0.35,
                PIPE,
            );
        }
        // Own ship has no cranes: they would hide what is ahead.
        if hold % 2 == 0 && hold < 6 && !own {
            let y = front - 21.5;
            shape.crane([0.0, y, 8.0], 23.0, [0.0, y + 23.5, 16.5]);
        } else {
            let y = front - 21.5;
            shape.centred(9.0, [y - 1.6, y + 1.6], [8.0, 11.2], WHITE);
            shape.centred(3.0, [y - 1.0, y + 1.0], [11.2, 13.0], WHITE);
        }
    }
    shape.deck_rails(&hull, -112.3, 98.4);
    shape.ladder_and_flag(112.5, 8.0, 11.0);
}

pub fn tanker(shape: &mut Shape) {
    let hull = Hull {
        length: 250.0,
        beam: 44.0,
        deck: [8.0, 11.0],
        forecastle: 15.0,
        bow: 0.13,
        rake: 3.0,
        bulwark: 1.1,
        skin: HULL,
    };
    hull.build(shape);
    shape.bow_gear([111.0, 121.0], 11.0, 26.0, 1.2);
    shape.mast(116.0, [11.0, 24.0], 0.7);
    shape.cabins(33.0, [-108.0, -94.6], [8.0, 29.8], 4.0);
    shape.wheelhouse(&Bridge {
        y: [-104.0, -94.0],
        floor: 30.2,
        wings: 44.0,
        width: 26.0,
    });
    shape.signal_mast(-101.0, [33.0, 42.0]);
    shape.side_lights([21.8, -95.0, 17.0], 16.5);
    shape.funnel(9.0, [-121.0, -110.0], [8.0, 31.0]);
    shape.lifeboat([11.0, -120.0, 15.5], [0.0, -0.85, -0.5], 8.0);
    shape.block([9.4, 12.6], [-122.0, -115.0], [8.0, 12.6], WHITE);
    shape.tank_deck([-90.0, 108.0], 8.0, 44.0, 6);
    shape.deck_rails(&hull, -124.8, 109.8);
    shape.ladder_and_flag(125.0, 8.0, 11.0);
}

pub fn ferry(shape: &mut Shape, own: bool) {
    let hull = Hull {
        length: 185.0,
        beam: 28.0,
        deck: [13.0, 14.0],
        forecastle: 0.0,
        bow: 0.24,
        rake: 8.0,
        bulwark: 1.2,
        skin: HULL,
    };
    hull.build(shape);
    shape.bow_gear([68.0, 82.0], 13.6, 13.0, 1.0);
    shape.mast(86.0, [14.0, 26.0], 0.4);
    // Passenger decks, narrower towards the bow.
    // The boats hang in a gallery along the upper ones.
    shape.cabins(27.0, [-84.0, 43.0], [13.0, 18.5], 0.0);
    shape.cabins(23.0, [-84.0, 16.0], [18.5, 23.6], 0.0);
    shape.cabins(27.0, [16.0, 43.0], [18.5, 24.0], 0.0);
    shape.cabins(20.0, [43.0, 49.0], [13.0, 24.0], 0.0);
    shape.centred(27.6, [-84.4, 16.0], [23.6, 24.0], WHITE);
    shape.both([13.5, 13.56], [-76.0, 38.0], [14.0, 15.3], GLASS);
    for level in [14.0, 19.7] {
        shape.centred(18.4, [49.0, 49.06], [level, level + 1.2], GLASS);
    }
    for side in [-13.6, 13.6] {
        shape.rail(&[[side, -84.0, 18.5], [side, 16.0, 18.5]], 1.1, WHITE);
    }
    shape.top([-13.0, 13.0], [-83.5, 42.5], 24.05, ROOF);
    shape.rail_around([-13.3, 13.3], [-83.8, 42.8], 24.0, WHITE);
    // Cabins on the roof and lounge.
    shape.cabins(17.0, [-40.0, 14.0], [24.0, 26.9], 0.0);
    shape.top([-8.3, 8.3], [-39.7, 13.7], 26.95, ROOF);
    for y in [-52.0, -36.0, -20.0, -4.0] {
        for side in [-1.0, 1.0] {
            shape.lifeboat([side * 13.0, y, 21.0], [0.0, 1.0, 0.0], 8.0);
            for end in [-3.0, 3.0] {
                shape.bar(
                    [side * 11.6, y + end, 23.4],
                    [side * 13.2, y + end, 22.4],
                    0.3,
                    WHITE,
                );
            }
        }
    }
    for side in [-1.0, 1.0] {
        let mut funnel = Shape::default();
        funnel.funnel(4.4, [-62.0, -50.0], [24.0, 35.0]);
        for mut vertex in funnel.0 {
            vertex.position[0] += side * 7.0;
            shape.0.push(vertex);
        }
    }
    let bridge = Bridge {
        y: [36.0, 45.0],
        floor: 26.6,
        wings: 28.4,
        width: 19.0,
    };
    if own {
        shape.centred(14.0, [45.6, 48.4], [24.0, 25.4], WHITE);
    } else {
        shape.cabins(20.0, [33.0, 45.0], [24.0, 26.4], 0.0);
        shape.wheelhouse(&bridge);
        shape.signal_mast(38.0, [29.4, 35.6]);
    }
    shape.both([13.9, 14.3], [39.8, 41.8], [20.0, 21.6], WHITE);
    shape.signal_mast(-10.0, [26.9, 40.0]);
    for side in [-1.0, 1.0] {
        let mut edge = hull.edge(49.0, 90.0, 0.15);
        for point in &mut edge {
            point[0] *= side;
            point[2] += 1.2;
        }
        shape.rail(&edge, 0.5, WHITE);
    }
    // Door for the cars.
    shape.face(
        [
            [-8.0, -92.55, 3.0],
            [8.0, -92.55, 3.0],
            [8.0, -92.55, 9.5],
            [-8.0, -92.55, 9.5],
        ],
        STEEL,
    );
    shape.ladder_and_flag(92.5, 13.0, 16.0);
}

pub fn fishing(shape: &mut Shape) {
    let hull = Hull {
        length: 24.0,
        beam: 7.0,
        deck: [2.2, 4.4],
        forecastle: 0.0,
        bow: 0.42,
        rake: 2.0,
        bulwark: 0.7,
        skin: HULL,
    };
    hull.build(shape);
    shape.both([2.95, 3.1], [-11.8, -1.0], [2.2, 3.1], WHITE);
    shape.centred(4.4, [0.0, 5.5], [2.2, 4.8], WHITE);
    shape.wheelhouse(&Bridge {
        y: [0.8, 5.2],
        floor: 4.6,
        wings: 4.4,
        width: 3.9,
    });
    shape.bar([0.0, 2.0, 7.4], [0.0, 2.0, 11.0], 0.22, WHITE);
    shape.bar([-1.4, 2.0, 9.4], [1.4, 2.0, 9.4], 0.10, WHITE);
    for side in [-1.0, 1.0] {
        shape.bar([side * 1.3, 0.6, 7.2], [0.0, 2.0, 10.0], 0.10, WHITE);
        // Gantry that lifts the trawl.
        shape.bar(
            [side * 2.7, -10.8, 2.2],
            [side * 2.3, -10.9, 7.2],
            0.35,
            ORANGE,
        );
        shape.bar(
            [side * 2.4, -10.9, 6.6],
            [side * 1.6, -5.0, 2.3],
            0.2,
            ORANGE,
        );
        shape.block(
            [side * 2.95 - 0.12, side * 2.95 + 0.12],
            [-10.6, -8.6],
            [2.6, 4.6],
            BUFF,
        );
    }
    shape.bar([-2.4, -10.9, 7.1], [2.4, -10.9, 7.1], 0.4, ORANGE);
    // Net drum and winch.
    shape.tube([-1.7, -7.4, 3.4], [1.7, -7.4, 3.4], 0.95, NET);
    shape.tube([-1.2, -2.4, 3.0], [1.2, -2.4, 3.0], 0.5, STEEL);
    shape.centred(1.6, [-5.4, -4.0], [2.2, 3.0], STEEL);
    shape.both(
        [1.0, 2.2],
        [-4.6, -3.4],
        [2.2, 2.9],
        Skin::paint(48, 92, 150),
    );
    shape.tube([0.9, -0.3, 4.6], [0.9, -0.3, 7.6], 0.22, BLACK);
    shape.bow_gear([7.4, 9.4], 3.7, 2.6, 0.4);
}

pub fn sailing(shape: &mut Shape) {
    let hull = Hull {
        length: 12.0,
        beam: 4.0,
        deck: [1.1, 1.4],
        forecastle: 0.0,
        bow: 0.6,
        rake: 1.0,
        bulwark: 0.0,
        skin: WHITE.made_of(Material::Hull),
    };
    hull.build(shape);
    // Low cabin with dark windows, cockpit and wheel.
    shape.centred(1.9, [-1.2, 2.4], [1.1, 1.65], WHITE);
    shape.centred(1.95, [-0.8, 1.9], [1.28, 1.5], GLASS);
    shape.centred(
        1.7,
        [-4.6, -1.6],
        [1.12, 1.16],
        BUFF.made_of(Material::Deck),
    );
    shape.both([0.9, 1.15], [-4.6, -1.6], [1.1, 1.5], WHITE);
    shape.tube([0.0, -3.8, 1.8], [0.0, -3.72, 1.8], 0.45, STEEL);
    shape.centred(1.7, [-1.7, -0.9], [2.05, 2.15], Skin::paint(36, 58, 104));
    shape.tube([0.0, 1.3, 1.1], [0.0, 1.3, 15.5], 0.09, STEEL);
    shape.tube([0.0, 1.2, 2.3], [1.5, -3.7, 2.4], 0.07, STEEL);
    shape.bar([-0.9, 1.3, 9.0], [0.9, 1.3, 9.0], 0.06, STEEL);
    for (from, to) in [
        ([0.0, 1.3, 15.3], [0.0, 5.8, 1.4]),
        ([0.0, 1.3, 15.3], [0.0, -5.8, 1.2]),
        ([0.9, 1.3, 9.0], [1.8, 0.9, 1.1]),
        ([-0.9, 1.3, 9.0], [-1.8, 0.9, 1.1]),
    ] {
        shape.bar(from, to, 0.03, STEEL);
    }
    // Sails filled by the wind, set to starboard.
    sail(
        shape,
        [[0.0, 1.15, 2.5], [1.5, -3.6, 2.6], [0.0, 1.15, 15.1]],
        0.55,
    );
    sail(
        shape,
        [[0.0, 5.6, 1.7], [1.5, 0.4, 2.1], [0.0, 1.55, 14.2]],
        0.5,
    );
    for side in [-1.0, 1.0] {
        let mut edge = hull.edge(-5.6, 5.4, 0.08);
        for point in &mut edge {
            point[0] *= side;
        }
        shape.rail(&edge, 0.6, STEEL);
    }
}

/// Sail between its foot ahead, its foot astern and its head, swollen to
/// starboard.
fn sail(shape: &mut Shape, [tack, clew, head]: [Point; 3], depth: f32) {
    const ROWS: usize = 10;
    const COLUMNS: usize = 6;
    let at = |column: usize, row: usize| -> Point {
        let (u, v) = (column as f32 / COLUMNS as f32, row as f32 / ROWS as f32);
        // The back of the sail is a little round.
        let width = (1.0 - v).max(0.04) + 0.10 * (v * std::f32::consts::PI).sin();
        let belly = depth * (u * std::f32::consts::PI).sin() * (1.0 - v * 0.7);
        let point =
            [0, 1, 2].map(|i| tack[i] + (head[i] - tack[i]) * v + (clew[i] - tack[i]) * u * width);
        [point[0] + belly, point[1], point[2]]
    };
    for row in 0..ROWS {
        for column in 0..COLUMNS {
            shape.face(
                [
                    at(column, row),
                    at(column + 1, row),
                    at(column + 1, row + 1),
                    at(column, row + 1),
                ],
                SAIL,
            );
        }
    }
}

pub fn tug(shape: &mut Shape, own: bool) {
    let hull = Hull {
        length: 32.0,
        beam: 12.0,
        deck: [2.6, 5.0],
        forecastle: 0.0,
        bow: 0.35,
        rake: 1.5,
        bulwark: 0.9,
        skin: HULL,
    };
    hull.build(shape);
    // Rubber all around the sides.
    for side in [-1.0, 1.0] {
        let line = hull.edge(-15.9, 15.6, -0.02);
        for pair in line.windows(2) {
            let place = |p: Point| [p[0] * side, p[1], p[2] - 0.35];
            shape.bar(place(pair[0]), place(pair[1]), 0.5, BLACK);
        }
        shape.both([5.0, 5.2], [-15.0, 3.0], [2.6, 3.4], PAINT);
    }
    shape.centred(8.0, [-3.0, 9.0], [2.6, 5.2], CABIN);
    shape.centred(7.0, [-2.0, 8.4], [5.2, 7.4], WHITE);
    shape.both([3.5, 4.1], [5.2, 6.8], [6.9, 8.1], WHITE);
    if !own {
        shape.wheelhouse(&Bridge {
            y: [1.0, 7.0],
            floor: 7.4,
            wings: 7.0,
            width: 5.4,
        });
    }
    shape.bar([0.0, 2.5, 10.2], [0.0, 2.5, 16.5], 0.3, WHITE);
    shape.bar([-1.6, 2.5, 13.2], [1.6, 2.5, 13.2], 0.14, WHITE);
    for side in [-1.0, 1.0] {
        shape.bar([side * 1.3, 1.4, 10.2], [0.0, 2.5, 14.0], 0.14, WHITE);
        let mut funnel = Shape::default();
        funnel.funnel(1.3, [-3.2, -0.9], [5.2, 9.4]);
        for mut vertex in funnel.0 {
            vertex.position[0] += side * 2.8;
            shape.0.push(vertex);
        }
    }
    // Post of the stern and towing lights.
    shape.mast(-15.7, [2.6, 5.8], 0.2);
    // Towing winch, hook and rail.
    shape.tube([-1.6, -6.8, 3.7], [1.6, -6.8, 3.7], 0.95, STEEL);
    shape.both([1.6, 2.1], [-7.8, -5.8], [2.6, 4.8], BUFF);
    shape.bar([-3.4, -11.0, 4.0], [3.4, -11.0, 4.0], 0.3, BUFF);
    shape.both([3.2, 3.5], [-11.2, -10.8], [2.6, 4.1], BUFF);
    shape.bow_gear([10.4, 13.0], 4.2, 4.0, 0.55);
    shape.dome([2.6, 8.2, 8.2], 0.35, false, RED);
}
