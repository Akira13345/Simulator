//! What the radar works out about another ship.

use sim::{Approach, Vec2};

/// Slowest crossing of the heading line taken into account, in metres per
/// second.
const SLOWEST_CROSSING: f64 = 0.05;

/// Position and movement of another ship, as measured.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Contact {
    /// Position from own ship, in metres.
    pub position: Vec2,
    /// Velocity through the water or over the ground.
    pub velocity: Vec2,
    /// Velocity as seen from own ship.
    pub relative: Vec2,
}

/// Where and when a ship crosses own ship's heading line.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BowCrossing {
    /// Distance ahead in metres, negative when the ship passes astern.
    pub range: f64,
    /// Seconds until then, negative once it has crossed.
    pub time: f64,
}

impl Contact {
    pub fn approach(&self) -> Approach {
        Approach::new(self.position, self.relative)
    }

    /// `None` when the ship moves along the heading line.
    pub fn bow_crossing(&self, heading: f64) -> Option<BowCrossing> {
        let ahead = Vec2::from_bearing(heading, 1.0);
        let right = Vec2::new(ahead.y, -ahead.x);
        let crossing = self.relative.dot(right);
        if crossing.abs() < SLOWEST_CROSSING {
            return None;
        }
        let time = -self.position.dot(right) / crossing;
        Some(BowCrossing {
            range: (self.position + self.relative * time).dot(ahead),
            time,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn contact(position: (f64, f64), relative: (f64, f64)) -> Contact {
        Contact {
            position: Vec2::new(position.0, position.1),
            velocity: Vec2::ZERO,
            relative: Vec2::new(relative.0, relative.1),
        }
    }

    #[test]
    fn crossing_ahead_and_astern() {
        let ahead = contact((1000.0, 3000.0), (-5.0, -5.0));
        let crossing = ahead.bow_crossing(0.0).expect("it crosses");
        assert!((crossing.time - 200.0).abs() < 1e-9);
        assert!((crossing.range - 2000.0).abs() < 1e-9);
        // The same ship passes astern of a ship heading south.
        let crossing = ahead.bow_crossing(std::f64::consts::PI);
        assert!((crossing.expect("it crosses").range + 2000.0).abs() < 1e-6);
    }

    #[test]
    fn a_reciprocal_course_never_crosses() {
        assert_eq!(
            contact((500.0, 3000.0), (0.0, -9.0)).bow_crossing(0.0),
            None
        );
    }
}
