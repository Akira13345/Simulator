//! Guard zones: parts of a ring around own ship watched by the radar.

use sim::Vec2;
use sim::geo::{NM, wrap_tau};

/// Thinnest zone, in metres.
const THINNEST: f64 = 0.05 * NM;

/// Zone fixed to the bow. Angles are relative bearings.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GuardZone {
    pub on: bool,
    /// The zone goes clockwise from here...
    pub start: f64,
    /// ...to here.
    pub stop: f64,
    inner: f64,
    depth: f64,
}

impl GuardZone {
    /// Zone covering everything ahead of the beam, given in miles.
    pub(crate) fn ahead(inner: f64, depth: f64) -> Self {
        Self {
            on: false,
            start: 270f64.to_radians(),
            stop: 90f64.to_radians(),
            inner: inner * NM,
            depth: depth * NM,
        }
    }

    pub fn inner(&self) -> f64 {
        self.inner
    }

    pub fn outer(&self) -> f64 {
        self.inner + self.depth
    }

    /// Moves the whole zone.
    pub fn set_inner(&mut self, range: f64) {
        self.inner = range.max(0.0);
    }

    /// Changes the depth of the zone.
    pub fn set_outer(&mut self, range: f64) {
        self.depth = (range - self.inner).max(THINNEST);
    }

    /// Angle between both ends.
    pub fn width(&self) -> f64 {
        wrap_tau(self.stop - self.start)
    }

    /// Whether a place given from own ship is inside.
    pub fn contains(&self, place: Vec2, heading: f64) -> bool {
        let from_start = wrap_tau(place.bearing() - heading - self.start);
        (self.inner..=self.outer()).contains(&place.length()) && from_start <= self.width()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zone_turns_with_the_bow() {
        let zone = GuardZone::ahead(3.0, 1.0);
        let place = |bearing: f64, miles: f64| Vec2::from_bearing(bearing.to_radians(), miles * NM);
        assert!(zone.contains(place(0.0, 3.5), 0.0));
        assert!(zone.contains(place(271.0, 3.5), 0.0), "through north");
        assert!(!zone.contains(place(180.0, 3.5), 0.0));
        assert!(zone.contains(place(180.0, 3.5), std::f64::consts::PI));
        assert!(!zone.contains(place(0.0, 2.9), 0.0));
        assert!(!zone.contains(place(0.0, 4.1), 0.0));
    }

    #[test]
    fn moving_the_inner_arc_keeps_the_depth() {
        let mut zone = GuardZone::ahead(3.0, 1.0);
        zone.set_inner(5.0 * NM);
        assert!((zone.outer() - 6.0 * NM).abs() < 1e-9);
        zone.set_outer(2.0 * NM);
        assert!(zone.outer() > zone.inner());
    }
}
