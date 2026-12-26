//! Window shared by the outside view, the radar and the conning display.
//!
//! The view runs along the top, above the two consoles, like on a bridge. The
//! electronic chart joins it when there is a route to follow.

use eframe::egui::{Color32, CursorIcon, Rect, Sense, Ui, WidgetInfo};

use crate::simulator::Screen;

/// Space between two parts, in points.
const GAP: f32 = 5.0;
/// Least part of the window left to each side.
const LEAST: f32 = 0.2;

/// Where the borders are, as fractions of the window.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Split {
    /// Height of the outside view.
    view: f32,
    /// Width of the outside view, when the chart is beside it.
    chart: f32,
    /// Width of the radar.
    radar: f32,
}

impl Default for Split {
    fn default() -> Self {
        Self {
            view: 0.4,
            chart: 0.58,
            radar: 0.5,
        }
    }
}

impl Split {
    /// Place of each screen, after moving the borders held by the mouse. The
    /// others share the space of the one shown `elsewhere`.
    pub fn places(
        &mut self,
        ui: &mut Ui,
        elsewhere: Option<Screen>,
        has_chart: bool,
    ) -> Vec<(Screen, Rect)> {
        let all = ui.available_rect_before_wrap();
        ui.painter().rect_filled(all, 0.0, Color32::from_gray(44));
        let half = GAP / 2.0;
        let mut places = Vec::new();

        let mut consoles = all;
        let mut top = vec![Screen::Outside];
        if has_chart {
            top.push(Screen::Chart);
        }
        top.retain(|&screen| elsewhere != Some(screen));
        if !top.is_empty() {
            let y = all.top() + self.view * all.height();
            let border = Rect::from_x_y_ranges(all.x_range(), y - half..=y + half);
            if let Some(at) = pull(ui, "View border", border, CursorIcon::ResizeVertical) {
                self.view = ((at.y - all.top()) / all.height()).clamp(LEAST, 1.0 - LEAST);
            }
            let y = all.top() + self.view * all.height();
            let strip = all.with_max_y(y - half);
            if let [left, right] = top[..] {
                let x = all.left() + self.chart * all.width();
                let border = Rect::from_x_y_ranges(x - half..=x + half, strip.y_range());
                if let Some(at) = pull(ui, "Chart border", border, CursorIcon::ResizeHorizontal) {
                    self.chart = ((at.x - all.left()) / all.width()).clamp(LEAST, 1.0 - LEAST);
                }
                let x = all.left() + self.chart * all.width();
                places.push((left, strip.with_max_x(x - half)));
                places.push((right, strip.with_min_x(x + half)));
            } else {
                places.extend(top.iter().map(|&screen| (screen, strip)));
            }
            consoles.min.y = y + half;
        }

        let sides = [Screen::Radar, Screen::Conning];
        if let Some(alone) = sides.iter().find(|&&side| elsewhere == Some(side)) {
            places.extend(
                sides
                    .iter()
                    .filter(|side| *side != alone)
                    .map(|&s| (s, consoles)),
            );
            return places;
        }
        let x = all.left() + self.radar * all.width();
        let border = Rect::from_x_y_ranges(x - half..=x + half, consoles.y_range());
        if let Some(at) = pull(ui, "Radar border", border, CursorIcon::ResizeHorizontal) {
            self.radar = ((at.x - all.left()) / all.width()).clamp(LEAST, 1.0 - LEAST);
        }
        let x = all.left() + self.radar * all.width();
        places.push((Screen::Radar, consoles.with_max_x(x - half)));
        places.push((Screen::Conning, consoles.with_min_x(x + half)));
        places
    }
}

/// Border that can be dragged. Returns where the mouse takes it; a double
/// click is left alone.
fn pull(ui: &Ui, name: &str, border: Rect, cursor: CursorIcon) -> Option<eframe::egui::Pos2> {
    let id = ui.scope_id().with(name);
    // Easier to catch than it looks.
    let response = ui
        .interact(border.expand(2.0), id, Sense::drag())
        .on_hover_cursor(cursor);
    response.widget_info(|| WidgetInfo::labeled(eframe::egui::Role::Splitter, true, name));
    if response.hovered() || response.dragged() {
        ui.painter()
            .rect_filled(border, 0.0, Color32::from_gray(130));
    }
    response
        .interact_pointer_pos()
        .filter(|_| response.dragged())
}
