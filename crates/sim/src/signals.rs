//! Navigation lights and day shapes, from part C and annex I of the
//! collision regulations.

use std::f64::consts::PI;

use crate::ais::NavStatus;
use crate::geo::{NM, wrap_pi};
use crate::target::VesselKind;

/// Speed from which a vessel is said to make way.
const MAKING_WAY: f64 = 0.3;

/// What a vessel is doing, as far as her signals tell.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Condition {
    /// Power-driven, with nothing special.
    UnderWay,
    Sailing,
    Trawling,
    /// Fishing with anything but a trawl.
    Fishing,
    /// Towing; `long` when the tow is longer than 200 metres.
    Towing {
        long: bool,
    },
    Towed {
        long: bool,
    },
    NotUnderCommand,
    RestrictedManoeuvrability,
    ConstrainedByDraught,
    AtAnchor,
    Aground,
}

impl Condition {
    pub const ALL: [Self; 13] = [
        Self::UnderWay,
        Self::Sailing,
        Self::Trawling,
        Self::Fishing,
        Self::Towing { long: false },
        Self::Towing { long: true },
        Self::Towed { long: false },
        Self::Towed { long: true },
        Self::NotUnderCommand,
        Self::RestrictedManoeuvrability,
        Self::ConstrainedByDraught,
        Self::AtAnchor,
        Self::Aground,
    ];

    /// What a vessel of this type usually does at sea.
    pub fn usual(kind: VesselKind) -> Self {
        match kind {
            VesselKind::Fishing => Self::Trawling,
            VesselKind::Sailing => Self::Sailing,
            _ => Self::UnderWay,
        }
    }

    /// Whether the vessel is held by the bottom.
    pub fn is_fixed(self) -> bool {
        matches!(self, Self::AtAnchor | Self::Aground)
    }

