//! Buoys and lighthouses, with the rhythm of their lights (IALA region A).

use crate::geo::{NM, Vec2};
use crate::signals::{Colour, Light, Sector};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MarkKind {
    /// Lateral marks, on the side they have when coming from the sea.
    Port,
    Starboard,
    /// Cardinal marks: the safe water lies on that side of them.
    North,
    East,
    South,
    West,
    IsolatedDanger,
    SafeWater,
    Special,
    LightVessel,
    Lighthouse,
    /// Light on a post or at the end of a breakwater.
    Beacon,
}

impl MarkKind {
    pub const ALL: [Self; 12] = [
        Self::Port,
        Self::Starboard,
        Self::North,
        Self::East,
        Self::South,
        Self::West,
        Self::IsolatedDanger,
        Self::SafeWater,
        Self::Special,
        Self::LightVessel,
        Self::Lighthouse,
        Self::Beacon,
    ];

    fn named(name: &str) -> Option<Self> {
        Some(match name {
            "port" => Self::Port,
            "starboard" => Self::Starboard,
            "north" => Self::North,
            "east" => Self::East,
            "south" => Self::South,
            "west" => Self::West,
            "danger" => Self::IsolatedDanger,
            "safe" => Self::SafeWater,
            "special" => Self::Special,
            "vessel" => Self::LightVessel,
            "lighthouse" => Self::Lighthouse,
            "pole" => Self::Beacon,
            _ => return None,
        })
    }

    /// Range of her light when the data does not give it, in nautical miles.
    fn usual_range(self) -> f64 {
        match self {
            Self::LightVessel | Self::Lighthouse => 15.0,
            _ => 4.0,
        }
    }

    /// Whether it floats, unlike lighthouses and posts.
    pub fn floats(self) -> bool {
        !matches!(self, Self::Lighthouse | Self::Beacon)
    }

    /// Colour the light must have, when the system leaves no choice.
    fn colour(self) -> Option<Colour> {
        match self {
            Self::Port => Some(Colour::Red),
            Self::Starboard => Some(Colour::Green),
            Self::Special => Some(Colour::Yellow),
            Self::LightVessel | Self::Lighthouse | Self::Beacon => None,
            _ => Some(Colour::White),
        }
    }
}

/// When a light shines.
#[derive(Debug, Clone, PartialEq)]
pub struct Rhythm {
    /// Lit intervals of one period: start and end, in seconds.
    lit: Vec<(f64, f64)>,
    period: f64,
}

impl Rhythm {
    pub fn is_lit(&self, time: f64) -> bool {
        let time = time.rem_euclid(self.period);
        self.lit.iter().any(|&(on, off)| (on..off).contains(&time))
    }

