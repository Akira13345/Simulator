//! Receiver noise and conversion of power into picture brightness.

/// Size of the table of random powers; a power of two.
const TABLE: usize = 1 << 16;
/// Pulses averaged for one picture element; more give a steadier noise.
const PULSES: u32 = 4;
/// Detection threshold above the mean noise at half gain, in dB.
const HALF_GAIN_THRESHOLD: f64 = 4.8;
/// Threshold change over the whole travel of the gain control, in dB.
const GAIN_TRAVEL: f64 = 50.0;
/// Power above the threshold that saturates the picture, in dB.
const DYNAMIC_RANGE: f32 = 25.0;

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
}

/// Precomputed random powers of mean one, as measured after averaging.
#[derive(Debug, Clone)]
pub(crate) struct Fluctuation(Vec<f32>);

impl Fluctuation {
    pub fn new(random: &mut Random) -> Self {
        let sample = |_| {
            let sum: f64 = (0..PULSES).map(|_| -(1.0 - random.unit()).ln()).sum();
            (sum / f64::from(PULSES)) as f32
        };
        Self((0..TABLE).map(sample).collect())
    }

    pub fn get(&self, index: u64) -> f32 {
        self.0[index as usize & (TABLE - 1)]
    }

    /// `count` consecutive values starting anywhere in the table.
    pub fn run(&self, start: u64, count: usize) -> impl Iterator<Item = f32> + '_ {
        let start = start as usize;
        (0..count).map(move |i| self.0[(start + i) & (TABLE - 1)])
    }
}

/// Turns power into brightness for a given gain.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Detector {
    threshold: f32,
}

impl Detector {
    pub fn new(gain: f64) -> Self {
        let decibels = HALF_GAIN_THRESHOLD + (0.5 - gain) * GAIN_TRAVEL;
        Self {
            threshold: 10f64.powf(decibels / 10.0) as f32,
        }
    }

    /// Zero below the threshold, then 1 to 255 on a logarithmic scale.
    pub fn brightness(self, power: f32) -> u8 {
        if power < self.threshold {
            return 0;
        }
        let decibels = 10.0 * (power / self.threshold).log10();
        1 + (decibels / DYNAMIC_RANGE * 254.0).min(254.0) as u8
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fluctuation_has_a_mean_of_one() {
        let table = Fluctuation::new(&mut Random::new(7));
        let mean = table.run(0, TABLE).map(f64::from).sum::<f64>() / TABLE as f64;
        assert!((mean - 1.0).abs() < 0.02, "{mean}");
    }

    #[test]
    fn half_gain_leaves_a_light_speckle() {
        let table = Fluctuation::new(&mut Random::new(7));
        let lit = |gain| {
            let detector = Detector::new(gain);
            let count = table
                .run(0, TABLE)
                .filter(|&p| detector.brightness(p) > 0)
                .count();
            count as f64 / TABLE as f64
        };
        assert!((0.0003..0.01).contains(&lit(0.5)), "{}", lit(0.5));
        assert_eq!(lit(0.3), 0.0);
        assert!(lit(0.7) > 0.9, "too much gain floods the picture");
    }

    #[test]
    fn brightness_grows_then_saturates() {
        let d = Detector::new(0.5);
        assert!(d.brightness(5.0) < d.brightness(50.0));
        assert_eq!(d.brightness(1e9), 255);
    }
}
