//! Unwanted echoes: waves and rain.
//!
//! Both are spread over the whole beam, so their strength grows with the
//! size of the patch of sea, or the volume of air, lit by one pulse.

use sim::geo::NM;
use sim::{Vec2, World};

use crate::echo::{Antenna, hidden_by_horizon};
use crate::receiver::Fluctuation;
use crate::scanner::RANGE_BINS;
use crate::settings::{Band, Pulse};

/// Vertical opening of the beam, as height over range, below the axis.
const BEAM_HEIGHT: f64 = 0.2;
/// Height of the clouds the rain falls from, in metres.
const CLOUD_BASE: f64 = 3000.0;
/// Clutter weaker than this part of the noise is not worth adding.
const NEGLIGIBLE: f32 = 0.05;

struct Shower {
    /// Centre from the antenna.
    centre: Vec2,
    radius: f64,
    /// Radar cross-section per cubic metre in the middle.
    reflectivity: f64,
    /// Part of the power lost over one picture element in the middle, as an
    /// exponent.
    loss: f64,
}

/// Clutter around own ship, ready to be added direction by direction.
pub(crate) struct Clutter {
    /// Mean power of the waves by range, looking upwind.
    sea: Vec<f32>,
    /// Bearing the wind comes from.
    wind_from: f64,
    showers: Vec<Shower>,
    /// Power of 1 m² spread over the width of the beam, by range.
    volume: Vec<f32>,
    bin: f64,
}

impl Clutter {
    pub fn new(world: &World, antenna: &Antenna, pulse: Pulse, bin: f64) -> Self {
        let wind = world.environment.wind_speed;
        let range = |i: usize| (i as f64 + 0.5) * bin;
        let sensitivity = 10f64.powf((antenna.band.sensitivity() + pulse.gain()) / 10.0);
        let depth = pulse.echo_length();
        // Power received from 1 m² and width of the beam, together.
        let spread = |r: f64| sensitivity / (r / NM).powi(4) * r * antenna.band.beam_width();

        let sea = (0..RANGE_BINS)
            .map(|i| {
                let r = range(i);
                if wind < 1.0 || hidden_by_horizon(antenna.height, r) > 0.0 {
                    return 0.0;
                }
                let grazing = (antenna.height / r).min(0.2);
                let area = depth;
                (spread(r) * area * sea_reflectivity(antenna.band, wind, grazing)) as f32
            })
            .collect();
        let volume = (0..RANGE_BINS)
            .map(|i| {
                let r = range(i);
                (spread(r) * depth * (r * BEAM_HEIGHT).min(CLOUD_BASE)) as f32
            })
            .collect();
        let showers = world
            .showers
            .iter()
            .map(|s| Shower {
                centre: s.position - antenna.position,
                radius: s.radius,
                reflectivity: rain_reflectivity(antenna.band, s.rate),
                loss: rain_loss(antenna.band, s.rate) * bin,
            })
            .collect();
        Self {
            sea,
            wind_from: world.environment.wind_from,
            showers,
            volume,
            bin,
        }
    }

    /// Adds the clutter seen in one direction to `signal`, and stores in
    /// `passed` the part of the power that gets through the rain.
    ///
    /// `speckle` gives the start of the random values to use, and `grain`
    /// the number of picture elements covered by each of them.
    pub fn add(
        &self,
        bearing: f64,
        fluctuation: &Fluctuation,
        speckle: u64,
        grain: usize,
        signal: &mut [f32],
        passed: &mut [f32],
    ) {
        passed.fill(1.0);
        // Waves show their steep side upwind, and little across the wind.
        let along = (bearing - self.wind_from).cos();
        let facing = (0.15 + 0.6 * along * along + 0.25 * along.max(0.0)) as f32;
        for (power, sea) in signal.iter_mut().zip(&self.sea) {
            *power += sea * facing;
        }
        for shower in &self.showers {
            self.add_rain(shower, bearing, signal, passed);
        }
        let grains = fluctuation.run(speckle, signal.len().div_ceil(grain));
        for (powers, value) in signal.chunks_mut(grain).zip(grains) {
            for power in powers {
                *power = if *power < NEGLIGIBLE {
                    0.0
                } else {
                    *power * value
                };
            }
        }
    }

