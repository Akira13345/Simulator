//! Closest point of approach, computed from exact positions and velocities.
//!
//! This is the reference the radar tracker will be compared with; the radar
//! itself only knows what its echoes tell.

use crate::geo::Vec2;

/// Closest approach of a target if nobody changes course or speed.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Approach {
    /// Distance at the closest point, in metres.
    pub cpa: f64,
    /// Seconds until then; negative once the closest point has passed.
    pub tcpa: f64,
}

impl Approach {
    /// Both arguments are those of the target minus those of own ship.
    ///
    /// Without relative motion the range never changes, so it is the CPA and
    /// the time is zero.
    pub fn new(relative_position: Vec2, relative_velocity: Vec2) -> Self {
        let speed_squared = relative_velocity.dot(relative_velocity);
        if speed_squared < 1e-6 {
            return Self {
                cpa: relative_position.length(),
                tcpa: 0.0,
            };
        }
        let tcpa = -relative_position.dot(relative_velocity) / speed_squared;
        Self {
            cpa: (relative_position + relative_velocity * tcpa).length(),
            tcpa,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geo::{KNOT, NM};

    #[test]
    fn reciprocal_courses_meet_halfway() {
        // 6 miles apart, closing at 20 + 10 knots: 12 minutes.
        let a = Approach::new(Vec2::new(0.0, 6.0 * NM), Vec2::new(0.0, -30.0 * KNOT));
        assert!(a.cpa < 1e-6);
        assert!((a.tcpa - 720.0).abs() < 1e-6);
    }

    #[test]
    fn crossing_target_passes_clear() {
        let a = Approach::new(Vec2::new(3.0 * NM, 4.0 * NM), Vec2::new(-10.0 * KNOT, 0.0));
        assert!((a.cpa - 4.0 * NM).abs() < 1e-6);
        assert!((a.tcpa - 0.3 * 3600.0).abs() < 1e-6);
    }

    #[test]
    fn opening_target_has_a_negative_time() {
        let a = Approach::new(Vec2::new(0.0, -NM), Vec2::new(0.0, -5.0 * KNOT));
        assert!(a.tcpa < 0.0);
    }

    #[test]
    fn same_velocity_keeps_the_range() {
        let a = Approach::new(Vec2::new(NM, 0.0), Vec2::ZERO);
        assert_eq!((a.cpa, a.tcpa), (NM, 0.0));
    }
}
