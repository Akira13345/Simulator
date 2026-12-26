//! Radar beacons: marks that answer with a letter in Morse code, drawn on the
//! screen from their own echo outwards.

use sim::geo::{NM, wrap_pi};
use sim::{Area, Vec2};

use crate::echo::{Antenna, hidden_by_horizon};
use crate::land::hidden_by_land;

/// Range of the answer in clear air, in metres.
const REACH: f64 = 12.0 * NM;
/// Length of a dot on the screen, in metres. A dash is three times longer.
const DOT: f64 = 260.0;
/// The beacon answers this many seconds a minute, to leave the echoes visible
/// the rest of the time.
const ON: f64 = 25.0;
/// Part of the beam that wakes the beacon.
const WIDTH: f64 = 0.7;
const POWER: f32 = 60.0;

/// Answer to the radar of own ship.
pub(crate) struct Racon {
    bearing: f64,
    /// Start and end of the dots and dashes, in metres from the antenna.
    code: Vec<(f64, f64)>,
}

fn morse(letter: char) -> &'static str {
    match letter {
        'A' => ".-",
        'B' => "-...",
        'C' => "-.-.",
        'D' => "-..",
        'G' => "--.",
        'K' => "-.-",
        'M' => "--",
        'N' => "-.",
        'O' => "---",
        'Q' => "--.-",
        'X' => "-..-",
        'Y' => "-.--",
        'Z' => "--..",
        // By far the most common.
        _ => "-",
    }
}

/// Beacons that answer at a time.
pub(crate) fn racons(area: &Area, antenna: &Antenna, time: f64) -> Vec<Racon> {
    let marks = area.marks.iter().enumerate();
    marks
        .filter_map(|(i, mark)| {
            let letter = mark.racon?;
            let line: Vec2 = mark.position - antenna.position;
            let range = line.length();
            let is_on = (time + 17.0 * i as f64).rem_euclid(60.0) < ON;
            let height = mark.dimensions()[2];
            let hidden = || {
                hidden_by_horizon(antenna.height, range)
                    + hidden_by_land(area, antenna, mark.position)
            };
            if !is_on || range > REACH || hidden() > height {
                return None;
            }
            let mut at = range + 120.0;
            let sign = |sign: char| {
                let from = at;
                let length = if sign == '-' { 3.0 * DOT } else { DOT };
                at += length + DOT;
                (from, from + length)
            };
            Some(Racon {
                bearing: line.bearing(),
                code: morse(letter).chars().map(sign).collect(),
            })
        })
        .collect()
}

impl Racon {
    /// Adds the answer received in a direction to picture elements of `bin`
    /// metres.
    pub fn add(&self, bearing: f64, beam: f64, bin: f64, power: &mut [f32]) {
        if wrap_pi(bearing - self.bearing).abs() > beam * WIDTH {
            return;
        }
        for &(from, to) in &self.code {
            let last = ((to / bin) as usize).min(power.len());
            let first = ((from / bin) as usize).min(last);
            for p in &mut power[first..last] {
                *p += POWER;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::Band;
    use sim::AreaKind;

    #[test]
    fn a_light_vessel_answers_with_her_letter() {
        let area = AreaKind::DoverStrait.area();
        let varne = area.marks.iter().find(|m| m.name == "Varne");
        let varne = varne.expect("Varne").position;
        let antenna = Antenna {
            position: varne - Vec2::new(0.0, 5.0 * NM),
            height: 40.0,
            band: Band::X,
        };
        let north = |time: f64| {
            let mut power = [0f32; 1000];
            for racon in racons(area, &antenna, time) {
                racon.add(0.0, 0.02, 20.0, &mut power);
            }
            power.iter().filter(|p| **p > 0.0).count()
        };
        let lengths: Vec<usize> = (0..12).map(|i| north(f64::from(i) * 5.0)).collect();
        let dash = (3.0 * DOT / 20.0) as usize;
        assert!(lengths.iter().any(|l| l.abs_diff(dash) < 3), "{lengths:?}");
        assert!(lengths.contains(&0), "silent some of the time");
    }
}
