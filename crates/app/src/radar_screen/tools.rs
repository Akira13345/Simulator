//! Measuring tools: bearing lines, range markers, index lines and marks.
//!
//! Bearings and places are kept in the frame of the display: true when it is
//! stabilised, relative to the bow otherwise. Places are given in metres from
//! own ship.

use sim::Vec2;
use sim::geo::{NM, wrap_pi, wrap_tau};

pub const MOST_MARKS: usize = 20;
/// A click this close to a mark designates it, as a part of the range scale.
const REACH: f64 = 0.03;

/// Electronic bearing line and the variable range marker that goes with it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Marker {
    pub bearing: f64,
    pub range: f64,
    pub ebl: bool,
    pub vrm: bool,
}

impl Marker {
    /// Marker that is off, from a bearing in degrees and a range in miles.
    const fn new(bearing: f64, miles: f64) -> Self {
        Self {
            bearing: bearing.to_radians(),
            range: miles * NM,
            ebl: false,
            vrm: false,
        }
    }

    pub fn is_on(&self) -> bool {
        self.ebl || self.vrm
    }
}

/// Parallel index line.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct IndexLine {
    pub bearing: f64,
    /// Distance from own ship, positive when the line passes to the right of
    /// someone looking along its bearing.
    pub offset: f64,
    pub dashed: bool,
}

impl IndexLine {
    /// Point of the line closest to own ship.
    pub fn pivot(&self) -> Vec2 {
        Vec2::from_bearing(self.bearing + std::f64::consts::FRAC_PI_2, self.offset)
    }

    /// Moves the line sideways to a point.
    pub fn slide_to(&mut self, point: Vec2) {
        let right = Vec2::from_bearing(self.bearing + std::f64::consts::FRAC_PI_2, 1.0);
        self.offset = point.dot(right);
    }

    /// Turns the line towards a point, at the same distance from own ship.
    pub fn turn_to(&mut self, point: Vec2) {
        let distance = point.length();
        if distance <= self.offset.abs() {
            return;
        }
        let angle = (self.offset / distance).asin();
        let ahead = point.bearing() - angle;
        let astern = point.bearing() + std::f64::consts::PI + angle;
        let closest = |b: f64| wrap_pi(b - self.bearing).abs();
        self.bearing = wrap_tau(if closest(ahead) <= closest(astern) {
            ahead
        } else {
            astern
        });
    }

    /// Sets the distance without changing side.
    pub fn set_range(&mut self, range: f64) {
        self.offset = if self.offset < 0.0 { -range } else { range };
    }
}

/// White lines turning around own ship.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RotatingCursor {
    pub shown: bool,
    /// Both sides of own ship instead of one.
    pub full: bool,
    pub bearing: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Tools {
    pub markers: [Marker; 2],
    /// Origin of the second marker, if it was moved away from own ship.
    pub origin: Option<Vec2>,
    /// The origin stays where it is instead of following own ship.
    pub origin_dropped: bool,
    pub lines: [Option<IndexLine>; 4],
    pub lines_shown: bool,
    /// Index line being edited.
    pub editing: Option<usize>,
    pub cursor: RotatingCursor,
    pub marks: Vec<Vec2>,
    pub marks_shown: bool,
    pub marks_dropped: bool,
    stabilised: bool,
    transmitting: bool,
    /// Own ship's dead-reckoned position at the last call.
    travelled: Vec2,
}

impl Default for Tools {
    fn default() -> Self {
        Self {
            markers: Self::MARKERS,
            origin: None,
            origin_dropped: false,
            lines: [None; 4],
            lines_shown: true,
            editing: None,
            cursor: RotatingCursor {
                shown: false,
                full: false,
                bearing: 0.0,
            },
            marks: Vec::new(),
            marks_shown: true,
            marks_dropped: false,
            stabilised: false,
            transmitting: false,
            travelled: Vec2::ZERO,
        }
    }
}

impl Tools {
    /// Settings the markers come back to.
    const MARKERS: [Marker; 2] = [Marker::new(5.0, 2.5), Marker::new(355.0, 4.5)];

    /// Follows own ship and the modes of the radar.
    pub fn follow(&mut self, travelled: Vec2, heading: f64, stabilised: bool, transmitting: bool) {
        let moved = travelled - self.travelled;
        self.travelled = travelled;
        if transmitting != self.transmitting {
            self.transmitting = transmitting;
            for marker in &mut self.markers {
                marker.ebl = false;
                marker.vrm = false;
            }
        }
        if stabilised != self.stabilised {
            self.stabilised = stabilised;
            self.markers = Self::MARKERS;
            self.origin = None;
            self.origin_dropped = false;
            self.marks.clear();
            // Lines stay where they are, only their bearing reads otherwise.
            let change = if stabilised { heading } else { -heading };
            for line in self.lines.iter_mut().flatten() {
                line.bearing = wrap_tau(line.bearing + change);
            }
            self.cursor.bearing = wrap_tau(self.cursor.bearing + change);
            return;
        }
        if self.origin_dropped
            && let Some(origin) = &mut self.origin
        {
            *origin = *origin - moved;
        }
        if self.marks_dropped {
            for mark in &mut self.marks {
                *mark = *mark - moved;
            }
        }
    }

    /// Starts or stops editing an index line, created if need be.
    pub fn edit_line(&mut self, index: usize) {
        if self.editing == Some(index) {
            self.editing = None;
            return;
        }
        self.editing = Some(index);
        self.lines_shown = true;
        if self.lines[index].is_none() {
            // Parallel to another line, or across the display.
            let bearing = self
                .lines
                .iter()
                .flatten()
                .next()
                .map_or(std::f64::consts::FRAC_PI_2, |line| line.bearing);
            self.lines[index] = Some(IndexLine {
                bearing,
                offset: 0.0,
                dashed: false,
            });
        }
    }