    /// Clutter power at a place given from the antenna, and the part of an
    /// echo that comes back from there through the rain.
    pub fn at(&self, place: Vec2, fluctuation: &Fluctuation, speckle: u64) -> (f64, f64) {
        let mut signal = [0f32; RANGE_BINS];
        let mut passed = [1f32; RANGE_BINS];
        let bearing = place.bearing();
        self.add(bearing, fluctuation, speckle, 1, &mut signal, &mut passed);
        let bin = ((place.length() / self.bin) as usize).min(RANGE_BINS - 1);
        (signal[bin].into(), passed[bin].into())
    }

    fn add_rain(&self, shower: &Shower, bearing: f64, signal: &mut [f32], passed: &mut [f32]) {
        let along = shower.centre.dot(Vec2::from_bearing(bearing, 1.0));
        let across = shower.centre.dot(shower.centre) - along * along;
        let half = shower.radius * shower.radius - across;
        if half <= 0.0 || along + half.sqrt() <= 0.0 {
            return;
        }
        let half = half.sqrt();
        let first = ((along - half).max(0.0) / self.bin) as usize;
        let last = (((along + half) / self.bin) as usize).min(signal.len());
        let mut lost = 0.0;
        for i in first..last {
            let r = (i as f64 + 0.5) * self.bin;
            let distance = across + (r - along) * (r - along);
            // Heaviest in the middle, fading out towards the edge.
            let density = (1.0 - distance / (shower.radius * shower.radius)).max(0.0);
            signal[i] += self.volume[i] * passed[i] * (shower.reflectivity * density) as f32;
            lost += shower.loss * density;
            passed[i] *= (-lost).exp() as f32;
        }
        let rest = (-lost).exp() as f32;
        for part in passed.iter_mut().skip(last) {
            *part *= rest;
        }
    }
}

/// Radar cross-section of one square metre of sea, looking upwind.
///
/// Follows the shape of the usual empirical tables: about 26 dB more for ten
/// times the wind, proportional to the grazing angle, and falling much faster
/// once the waves hide each other.
fn sea_reflectivity(band: Band, wind: f64, grazing: f64) -> f64 {
    let wave_height = 0.0214 * wind * wind;
    let critical = band.wavelength() / (2.0 * std::f64::consts::PI * wave_height.max(0.05));
    let lit = (grazing / critical).powi(4);
    let band_offset = match band {
        Band::X => 0.0,
        Band::S => -10.0,
    };
    let decibels = -36.0 + band_offset + 26.0 * (wind / 10.0).log10();
    10f64.powf(decibels / 10.0) * (grazing.to_degrees()) * lit / (1.0 + lit)
}

/// Radar cross-section of one cubic metre of rain, in millimetres per hour.
fn rain_reflectivity(band: Band, rate: f64) -> f64 {
    // Rayleigh scattering grows with the fourth power of the frequency.
    let gigahertz = 0.3 / band.wavelength();
    // Drops fill the beam and stay from one pulse to the next, which the
    // receiver adds up: worth about 6 dB.
    4.0 * 6e-14 * rate.powf(1.6) * gigahertz.powi(4)
}

/// Power lost in rain over one metre, both ways, as an exponent.
fn rain_loss(band: Band, rate: f64) -> f64 {
    let decibels_per_km = match band {
        Band::X => 0.012 * rate.powf(1.18),
        Band::S => 0.0005 * rate,
    };
    2.0 * decibels_per_km / 1000.0 * std::f64::consts::LN_10 / 10.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sea_clutter_grows_with_the_wind_and_shrinks_on_s_band() {
        let grazing = 1f64.to_radians();
        let level = |band, wind| 10.0 * sea_reflectivity(band, wind, grazing).log10();
        assert!(level(Band::X, 15.0) > level(Band::X, 8.0) + 6.0);
        assert!(level(Band::S, 10.0) < level(Band::X, 10.0) - 6.0);
        // Tables give about -36 dB at one degree in a strong breeze.
        assert!((level(Band::X, 10.0) + 36.0).abs() < 2.0);
    }

    #[test]
    fn rain_mostly_shows_on_x_band() {
        let ratio = rain_reflectivity(Band::X, 10.0) / rain_reflectivity(Band::S, 10.0);
        assert!((10.0 * ratio.log10() - 19.8).abs() < 0.5);
        assert!(rain_loss(Band::X, 25.0) > 10.0 * rain_loss(Band::S, 25.0));
    }
}
