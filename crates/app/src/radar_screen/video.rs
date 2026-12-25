//! Everything drawn inside the video circle and around its edge.

use eframe::egui::{Align2, Pos2, Shape, Stroke, pos2, vec2};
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

    /// Where a line leaving own ship on a true bearing meets the circle.
    pub fn edge(&self, bearing: f64) -> Pos2 {
        let line = Vec2::from_bearing(bearing - self.top, 1.0);
        let across = self.own.dot(line);
        let distance = -across + (across * across + 1.0 - self.own.dot(self.own)).sqrt();
        let p = self.own + line * distance;
        CENTRE + vec2(p.x as f32, -p.y as f32) * RADIUS
    }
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
    let mut run: Vec<Pos2> = Vec::new();
    for step in 0..=ARC_STEPS {
        let (sin, cos) = (step as f32 / ARC_STEPS as f32 * std::f32::consts::TAU).sin_cos();
        let point = centre + vec2(sin, cos) * radius;
        if inside(point) {
            run.push(c.to_screen(point));
        }
        if !inside(point) || step == ARC_STEPS {
            c.add(Shape::line(std::mem::take(&mut run), stroke));
        }
    }
}

pub fn heading_line(c: &Canvas, chart: &Chart, heading: f64) {
    let stroke = Stroke::new(1.0, c.palette.heading_line);
    let own = c.to_screen(chart.place(Vec2::ZERO));
    c.painter()
        .line_segment([own, c.to_screen(chart.edge(heading))], stroke);
    c.painter()
        .circle_filled(own, 3.0 * c.scale(), c.palette.heading_line);
}

/// Reminder of the heading at the edge, for when own ship is off-centre.
pub fn heading_mark(c: &Canvas, chart: &Chart, heading: f64) {
    let colour = c.palette.heading_line;
    let out = Vec2::from_bearing(heading - chart.top, 1.0);
    let out = vec2(out.x as f32, -out.y as f32);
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
    fn edge_lies_on_the_circle() {
        for bearing in [0.0, 1.0, 2.5, 4.0] {
            let edge = CHART.edge(bearing);
            assert!((edge.distance(CENTRE) - RADIUS).abs() < 0.01);
            let direction = CHART.locate(edge).bearing();
            assert!(sim::geo::wrap_pi(direction - bearing).abs() < 1e-3);
        }
    }
}