    /// Status an honest officer enters in the transponder.
    pub fn nav_status(self) -> NavStatus {
        match self {
            Self::UnderWay | Self::Towing { .. } | Self::Towed { .. } => NavStatus::UnderWay,
            Self::Sailing => NavStatus::UnderSail,
            Self::Trawling | Self::Fishing => NavStatus::Fishing,
            Self::NotUnderCommand => NavStatus::NotUnderCommand,
            Self::RestrictedManoeuvrability => NavStatus::RestrictedManoeuvrability,
            Self::ConstrainedByDraught => NavStatus::ConstrainedByDraught,
            Self::AtAnchor => NavStatus::AtAnchor,
            Self::Aground => NavStatus::Aground,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Colour {
    White,
    Red,
    Green,
    Yellow,
}

/// Part of the horizon lit by a light.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sector {
    /// 225 degrees, from ahead to 22.5 degrees abaft the beam on each side.
    Masthead,
    /// 112.5 degrees on the starboard side.
    Starboard,
    /// 112.5 degrees on the port side.
    Port,
    /// 135 degrees centred on the stern.
    Stern,
    AllRound,
}

/// Place on board: to starboard, ahead of the middle, above the water.
pub type Place = [f64; 3];

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Light {
    pub place: Place,
    pub colour: Colour,
    pub sector: Sector,
    /// Distance at which it must be seen on a clear dark night.
    pub range: f64,
}

impl Light {
    /// Luminous intensity in candelas that gives the required range, with
    /// the formula and the air of annex I, section 8.
    pub fn intensity(&self) -> f64 {
        let miles = self.range / NM;
        3.43e6 * FAINTEST * miles * miles * 0.8f64.powf(-miles)
    }

    /// Part of the light sent towards a bearing counted from the bow.
    pub fn strength_towards(&self, bearing: f64) -> f64 {
        const ABAFT: f64 = 112.5;
        let bearing = wrap_pi(bearing).to_degrees();
        match self.sector {
            Sector::AllRound => 1.0,
            Sector::Masthead => soft_edge(ABAFT - bearing.abs()),
            Sector::Stern => soft_edge(bearing.abs() - ABAFT),
            Sector::Starboard => side(bearing),
            Sector::Port => side(-bearing),
        }
    }
}

/// Weakest light seen by a dark-adapted eye, in lux (annex I, section 8).
pub const FAINTEST: f64 = 2e-7;

/// Light left at some degrees inside a sector, negative outside: half at the
/// limit and nothing five degrees further (annex I, section 9).
fn soft_edge(inside: f64) -> f64 {
    (0.5 + inside / 10.0).clamp(0.0, 1.0)
}

/// Side light seen from some degrees off the bow, on her own side.
fn side(bearing: f64) -> f64 {
    // The screen cuts the light within three degrees across the bow.
    let ahead = (1.0 + bearing / 2.0).clamp(0.0, 1.0);
    ahead * soft_edge(112.5 - bearing)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShapeKind {
    Ball,
    /// Two cones joined by their bases.
    Diamond,
    Cylinder,
    ConeUp,
    ConeDown,
}

/// Black shape hoisted by day.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Shape {
    pub place: Place,
    pub kind: ShapeKind,
    /// Diameter in metres.
    pub size: f64,
}

/// Where the lights of a vessel are fixed.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rig {
    pub length: f64,
    pub beam: f64,
    /// Height of the uppermost continuous deck.
    pub deck: f64,
    /// Top of the foremast, or of the only mast.
    pub fore: Place,
    /// Top of the second mast of long vessels.
    pub main: Option<Place>,
    /// Starboard side light.
    pub side: Place,
    pub stern: Place,
}

impl VesselKind {
    pub fn rig(self) -> Rig {
        let (length, beam) = self.dimensions();
        let (deck, fore, main, side, stern) = match self {
            Self::Container => (
                12.0,
                (141.0, 31.0),
                Some((-80.0, 57.0)),
                [20.2, -74.0, 22.0],
                14.0,
            ),
            Self::Bulk => (
                8.0,
                (104.0, 24.0),
                Some((-97.0, 41.0)),
                [15.8, -91.0, 17.0],
                10.0,
            ),
            Self::Tanker => (
                8.0,
                (116.0, 24.0),
                Some((-101.0, 42.0)),
                [21.8, -95.0, 17.0],
                10.0,
            ),
            Self::Ferry => (
                13.0,
                (86.0, 26.0),
                Some((-10.0, 40.0)),
                [14.4, 41.0, 21.0],
                15.0,
            ),
            Self::Fishing => (2.2, (2.0, 11.0), None, [2.5, 4.0, 4.6], 3.6),
            Self::Sailing => (1.1, (1.3, 15.5), None, [0.7, 4.6, 1.9], 1.9),
            Self::Tug => (2.6, (2.5, 16.5), None, [4.0, 6.0, 7.6], 3.6),
            Self::Coaster => (
                5.0,
                (39.0, 17.4),
                Some((-36.0, 27.5)),
                [6.8, -31.5, 12.0],
                6.5,
            ),
            Self::Vlcc => (
                10.0,
                (156.0, 27.0),
                Some((-136.0, 52.0)),
                [29.8, -125.0, 20.0],
                12.0,
            ),
            Self::Gas => (
                15.0,
                (138.0, 33.0),
                Some((-118.0, 54.0)),
                [22.8, -108.0, 26.0],
                17.0,
            ),
            Self::Cruise => (
                14.0,
                (150.0, 30.0),
                Some((40.0, 64.0)),
                [19.8, 118.0, 25.0],
                16.0,
            ),
            Self::CarCarrier => (
                14.0,
                (94.0, 31.0),
                Some((-10.0, 45.0)),
                [15.8, 78.0, 25.0],
                16.0,
            ),
            Self::Supply => (
                3.6,
                (38.0, 16.5),
                Some((-6.0, 26.0)),
                [8.8, 20.0, 12.0],
                5.0,
            ),
        };
        let on_mast = |(ahead, height): (f64, f64)| [0.0, ahead, height];
        Rig {
            length,
            beam,
            deck,
            fore: on_mast(fore),
            main: main.map(on_mast),
            side,
            stern: [0.0, -length / 2.0 + 0.2, stern],
        }
    }
}

impl Rig {
    /// Vertical distance between lights or shapes one above the other.
    fn spacing(&self) -> f64 {
        match self.length {
            l if l >= 50.0 => 2.5,
            l if l >= 20.0 => 2.0,
            _ => 1.0,
        }
    }

