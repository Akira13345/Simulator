//! Chart drawn north up: land, traffic lanes, marks and ships. It serves the
//! instructor and the electronic chart of the bridge.

use std::collections::VecDeque;
use std::sync::Arc;

use eframe::egui::{Align2, Color32, FontId, Mesh, Painter, Pos2, Rect, Shape, Stroke, vec2};
use sim::geo::NM;
use sim::{Area, AreaKind, Mark, MarkKind, Vec2, World};

use crate::land::{self, CREDIT};

/// Speed vectors show the distance run in this many seconds.
pub const VECTOR_TIME: f64 = 360.0;
/// Smallest drawn length of a ship, in points.
const SMALLEST_SHIP: f32 = 14.0;
/// Smallest distance drawn between two points of the coast, in points.
const COAST_DETAIL: f32 = 1.5;
/// Distance between two arrows along a traffic lane, in metres.
const ARROWS: f64 = 4.0 * NM;
/// Points in a nautical mile above which the marks, then their names, are drawn.
const MARKS_FROM: f32 = 9.0;
const NAMES_FROM: f32 = 55.0;

/// Colours of a chart.
pub struct Colours {
    pub sea: Color32,
    pub land: Color32,
    pub coast: Color32,
    pub lanes: Color32,
    pub text: Color32,
}

/// Triangles of the land, kept from one picture to the next.
#[derive(Default)]
pub struct LandCache(Option<(AreaKind, Vec<[Vec2; 3]>)>);

impl LandCache {
    /// Draws the sea, and what is known of the waters around.
    pub fn draw(&mut self, world: &World, view: &View, painter: &Painter) {
        painter.rect_filled(view.rect, 0.0, view.colours.sea);
        let Some(area) = world.area else {
            return;
        };
        if self.0.as_ref().is_none_or(|(kind, _)| *kind != area.kind) {
            self.0 = Some((area.kind, land::triangles(area, 4)));
        }
        if let Some((_, land)) = &self.0 {
            view.land(painter, area, land);
        }
        view.marks(painter, area);
        painter.text(
            view.rect.right_bottom() + vec2(-10.0, -8.0),
            Align2::RIGHT_BOTTOM,
            CREDIT,
            FontId::proportional(12.0),
            view.colours.text,
        );
    }
}

pub fn text(painter: &Painter, at: Pos2, text: &str, size: f32, colour: Color32) {
    painter.text(
        at,
        Align2::LEFT_TOP,
        text,
        FontId::proportional(size),
        colour,
    );
}

/// Colours of a mark, from the bottom to the top.
fn mark_colours(mark: &Mark) -> [Color32; 3] {
    const RED: Color32 = Color32::from_rgb(230, 60, 60);
    const GREEN: Color32 = Color32::from_rgb(50, 190, 100);
    const YELLOW: Color32 = Color32::from_rgb(250, 220, 60);
    const DARK: Color32 = Color32::from_gray(20);
    match mark.kind {
        MarkKind::Port | MarkKind::LightVessel => [RED; 3],
        MarkKind::Starboard => [GREEN; 3],
        MarkKind::North => [YELLOW, YELLOW, DARK],
        MarkKind::South => [DARK, DARK, YELLOW],
        MarkKind::East => [DARK, YELLOW, DARK],
        MarkKind::West => [YELLOW, DARK, YELLOW],
        MarkKind::IsolatedDanger => [DARK, RED, DARK],
        MarkKind::SafeWater => [RED, Color32::WHITE, RED],
        MarkKind::Special => [YELLOW; 3],
        MarkKind::Lighthouse | MarkKind::Beacon => [Color32::WHITE; 3],
    }
}

/// Placement of the local plane on the screen.
pub struct View {
    pub rect: Rect,
    pub origin: Vec2,
    pub points_per_metre: f32,
    pub colours: &'static Colours,
}

