//! Colours of the sky and the sea, from the height of the sun.

/// Red, green and blue, proportional to the light received.
pub type Rgb = [f32; 3];

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Light {
    pub zenith: Rgb,
    pub horizon: Rgb,
    /// Direct light of the sun.
    pub sun: Rgb,
    /// Light coming back from below the surface.
    pub water: Rgb,
    /// How visible the stars are, from 0 to 1.
    pub stars: f32,
}

/// Altitude of the sun in degrees, then colours of the zenith, the horizon
/// and the direct light. The eye gets used to the dark, so nights are
/// brighter here than a light meter would say.
const HOURS: [(f64, Rgb, Rgb, Rgb); 8] = [
    (
        -18.0,
        [0.0007, 0.0010, 0.0022],
        [0.0014, 0.0019, 0.0034],
        DARK,
    ),
    (
        -12.0,
        [0.0016, 0.0027, 0.0075],
        [0.0060, 0.0080, 0.0140],
        DARK,
    ),
    (-6.0, [0.010, 0.022, 0.060], [0.090, 0.075, 0.080], DARK),
    (-1.0, [0.045, 0.095, 0.22], [0.40, 0.27, 0.20], DARK),
    (
        3.0,
        [0.075, 0.16, 0.36],
        [0.56, 0.43, 0.33],
        [0.70, 0.33, 0.12],
    ),
    (
        10.0,
        [0.085, 0.20, 0.48],
        [0.54, 0.56, 0.59],
        [0.95, 0.74, 0.50],
    ),
    (
        30.0,
        [0.075, 0.22, 0.58],
        [0.50, 0.63, 0.78],
        [1.0, 0.94, 0.84],
    ),
    (
        65.0,
        [0.065, 0.205, 0.58],
        [0.51, 0.65, 0.81],
        [1.0, 0.98, 0.94],
    ),
];
const DARK: Rgb = [0.0; 3];

fn mix(a: Rgb, b: Rgb, part: f32) -> Rgb {
    [0, 1, 2].map(|i| a[i] + (b[i] - a[i]) * part)
}

impl Light {
    /// Light when the sun is at some height, in radians.
    pub fn at(altitude: f64) -> Self {
        let degrees = altitude.to_degrees();
        let last = HOURS.len() - 1;
        let next = HOURS.iter().position(|h| h.0 > degrees).unwrap_or(last);
        let (a, b) = (HOURS[next.saturating_sub(1)], HOURS[next]);
        let part = if a.0 == b.0 {
            0.0
        } else {
            ((degrees - a.0) / (b.0 - a.0)).clamp(0.0, 1.0) as f32
        };
        let zenith = mix(a.1, b.1, part);
        let horizon = mix(a.2, b.2, part);
        let daylight = (zenith[2] + horizon[2]) / 1.4;
        Self {
            zenith,
            horizon,
            sun: mix(a.3, b.3, part),
            water: [0.012, 0.050, 0.070].map(|c| c * daylight),
            stars: ((-6.0 - degrees) / 8.0).clamp(0.0, 1.0) as f32,
        }
    }
}

/// How many times brighter a light must be than on a dark night to be seen
/// against the sky.
pub fn glare(altitude: f64) -> f64 {
    let sky = f64::from(Light::at(altitude).horizon[1]);
    (sky / 0.004).powf(1.2).max(1.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_only_gets_lighter_as_the_sun_rises() {
        let brightness = |degrees: i32| {
            let light = Light::at(f64::from(degrees).to_radians());
            light.horizon.iter().sum::<f32>()
        };
        for degrees in -30..70 {
            assert!(brightness(degrees + 1) >= brightness(degrees), "{degrees}°");
        }
        assert!(brightness(40) > 100.0 * brightness(-30));
        assert_eq!(Light::at(-1.0).sun, DARK);
        assert_eq!(Light::at(1.0).stars, 0.0);
    }
}