    /// Mast that carries the special signals.
    fn signal_mast(&self) -> Place {
        self.main.unwrap_or(self.fore)
    }

    /// Range in miles of each kind of light (rule 22).
    fn range(&self, sector: Sector) -> f64 {
        let [masthead, side, other] = match self.length {
            l if l >= 50.0 => [6.0, 3.0, 3.0],
            l if l >= 20.0 => [5.0, 2.0, 2.0],
            l if l >= 12.0 => [3.0, 2.0, 2.0],
            _ => [2.0, 1.0, 2.0],
        };
        NM * match sector {
            Sector::Masthead => masthead,
            Sector::Port | Sector::Starboard => side,
            Sector::Stern | Sector::AllRound => other,
        }
    }

    fn light(&self, place: Place, colour: Colour, sector: Sector) -> Light {
        Light {
            place,
            colour,
            sector,
            range: self.range(sector),
        }
    }

    /// Lights shown from sunset to sunrise and in restricted visibility, for
    /// a vessel moving through the water at some speed.
    pub fn lights(&self, condition: Condition, speed: f64) -> Vec<Light> {
        use Colour::{Green, Red, White, Yellow};
        let mut lights = Vec::new();
        let making_way = speed.abs() > MAKING_WAY;
        let long = self.length >= 50.0;
        let lower = |[x, y, z]: Place, steps: usize| [x, y, z - self.spacing() * steps as f64];

        // White lights on the masts.
        let masthead = match condition {
            Condition::UnderWay | Condition::ConstrainedByDraught | Condition::Towing { .. } => {
                true
            }
            Condition::RestrictedManoeuvrability => making_way,
            _ => false,
        };
        if masthead {
            let count = match condition {
                Condition::Towing { long: true } => 3,
                Condition::Towing { long: false } => 2,
                _ => 1,
            };
            for step in 0..count {
                lights.push(self.light(lower(self.fore, step), White, Sector::Masthead));
            }
        }
        if let Some(main) = self.main
            && (masthead || condition == Condition::Trawling)
        {
            lights.push(self.light(main, White, Sector::Masthead));
        }

        // Lights that tell the heading.
        let always = masthead || matches!(condition, Condition::Sailing | Condition::Towed { .. });
        if always || (making_way && !condition.is_fixed()) {
            let [x, y, z] = self.side;
            lights.push(self.light([x, y, z], Green, Sector::Starboard));
            lights.push(self.light([-x, y, z], Red, Sector::Port));
            lights.push(self.light(self.stern, White, Sector::Stern));
            if let Condition::Towing { .. } = condition {
                let [x, y, z] = self.stern;
                let above = [x, y, z + self.spacing()];
                lights.push(self.light(above, Yellow, Sector::Stern));
            }
        }

        // Lights that tell what she is doing, one above the other.
        let stack: &[Colour] = match condition {
            Condition::Trawling => &[Green, White],
            Condition::Fishing => &[Red, White],
            Condition::NotUnderCommand | Condition::Aground => &[Red, Red],
            Condition::RestrictedManoeuvrability => &[Red, White, Red],
            Condition::ConstrainedByDraught => &[Red, Red, Red],
            _ => &[],
        };
        // The top of the mast is free on small fishing vessels.
        let is_fishing = matches!(condition, Condition::Trawling | Condition::Fishing);
        let first = usize::from(long || !is_fishing);
        for (step, &colour) in stack.iter().enumerate() {
            let place = lower(self.signal_mast(), first + step);
            lights.push(self.light(place, colour, Sector::AllRound));
        }

        if condition.is_fixed() {
            lights.push(self.light(self.fore, White, Sector::AllRound));
            if long {
                lights.push(self.light(self.stern, White, Sector::AllRound));
            }
            if self.length >= 100.0 {
                lights.extend(self.deck_lights());
            }
        }
        lights
    }

