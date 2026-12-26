//! Echoes of the land, and what it hides.
//!
//! Along each direction the ground is lit wherever it rises above everything
//! closer to the antenna. Cliffs give strong echoes, beaches hardly any, and
//! nothing comes back from behind a hill.

use std::ops::Range;

use sim::{Area, Vec2};

use crate::echo::{Antenna, received};
use crate::scanner::{RANGE_BINS, SPOKES, beam_pattern, spoke_bearing};
use crate::settings::Pulse;

/// Radar cross-section per square metre of ground facing the antenna.
const REFLECTIVITY: f64 = 0.12;
/// Fields and roofs seen at a grazing angle, per metre of ground.
const GRAZING: f64 = 0.0006;
/// Shortest step along a direction, in metres.
const SHORTEST_STEP: f64 = 12.0;
/// Twice the radius of the Earth, enlarged because the air bends the waves.
const TWICE_EARTH: f64 = 2.0 * 8.49e6;
/// Directions on each side that the beam still lights.
const SPILL: u64 = 8;
/// Closer than this, the echo is lost in the transmission.
const BLIND_RANGE: f64 = 30.0;
/// Size of the patches of ground that shine more or less, in metres.
const PATCH: f64 = 90.0;

/// Land echoes in consecutive directions, before the width of the beam.
pub(crate) struct Land {
    first: u64,
    rows: Vec<f32>,
    weights: [f32; SPILL as usize + 1],
}

impl Land {
    /// Looks at the ground in the directions needed to paint `spokes`. None
    /// when there is no land in sight.
    pub fn new(
        area: &Area,
        antenna: &Antenna,
        spokes: Range<u64>,
        (bin, pulse, spot): (f64, Pulse, f64),
    ) -> Option<Self> {
        let reach = bin * RANGE_BINS as f64;
        if !area.is_near_land(antenna.position, reach) {
            return None;
        }
        let first = spokes.start + SPOKES as u64 - SPILL;
        let count = (spokes.end - spokes.start + 2 * SPILL) as usize;
        let gain = 10f64.powf(pulse.gain() / 10.0);
        let spread = (pulse.echo_length().max(spot) / bin).ceil() as usize;
        let mut rows = vec![0f32; count * RANGE_BINS];
        for (number, row) in (first..).zip(rows.chunks_mut(RANGE_BINS)) {
            light_up(area, antenna, spoke_bearing(number), bin, gain, row);
            smear(row, spread);
        }
        let beam = antenna.band.beam_width() as f32;
        let angle = std::f32::consts::TAU / SPOKES as f32;
        let mut weights = [0.0; SPILL as usize + 1];
        for (i, weight) in weights.iter_mut().enumerate() {
            *weight = beam_pattern(i as f32 * angle, beam);
        }
        let total = weights[0] + 2.0 * weights[1..].iter().sum::<f32>();
        weights = weights.map(|w| w / total);
        Some(Self {
            first,
            rows,
            weights,
        })
    }

    /// Adds what the beam receives in a direction. `sparkle` changes the
    /// strength of each group of `grain` picture elements.
    pub fn add(
        &self,
        number: u64,
        passed: &[f32],
        sparkle: impl Iterator<Item = f32>,
        grain: usize,
        power: &mut [f32],
    ) {
        let middle = (number + SPOKES as u64 - self.first) as usize;
        let mut sum = [0f32; RANGE_BINS];
        for (i, &weight) in self.weights.iter().enumerate() {
            if weight < 1e-4 {
                continue;
            }
            let sides = if i == 0 {
                &[middle][..]
            } else {
                &[middle - i, middle + i]
            };
            for &side in sides {
                let row = &self.rows[side * RANGE_BINS..][..RANGE_BINS];
                for (sum, value) in sum.iter_mut().zip(row) {
                    *sum += value * weight;
                }
            }
        }
        let grains = power.chunks_mut(grain).zip(sum.chunks(grain));
        for (((power, sum), passed), sparkle) in grains.zip(passed.chunks(grain)).zip(sparkle) {
            // Many reflectors together change less than a single one.
            let sparkle = 0.4 + 0.6 * sparkle;
            for ((p, s), through) in power.iter_mut().zip(sum).zip(passed) {
                *p += s * through * sparkle;
            }
        }
    }
}

/// Height of the line of sight above the ground at a distance.
fn drop(range: f64) -> f64 {
    range * range / TWICE_EARTH
}