    pub fn edited_line(&mut self) -> Option<&mut IndexLine> {
        self.lines[self.editing?].as_mut()
    }

    /// Adds a mark. Returns false when there are already too many.
    pub fn add_mark(&mut self, place: Vec2) -> bool {
        let room = self.marks.len() < MOST_MARKS;
        if room {
            self.marks.push(place);
        }
        room
    }

    /// Removes the mark closest to a place, if one is close enough.
    pub fn remove_mark(&mut self, place: Vec2, range: f64) {
        let distance = |mark: &Vec2| (*mark - place).length();
        let closest = (0..self.marks.len())
            .min_by(|&a, &b| distance(&self.marks[a]).total_cmp(&distance(&self.marks[b])));
        if let Some(index) = closest
            && distance(&self.marks[index]) < REACH * range
        {
            self.marks.remove(index);
        }
    }

    /// Marks left behind and marks carried along are never mixed.
    pub fn toggle_mark_mode(&mut self) {
        self.marks_dropped = !self.marks_dropped;
        self.marks.clear();
    }
}

/// Turns a vector clockwise.
pub fn turned(v: Vec2, angle: f64) -> Vec2 {
    Vec2::from_bearing(v.bearing() + angle, v.length())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::FRAC_PI_2;

    fn stabilised() -> Tools {
        let mut tools = Tools::default();
        tools.follow(Vec2::ZERO, 0.0, true, true);
        tools
    }

    #[test]
    fn defaults_come_back_when_the_compass_mode_changes() {
        let mut tools = stabilised();
        tools.markers[0] = Marker {
            ebl: true,
            ..Marker::new(80.0, 1.0)
        };
        tools.marks.push(Vec2::ZERO);
        tools.follow(Vec2::ZERO, 0.0, false, true);
        assert_eq!(tools.markers, Tools::MARKERS);
        assert!(tools.marks.is_empty());
        assert!((tools.markers[0].bearing.to_degrees() - 5.0).abs() < 1e-9);
    }

    #[test]
    fn standby_only_switches_markers_off() {
        let mut tools = stabilised();
        tools.markers[0] = Marker {
            vrm: true,
            ..Marker::new(80.0, 1.0)
        };
        tools.follow(Vec2::ZERO, 0.0, true, false);
        assert_eq!(tools.markers[0], Marker::new(80.0, 1.0));
    }

    #[test]
    fn dropped_things_are_left_behind() {
        let mut tools = stabilised();
        tools.origin = Some(Vec2::new(0.0, 1000.0));
        tools.add_mark(Vec2::new(500.0, 0.0));
        let step = Vec2::new(0.0, 100.0);
        tools.follow(step, 0.0, true, true);
        assert_eq!(tools.origin, Some(Vec2::new(0.0, 1000.0)), "carried");
        tools.origin_dropped = true;
        tools.marks_dropped = true;
        tools.follow(step * 2.0, 0.0, true, true);
        assert_eq!(tools.origin, Some(Vec2::new(0.0, 900.0)));
        assert_eq!(tools.marks[0], Vec2::new(500.0, -100.0));
    }

    #[test]
    fn index_lines_slide_and_turn() {
        let mut tools = Tools::default();
        tools.edit_line(2);
        let line = tools.edited_line().expect("line 3 is being edited");
        assert!((line.bearing - FRAC_PI_2).abs() < 1e-9, "across at first");
        line.slide_to(Vec2::new(300.0, -800.0));
        assert!((line.offset - 800.0).abs() < 1e-9);
        assert!((line.pivot() - Vec2::new(0.0, -800.0)).length() < 1e-6);
        // Turned to go through a point, it keeps its distance.
        let point = Vec2::new(2000.0, 500.0);
        line.turn_to(point);
        let along = Vec2::from_bearing(line.bearing, 1.0);
        let from_pivot = point - line.pivot();
        let across = from_pivot - along * from_pivot.dot(along);
        assert!(across.length() < 1e-6, "goes through the point");
        assert!((line.pivot().length() - 800.0).abs() < 1e-6);

        let bearing = line.bearing;
        tools.edit_line(0);
        assert_eq!(tools.edited_line().map(|l| l.bearing), Some(bearing));
        tools.edit_line(0);
        assert_eq!(tools.editing, None, "a second click ends the edition");
    }

    #[test]
    fn index_lines_keep_their_place_between_modes() {
        let mut tools = Tools::default();
        tools.edit_line(0);
        tools.follow(Vec2::ZERO, 1.0, true, false);
        let bearing = tools.lines[0].map(|l| l.bearing);
        assert_eq!(bearing, Some(FRAC_PI_2 + 1.0));
    }

    #[test]
    fn marks_are_limited_and_removed_by_pointing() {
        let mut tools = stabilised();
        for i in 0..MOST_MARKS {
            assert!(tools.add_mark(Vec2::new(i as f64 * 500.0, 0.0)));
        }
        assert!(!tools.add_mark(Vec2::ZERO));
        tools.remove_mark(Vec2::new(1010.0, 0.0), 6000.0);
        assert_eq!(tools.marks.len(), MOST_MARKS - 1);
        tools.remove_mark(Vec2::new(0.0, 4000.0), 6000.0);
        assert_eq!(tools.marks.len(), MOST_MARKS - 1, "nothing there");
        tools.toggle_mark_mode();
        assert!(tools.marks.is_empty());
    }
}