    /// Working lights that long vessels must use at anchor.
    fn deck_lights(&self) -> impl Iterator<Item = Light> {
        let (length, beam, height) = (self.length, self.beam, self.deck + 5.0);
        [-0.3, 0.0, 0.3].into_iter().flat_map(move |part| {
            [-0.47, 0.47].map(|side| Light {
                place: [side * beam, part * length, height],
                colour: Colour::White,
                sector: Sector::AllRound,
                range: NM,
            })
        })
    }

    /// Shapes shown by day. They are larger than the least allowed, 60
    /// centimetres, on long vessels only.
    pub fn shapes(&self, condition: Condition) -> Vec<Shape> {
        use ShapeKind::{Ball, ConeDown, ConeUp, Cylinder, Diamond};
        let stack: &[ShapeKind] = match condition {
            // Two cones with their points together.
            Condition::Trawling | Condition::Fishing => &[ConeDown, ConeUp],
            Condition::Towing { long: true } | Condition::Towed { long: true } => &[Diamond],
            Condition::NotUnderCommand => &[Ball, Ball],
            Condition::RestrictedManoeuvrability => &[Ball, Diamond, Ball],
            Condition::ConstrainedByDraught => &[Cylinder],
            Condition::AtAnchor => &[Ball],
            Condition::Aground => &[Ball, Ball, Ball],
            _ => &[],
        };
        let size = if self.length >= 50.0 { 1.4 } else { 0.6 };
        let is_fishing = stack.first() == Some(&ConeDown);
        let gap = if is_fishing {
            size
        } else {
            self.spacing().max(1.5)
        };
        let [_, y, top] = if condition == Condition::AtAnchor {
            self.fore
        } else {
            self.signal_mast()
        };
        // Hoisted beside the mast, which would hide them.
        let aside = 1.2 + size;
        let hoist = |(step, &kind): (usize, &ShapeKind)| Shape {
            place: [aside, y, top - self.spacing() - gap * step as f64],
            kind,
            size,
        };
        stack.iter().enumerate().map(hoist).collect()
    }
}

/// Lights of own ship that have their own switch.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lamp {
    ForeMasthead,
    AftMasthead,
    Starboard,
    Port,
    Stern,
    BowAnchor,
    SternAnchor,
    /// All-round light of the signal mast, on one of three levels from the top.
    Signal(u8, Colour),
    /// Working lights on deck.
    Deck,
}

impl Lamp {
    /// Lights of a power-driven vessel under way.
    pub const NAVIGATION: [Self; 5] = [
        Self::ForeMasthead,
        Self::AftMasthead,
        Self::Starboard,
        Self::Port,
        Self::Stern,
    ];
}

/// Lights and shapes shown by own ship, chosen by hand.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct OwnSignals {
    pub lamps: Vec<Lamp>,
    /// From the top of the halyard.
    pub shapes: Vec<ShapeKind>,
}

impl OwnSignals {
    /// Most shapes ever hoisted one above the other.
    pub const MOST_SHAPES: usize = 3;

    pub fn is_lit(&self, lamp: Lamp) -> bool {
        self.lamps.contains(&lamp)
    }

    pub fn switch(&mut self, lamp: Lamp) {
        if self.is_lit(lamp) {
            self.lamps.retain(|&l| l != lamp);
        } else {
            self.lamps.push(lamp);
        }
    }

    /// Hoists one more shape under the others.
    pub fn hoist(&mut self, shape: ShapeKind) {
        if self.shapes.len() < Self::MOST_SHAPES {
            self.shapes.push(shape);
        }
    }
}

