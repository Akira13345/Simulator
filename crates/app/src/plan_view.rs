//! Provisional view from above, north up and centred on own ship.

use eframe::egui::{Align2, Color32, FontId, Painter, Pos2, Rect, Sense, Shape, Stroke, Ui, vec2};
use sim::Vec2;
use sim::geo::NM;

use crate::simulator::Simulator;

/// Radii that can be displayed, in nautical miles.
const RANGES: [f64; 7] = [0.5, 1.0, 1.5, 3.0, 6.0, 12.0, 24.0];
pub const DEFAULT_RANGE: usize = 4;
/// Speed vectors show the distance run in this many seconds.
const VECTOR_TIME: f64 = 360.0;
/// Smallest drawn length of a ship, in points.
const SMALLEST_SHIP: f32 = 12.0;

const SEA: Color32 = Color32::from_rgb(10, 30, 48);
const GRID: Color32 = Color32::from_rgb(44, 74, 98);
const TEXT: Color32 = Color32::from_rgb(150, 178, 198);
const OWN: Color32 = Color32::from_rgb(240, 240, 240);
const TARGET: Color32 = Color32::from_rgb(240, 196, 80);

pub fn show(sim: &mut Simulator, ui: &mut Ui) {
    let (response, painter) = ui.allocate_painter(ui.available_size(), Sense::hover());
    let rect = response.rect;
    painter.rect_filled(rect, 0.0, SEA);

    if response.hovered() {
        zoom(sim, ui);
    }

    let range = RANGES[sim.plan_range];
    let view = View {
        centre: rect.center(),
        origin: sim.world.own.position(),
        points_per_metre: (rect.width().min(rect.height()) / 2.0 - 16.0) / (range * NM) as f32,
    };

    for ring in 1..=3 {
        let miles = range * f64::from(ring) / 3.0;
        let radius = (miles * NM) as f32 * view.points_per_metre;
        painter.circle_stroke(view.centre, radius, Stroke::new(1.0, GRID));
        painter.text(
            view.centre + vec2(4.0, -radius),
            Align2::LEFT_TOP,
            miles_label(miles),
            FontId::proportional(11.0),
            TEXT,
        );
    }

    for target in &sim.world.targets {
        let (length, beam) = target.kind.dimensions();
        let hull = (length, beam, target.heading());
        view.ship(&painter, target.position(), target.velocity(), hull, TARGET);
        painter.text(
            view.to_screen(target.position()) + vec2(12.0, 8.0),
            Align2::LEFT_TOP,
            &target.name,
            FontId::proportional(12.0),
            TARGET,
        );
    }
    let own = &sim.world.own;
    let p = own.particulars();
    let hull = (p.length, p.beam, own.heading());
    view.ship(&painter, own.position(), own.velocity(), hull, OWN);

    legend(&painter, rect, range);
}

fn zoom(sim: &mut Simulator, ui: &Ui) {
    // One step per notch, whatever the speed of the wheel or trackpad.
    let id = ui.scope_id().with("zoom");
    let scroll = ui.input(|i| i.smooth_scroll_delta().y);
    let mut total = ui.data(|d| d.get_temp::<f32>(id)).unwrap_or(0.0) + scroll;
    while total >= 40.0 {
        sim.plan_range = sim.plan_range.saturating_sub(1);
        total -= 40.0;
    }
    while total <= -40.0 {
        sim.plan_range = (sim.plan_range + 1).min(RANGES.len() - 1);
        total += 40.0;
    }
    ui.data_mut(|d| d.insert_temp(id, total));
}

fn miles_label(miles: f64) -> String {
    let text = format!("{miles:.2}");
    let text = text.trim_end_matches('0').trim_end_matches('.');
    format!("{text} NM")
}

fn legend(painter: &Painter, rect: Rect, range: f64) {
    let lines = [
        format!("Rayon {} (molette)", miles_label(range)),
        format!("Vecteurs {:.0} min", VECTOR_TIME / 60.0),
        "Flèches : machine et barre · X : zéro · A : pilote auto · Espace : pause".to_owned(),
    ];
    painter.text(
        rect.left_bottom() + vec2(10.0, -10.0),
        Align2::LEFT_BOTTOM,
        lines.join("\n"),
        FontId::proportional(12.0),
        TEXT,
    );
}

/// Placement of the local plane on the screen.
struct View {
    centre: Pos2,
    origin: Vec2,
    points_per_metre: f32,
}

impl View {
    fn to_screen(&self, p: Vec2) -> Pos2 {
        let d = p - self.origin;
        self.centre + vec2(d.x as f32, -d.y as f32) * self.points_per_metre
    }

    /// Hull outline and speed vector; `hull` is length, beam and heading.
    fn ship(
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
