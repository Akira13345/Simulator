//! Receiver: noise, clutter controls and conversion into brightness.

use sim::geo::NM;

use crate::settings::{AntiClutter, Settings};

/// Size of the tables of random powers; a power of two.
const TABLE: usize = 1 << 16;
/// Pulses averaged for one picture element; more give a steadier noise.
const PULSES: u32 = 4;
/// Detection threshold above the mean noise at half gain, in dB.
const HALF_GAIN_THRESHOLD: f32 = 4.8;
/// Threshold change over the whole travel of the gain control, in dB.
const GAIN_TRAVEL: f32 = 50.0;
/// Power above the threshold that saturates the picture, in dB.
const DYNAMIC_RANGE: f32 = 25.0;
/// Range up to which the sea control works at its highest setting.
const SEA_REACH: f64 = 20.0 * NM;
/// Picture elements used by the rain control to measure the level just
/// before each point.
const RAIN_WINDOW: usize = 40;
/// Same for the automatic control, on each side of the point.
const AUTO_WINDOW: usize = 60;

/// Small and fast random generator (xorshift64*).
#[derive(Debug, Clone)]
pub(crate) struct Random(u64);

impl Random {
    pub fn new(seed: u64) -> Self {
        Self(seed | 1)
    }

    pub fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }

    /// Uniform number in `0..1`.
    fn unit(&mut self) -> f64 {
        (self.next() >> 11) as f64 / (1u64 << 53) as f64
    }

    /// Random number of mean zero and standard deviation one.
    pub fn normal(&mut self) -> f64 {
        (0..12).map(|_| self.unit()).sum::<f64>() - 6.0
    }

    /// Random power of mean one, averaged over a few pulses.
    fn power(&mut self) -> f64 {
        let sum: f64 = (0..PULSES).map(|_| -(1.0 - self.unit()).ln()).sum();
        sum / f64::from(PULSES)
    }
}

/// Precomputed random powers of mean one.
#[derive(Debug, Clone)]
pub(crate) struct Fluctuation(Vec<f32>);

impl Fluctuation {
    /// Steady values, for the noise and for ships.
    pub fn smooth(random: &mut Random) -> Self {
        Self((0..TABLE).map(|_| random.power() as f32).collect())
    }

    /// Values with occasional peaks, for waves and showers.
    pub fn spiky(random: &mut Random) -> Self {
        let sample = |_| (random.power() * random.power()) as f32;
        Self((0..TABLE).map(sample).collect())
    }

    pub fn get(&self, index: u64) -> f32 {
        self.0[index as usize & (TABLE - 1)]
    }

    /// `count` consecutive values starting anywhere in the table.
    pub fn run(&self, start: u64, count: usize) -> impl Iterator<Item = f32> + '_ {
        let start = start as usize;
        (0..count).map(move |i| self.0[start.wrapping_add(i) & (TABLE - 1)])
    }
}

/// Turns received power into brightness, following the operator's settings.
pub(crate) struct Receiver {
    threshold: f32,
    /// Sensitivity removed close to own ship by the sea control, in dB.
    sea: Vec<f32>,
    rain: f32,
    automatic: bool,
    levels: Vec<f32>,
    /// Running total of the levels above the noise.
    totals: Vec<f32>,
}

impl Receiver {
    pub fn new(settings: &Settings, bin: f64, bins: usize) -> Self {
        let automatic = settings.anti_clutter == AntiClutter::Automatic;
        let reach = if automatic {
            0.0
        } else {
            // Finer steps at the low settings used most of the time.
            settings.sea * settings.sea * SEA_REACH
        };
        let sea = (0..bins)
            .map(|i| (40.0 * (reach / ((i as f64 + 0.5) * bin)).log10()).max(0.0) as f32)
            .collect();
        Self {
            threshold: HALF_GAIN_THRESHOLD + (0.5 - settings.gain() as f32) * GAIN_TRAVEL,
            sea,
            // A little more than the mean level at the end of the travel.
            rain: if automatic {
                0.0
            } else {
                1.3 * settings.rain as f32
            },
            automatic,
            levels: vec![0.0; bins],
            totals: vec![0.0; bins + 1],
        }
    }