impl Rig {
    /// Lights switched on by hand.
    pub fn switched(&self, lamps: &[Lamp]) -> Vec<Light> {
        use Colour::{Green, Red, White};
        let mut lights = Vec::new();
        for &lamp in lamps {
            let [x, y, z] = self.side;
            let (place, colour, sector) = match lamp {
                Lamp::ForeMasthead => (self.fore, White, Sector::Masthead),
                Lamp::AftMasthead => match self.main {
                    Some(main) => (main, White, Sector::Masthead),
                    None => continue,
                },
                Lamp::Starboard => ([x, y, z], Green, Sector::Starboard),
                Lamp::Port => ([-x, y, z], Red, Sector::Port),
                Lamp::Stern => (self.stern, White, Sector::Stern),
                Lamp::BowAnchor => (self.fore, White, Sector::AllRound),
                Lamp::SternAnchor => (self.stern, White, Sector::AllRound),
                Lamp::Signal(level, colour) => {
                    let [x, y, z] = self.signal_mast();
                    let down = self.spacing() * f64::from(level + 1);
                    ([x, y, z - down], colour, Sector::AllRound)
                }
                Lamp::Deck => {
                    lights.extend(self.deck_lights());
                    continue;
                }
            };
            lights.push(self.light(place, colour, sector));
        }
        lights
    }

    /// Shapes hoisted by hand at the foremast.
    pub fn hoisted(&self, shapes: &[ShapeKind]) -> Vec<Shape> {
        let size = if self.length >= 50.0 { 1.4 } else { 0.6 };
        let [_, y, top] = self.fore;
        let gap = self.spacing().max(1.5);
        let hoist = |(step, &kind): (usize, &ShapeKind)| Shape {
            place: [1.2 + size, y, top - gap * (step + 1) as f64],
            kind,
            size,
        };
        shapes.iter().enumerate().map(hoist).collect()
    }
}

/// Whether shapes are hoisted: from sunrise to sunset (rule 20).
pub fn is_day(sun_altitude: f64) -> bool {
    // The upper edge of the sun, raised by the air, touches the horizon.
    sun_altitude >= -0.833 * PI / 180.0
}

/// Whether vessels show their lights: the sun is down, or haze hides them.
pub fn lights_are_on(sun_altitude: f64, visibility: f64) -> bool {
    !is_day(sun_altitude) || visibility < 3.0 * NM
}

#[cfg(test)]
mod tests {
    use super::Colour::{Green, Red, White, Yellow};
    use super::*;

    #[test]
    fn switches_give_the_lights_of_the_rules() {
        let sorted = |lights: Vec<Light>| {
            let mut all: Vec<String> = lights.iter().map(|l| format!("{l:?}")).collect();
            all.sort();
            all
        };
        let rig = VesselKind::Container.rig();
        let by_hand = rig.switched(&Lamp::NAVIGATION);
        assert_eq!(
            sorted(by_hand),
            sorted(rig.lights(Condition::UnderWay, 5.0))
        );
        let anchored = rig.switched(&[Lamp::BowAnchor, Lamp::SternAnchor, Lamp::Deck]);
        assert_eq!(
            sorted(anchored),
            sorted(rig.lights(Condition::AtAnchor, 0.0))
        );
        let stopped = [Lamp::Signal(0, Red), Lamp::Signal(1, Red)];
        assert_eq!(
            sorted(rig.switched(&stopped)),
            sorted(rig.lights(Condition::NotUnderCommand, 0.0))
        );
    }

    #[test]
    fn the_halyard_holds_three_shapes() {
        let mut signals = OwnSignals::default();
        for _ in 0..5 {
            signals.hoist(ShapeKind::Ball);
        }
        assert_eq!(signals.shapes.len(), 3);
        signals.switch(Lamp::Stern);
        assert!(signals.is_lit(Lamp::Stern));
        signals.switch(Lamp::Stern);
        assert!(!signals.is_lit(Lamp::Stern));
    }

    /// Colours seen from a bearing, from the highest light to the lowest.
    fn seen(kind: VesselKind, condition: Condition, speed: f64, bearing: f64) -> Vec<Colour> {
        let mut lights = kind.rig().lights(condition, speed);
        lights.retain(|l| l.strength_towards(bearing.to_radians()) > 0.5 && l.range > NM);
        lights.sort_by(|a, b| b.place[2].total_cmp(&a.place[2]));
        lights.iter().map(|l| l.colour).collect()
    }

