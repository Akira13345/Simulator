//! The hull: rounded sides, flared bow and the decks.

use super::shape::{Material, Point, Shape, Skin, cross, scaled, sub, unit};
use super::{DECK_GREEN, STEEL, WHITE};

/// How far the hull goes below the water, so that no gap shows in the swell.
const KEEL: f32 = -3.0;
/// Red paint of the bottom.
const UNDERWATER: Skin = Skin([112, 38, 32, 255], Material::Hull);
/// Heights at which the sides are cut, from the paint line to the deck.
const LEVELS: usize = 7;

pub struct Hull {
    pub length: f32,
    pub beam: f32,
    /// Height of the main deck, then of the deck at the bow.
    pub deck: [f32; 2],
    /// Length of the raised deck, or zero to climb gently to the bow.
    pub forecastle: f32,
    /// Part of the length taken by the rounded bow.
    pub bow: f32,
    /// How far the bow leans forward.
    pub rake: f32,
    /// Height of the plating above the deck at the bow.
    pub bulwark: f32,
    pub skin: Skin,
}

impl Hull {
    fn half(&self) -> f32 {
        self.length / 2.0
    }

    /// Where the raised deck begins.
    fn step(&self) -> f32 {
        self.half() - self.forecastle
    }

    /// Height of the deck at some distance ahead of the middle, just aft of
    /// the step or just ahead of it.
    pub fn deck_at(&self, y: f32, ahead: bool) -> f32 {
        let [low, high] = self.deck;
        if self.forecastle > 0.0 {
            let raised = y > self.step() + 0.01 || (ahead && y > self.step() - 0.01);
            if raised { high } else { low }
        } else {
            let climb = ((y / self.half() + 0.2) / 1.2).max(0.0);
            low + (high - low) * climb * climb
        }
    }

    /// Height of the top of the sides.
    fn top(&self, y: f32, ahead: bool) -> f32 {
        let starts = if self.forecastle > 0.0 {
            self.step()
        } else {
            self.half() * 0.35
        };
        let is_plated = y > starts + 0.01 || (ahead && y > starts - 0.01);
        self.deck_at(y, ahead) + if is_plated { self.bulwark } else { 0.0 }
    }

    /// Place on the starboard side: distance ahead at the deck, then height.
    fn side(&self, y: f32, z: f32) -> Point {
        let half = self.half();
        let start = half - self.bow * self.length;
        let round = |start: f32| {
            let part = ((y - start) / (half - start)).clamp(0.0, 1.0);
            (1.0 - part.powf(2.3)).max(0.0)
        };
        let aft = ((-y - half * 0.62) / (half * 0.38)).clamp(0.0, 1.0);
        let wide = round(start) * (1.0 - 0.10 * aft * aft);
        let low = round(start - 0.10 * self.length) * (1.0 - 0.45 * aft * aft);
        // The sides open towards the deck at both ends.
        let up = ((z - KEEL) / (self.deck[0] - KEEL)).max(0.0);
        let flare = up.powf(1.7);
        let x = (self.beam / 2.0 * (low + (wide - low) * flare)).clamp(0.0, self.beam / 2.0);
        let lean = ((y - start) / (half - start)).clamp(0.0, 1.0).powi(2);
        let height = ((z - KEEL) / (self.deck[1] - KEEL)).clamp(0.0, 1.0);
        let counter = aft.powi(3) * 0.035 * self.length * (1.0 - height).powi(2);
        [
            x,
            y - self.rake * lean * (1.0 - height).powf(1.2) + counter,
            z,
        ]
    }

    fn normal(&self, y: f32, z: f32) -> Point {
        let (dy, dz) = (self.length * 0.002, 0.15);
        let ahead = sub(self.side(y + dy, z), self.side(y - dy, z));
        let above = sub(self.side(y, z + dz), self.side(y, z - dz));
        let out = cross(ahead, above);
        if out.iter().all(|v| v.abs() < 1e-6) {
            return [0.0, 1.0, 0.0];
        }
        let out = unit(out);
        if out[0] < 0.0 { scaled(out, -1.0) } else { out }
    }

