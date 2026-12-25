//! Plane geometry, angles, units and geographic positions.

use std::f64::consts::{PI, TAU};
use std::ops::{Add, AddAssign, Mul, Neg, Sub};

/// Metres in one nautical mile.
pub const NM: f64 = 1852.0;
/// Metres per second in one knot.
pub const KNOT: f64 = NM / 3600.0;

/// Point or vector on the local plane, in metres (east, north).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Vec2 {
    pub x: f64,
    pub y: f64,
}

impl Vec2 {
    pub const ZERO: Self = Self { x: 0.0, y: 0.0 };

    pub const fn new(x: f64, y: f64) -> Self {
        Self { x, y }
    }

    /// Vector of the given length pointing along a true bearing.
    pub fn from_bearing(bearing: f64, length: f64) -> Self {
        Self::new(bearing.sin() * length, bearing.cos() * length)
    }

    pub fn dot(self, other: Self) -> f64 {
        self.x * other.x + self.y * other.y
    }

    pub fn length(self) -> f64 {
        self.x.hypot(self.y)
    }

    /// True bearing of this vector, in `0..TAU`.
    pub fn bearing(self) -> f64 {
        wrap_tau(self.x.atan2(self.y))
    }
}

impl Add for Vec2 {
    type Output = Self;
    fn add(self, o: Self) -> Self {
        Self::new(self.x + o.x, self.y + o.y)
    }
}

impl AddAssign for Vec2 {
    fn add_assign(&mut self, o: Self) {
        *self = *self + o;
    }
}

impl Sub for Vec2 {
    type Output = Self;
    fn sub(self, o: Self) -> Self {
        Self::new(self.x - o.x, self.y - o.y)
    }
}

impl Mul<f64> for Vec2 {
    type Output = Self;
    fn mul(self, k: f64) -> Self {
        Self::new(self.x * k, self.y * k)
    }
}

impl Neg for Vec2 {
    type Output = Self;
    fn neg(self) -> Self {
        self * -1.0
    }
}

/// Wraps an angle to `0..TAU`.
pub fn wrap_tau(angle: f64) -> f64 {
    let wrapped = angle.rem_euclid(TAU);
    // rem_euclid may round a tiny negative angle up to TAU itself.
    if wrapped >= TAU { 0.0 } else { wrapped }
}

/// Wraps an angle to `-PI..PI`, for signed differences.
pub fn wrap_pi(angle: f64) -> f64 {
    wrap_tau(angle + PI) - PI
}

/// Geographic position in degrees; north and east are positive.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LatLon {
    pub lat: f64,
    pub lon: f64,
}

/// Converts between geographic positions and the local plane.
///
/// Uses a flat projection around an origin, which is accurate enough for the
/// few tens of miles covered by one exercise.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LocalFrame {
    origin: LatLon,
}

impl LocalFrame {
    pub const fn new(origin: LatLon) -> Self {
        Self { origin }
    }

    fn metres_per_degree(&self) -> Vec2 {
        let lat = 60.0 * NM;
        Vec2::new(lat * self.origin.lat.to_radians().cos(), lat)
    }

    pub fn to_local(&self, p: LatLon) -> Vec2 {
        let k = self.metres_per_degree();
        Vec2::new(
            (p.lon - self.origin.lon) * k.x,
            (p.lat - self.origin.lat) * k.y,
        )
    }

    pub fn to_geo(&self, p: Vec2) -> LatLon {
        let k = self.metres_per_degree();
        LatLon {
            lat: self.origin.lat + p.y / k.y,
            lon: self.origin.lon + p.x / k.x,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bearings_turn_clockwise_from_north() {
        assert!((Vec2::new(0.0, 1.0).bearing()).abs() < 1e-12);
        assert!((Vec2::new(1.0, 0.0).bearing().to_degrees() - 90.0).abs() < 1e-9);
        assert!((Vec2::new(-1.0, 0.0).bearing().to_degrees() - 270.0).abs() < 1e-9);
    }

    #[test]
    fn signed_difference_takes_the_short_way() {
        let d = wrap_pi(10f64.to_radians() - 350f64.to_radians());
        assert!((d.to_degrees() - 20.0).abs() < 1e-9);
        assert!(wrap_tau(-1e-20) < TAU);
    }

    #[test]
    fn geographic_round_trip() {
        let frame = LocalFrame::new(LatLon {
            lat: 51.0,
            lon: 1.5,
        });
        let p = LatLon {
            lat: 51.1,
            lon: 1.3,
        };
        let back = frame.to_geo(frame.to_local(p));
        assert!((back.lat - p.lat).abs() < 1e-9 && (back.lon - p.lon).abs() < 1e-9);
        // One minute of latitude is one nautical mile.
        let north = frame.to_local(LatLon {
            lat: 51.0 + 1.0 / 60.0,
            lon: 1.5,
        });
        assert!((north.y - NM).abs() < 1e-6);
    }
}
