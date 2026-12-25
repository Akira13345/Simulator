//! Position of the sun, precise enough to light the scene.

use std::f64::consts::TAU;

use crate::geo::{LatLon, wrap_tau};

/// Greatest declination of the sun.
const TILT: f64 = 23.44 * std::f64::consts::PI / 180.0;
/// Seconds in one day.
pub const DAY: f64 = 86_400.0;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Sun {
    /// True bearing.
    pub azimuth: f64,
    /// Angle above the horizon, negative at night.
    pub altitude: f64,
}

impl Sun {
    /// Sun seen from a place, on a day counted from the 1st of January and at
    /// a number of seconds after midnight UTC.
    pub fn new(place: LatLon, day: f64, time: f64) -> Self {
        let declination = -TILT * (TAU * (day + 9.0) / 365.25).cos();
        let hour_angle = TAU * (time / DAY - 0.5) + place.lon.to_radians();
        let (sin_lat, cos_lat) = place.lat.to_radians().sin_cos();
        let (sin_dec, cos_dec) = declination.sin_cos();
        let altitude = (sin_lat * sin_dec + cos_lat * cos_dec * hour_angle.cos()).asin();
        let east = -cos_dec * hour_angle.sin();
        let north = cos_lat * sin_dec - sin_lat * cos_dec * hour_angle.cos();
        Self {
            azimuth: wrap_tau(east.atan2(north)),
            altitude,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CALAIS: LatLon = LatLon {
        lat: 51.0,
        lon: 0.0,
    };

    #[test]
    fn noon_is_south_and_highest_in_summer() {
        let summer = Sun::new(CALAIS, 172.0, 12.0 * 3600.0);
        assert!((summer.azimuth.to_degrees() - 180.0).abs() < 0.5);
        assert!((summer.altitude.to_degrees() - 62.4).abs() < 0.5);
        let winter = Sun::new(CALAIS, 356.0, 12.0 * 3600.0);
        assert!((winter.altitude.to_degrees() - 15.6).abs() < 0.5);
    }

    #[test]
    fn it_rises_in_the_east() {
        let morning = Sun::new(CALAIS, 80.0, 6.0 * 3600.0);
        assert!(morning.altitude.to_degrees().abs() < 1.0);
        assert!((morning.azimuth.to_degrees() - 90.0).abs() < 1.0);
        let midnight = Sun::new(CALAIS, 80.0, 0.0);
        assert!(midnight.altitude.to_degrees() < -30.0);
    }
}
