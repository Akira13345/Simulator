//! Operator settings of the transceiver.

use sim::geo::NM;

/// Range scales, in nautical miles.
pub const RANGE_SCALES: [f64; 11] = [
    0.125, 0.25, 0.5, 0.75, 1.5, 3.0, 6.0, 12.0, 24.0, 48.0, 96.0,
];

/// Transmitter band.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Band {
    /// 3 cm: sharp picture, sensitive to rain and sea.
    X,
    /// 10 cm: wider beam, sees through rain.
    S,
}

impl Band {
    pub(crate) fn wavelength(self) -> f64 {
        match self {
            Self::X => 0.032,
            Self::S => 0.10,
        }
    }

    /// Horizontal beam width between half-power points.
    pub fn beam_width(self) -> f64 {
        match self {
            Self::X => 1.0f64.to_radians(),
            Self::S => 1.9f64.to_radians(),
        }
    }

    /// Signal to noise ratio of 1 m² at one mile with the medium pulse, in dB.
    pub(crate) fn sensitivity(self) -> f64 {
        match self {
            Self::X => 31.0,
            Self::S => 30.0,
        }
    }
}

/// Transmission pulse length.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pulse {
    Short,
    Medium,
    Long,
}

impl Pulse {
    /// Pulses allowed on a range scale given in nautical miles.
    pub fn available(range_scale: f64) -> &'static [Self] {
        if range_scale <= 0.5 {
            &[Self::Short]
        } else if range_scale <= 3.0 {
            &[Self::Short, Self::Medium]
        } else {
            &[Self::Medium, Self::Long]
        }
    }

    /// Length of the echo of a point, in metres.
    pub(crate) fn echo_length(self) -> f64 {
        let microseconds = match self {
            Self::Short => 0.06,
            Self::Medium => 0.25,
            Self::Long => 0.9,
        };
        microseconds * 150.0
    }

    /// Sensitivity gained over the medium pulse, in dB.
    pub(crate) fn gain(self) -> f64 {
        10.0 * (self.echo_length() / Self::Medium.echo_length()).log10()
    }
}

/// Everything the operator can set that changes the picture itself.
#[derive(Debug, Clone, PartialEq)]
pub struct Settings {
    /// Off in standby, which is how a radar always starts.
    pub transmitting: bool,
    pub band: Band,
    /// Position in [`RANGE_SCALES`].
    range: usize,
    pulse: Pulse,
    /// Receiver gain, from 0 to 1.
    pub gain: f64,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            transmitting: false,
            band: Band::X,
            range: 6,
            pulse: Pulse::Medium,
            gain: 0.5,
        }
    }
}

impl Settings {
    /// Range scale in nautical miles.
    pub fn range_scale(&self) -> f64 {
        RANGE_SCALES[self.range]
    }

    /// Range scale in metres.
    pub fn range_metres(&self) -> f64 {
        self.range_scale() * NM
    }

    pub fn range_index(&self) -> usize {
        self.range
    }

    /// Selects a range scale; the pulse follows if it is not allowed there.
    pub fn set_range_index(&mut self, index: usize) {
        self.range = index.min(RANGE_SCALES.len() - 1);
        let allowed = Pulse::available(self.range_scale());
        if !allowed.contains(&self.pulse) {
            self.pulse = Pulse::Medium;
        }
        if !allowed.contains(&self.pulse) {
            self.pulse = allowed[0];
        }
    }

    pub fn pulse(&self) -> Pulse {
        self.pulse
    }

    /// Selects a pulse length, ignored if the range scale does not allow it.
    pub fn set_pulse(&mut self, pulse: Pulse) {
        if Pulse::available(self.range_scale()).contains(&pulse) {
            self.pulse = pulse;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pulse_follows_the_range_scale() {
        let mut s = Settings::default();
        s.set_pulse(Pulse::Long);
        assert_eq!(s.pulse(), Pulse::Long);
        s.set_range_index(5);
        assert_eq!((s.range_scale(), s.pulse()), (3.0, Pulse::Medium));
        s.set_pulse(Pulse::Long);
        assert_eq!(s.pulse(), Pulse::Medium, "not allowed at 3 miles");
        s.set_range_index(0);
        assert_eq!(s.pulse(), Pulse::Short);
        s.set_range_index(99);
        assert_eq!(s.range_scale(), 96.0);
    }
}