/// Power that comes back from the ground along one direction.
fn light_up(area: &Area, antenna: &Antenna, bearing: f64, bin: f64, gain: f64, row: &mut [f32]) {
    let along = Vec2::from_bearing(bearing, 1.0);
    let step = bin.max(SHORTEST_STEP);
    let count = (bin * row.len() as f64 / step) as usize;
    let horizon = (TWICE_EARTH * antenna.height).sqrt();
    // Highest slope met so far, from the antenna.
    let mut skyline = f64::NEG_INFINITY;
    for i in 0..count {
        let range = (i as f64 + 0.5) * step;
        let place = antenna.position + along * range;
        let height = area.height(place);
        if height <= 0.0 || range < BLIND_RANGE {
            continue;
        }
        let slope = (height - drop(range) - antenna.height) / range;
        // The first shore rises from the sea, or from the horizon.
        let water = range.min(horizon);
        let foot = (-drop(water) - antenna.height) / water;
        let lit = (slope - skyline.max(foot)).max(0.0) * range;
        if slope < skyline {
            continue;
        }
        skyline = slope;
        let width = range * antenna.band.beam_width();
        let area_lit = lit * REFLECTIVITY + step * GRAZING;
        let section = width * area_lit * shine(place);
        let power = received(antenna, range, height.max(4.0), section) * gain;
        let from = (i as f64 * step / bin) as usize;
        let to = (((i + 1) as f64 * step / bin).ceil() as usize).min(row.len());
        // Long steps over short picture elements share the power out.
        let part = (power / (step / bin).max(1.0)) as f32;
        for p in &mut row[from..to] {
            *p += part;
        }
    }
}

/// How bright a patch of ground is, the same at each turn.
fn shine(place: Vec2) -> f64 {
    let (x, y) = ((place.x / PATCH).floor(), (place.y / PATCH).floor());
    let hash = (x as i64 as u64)
        .wrapping_mul(0x9E37_79B9_7F4A_7C15)
        .wrapping_add((y as i64 as u64).wrapping_mul(0xC2B2_AE3D_27D4_EB4F));
    let hash = (hash ^ (hash >> 29)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    let random = (hash >> 40) as f64 / (1u64 << 24) as f64;
    0.15 + 3.0 * random * random * random
}

/// Each echo lasts as long as the pulse.
fn smear(row: &mut [f32], length: usize) {
    if length < 2 {
        return;
    }
    let original = row.to_vec();
    let mut sum = 0f64;
    for (i, value) in row.iter_mut().enumerate() {
        sum += f64::from(original[i]);
        if i >= length {
            sum -= f64::from(original[i - length]);
        }
        *value = sum.max(0.0) as f32;
    }
}

/// Height hidden by the land in front of something at `place`, in metres.
pub(crate) fn hidden_by_land(area: &Area, antenna: &Antenna, place: Vec2) -> f64 {
    let line = place - antenna.position;
    let range = line.length();
    let count = (range / 40.0) as usize;
    let mut skyline = f64::NEG_INFINITY;
    // What stands right behind the target does not hide it.
    for i in 1..count.saturating_sub(1) {
        let part = i as f64 / count as f64;
        let height = area.height(antenna.position + line * part);
        if height > 0.0 {
            let away = range * part;
            skyline = skyline.max((height - drop(away) - antenna.height) / away);
        }
    }
    if skyline == f64::NEG_INFINITY {
        return 0.0;
    }
    (antenna.height + skyline * range + drop(range)).max(0.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::Band;
    use sim::AreaKind;
    use sim::geo::{LatLon, NM};

    fn antenna(lat: f64, lon: f64) -> (&'static Area, Antenna) {
        let area = AreaKind::DoverStrait.area();
        let antenna = Antenna {
            position: area.frame.to_local(LatLon { lat, lon }),
            height: 40.0,
            band: Band::X,
        };
        (area, antenna)
    }

    /// Strongest echo in a direction, and its range in nautical miles.
    fn strongest(lat: f64, lon: f64, bearing: f64) -> (f32, f64) {
        let (area, antenna) = antenna(lat, lon);
        let bin = 30.0;
        let mut row = vec![0.0; RANGE_BINS];
        light_up(area, &antenna, bearing.to_radians(), bin, 1.0, &mut row);
        let (i, power) = row
            .iter()
            .enumerate()
            .max_by(|a, b| a.1.total_cmp(b.1))
            .expect("the row is not empty");
        (*power, i as f64 * bin / NM)
    }

    #[test]
    fn cliffs_echo_more_than_beaches() {
        // Five miles off each time: Dover, then the dunes east of Calais.
        let (cliff, at) = strongest(51.09, 1.45, 315.0);
        assert!((2.0..7.0).contains(&at), "{at}");
        let (beach, _) = strongest(51.07, 2.0, 180.0);
        assert!(cliff > 10.0 * beach, "{cliff} {beach}");
        assert!(beach > 0.05, "{beach}");
        assert_eq!(strongest(51.0, 1.5, 45.0).0, 0.0, "open sea");
    }

    #[test]
    fn a_cape_hides_what_is_behind_it() {
        // From Wissant bay, Cap Gris-Nez hides Boulogne roads.
        let (area, antenna) = antenna(50.93, 1.62);
        let place = |lat, lon| area.frame.to_local(LatLon { lat, lon });
        assert!(hidden_by_land(area, &antenna, place(50.80, 1.57)) > 30.0);
        assert_eq!(hidden_by_land(area, &antenna, place(50.95, 1.40)), 0.0);
    }

    #[test]
    fn far_land_appears_from_the_top() {
        // Dover cliffs from the French side, 18 miles away: still in sight.
        assert!(strongest(50.95, 1.65, 312.0).0 > 0.0);
    }
}
