//! Guard zones: menu, drawing and edition with the mouse.

use eframe::egui::{Pos2, Rect, Stroke};
use radar::{GuardZone, Scanner};
use sim::geo::wrap_tau;

use super::RadarScreen;
use super::canvas::{Canvas, Keys};
use super::measure::{GRAB, Grab};
use super::video::{self, Chart};

impl RadarScreen {
    /// Moves the edges of the zone being edited.
    pub(super) fn edit_zone(
        &mut self,
        c: &mut Canvas,
        chart: &Chart,
        heading: f64,
        radar: &mut Scanner,
    ) {
        let Some(index) = self.edited_zone else {
            return;
        };
        let zone = &mut radar.zones[index];
        let Some((start, now)) = c.drag_area("GUARD ZONE", video::circle_area()) else {
            self.grab = None;
            return;
        };
        let grab = self
            .grab
            .unwrap_or_else(|| edge(chart, heading, zone, start));
        self.grab = Some(grab);
        let place = chart.locate(now);
        let bearing = wrap_tau(place.bearing() - heading);
        match grab {
            Grab::Start => zone.start = bearing,
            Grab::Stop => zone.stop = bearing,
            Grab::Inner => zone.set_inner(place.length()),
            Grab::Outer => zone.set_outer(place.length()),
            Grab::Pivot | Grab::Line | Grab::Nothing => {}
        }
    }

    /// Ends the edition of a zone, which switches it on.
    pub(super) fn store_zone(&mut self, radar: &mut Scanner) {
        if let Some(index) = self.edited_zone.take() {
            radar.zones[index].on = true;
        }
    }

    pub(super) fn draw_zones(&self, c: &Canvas, chart: &Chart, heading: f64, radar: &Scanner) {
        let colours = [c.palette.target, c.palette.danger];
        for (index, zone) in radar.zones.iter().enumerate() {
            // The other zone is shown too while one is being edited.
            if !zone.on && self.edited_zone.is_none() {
                continue;
            }
            let colour = if self.edited_zone == Some(index) {
                c.palette.active
            } else {
                colours[index]
            };
            let stroke = Stroke::new(1.3, colour);
            let own = chart.place(sim::Vec2::ZERO);
            let on_grid = |range: f64| (range / chart.range) as f32 * video::RADIUS;
            let (inner, outer) = (on_grid(zone.inner()), on_grid(zone.outer()));
            let start = heading + zone.start - chart.top;
            for radius in [inner, outer] {
                video::arc(c, own, radius, start, zone.width(), stroke);
            }
            for end in [zone.start, zone.stop] {
                let out = chart.direction(heading + end);
                video::segment(c, [own + out * inner, own + out * outer], stroke, false);
            }
        }
    }

    pub(super) fn zones_menu(
        &mut self,
        c: &mut Canvas,
        line: impl Fn(usize) -> Rect,
        radar: &mut Scanner,
    ) {
        for (index, zone) in radar.zones.iter_mut().enumerate() {
            let state = match zone.on {
                _ if self.edited_zone == Some(index) => "EDIT",
                true => "ON",
                false => "OFF",
            };
            let name = format!("ZONE {}", index + 1);
            if c.line(&name, line(index), state, Keys::Left).left && self.edited_zone != Some(index)
            {
                zone.on = !zone.on;
            }
        }
    }

    /// Soft keys under the guard zone menu.
    pub(super) fn zone_keys(
        &mut self,
        c: &mut Canvas,
        place: impl Fn(usize, usize) -> Rect,
        radar: &mut Scanner,
    ) {
        for index in 0..radar.zones.len() {
            let name = format!("EDIT {}", index + 1);
            if c.key(&name, place(index + 1, 0), &name, 25.0, Keys::Left)
                .left
            {
                let again = self.edited_zone == Some(index);
                self.store_zone(radar);
                if !again {
                    // A zone does not watch while it is being defined.
                    radar.zones[index].on = false;
                    self.edited_zone = Some(index);
                }
            }
        }
    }
}

/// Part of a zone under the mouse.
fn edge(chart: &Chart, heading: f64, zone: &GuardZone, at: Pos2) -> Grab {
    let place = chart.locate(at);
    let on_grid = |metres: f64| (metres / chart.range) as f32 * video::RADIUS;
    let range = on_grid(place.length());
    let (inner, outer) = (on_grid(zone.inner()), on_grid(zone.outer()));

    let along = (inner - GRAB..=outer + GRAB).contains(&range);
    let own = chart.place(sim::Vec2::ZERO);
    let from_end = |end: f64| (own + chart.direction(heading + end) * range).distance(at);
    let past_start = wrap_tau(place.bearing() - heading - zone.start);
    if along && from_end(zone.start) < GRAB {
        Grab::Start
    } else if along && from_end(zone.stop) < GRAB {
        Grab::Stop
    } else if past_start > zone.width() {
        Grab::Nothing
    } else if (range - inner).abs() < GRAB {
        Grab::Inner
    } else if (range - outer).abs() < GRAB {
        Grab::Outer
    } else {
        Grab::Nothing
    }
}
