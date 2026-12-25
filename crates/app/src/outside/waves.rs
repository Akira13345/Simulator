//! Waves raised by the wind, as a sum of simple ones.
//!
//! The spectrum starts at the longest waves the wind can raise and gives the
//! same steepness to each band of lengths. The total steepness follows what
//! is measured from the reflection of the sun at sea.

use std::f64::consts::TAU;

use sim::{Environment, Vec2};

pub const WAVES: usize = 28;
const GRAVITY: f64 = 9.81;
/// Shortest waves drawn one by one, in metres; the others are only roughness.
const SHORTEST: f64 = 0.7;
/// Waves of the open sea never lie completely flat.
const LEAST_WIND: f64 = 2.5;
/// Wave number of the shortest ripples that catch the light.
const RIPPLES: f64 = 900.0;

/// The waves as seen from a place: wave vector, slope and phase.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Sea {
    pub waves: [[f32; 4]; WAVES],
    /// Variance of the slope of all that is too short to be drawn.
    pub roughness: f32,
}

/// Number between 0 and 1 that looks random, the same for each index.
fn scatter(index: usize, step: f64) -> f64 {
    (index as f64 * step + 0.37).fract()
}

impl Sea {
    pub fn new(environment: &Environment, place: Vec2, time: f64) -> Self {
        let wind = environment.wind_speed.max(LEAST_WIND);
        let slope_variance = 0.003 + 0.005_12 * environment.wind_speed.min(30.0);
        let first = (0.77 * GRAVITY / wind.powi(2)).ln();
        let last = (TAU / SHORTEST).ln();
        let drawn = slope_variance * (last - first) / (RIPPLES.ln() - first);
        let slope = (2.0 * drawn / WAVES as f64).sqrt();
        let downwind = environment.wind().bearing();
        let drift = environment.current() * time;
        let waves = std::array::from_fn(|i| {
            let part = (i as f64 + scatter(i, 0.618_034)) / WAVES as f64;
            let number = (first + (last - first) * part).exp();
            // Short waves run in more varied directions than long ones.
            let spread = 0.35 + 0.75 * part;
            let aside = (2.0 * scatter(i, 0.754_878) - 1.0) * spread;
            let k = Vec2::from_bearing(downwind + aside, number);
            let phase = k.dot(place + -drift) - (GRAVITY * number).sqrt() * time
                + TAU * scatter(i, 0.569_84);
            [k.x, k.y, slope, phase.rem_euclid(TAU)].map(|v| v as f32)
        });
        Self {
            waves,
            roughness: (slope_variance - drawn) as f32,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn windy(speed: f64) -> Sea {
        let environment = Environment {
            wind_speed: speed,
            wind_from: 0.0,
            ..Environment::default()
        };
        Sea::new(&environment, Vec2::ZERO, 0.0)
    }

    #[test]
    fn more_wind_raises_longer_and_steeper_waves() {
        let (calm, storm) = (windy(3.0), windy(20.0));
        let longest = |sea: &Sea| TAU as f32 / sea.waves[0][0].hypot(sea.waves[0][1]);
        assert!(longest(&storm) > 10.0 * longest(&calm));
        assert!(storm.waves[0][2] > 1.5 * calm.waves[0][2]);
        assert!(storm.roughness > calm.roughness);
    }

    #[test]
    fn waves_run_with_the_wind() {
        let south: f32 = windy(10.0).waves.iter().map(|w| w[1]).sum();
        assert!(south < 0.0, "the wind blows from the north");
    }
}
