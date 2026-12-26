//! Waves raised by the wind, as a sum of simple ones.
//!
//! They follow the spectrum of Pierson and Moskowitz: the sea is as high as
//! the wind can make it. They are drawn on squares that repeat, one for each
//! band of wavelengths. The shortest are made steeper with the wind, so that
//! the sea reflects light as measured by Cox and Munk.

use std::f64::consts::TAU;

use sim::{Environment, Vec2};

/// Squares of waves, and waves on each. Same as in `waves.wgsl`.
pub const CASCADES: usize = 4;
pub const PER_CASCADE: usize = 64;
/// Points across each square. Same as in `sea.wgsl`.
pub const POINTS: u32 = 256;
/// Ages of the foam that is drawn, in seconds.
const PAST: [f64; 3] = [0.9, 2.0, 3.4];
/// Sizes of the squares in metres. They have no common multiple, or the eye
/// would see them repeat.
const SQUARES: [f64; CASCADES] = [907.0, 171.0, 33.1, 6.37];
/// Longest wave of the first square, compared with it.
const LONGEST: f64 = 0.36;
/// Shortest wave of each square, compared with it.
const SHORTEST: f64 = 1.0 / 32.0;
const GRAVITY: f64 = 9.81;
/// The sea never lies completely flat.
const LEAST_WIND: f64 = 2.5;
/// Constants of the spectrum.
const ALPHA: f64 = 0.0081;
const BETA: f64 = 0.74;
/// Wave number of the shortest ripples that catch the light.
const RIPPLES: f64 = 900.0;
/// Swell that comes from far away: height and length in metres, and
/// direction from the one of the wind.
const SWELL: [(f64, f64, f64); 3] = [(0.13, 118.0, 0.7), (0.10, 96.0, 0.9), (0.08, 141.0, 0.5)];
/// Groups of waves: length in metres, bearing and strength.
const GROUPS: [(f64, f64, f64); 4] = [
    (1370.0, 0.4, 0.15),
    (823.0, 1.9, 0.13),
    (537.0, 3.3, 0.10),
    (2110.0, 5.1, 0.12),
];

/// Mirrors `Wave` in `waves.wgsl`, which explains each value.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub struct Wave {
    pub shape: [f32; 4],
    pub slope: [f32; 4],
    pub step: [f32; 4],
    pub past_cos: [f32; 4],
    pub past_sin: [f32; 4],
}

/// The waves at some time, as seen from a place.
#[derive(Debug, Clone, PartialEq)]
pub struct Sea {
    pub waves: Vec<Wave>,
    /// Variance of the slope of all that is too short to be drawn.
    pub roughness: f64,
    /// Usual steepness of the waves that break.
    pub steepness: f64,
    /// How far the current has carried the water.
    drift: Vec2,
}

/// Number between 0 and 1 that looks random, the same for each index.
fn scatter(index: usize, step: f64) -> f64 {
    ((index as f64 + 0.5) * step + 0.37).fract()
}

/// Variance of the slope of the sea for a wind.
fn slope_variance(wind: f64) -> f64 {
    0.003 + 0.005_12 * wind.min(30.0)
}

impl Sea {
    pub fn new(environment: &Environment, time: f64) -> Self {
        let wind = environment.wind_speed.max(LEAST_WIND);
        let peak = GRAVITY / wind.powi(2) * BETA.sqrt();
        let downwind = environment.wind().bearing();
        // Part of the slope that each band of lengths should have.
        let wanted = slope_variance(environment.wind_speed) / (RIPPLES / peak).ln();
        let steeper = (wanted / (ALPHA / 2.0)).sqrt();

        let mut waves = Vec::with_capacity(CASCADES * PER_CASCADE);
        let mut variance = 0.0;
        let mut breaking = 0.0;
        let mut longest = SQUARES[0] * LONGEST;
        for (cascade, square) in SQUARES.into_iter().enumerate() {
            let shortest = square * SHORTEST;
            let width = (longest / shortest).ln() / PER_CASCADE as f64;
            for i in 0..PER_CASCADE {
                let index = cascade * PER_CASCADE + i;
                let part = (i as f64 + scatter(index, 0.618_034)) * width;
                let number = TAU / longest * part.exp();
                // Short waves run in more varied directions than long ones.
                let octaves = (number / peak).max(1.0).ln();
                let spread = 0.38 + 0.16 * octaves.min(5.0);
                let luck = |step| scatter(index, step) - 0.5;
                let aside = (luck(0.754_878) + luck(0.569_84) + luck(0.327_19)) * 1.8 * spread;
                let blown = (1.0 - (-0.6 * octaves).exp()).clamp(0.0, 1.0);
                let boost = 1.0 + (steeper - 1.0) * blown;
                let density = ALPHA / (2.0 * number.powi(2))
                    * (-BETA * (GRAVITY / (wind.powi(2) * number)).powi(2)).exp();
                let mut height = (2.0 * density * width).sqrt() * boost;
                let mut ahead = Vec2::from_bearing(downwind + aside, number);
                if let Some(&(swell, length, from)) = SWELL.get(index) {
                    height = height.max(swell);
                    if height == swell {
                        ahead = Vec2::from_bearing(downwind + from, TAU / length);
                    }
                }
                // Only whole turns fit on a square that repeats.
                let mut turns = [ahead.x, ahead.y].map(|v| (v * square / TAU).round());
                if turns == [0.0; 2] {
                    turns[0] = 1.0;
                }
                let number = turns[0].hypot(turns[1]) * TAU / square;
                let pace = (GRAVITY * number).sqrt() / TAU;
                let phase = scatter(index, 0.819_173) - pace * time;
                let slope = (height * number).powi(2) / 2.0;
                variance += slope;
                if cascade < 2 {
                    breaking += slope;
                }
                let single = |values: [f64; 4]| values.map(|v| v as f32);
                let heading = turns.map(|t| t / turns[0].hypot(turns[1]));
                let step = turns.map(|t| (t * TAU / f64::from(POINTS)).sin_cos());
                let past = PAST.map(|ago| (pace * TAU * ago).sin_cos());
                waves.push(Wave {
                    shape: single([turns[0], turns[1], height, phase.rem_euclid(1.0)]),
                    slope: single([heading[0], heading[1], height * number, 0.0]),
                    step: single([step[0].1, step[0].0, step[1].1, step[1].0]),
                    past_cos: single([past[0].1, past[1].1, past[2].1, 0.0]),
                    past_sin: single([past[0].0, past[1].0, past[2].0, 0.0]),
                });
            }
            longest = shortest;
        }
        Self {
            waves,
            roughness: (slope_variance(environment.wind_speed) - variance).max(0.002),
            steepness: breaking.sqrt(),
            drift: environment.current() * time,
        }
    }

