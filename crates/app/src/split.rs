//! Window shared by the outside view, the radar and the conning display.
//!
//! The view runs along the top, above the two consoles, like on a bridge.

use eframe::egui::{Color32, CursorIcon, Rect, Sense, Ui, WidgetInfo, pos2, vec2};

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
    /// Width of the radar.
    radar: f32,
}

impl Default for Split {
    fn default() -> Self {
        Self {
            view: 0.38,
            radar: 0.5,
        }
    }
}

impl Split {
    /// Place of each screen, after moving the borders held by the mouse.
    pub fn places(&mut self, ui: &mut Ui) -> [(Screen, Rect); 3] {
        let all = ui.available_rect_before_wrap();
        ui.painter().rect_filled(all, 0.0, Color32::from_gray(44));

        let y = all.top() + self.view * all.height();
        let border = Rect::from_x_y_ranges(all.x_range(), y - GAP / 2.0..=y + GAP / 2.0);
        if let Some(at) = pull(ui, "View border", border, CursorIcon::ResizeVertical) {
            self.view = (at.y - all.top()) / all.height();
        }
        let x = all.left() + self.radar * all.width();
        let border = Rect::from_x_y_ranges(x - GAP / 2.0..=x + GAP / 2.0, y..=all.bottom());
        if let Some(at) = pull(ui, "Radar border", border, CursorIcon::ResizeHorizontal) {
            self.radar = (at.x - all.left()) / all.width();
        }
        for part in [&mut self.view, &mut self.radar] {
            *part = part.clamp(LEAST, 1.0 - LEAST);
        }

        let corner = all.min + vec2(self.radar * all.width(), self.view * all.height());
        let half = GAP / 2.0;
        [
            (
                Screen::Outside,
                Rect::from_min_max(all.min, pos2(all.right(), corner.y - half)),
            ),
            (
                Screen::Radar,
                Rect::from_min_max(
                    pos2(all.left(), corner.y + half),
                    pos2(corner.x - half, all.bottom()),
                ),
            ),
            (
                Screen::Conning,
                Rect::from_min_max(corner + vec2(half, half), all.max),
            ),
        ]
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