    /// Edge of the deck to starboard, from the stern to the bow.
    pub fn edge(&self, from: f32, to: f32, inside: f32) -> Vec<Point> {
        let count = (((to - from) / self.length * 60.0).ceil() as usize).max(2);
        (0..=count)
            .map(|i| {
                let y = from + (to - from) * i as f32 / count as f32;
                let z = self.deck_at(y, true);
                let [x, y, _] = self.side(y, z);
                [(x - inside).max(0.0), y, z]
            })
            .collect()
    }

    fn stations(&self) -> Vec<f32> {
        let half = self.half();
        let start = half - (self.bow + 0.1) * self.length;
        let mut stations: Vec<f32> = (0..=6)
            .map(|i| -half + half * 0.4 * i as f32 / 6.0)
            .collect();
        let middle = (((start + half * 0.6) / 9.0).ceil() as usize).clamp(1, 24);
        stations.extend(
            (1..=middle).map(|i| -half * 0.6 + (start + half * 0.6) * i as f32 / middle as f32),
        );
        // Closer and closer to the stem, where the sides turn fast.
        stations.extend((1..=22).map(|i| {
            let part = i as f32 / 22.0;
            start + (half - start) * (1.0 - (1.0 - part).powf(1.7))
        }));
        if self.forecastle > 0.0 {
            stations.push(self.step());
        } else {
            stations.push(half * 0.35);
        }
        stations.sort_by(f32::total_cmp);
        stations
    }

    pub fn build(&self, shape: &mut Shape) {
        let red = self.deck[0] * 0.13;
        let mirror = |p: Point| [-p[0], p[1], p[2]];
        let deck_skin = if self.skin.0 == WHITE.0 {
            STEEL.made_of(Material::Deck)
        } else {
            DECK_GREEN
        };
        let stations = self.stations();
        for pair in stations.windows(2) {
            let tops = [self.top(pair[0], true), self.top(pair[1], false)];
            for level in 0..=LEVELS {
                let [low, high] = [level, level + 1].map(|l| {
                    tops.map(|top| match l {
                        0 => KEEL,
                        _ => red + (top - red) * (l - 1) as f32 / LEVELS as f32,
                    })
                });
                let places = [
                    [pair[0], low[0]],
                    [pair[1], low[1]],
                    [pair[1], high[1]],
                    [pair[0], high[0]],
                ];
                let corners = places.map(|[y, z]| self.side(y, z));
                let normals = places.map(|[y, z]| self.normal(y, z));
                let skin = if level == 0 { UNDERWATER } else { self.skin };
                shape.patch(corners, normals, places, skin);
                shape.patch(corners.map(mirror), normals.map(mirror), places, skin);
            }
            let ends = [(pair[0], true), (pair[1], false)].map(|(y, ahead)| {
                let z = self.deck_at(y, ahead);
                let [x, y, _] = self.side(y, z);
                [x, y, z]
            });
            let across = ((ends[0][0] / 5.0).ceil() as usize).max(1) * 2;
            for i in 0..across {
                let [left, right] = [i, i + 1].map(|i| i as f32 / across as f32 * 2.0 - 1.0);
                let at = |end: Point, part: f32| [end[0] * part, end[1], end[2]];
                shape.face(
                    [
                        at(ends[0], left),
                        at(ends[0], right),
                        at(ends[1], right),
                        at(ends[1], left),
                    ],
                    deck_skin,
                );
            }
        }
        self.ends(shape, red);
    }

    /// Flat stern, and front of the raised deck.
    fn ends(&self, shape: &mut Shape, red: f32) {
        let mirror = |p: Point| [-p[0], p[1], p[2]];
        let y = -self.half();
        let heights = [KEEL, red, self.deck[0] * 0.5, self.deck[0]];
        for pair in heights.windows(2) {
            let [low, high] = [pair[0], pair[1]].map(|z| self.side(y, z));
            let skin = if pair[1] <= red {
                UNDERWATER
            } else {
                self.skin
            };
            shape.face([mirror(low), low, high, mirror(high)], skin);
        }
        if self.forecastle > 0.0 {
            let y = self.step();
            let [low, high] = [self.deck[0], self.deck[1]].map(|z| self.side(y, z));
            shape.face([low, mirror(low), mirror(high), high], WHITE);
        }
    }
}