impl View {
    pub fn to_screen(&self, p: Vec2) -> Pos2 {
        let d = p - self.origin;
        self.rect.center() + vec2(d.x as f32, -d.y as f32) * self.points_per_metre
    }

    pub fn to_sea(&self, p: Pos2) -> Vec2 {
        let d = p - self.rect.center();
        let metres = 1.0 / f64::from(self.points_per_metre);
        self.origin + Vec2::new(f64::from(d.x), -f64::from(d.y)) * metres
    }

    /// Whether something between two corners may be on the screen.
    fn shows(&self, places: &[Pos2]) -> bool {
        Rect::from_points(places).intersects(self.rect)
    }

    /// Part of a line that is on the screen.
    pub fn clip(&self, [from, to]: [Pos2; 2]) -> Option<[Pos2; 2]> {
        let (along, rect) = (to - from, self.rect.expand(8.0));
        let (mut first, mut last) = (0f32, 1f32);
        for (start, step, low, high) in [
            (from.x, along.x, rect.left(), rect.right()),
            (from.y, along.y, rect.top(), rect.bottom()),
        ] {
            if step.abs() < 1e-3 {
                if start < low || start > high {
                    return None;
                }
                continue;
            }
            let (a, b) = ((low - start) / step, (high - start) / step);
            first = first.max(a.min(b));
            last = last.min(a.max(b));
        }
        (first < last).then_some([from + along * first, from + along * last])
    }

    pub fn land(&self, painter: &Painter, area: &Area, triangles: &[[Vec2; 3]]) {
        let mut mesh = Mesh::default();
        for triangle in triangles {
            let corners = triangle.map(|p| self.to_screen(p));
            if self.shows(&corners) {
                let first = mesh.vertices.len() as u32;
                for corner in corners {
                    mesh.colored_vertex(corner, self.colours.land);
                }
                mesh.add_triangle(first, first + 1, first + 2);
            }
        }
        painter.add(Shape::Mesh(Arc::new(mesh)));

        let coast = Stroke::new(1.0, self.colours.coast);
        for outline in &area.land {
            let mut line = Vec::new();
            let mut last = outline[outline.len() - 1];
            for &point in outline {
                if area.is_limit(last, point) {
                    self.line(painter, std::mem::take(&mut line), coast);
                }
                line.push(self.to_screen(point));
                last = point;
            }
            if !area.is_limit(last, outline[0]) {
                line.push(self.to_screen(outline[0]));
            }
            self.line(painter, line, coast);
        }
        let on_screen = |line: &Vec<Vec2>| line.iter().map(|&p| self.to_screen(p)).collect();
        for wall in &area.walls {
            self.line(
                painter,
                on_screen(wall),
                Stroke::new(1.5, self.colours.coast),
            );
        }

        let thin = Stroke::new(1.0, self.colours.lanes);
        for zone in &area.zones {
            self.line(painter, on_screen(zone), thin);
        }
        for boundary in &area.boundaries {
            let line: Vec<Pos2> = on_screen(boundary);
            if self.shows(&line) {
                painter.extend(Shape::dashed_line(&line, thin, 8.0, 5.0));
            }
        }
        for lane in &area.lanes {
            for leg in lane.windows(2) {
                let (length, bearing) = ((leg[1] - leg[0]).length(), (leg[1] - leg[0]).bearing());
                let count = (length / ARROWS).ceil();
                for i in 0..count as usize {
                    let at = leg[0] + (leg[1] - leg[0]) * ((i as f64 + 0.5) / count);
                    self.arrow(painter, at, bearing);
                }
            }
        }
    }

