//! Drawing and planning of the route of own ship, on the electronic chart
//! and on the chart of the instructor.

use eframe::egui::{
    Color32, CursorIcon, Painter, PointerButton, Pos2, Response, Shape, Stroke, vec2,
};
use sim::geo::NM;
use sim::{Area, Route, Vec2, Waypoint, World};

use crate::sea_chart::{View, text};

/// Distance from the route shown on both sides.
pub const CORRIDOR: f64 = 0.5 * NM;
/// Land closer than this to a leg raises an alarm.
const CLEAR_OF_LAND: f64 = 0.2 * NM;
/// How close to a waypoint or to a leg a click must be, in points.
const REACH: f32 = 14.0;
const NEAR_LEG: f32 = 8.0;

/// What the mouse does, for the person who plans a route.
pub const HELP: &str =
    "Clic : ajouter ou insérer un point · Glisser : déplacer · Clic droit : supprimer";

/// Whether a leg passes too close to the land.
pub fn is_unsafe(area: Option<&Area>, from: Vec2, to: Vec2) -> bool {
    area.is_some_and(|area| area.is_leg_near_land(from, to, CLEAR_OF_LAND))
}

/// Mouse of the person who plans the route.
#[derive(Debug, Default)]
pub struct Planner {
    /// Waypoint held.
    grab: Option<usize>,
}

impl Planner {
    /// Changes the route, and returns how much the chart itself was dragged.
    pub fn mouse(&mut self, world: &mut World, view: &View, response: &Response) -> Option<Vec2> {
        if response.hovered() {
            response.ctx.set_cursor_icon(CursorIcon::Crosshair);
        }
        let pointer = response.interact_pointer_pos()?;
        if response.drag_started_by(PointerButton::Primary) {
            // Where the button went down, not where the pointer is by now.
            let origin = response.ctx.input(|i| i.pointer.press_origin());
            self.grab = waypoint(world, view, origin.unwrap_or(pointer));
        }
        let mut dragged = None;
        if response.dragged_by(PointerButton::Primary) {
            let shift = view.to_sea(pointer) - view.to_sea(pointer - response.drag_delta());
            match (self.grab, &mut world.route) {
                (Some(rank), Some(route)) => route.shift(rank, shift),
                _ => dragged = Some(shift),
            }
        }
        if response.drag_stopped() {
            self.grab = None;
        }
        let under = waypoint(world, view, pointer);
        if response.clicked() && under.is_none() {
            add(world, view, pointer);
        }
        if response.secondary_clicked()
            && let (Some(rank), Some(route)) = (under, &mut world.route)
            && !route.remove(rank)
        {
            world.route = None;
        }
        dragged
    }
}

/// Waypoint under the pointer.
fn waypoint(world: &World, view: &View, at: Pos2) -> Option<usize> {
    let points = world.route.as_ref()?.points().iter().enumerate();
    points
        .map(|(rank, point)| (rank, view.to_screen(point.place).distance(at)))
        .filter(|(_, away)| *away < REACH)
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(rank, _)| rank)
}

/// Adds a waypoint in the leg under the pointer, or at the end.
fn add(world: &mut World, view: &View, at: Pos2) {
    let place = view.to_sea(at);
    let Some(route) = &mut world.route else {
        // The first leg starts from own ship.
        let point = |name: &str, place| Waypoint {
            name: name.to_owned(),
            place,
        };
        let start = point("WP 1", world.own.position());
        world.route = Route::new(vec![start, point("WP 2", place)]);
        return;
    };
    let away = |leg: &[Waypoint]| {
        let (from, to) = (view.to_screen(leg[0].place), view.to_screen(leg[1].place));
        let along = to - from;
        let part = (at - from).dot(along) / along.length_sq().max(1.0);
        (from + along * part.clamp(0.0, 1.0)).distance(at)
    };
    let legs = route.points().windows(2).map(away).enumerate();
    let nearest = legs.min_by(|a, b| a.1.total_cmp(&b.1));
    let rank = match nearest {
        Some((leg, away)) if away < NEAR_LEG => leg + 1,
        _ => route.points().len(),
    };
    route.insert(rank, place);
}

/// Legs with their courses, the corridor around them, and the waypoints. Legs
/// too close to the land take the colour of danger.
pub fn draw(world: &World, view: &View, (colour, danger): (Color32, Color32), painter: &Painter) {
    let Some(route) = &world.route else {
        return;
    };
    let points = route.points();
    for (i, leg) in points.windows(2).enumerate() {
        let (from, to) = (leg[0].place, leg[1].place);
        let course = (to - from).bearing();
        let colour = if is_unsafe(world.area, from, to) {
            danger
        } else {
            colour
        };
        let line = [view.to_screen(from), view.to_screen(to)];
        let width = if i + 1 == route.next() { 3.0 } else { 1.8 };
        painter.line_segment(line, Stroke::new(width, colour));
        for side in [-1.0, 1.0] {
            let aside = Vec2::from_bearing(course + side * std::f64::consts::FRAC_PI_2, CORRIDOR);
            let line = [view.to_screen(from + aside), view.to_screen(to + aside)];
            let thin = Stroke::new(1.0, colour.gamma_multiply(0.6));
            // Dashes are only made where they can be seen.
            if let Some(line) = view.clip(line) {
                painter.extend(Shape::dashed_line(&line, thin, 6.0, 5.0));
            }
        }
        if line[0].distance(line[1]) > 90.0 {
            let middle = line[0] + (line[1] - line[0]) * 0.5;
            let degrees = course.to_degrees().round() as u32 % 360;
            let label = format!("{degrees:03}°");
            text(painter, middle + vec2(8.0, -16.0), &label, 13.0, colour);
        }
    }
    for point in points {
        let at = view.to_screen(point.place);
        painter.circle_stroke(at, 6.0, Stroke::new(2.0, colour));
        text(painter, at + vec2(9.0, 4.0), &point.name, 12.0, colour);
    }
}