    #[test]
    fn a_long_power_driven_vessel_seen_from_all_around() {
        let from = |bearing| seen(VesselKind::Tanker, Condition::UnderWay, 6.0, bearing);
        assert_eq!(from(0.0), [White, White, Green, Red]);
        assert_eq!(from(45.0), [White, White, Green]);
        assert_eq!(from(-45.0), [White, White, Red]);
        assert_eq!(from(111.0), [White, White, Green]);
        assert_eq!(from(180.0), [White]);
        assert_eq!(from(114.0), [White], "only the stern light");
    }

    #[test]
    fn sectors_end_where_the_rules_say() {
        let rig = VesselKind::Bulk.rig();
        let strength = |sector, bearing: f64| {
            let light = rig.light(rig.fore, White, sector);
            // Rounded, since the limits fall on the edge of a slope.
            (light.strength_towards(bearing.to_radians()) * 1e9).round() / 1e9
        };
        for (sector, limit) in [(Sector::Masthead, 112.5), (Sector::Starboard, 112.5)] {
            assert_eq!(strength(sector, limit - 5.0), 1.0);
            assert_eq!(strength(sector, limit), 0.5);
            assert_eq!(strength(sector, limit + 5.0), 0.0);
        }
        assert_eq!(strength(Sector::Stern, 117.5), 1.0);
        assert_eq!(strength(Sector::Stern, 107.0), 0.0);
        // Side lights are at full strength ahead and cut 1 to 3 degrees across.
        assert_eq!(strength(Sector::Starboard, 0.0), 1.0);
        assert!(strength(Sector::Starboard, -1.0) > 0.0);
        assert_eq!(strength(Sector::Starboard, -3.0), 0.0);
        assert_eq!(strength(Sector::Port, 3.0), 0.0);
        assert_eq!(strength(Sector::Port, -90.0), 1.0);
    }

    #[test]
    fn ranges_follow_the_length() {
        let miles = |kind: VesselKind, sector| kind.rig().range(sector) / NM;
        assert_eq!(miles(VesselKind::Ferry, Sector::Masthead), 6.0);
        assert_eq!(miles(VesselKind::Ferry, Sector::Port), 3.0);
        assert_eq!(miles(VesselKind::Tug, Sector::Masthead), 5.0);
        assert_eq!(miles(VesselKind::Tug, Sector::Stern), 2.0);
        assert_eq!(miles(VesselKind::Sailing, Sector::Starboard), 2.0);
        let small = Rig {
            length: 10.0,
            ..VesselKind::Sailing.rig()
        };
        assert_eq!(small.range(Sector::Starboard), NM);
    }

    #[test]
    fn intensities_match_the_table_of_annex_one() {
        let candelas = |miles: f64| {
            let light = Light {
                place: [0.0; 3],
                colour: White,
                sector: Sector::AllRound,
                range: miles * NM,
            };
            light.intensity()
        };
        for (miles, expected) in [
            (1.0, 0.9),
            (2.0, 4.3),
            (3.0, 12.0),
            (5.0, 52.0),
            (6.0, 94.0),
        ] {
            assert!((candelas(miles) / expected - 1.0).abs() < 0.05, "{miles}");
        }
    }