    /// Processes the power received in one direction.
    pub fn process(&mut self, power: &[f32], video: &mut [u8]) {
        for ((level, &p), sea) in self.levels.iter_mut().zip(power).zip(&self.sea) {
            *level = decibels(p) - sea;
        }
        if !self.automatic && self.rain == 0.0 {
            for (pixel, &level) in video.iter_mut().zip(&self.levels) {
                *pixel = self.brightness(level);
            }
            return;
        }

        let mut total = 0.0;
        for (sum, level) in self.totals[1..].iter_mut().zip(&self.levels) {
            total += level.max(0.0);
            *sum = total;
        }
        let bins = self.levels.len();
        let mean = |from: usize, to: usize| {
            (self.totals[to] - self.totals[from]) / (to - from).max(1) as f32
        };
        for (i, pixel) in video.iter_mut().enumerate() {
            let suppressed = if self.automatic {
                // Bring the surroundings of each point down to the noise.
                // As much on both sides, since clutter fades with range.
                let side = AUTO_WINDOW.min(i).min(bins - 1 - i);
                mean(i - side, i + side + 1)
            } else {
                // Only keep what rises above the level just before it.
                self.rain * mean(i.saturating_sub(RAIN_WINDOW), i)
            };
            *pixel = self.brightness(self.levels[i] - suppressed);
        }
    }

    /// Zero below the threshold, then 1 to 255.
    fn brightness(&self, level: f32) -> u8 {
        let above = level - self.threshold;
        if above < 0.0 {
            return 0;
        }
        1 + (above / DYNAMIC_RANGE * 254.0).min(254.0) as u8
    }
}

/// Fast `10 * log10(x)`, right to a few hundredths for positive numbers.
fn decibels(x: f32) -> f32 {
    let bits = x.to_bits();
    let exponent = (bits >> 23) as f32 - 127.0;
    let mantissa = f32::from_bits(bits & 0x007F_FFFF | 0x3F80_0000);
    let log2 = exponent + (2.0 - mantissa / 3.0) * mantissa - 5.0 / 3.0;
    log2 * 3.010_3
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fast_decibels_are_close() {
        for x in [0.01f32, 0.7, 1.0, 1.5, 3.0, 1000.0, 2.5e9] {
            assert!((decibels(x) - 10.0 * x.log10()).abs() < 0.05, "{x}");
        }
    }

    #[test]
    fn fluctuations_have_a_mean_of_one() {
        for table in [Fluctuation::smooth, Fluctuation::spiky] {
            let table = table(&mut Random::new(7));
            let mean = table.run(0, TABLE).map(f64::from).sum::<f64>() / TABLE as f64;
            assert!((mean - 1.0).abs() < 0.02, "{mean}");
        }
    }

    /// Part of the picture lit when `power` is received everywhere.
    fn lit(settings: &Settings, power: f32) -> f64 {
        let table = Fluctuation::smooth(&mut Random::new(7));
        let bins = 1280;
        let mut receiver = Receiver::new(settings, 100.0, bins);
        let mut video = vec![0; bins];
        let mut count = 0;
        for start in 0..40 {
            let received: Vec<f32> = table.run(start * 1280, bins).map(|p| p * power).collect();
            receiver.process(&received, &mut video);
            // Leave the edges out, where the controls have less to measure.
            count += video[200..1000].iter().filter(|&&v| v > 0).count();
        }
        count as f64 / (40.0 * 800.0)
    }

    #[test]
    fn automatic_control_clears_clutter_next_to_own_ship() {
        let mut s = settings(0.5);
        s.anti_clutter = AntiClutter::Automatic;
        let bins = 1280;
        let power: Vec<f32> = (0..bins)
            .map(|i| 1.0 + 1e9 / (i as f32 + 1.0).powi(4))
            .collect();
        let mut video = vec![0; bins];
        Receiver::new(&s, 10.0, bins).process(&power, &mut video);
        assert!(video[5..].iter().all(|&v| v == 0));
    }

    fn settings(gain: f64) -> Settings {
        let mut settings = Settings::default();
        settings.sea = 0.0;
        settings.set_gain(gain);
        settings
    }

    #[test]
    fn half_gain_leaves_a_light_speckle() {
        let speckle = lit(&settings(0.5), 1.0);
        assert!((0.0003..0.01).contains(&speckle), "{speckle}");
        assert_eq!(lit(&settings(0.3), 1.0), 0.0);
        assert!(lit(&settings(0.7), 1.0) > 0.9, "too much gain floods");
    }

    #[test]
    fn rain_and_automatic_controls_clear_even_clutter() {
        let mut s = settings(0.5);
        assert!(lit(&s, 100.0) > 0.99);
        s.rain = 0.8;
        assert!(lit(&s, 100.0) < 0.03, "{}", lit(&s, 100.0));
        s.anti_clutter = AntiClutter::Automatic;
        s.set_gain(0.5);
        assert!(lit(&s, 100.0) < 0.03, "{}", lit(&s, 100.0));
    }
}
