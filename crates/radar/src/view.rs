//! How the picture is oriented and how own ship moves across it.

use sim::Vec2;

/// Own ship can be moved from the centre by this part of the radius.
pub const MAX_OFFSET: f64 = 2.0 / 3.0;

/// Direction shown at the top of the display.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Presentation {
    /// Present heading: the picture turns with the ship.
    HeadUp,
    NorthUp,
    /// Heading at the time the mode was selected.
    CourseUp,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Motion {
    /// Own ship stays in place, trails show relative movements.
    RelativeTrails,
    /// Own ship stays in place, trails show true movements.
    TrueTrails,
    /// Own ship moves across the display.
    True,
}

/// Placement of the picture on the display.
#[derive(Debug, Clone, PartialEq)]
pub struct View {
    presentation: Presentation,
    motion: Motion,
    course: f64,
    own: Vec2,
}

impl Default for View {
    fn default() -> Self {
        Self {
            presentation: Presentation::HeadUp,
            motion: Motion::RelativeTrails,
            course: 0.0,
            own: Vec2::ZERO,
        }
    }
}

impl View {
    pub fn presentation(&self) -> Presentation {
        self.presentation
    }

    pub fn motion(&self) -> Motion {
        self.motion
    }

    /// Own ship from the centre in radii, right and up.
    pub fn own(&self) -> Vec2 {
        self.own
    }

    /// Whether true bearings keep their place when the ship turns.
    pub fn is_stabilised(&self) -> bool {
        self.presentation != Presentation::HeadUp
    }

    /// True bearing at the top of the display.
    pub fn top(&self, heading: f64) -> f64 {
        match self.presentation {
            Presentation::HeadUp => heading,
            Presentation::NorthUp => 0.0,
            Presentation::CourseUp => self.course,
        }
    }

    /// Selects an orientation. Selecting course-up again brings the new
    /// heading to the top.
    pub fn select_presentation(&mut self, presentation: Presentation, heading: f64) {
        let before = self.top(heading);
        self.presentation = presentation;
        self.course = heading;
        // Turn own ship's place with the rest of the picture.
        let turn = before - self.top(heading);
        self.own = Vec2::from_bearing(self.own.bearing() + turn, self.own.length());
        if !self.is_stabilised() {
            self.motion = Motion::RelativeTrails;
        }
    }

    /// Selects how own ship moves; unstabilised pictures are always relative.
    pub fn select_motion(&mut self, motion: Motion) {
        if self.is_stabilised() {
            self.motion = motion;
        }
    }

    /// Moves own ship to a place given in radii, as far as allowed.
    pub fn place_own(&mut self, own: Vec2) {
        let distance = own.length();
        self.own = if distance > MAX_OFFSET {
            own * (MAX_OFFSET / distance)
        } else {
            own
        };
    }

    /// Moves own ship back to see as far as possible in a direction.
    pub fn look_ahead(&mut self, bearing: f64, heading: f64) {
        self.own = Vec2::from_bearing(bearing - self.top(heading), 1.0) * -MAX_OFFSET;
    }

    /// Follows own ship's movement, given in metres.
    pub(crate) fn advance(&mut self, moved: Vec2, range: f64, heading: f64) {
        if self.motion != Motion::True || moved == Vec2::ZERO {
            return;
        }
        let step = Vec2::from_bearing(moved.bearing() - self.top(heading), moved.length() / range);
        self.own += step;
        if self.own.length() > MAX_OFFSET && self.own.dot(step) > 0.0 {
            self.look_ahead(moved.bearing(), heading);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn course_up_keeps_the_heading_of_its_selection() {
        let mut view = View::default();
        assert_eq!(view.top(1.0), 1.0);
        view.select_presentation(Presentation::CourseUp, 1.0);
        assert_eq!(view.top(1.4), 1.0);
        view.select_presentation(Presentation::CourseUp, 1.4);
        assert_eq!(view.top(1.4), 1.4);
        view.select_presentation(Presentation::NorthUp, 1.4);
        assert_eq!(view.top(1.4), 0.0);
    }

    #[test]
    fn head_up_only_allows_relative_motion() {
        let mut view = View::default();
        view.select_motion(Motion::True);
        assert_eq!(view.motion(), Motion::RelativeTrails);
        view.select_presentation(Presentation::NorthUp, 0.0);
        view.select_motion(Motion::True);
        assert_eq!(view.motion(), Motion::True);
        view.select_presentation(Presentation::HeadUp, 0.0);
        assert_eq!(view.motion(), Motion::RelativeTrails);
    }

    #[test]
    fn own_ship_stays_within_two_thirds() {
        let mut view = View::default();
        view.place_own(Vec2::new(0.9, 0.0));
        assert!((view.own().length() - MAX_OFFSET).abs() < 1e-9);
        view.look_ahead(1.0, 1.0);
        assert!((view.own() - Vec2::new(0.0, -MAX_OFFSET)).length() < 1e-9);
    }

    #[test]
    fn true_motion_moves_own_ship_then_starts_again_from_behind() {
        let mut view = View::default();
        view.select_presentation(Presentation::NorthUp, 0.0);
        view.select_motion(Motion::True);
        let north = Vec2::new(0.0, 100.0);
        view.advance(north, 1000.0, 0.0);
        assert!((view.own().y - 0.1).abs() < 1e-9);
        for _ in 0..6 {
            view.advance(north, 1000.0, 0.0);
        }
        assert!((view.own().y + MAX_OFFSET).abs() < 1e-9, "{:?}", view.own());
        view.advance(north, 1000.0, 0.0);
        assert!(view.own().y > -MAX_OFFSET, "moves on");
    }

    #[test]
    fn off_centre_place_turns_with_the_picture() {
        let mut view = View::default();
        let east = std::f64::consts::FRAC_PI_2;
        // Heading east, own ship moved back: it is to the west.
        view.look_ahead(east, east);
        view.select_presentation(Presentation::NorthUp, east);
        assert!((view.own() - Vec2::new(-MAX_OFFSET, 0.0)).length() < 1e-9);
    }
}