    #[test]
    fn each_condition_has_its_lights() {
        let ahead = |kind, condition, speed| seen(kind, condition, speed, 0.0);
        let (tug, bulk) = (VesselKind::Tug, VesselKind::Bulk);
        assert_eq!(
            ahead(VesselKind::Sailing, Condition::Sailing, 3.0),
            [Green, Red]
        );
        let (boat, trawl) = (VesselKind::Fishing, Condition::Trawling);
        assert_eq!(ahead(boat, trawl, 2.0), [Green, White, Green, Red]);
        assert_eq!(ahead(boat, trawl, 0.0), [Green, White], "stopped");
        assert_eq!(ahead(boat, Condition::Fishing, 0.0), [Red, White]);
        let towing = |long| Condition::Towing { long };
        assert_eq!(ahead(tug, towing(false), 3.0), [White, White, Green, Red]);
        assert_eq!(ahead(tug, towing(true), 3.0)[..3], [White; 3]);
        assert_eq!(seen(tug, towing(true), 3.0, 180.0), [Yellow, White]);
        let towed = Condition::Towed { long: false };
        assert_eq!(ahead(bulk, towed, 3.0), [Green, Red]);
        let helpless = Condition::NotUnderCommand;
        assert_eq!(ahead(bulk, helpless, 0.0), [Red, Red]);
        assert_eq!(ahead(bulk, helpless, 2.0), [Red, Red, Green, Red]);
        let restricted = Condition::RestrictedManoeuvrability;
        assert_eq!(ahead(bulk, restricted, 0.0), [Red, White, Red]);
        assert_eq!(
            ahead(bulk, restricted, 4.0),
            [White, Red, White, Red, White, Green, Red]
        );
        assert_eq!(
            ahead(bulk, Condition::ConstrainedByDraught, 4.0),
            [White, Red, Red, Red, White, Green, Red]
        );
        assert_eq!(ahead(bulk, Condition::AtAnchor, 0.0), [White, White]);
        assert_eq!(ahead(tug, Condition::AtAnchor, 0.0), [White]);
        assert_eq!(
            ahead(bulk, Condition::Aground, 0.0),
            [Red, Red, White, White]
        );
    }

    #[test]
    fn each_condition_has_its_shapes() {
        use ShapeKind::*;
        let shapes = |condition| {
            let shapes = VesselKind::Bulk.rig().shapes(condition);
            assert!(shapes.windows(2).all(|p| p[0].place[2] > p[1].place[2]));
            shapes.iter().map(|s| s.kind).collect::<Vec<_>>()
        };
        assert_eq!(shapes(Condition::UnderWay), []);
        assert_eq!(shapes(Condition::Trawling), [ConeDown, ConeUp]);
        assert_eq!(shapes(Condition::Towing { long: false }), []);
        assert_eq!(shapes(Condition::Towing { long: true }), [Diamond]);
        assert_eq!(shapes(Condition::NotUnderCommand), [Ball, Ball]);
        assert_eq!(
            shapes(Condition::RestrictedManoeuvrability),
            [Ball, Diamond, Ball]
        );
        assert_eq!(shapes(Condition::ConstrainedByDraught), [Cylinder]);
        assert_eq!(shapes(Condition::AtAnchor), [Ball]);
        assert_eq!(shapes(Condition::Aground), [Ball, Ball, Ball]);
    }

    #[test]
    fn lights_are_placed_as_annex_one_requires() {
        for kind in VesselKind::ALL {
            let rig = kind.rig();
            let above_deck = |place: Place| place[2] - rig.deck;
            // The annex does not limit the height on short vessels.
            if rig.length < 20.0 {
                continue;
            }
            let least = rig.beam.clamp(6.0, 12.0);
            assert!(above_deck(rig.fore) >= least, "{kind:?}");
            assert!(
                above_deck(rig.side) <= 0.75 * above_deck(rig.fore),
                "{kind:?}"
            );
            assert!(rig.side[1] <= rig.fore[1] || rig.main.is_none(), "{kind:?}");
            if let Some(main) = rig.main {
                assert!(main[2] >= rig.fore[2] + 4.5, "{kind:?}");
                let apart = rig.fore[1] - main[1];
                assert!(apart >= (rig.length / 2.0).min(100.0), "{kind:?}: {apart}");
                let from_bow = rig.length / 2.0 - rig.fore[1];
                assert!(from_bow <= rig.length / 4.0, "{kind:?}");
                assert!(rig.fore[2] >= rig.stern[2] + 4.5, "{kind:?}");
            } else {
                assert!(rig.fore[1] > 0.0, "{kind:?}: ahead of the middle");
            }
        }
        // Rule for the two lights of a small fishing vessel.
        let rig = VesselKind::Fishing.rig();
        let lower = rig.fore[2] - rig.spacing();
        assert!(lower - rig.side[2] >= 2.0 * rig.spacing());
    }

    #[test]
    fn lights_are_lit_at_night_and_in_fog() {
        assert!(!lights_are_on(0.2, 20.0 * NM));
        assert!(lights_are_on(-0.05, 20.0 * NM));
        assert!(lights_are_on(0.2, NM));
    }
}
