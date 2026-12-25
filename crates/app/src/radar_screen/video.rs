//! Everything drawn inside the video circle and around its edge.

use eframe::egui::{self, Align2, Pos2, Shape, Stroke, pos2, vec2};
use sim::Vec2;

use super::canvas::Canvas;

/// Centre of the video circle on the grid.
pub const CENTRE: Pos2 = pos2(595.0, 555.0);
/// Radius of the video circle on the grid.
pub const RADIUS: f32 = 535.0;
/// Segments used for a circle that has to be cut.
const ARC_STEPS: u32 = 720;

/// Correspondence between the display and the sea around own ship.
#[derive(Debug, Clone, Copy)]
pub struct Chart {
    /// True bearing at the top.
    pub top: f64,
    /// Range scale in metres.
    pub range: f64,
    /// Own ship from the centre in radii, right and up.
    pub own: Vec2,
}

impl Chart {
    /// Position on the grid of a point given in metres from own ship.
    pub fn place(&self, from_own: Vec2) -> Pos2 {
        let turned = Vec2::from_bearing(from_own.bearing() - self.top, from_own.length());
        let p = self.own + turned * (1.0 / self.range);
        CENTRE + vec2(p.x as f32, -p.y as f32) * RADIUS
    }

    /// Point in metres from own ship shown at a position on the grid.
    pub fn locate(&self, at: Pos2) -> Vec2 {
        let p = (at - CENTRE) / RADIUS;
        let turned = Vec2::new(f64::from(p.x), f64::from(-p.y)) - self.own;
        Vec2::from_bearing(turned.bearing() + self.top, turned.length() * self.range)
    }

    /// Direction on the grid of a true bearing.
    pub fn direction(&self, bearing: f64) -> egui::Vec2 {
        let out = Vec2::from_bearing(bearing - self.top, 1.0);
        vec2(out.x as f32, -out.y as f32)
    }
}

/// Where a line through a point meets the video circle, as distances from
/// that point. `out` is its direction, of length one.
pub fn chord(point: Pos2, out: egui::Vec2) -> Option<(f32, f32)> {
    let from_centre = point - CENTRE;
    let along = from_centre.dot(out);
    let inside = along * along + RADIUS * RADIUS - from_centre.length_sq();
    let half = (inside > 0.0).then(|| inside.sqrt())?;
    Some((-along - half, -along + half))
}

pub fn line(c: &Canvas, ends: [Pos2; 2], stroke: Stroke, dashed: bool) {
    let ends = ends.map(|p| c.to_screen(p));
    if dashed {
        c.add(Shape::dashed_line(&ends, stroke, 9.0, 6.0));
    } else {
        c.add(Shape::line_segment(ends, stroke));
    }
}

/// Part of a line that lies inside the video circle.
pub fn segment(c: &Canvas, ends: [Pos2; 2], stroke: Stroke, dashed: bool) {
    let [from, to] = ends;
    let length = from.distance(to);
    if length < 0.1 {
        return;
    }
    let out = (to - from) / length;
    if let Some((enter, leave)) = chord(from, out) {
        let (first, last) = (enter.max(0.0), leave.min(length));
        if first < last {
            line(c, [from + out * first, from + out * last], stroke, dashed);
        }
    }
}

/// Closed shape around the given corners.
pub fn outline(c: &Canvas, corners: &[Pos2], stroke: Stroke, dashed: bool) {
    let points: Vec<Pos2> = corners
        .iter()
        .chain(corners.first())
        .map(|&corner| c.to_screen(corner))
        .collect();
    if dashed {
        c.add(Shape::dashed_line(&points, stroke, 4.0, 3.0));
    } else {
        c.add(Shape::line(points, stroke));
    }
}

/// Square around the video circle.
pub fn circle_area() -> egui::Rect {
    egui::Rect::from_center_size(CENTRE, vec2(2.0, 2.0) * RADIUS)
}

pub fn inside(at: Pos2) -> bool {
    at.distance(CENTRE) < RADIUS
}

/// Bearing scale around the circle. `top` is the reading at the top.
pub fn bearing_scale(c: &Canvas, top: f64) {
    let colour = c.palette.text;
    let thin = Stroke::new((1.2 * c.scale()).max(0.6), colour);
    let thick = Stroke::new((3.0 * c.scale()).max(1.0), colour);
    for degree in 0..360u32 {
        let (sin, cos) = (f64::from(degree).to_radians() - top).sin_cos();
        let out = vec2(sin as f32, -cos as f32);
        let at = |radius: f32| c.to_screen(CENTRE + out * radius);
        let (length, stroke) = match degree {
            d if d.is_multiple_of(10) => (4.0, thick),
            d if d.is_multiple_of(5) => (7.0, thick),
            _ => (3.0, thin),
        };
        let start = RADIUS + 3.0;
        c.painter()
            .line_segment([at(start), at(start + length)], stroke);
        if degree.is_multiple_of(10) {
            let position = CENTRE + out * vec2(RADIUS + 21.0, RADIUS + 14.0);
            let label = format!("{degree:03}");
            c.text(position, Align2::CENTER_CENTER, &label, 14.5, colour);
        }
    }
}