    /// Reads the abbreviations of charts: `Fl`, `2+1` and 15 seconds.
    fn read(character: &str, group: &str, period: Option<f64>) -> Option<Self> {
        let groups: Vec<u32> = group.split('+').filter_map(|n| n.parse().ok()).collect();
        let count: u32 = groups.iter().sum();
        let (character, long) = match character.strip_suffix("+LFl") {
            Some(rest) => (rest, true),
            None => (character, false),
        };
        // Quick lights follow each other every second, or twice as fast.
        let quick = |pace: f64, flash: f64, usual: f64| {
            if count == 0 {
                return Self {
                    lit: vec![(0.0, flash)],
                    period: pace,
                };
            }
            let flash_at = |i: u32| (f64::from(i) * pace, f64::from(i) * pace + flash);
            let mut lit: Vec<_> = (0..count).map(flash_at).collect();
            let end = f64::from(count) * pace;
            if long {
                lit.push((end, end + 2.0));
            }
            let least = end + if long { 3.0 } else { pace };
            Self {
                lit,
                period: period.unwrap_or(usual).max(least),
            }
        };
        let slow = match count {
            0 | 3 => 10.0,
            _ => 15.0,
        };
        Some(match character {
            "F" => Self {
                lit: vec![(0.0, 1.0)],
                period: 1.0,
            },
            "Q" => quick(1.0, 0.35, slow),
            "VQ" => quick(0.5, 0.2, if count == 3 { 5.0 } else { 10.0 }),
            "Iso" => {
                let period = period.unwrap_or(4.0);
                Self {
                    lit: vec![(0.0, period / 2.0)],
                    period,
                }
            }
            "LFl" => Self {
                lit: vec![(0.0, 2.0)],
                period: period.unwrap_or(10.0).max(4.0),
            },
            "Oc" => {
                let (count, period) = (count.max(1), period.unwrap_or(10.0));
                // Dark for one second at a time, at the end of the period.
                let mut lit = vec![(0.0, period - f64::from(2 * count - 1))];
                for i in 1..count {
                    let on = period - f64::from(2 * (count - i));
                    lit.push((on, on + 1.0));
                }
                Self { lit, period }
            }
            "Fl" => {
                let groups = if groups.is_empty() { vec![1] } else { groups };
                let period = period.unwrap_or(5.0);
                // Room for the flashes, and longer pauses between the groups.
                let gaps = f64::from(count.max(1)) + 1.5 * groups.len() as f64;
                let pace = (period / gaps).min(2.0);
                let flash = (pace * 0.35).min(0.6);
                let mut lit = Vec::new();
                let mut at = 0.0;
                for flashes in groups {
                    for _ in 0..flashes {
                        lit.push((at, at + flash));
                        at += pace;
                    }
                    at += 1.5 * pace;
                }
                Self { lit, period }
            }
            _ => return None,
        })
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct MarkLight {
    pub colour: Colour,
    pub rhythm: Rhythm,
    /// Nominal range in metres.
    pub range: f64,
    /// Above the sea, in metres.
    pub height: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Mark {
    pub kind: MarkKind,
    pub position: Vec2,
    pub name: String,
    pub light: Option<MarkLight>,
    /// Letter drawn on radar screens by the beacon that answers them.
    pub racon: Option<char>,
}

impl Mark {
    /// Reads a line written by `extract_area.py`, without its position.
    pub(crate) fn read(position: Vec2, text: &str) -> Option<Self> {
        let fields: Vec<&str> = text.splitn(9, ' ').collect();
        let [
            kind,
            character,
            group,
            period,
            colour,
            range,
            height,
            racon,
            name,
        ] = fields[..]
        else {
            return None;
        };
        let kind = MarkKind::named(kind)?;
        let number = |text: &str| text.parse::<f64>().ok().filter(|n| *n > 0.0);
        let colour = kind.colour().unwrap_or(match colour {
            "red" => Colour::Red,
            "green" => Colour::Green,
            "yellow" | "amber" => Colour::Yellow,
            _ => Colour::White,
        });
        let light = Rhythm::read(character, group, number(period)).map(|rhythm| MarkLight {
            colour,
            rhythm,
            range: number(range).unwrap_or(kind.usual_range()) * NM,
            height: number(height).unwrap_or(if kind.floats() { 5.0 } else { 10.0 }),
        });
        Some(Self {
            kind,
            position,
            name: if name == "-" { "" } else { name }.to_owned(),
            light,
            racon: racon.chars().next().filter(char::is_ascii_uppercase),
        })
    }

    /// Light shown at a time, if she shines then. The marks do not flash
    /// together.
    pub fn light_at(&self, time: f64) -> Option<Light> {
        let light = self.light.as_ref()?;
        let own_time = time + (self.position.x + 3.0 * self.position.y).rem_euclid(60.0);
        light.rhythm.is_lit(own_time).then_some(Light {
            place: [0.0, 0.0, light.height],
            colour: light.colour,
            sector: Sector::AllRound,
            range: light.range,
        })
    }

    /// Length, beam and height above the water, in metres.
    pub fn dimensions(&self) -> [f64; 3] {
        match self.kind {
            MarkKind::LightVessel => [30.0, 7.0, 12.0],
            MarkKind::Lighthouse => [7.0, 7.0, 20.0],
            MarkKind::Beacon => [2.0, 2.0, 8.0],
            _ => [3.0, 3.0, 5.0],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::AreaKind;

    /// Start of each flash during a time.
    fn flashes(rhythm: &Rhythm, seconds: u32) -> Vec<f64> {
        let lit = |i: u32| rhythm.is_lit(f64::from(i) * 0.05 - 0.05 + 1e-6);
        (1..=seconds * 20)
            .filter(|&i| lit(i) && !lit(i - 1))
            .map(|i| f64::from(i - 1) * 0.05)
            .collect()
    }

    fn rhythm(character: &str, group: &str, period: f64) -> Rhythm {
        Rhythm::read(character, group, Some(period)).expect("a known character")
    }

    #[test]
    fn cardinal_marks_count_like_a_clock() {
        assert_eq!(flashes(&rhythm("Q", "3", 10.0), 10).len(), 3);
        assert_eq!(flashes(&rhythm("Q", "9", 15.0), 15).len(), 9);
        let south = rhythm("Q+LFl", "6", 15.0);
        assert_eq!(flashes(&south, 15).len(), 7);
        assert!(south.is_lit(6.1) && south.is_lit(7.9) && !south.is_lit(8.1));
        let quick = Rhythm::read("VQ", "-", None).expect("known");
        assert_eq!(flashes(&quick, 10).len(), 20);
    }

    #[test]
    fn groups_are_separated() {
        let boulogne = flashes(&rhythm("Fl", "2+1", 15.0), 15);
        assert_eq!(boulogne.len(), 3);
        assert!(boulogne[2] - boulogne[1] > 2.0 * (boulogne[1] - boulogne[0]));
        let occulting = rhythm("Oc", "2", 6.0);
        assert!(occulting.is_lit(1.0) && !occulting.is_lit(3.5));
        assert!(occulting.is_lit(4.5) && !occulting.is_lit(5.5));
    }

    #[test]
    fn marks_of_the_strait_follow_the_system() {
        let marks = &AreaKind::DoverStrait.area().marks;
        assert!(marks.len() > 200, "{}", marks.len());
        for kind in MarkKind::ALL {
            assert!(marks.iter().any(|m| m.kind == kind), "{kind:?}");
        }
        for mark in marks {
            let colour = mark.light.as_ref().map(|l| l.colour);
            if let (Some(due), Some(colour)) = (mark.kind.colour(), colour) {
                assert_eq!(colour, due, "{}", mark.name);
            }
        }
        let varne = marks.iter().find(|m| m.name == "Varne").expect("Varne");
        assert_eq!(varne.kind, MarkKind::LightVessel);
        assert_eq!(varne.racon, Some('T'));
        let lit = (0..500).filter(|&i| varne.light_at(f64::from(i) * 0.1).is_some());
        assert!((30..90).contains(&lit.count()), "one flash every 5 s");
    }
}
