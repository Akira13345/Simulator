//! Contact between two hulls.

use crate::geo::Vec2;

/// Outline of a ship on the water, taken as a rectangle.
#[derive(Debug, Clone, Copy)]
pub struct Hull {
    pub position: Vec2,
    pub heading: f64,
    pub length: f64,
    pub beam: f64,
}

/// The first collision of an exercise.
#[derive(Debug, Clone, PartialEq)]
pub struct Collision {
    /// Name of the other ship.
    pub name: String,
    pub time: f64,
}

impl Hull {
    /// Half-lengths of the hull, ahead and to starboard.
    fn half_axes(&self) -> [Vec2; 2] {
        let ahead = Vec2::from_bearing(self.heading, 1.0);
        let starboard = Vec2::new(ahead.y, -ahead.x);
        [ahead * (self.length / 2.0), starboard * (self.beam / 2.0)]
    }

    /// Two rectangles are apart when a line parallel to one of their sides
    /// separates them.
    pub fn touches(&self, other: &Self) -> bool {
        let offset = other.position - self.position;
        let axes = [self.half_axes(), other.half_axes()].concat();
        axes.iter().all(|&side| {
            let reach: f64 = axes.iter().map(|axis| axis.dot(side).abs()).sum();
            offset.dot(side).abs() <= reach
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hulls_touch_when_they_overlap() {
        let hull = |east: f64, north: f64, heading: f64| Hull {
            position: Vec2::new(east, north),
            heading: heading.to_radians(),
            length: 200.0,
            beam: 30.0,
        };
        let me = hull(0.0, 0.0, 0.0);
        assert!(me.touches(&hull(0.0, 199.0, 0.0)));
        assert!(!me.touches(&hull(0.0, 201.0, 0.0)));
        assert!(!me.touches(&hull(32.0, 0.0, 0.0)), "side by side");
        assert!(me.touches(&hull(110.0, 0.0, 90.0)), "bow into the side");
        assert!(!me.touches(&hull(90.0, 170.0, 45.0)));
    }
}