pub fn rim(c: &Canvas) {
    let stroke = Stroke::new(1.0, c.palette.rim);
    c.painter()
        .circle_stroke(c.to_screen(CENTRE), RADIUS * c.scale(), stroke);
}

/// Number of range rings between own ship and the edge.
pub fn ring_count(range_scale: f64) -> u32 {
    // Five rings where a sixth of the scale would not be a round distance.
    if range_scale < 0.75 { 5 } else { 6 }
}

pub fn rings(c: &Canvas, chart: &Chart, count: u32) {
    let stroke = Stroke::new(1.0, c.palette.rings);
    let own = chart.place(Vec2::ZERO);
    let step = RADIUS / count as f32;
    // Off-centre, rings go on up to the far side of the circle.
    let farthest = (f64::from(count) * (1.0 + chart.own.length())).ceil() as u32;
    for ring in 1..=farthest {
        if ring == count && chart.own == Vec2::ZERO {
            break;
        }
        circle(c, own, step * ring as f32, stroke);
    }
}

/// Circle around a point of the grid, cut at the edge of the video circle.
pub fn circle(c: &Canvas, centre: Pos2, radius: f32, stroke: Stroke) {
    if centre.distance(CENTRE) + radius <= RADIUS {
        c.painter()
            .circle_stroke(c.to_screen(centre), radius * c.scale(), stroke);
        return;
    }
    arc(c, centre, radius, 0.0, std::f64::consts::TAU, stroke);
}

/// Part of a circle, going clockwise from an angle measured from the top.
pub fn arc(c: &Canvas, centre: Pos2, radius: f32, start: f64, width: f64, stroke: Stroke) {
    let steps = (width / std::f64::consts::TAU * f64::from(ARC_STEPS)).ceil() as u32;
    let mut run: Vec<Pos2> = Vec::new();
    for step in 0..=steps {
        let angle = start + width * f64::from(step) / f64::from(steps.max(1));
        let (sin, cos) = (angle as f32).sin_cos();
        let point = centre + vec2(sin, -cos) * radius;
        if inside(point) {
            run.push(c.to_screen(point));
        }
        if !inside(point) || step == steps {
            c.add(Shape::line(std::mem::take(&mut run), stroke));
        }
    }
}

pub fn heading_line(c: &Canvas, chart: &Chart, heading: f64) {
    let stroke = Stroke::new(1.0, c.palette.heading_line);
    let own = chart.place(Vec2::ZERO);
    let out = chart.direction(heading);
    if let Some((_, edge)) = chord(own, out) {
        line(c, [own, own + out * edge], stroke, false);
    }
    c.painter()
        .circle_filled(c.to_screen(own), 3.0 * c.scale(), stroke.color);
}

/// Reminder of the heading at the edge, for when own ship is off-centre.
pub fn heading_mark(c: &Canvas, chart: &Chart, heading: f64) {
    let colour = c.palette.heading_line;
    let out = chart.direction(heading);
    let at = |radius: f32| CENTRE + out * radius;
    let ends = [c.to_screen(at(RADIUS)), c.to_screen(at(RADIUS - 22.0))];
    c.painter().line_segment(ends, Stroke::new(1.5, colour));
    c.text(at(RADIUS - 34.0), Align2::CENTER_CENTER, "*", 30.0, colour);
}

/// Small cross that replaces the mouse arrow inside the circle.
pub fn cursor(c: &Canvas, at: Pos2) {
    let stroke = Stroke::new(1.0, c.palette.cursor);
    for arm in [vec2(13.0, 0.0), vec2(0.0, 13.0)] {
        let ends = [c.to_screen(at - arm), c.to_screen(at + arm)];
        c.painter().line_segment(ends, stroke);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CHART: Chart = Chart {
        top: 1.0,
        range: 6000.0,
        own: Vec2::new(0.3, -0.5),
    };

    #[test]
    fn place_and_locate_are_opposite() {
        let point = Vec2::new(1500.0, -2300.0);
        let back = CHART.locate(CHART.place(point));
        assert!((back - point).length() < 1.0, "{back:?}");
    }

    #[test]
    fn chords_end_on_the_circle() {
        let own = CHART.place(Vec2::ZERO);
        for bearing in [0.0, 1.0, 2.5, 4.0] {
            let out = CHART.direction(bearing);
            let (back, ahead) = chord(own, out).expect("own ship is inside");
            assert!(back < 0.0 && ahead > 0.0);
            for end in [own + out * back, own + out * ahead] {
                assert!((end.distance(CENTRE) - RADIUS).abs() < 0.01);
            }
            let direction = CHART.locate(own + out * ahead).bearing();
            assert!(sim::geo::wrap_pi(direction - bearing).abs() < 1e-3);
        }
        let outside = CENTRE + vec2(2.0 * RADIUS, 0.0);
        assert_eq!(chord(outside, vec2(0.0, 1.0)), None);
    }
}