    /// Place on each square, then its size.
    pub fn squares(&self, place: Vec2) -> [[f32; 4]; CASCADES] {
        let at = place - self.drift;
        SQUARES
            .map(|size| [at.x.rem_euclid(size), at.y.rem_euclid(size), size, 0.0].map(|v| v as f32))
    }

    /// Wave vector, phase at a place, and strength of the groups of waves.
    pub fn groups(&self, place: Vec2) -> [[f32; 4]; 4] {
        let at = place - self.drift;
        GROUPS.map(|(length, bearing, strength)| {
            let k = Vec2::from_bearing(bearing, TAU / length);
            [k.x, k.y, k.dot(at).rem_euclid(TAU), strength].map(|v| v as f32)
        })
    }

    /// Height and slopes, east and north, of the water that carries something
    /// `size` metres long. Shorter waves do not move it.
    pub fn lift(&self, place: Vec2, size: f64) -> (f64, Vec2) {
        let at = place - self.drift;
        let mut height = 0.0;
        let mut slope = Vec2::ZERO;
        for (i, wave) in self.waves[..2 * PER_CASCADE].iter().enumerate() {
            let square = SQUARES[i / PER_CASCADE];
            let [x, y, tall, phase] = wave.shape.map(f64::from);
            let k = Vec2::new(x, y) * (TAU / square);
            let kept = (-(k.length() * size / 5.0).powi(2)).exp();
            if kept < 0.01 {
                continue;
            }
            let (sin, cos) = (k.dot(at) + phase * TAU).sin_cos();
            height += tall * kept * cos;
            slope = slope - k * (tall * kept * sin);
        }
        let group: f64 = GROUPS
            .iter()
            .map(|&(length, bearing, strength)| {
                strength * Vec2::from_bearing(bearing, TAU / length).dot(at).sin()
            })
            .sum();
        (height * (1.0 + group), slope * (1.0 + group))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn windy(speed: f64) -> (Environment, Sea) {
        let environment = Environment {
            wind_speed: speed,
            wind_from: 0.0,
            ..Environment::default()
        };
        (environment, Sea::new(&environment, 0.0))
    }

    #[test]
    fn waves_are_as_high_as_the_instructor_is_told() {
        for speed in [8.0, 12.0, 17.0] {
            let (environment, sea) = windy(speed);
            let variance: f64 = sea
                .waves
                .iter()
                .map(|w| f64::from(w.shape[2]).powi(2) / 2.0)
                .sum();
            let ratio = 4.0 * variance.sqrt() / environment.wave_height();
            assert!((0.85..1.2).contains(&ratio), "{speed} m/s: {ratio}");
        }
    }

    #[test]
    fn more_wind_makes_a_rougher_sea() {
        let ((_, calm), (_, storm)) = (windy(3.0), windy(20.0));
        assert!(storm.steepness > 1.5 * calm.steepness);
        assert!(storm.roughness > calm.roughness);
    }

    #[test]
    fn waves_run_with_the_wind() {
        let (_, sea) = windy(10.0);
        let south: f32 = sea.waves.iter().map(|w| w.shape[1]).sum();
        assert!(south < 0.0, "the wind blows from the north");
    }

    #[test]
    fn small_boats_move_more_than_ships() {
        let (_, sea) = windy(14.0);
        let usual = |size: f64| {
            let places = (0..200).map(|i| Vec2::new(f64::from(i) * 37.0, 0.0));
            places.map(|p| sea.lift(p, size).0.powi(2)).sum::<f64>()
        };
        assert!(usual(12.0) > 2.0 * usual(250.0));
    }
}