    /// Buoys and lights, in their own colours.
    pub fn marks(&self, painter: &Painter, area: &Area) {
        let scale = self.points_per_metre * NM as f32;
        if scale < MARKS_FROM {
            return;
        }
        for mark in &area.marks {
            let at = self.to_screen(mark.position);
            if !self.rect.expand(20.0).contains(at) {
                continue;
            }
            let whole = Rect::from_center_size(at, vec2(6.0, 8.0));
            painter.rect_filled(whole, 0.0, Color32::from_gray(130));
            for (i, colour) in mark_colours(mark).into_iter().enumerate() {
                let band =
                    Rect::from_center_size(at + vec2(0.0, 2.0 - 2.0 * i as f32), vec2(4.0, 2.0));
                painter.rect_filled(band, 0.0, colour);
            }
            if scale > NAMES_FROM {
                text(
                    painter,
                    at + vec2(6.0, -6.0),
                    &mark.name,
                    10.0,
                    self.colours.text,
                );
            }
        }
    }

    /// Line without the details too small to be seen.
    fn line(&self, painter: &Painter, mut points: Vec<Pos2>, stroke: Stroke) {
        if points.len() < 2 || !self.shows(&points) {
            return;
        }
        let end = points[points.len() - 1];
        let mut last = points[0];
        let mut is_first = true;
        points.retain(|&point| {
            let kept = is_first || point.distance(last) > COAST_DETAIL;
            is_first = false;
            if kept {
                last = point;
            }
            kept
        });
        points.push(end);
        painter.add(Shape::line(points, stroke));
    }

    /// Direction of the traffic.
    fn arrow(&self, painter: &Painter, at: Vec2, bearing: f64) {
        let at = self.to_screen(at);
        if self.rect.expand(30.0).contains(at) {
            let along = vec2(bearing.sin() as f32, -bearing.cos() as f32);
            let start = at - along * 18.0;
            painter.arrow(start, along * 36.0, Stroke::new(1.5, self.colours.lanes));
        }
    }

    pub fn track(&self, painter: &Painter, passed: &[Vec2], now: Vec2, colour: Color32) {
        let line = passed.iter().chain([&now]).map(|&p| self.to_screen(p));
        let stroke = Stroke::new(1.0, colour.gamma_multiply(0.5));
        painter.add(Shape::line(line.collect(), stroke));
    }

    pub fn route(&self, painter: &Painter, from: Vec2, points: &VecDeque<Vec2>, colour: Color32) {
        let line = [&from]
            .into_iter()
            .chain(points)
            .map(|&p| self.to_screen(p));
        let stroke = Stroke::new(1.0, colour);
        painter.extend(Shape::dashed_line(
            &line.collect::<Vec<_>>(),
            stroke,
            6.0,
            5.0,
        ));
        for &point in points {
            painter.circle_stroke(self.to_screen(point), 5.0, Stroke::new(1.5, colour));
        }
    }

    /// Hull outline and speed vector; `hull` is length, beam and heading.
    pub fn ship(
        &self,
        painter: &Painter,
        position: Vec2,
        velocity: Vec2,
        hull: (f64, f64, f64),
        color: Color32,
    ) {
        let (length, beam, heading) = hull;
        let at = self.to_screen(position);
        painter.line_segment(
            [at, self.to_screen(position + velocity * VECTOR_TIME)],
            Stroke::new(1.0, color),
        );

        let drawn = (length as f32 * self.points_per_metre).max(SMALLEST_SHIP);
        // Tiny symbols are drawn wider than the real hull to stay readable.
        let width = (beam as f32 * self.points_per_metre)
            .max(drawn * 0.14)
            .max(5.0);
        let (sin, cos) = (heading as f32).sin_cos();
        let point = |ahead: f32, right: f32| {
            let (a, r) = (ahead * drawn, right * width);
            at + vec2(a * sin + r * cos, -a * cos + r * sin)
        };
        let outline = vec![
            point(0.5, 0.0),
            point(0.3, 0.5),
            point(-0.5, 0.5),
            point(-0.5, -0.5),
            point(0.3, -0.5),
        ];
        painter.add(Shape::convex_polygon(
            outline,
            color.gamma_multiply(0.35),
            Stroke::new(1.5, color),
        ));
    }
}
