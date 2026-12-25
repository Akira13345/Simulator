//! Drawing surface with the proportions of the original screen.
//!
//! Positions are given on a fixed grid, then scaled to the window. Every
//! field reacts to the left and right mouse keys and turns white under the
//! cursor.

use std::sync::Arc;

use eframe::egui::{
    self, Align2, Color32, Context, FontData, FontDefinitions, FontFamily, FontId, Painter, Pos2,
    Rect, Sense, Shape, Stroke, StrokeKind, Ui, Vec2, WidgetInfo, pos2, vec2,
};

use super::theme::Palette;

/// Size of the grid.
pub const SIZE: Vec2 = vec2(1497.0, 1116.0);

/// Bold sans-serif lettering of macOS, close to the original.
const FONT_FILE: &str = "/System/Library/Fonts/Supplemental/Arial Bold.ttf";
pub const FONT: &str = "radar";

/// Loads the lettering Falls back to the standard font of the application.
pub fn install_font(ctx: &Context) {
    let mut fonts = FontDefinitions::default();
    let mut family = Vec::new();
    if let Ok(data) = std::fs::read(FONT_FILE) {
        let data = Arc::new(FontData::from_owned(data));
        fonts.font_data.insert(FONT.to_owned(), data);
        family.push(FONT.to_owned());
    }
    family.extend(fonts.families[&FontFamily::Proportional].iter().cloned());
    fonts.families.insert(FontFamily::Name(FONT.into()), family);
    ctx.set_fonts(fonts);
}

/// Rectangle on the grid from its left, top, right and bottom edges.
pub const fn area(left: f32, top: f32, right: f32, bottom: f32) -> Rect {
    Rect {
        min: pos2(left, top),
        max: pos2(right, bottom),
    }
}

/// Mouse keys a field answers to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Keys {
    Left,
    Right,
    Both,
}

/// What the mouse did to a field during this frame.
#[derive(Debug, Clone, Copy, Default)]
pub struct Clicks {
    pub left: bool,
    pub right: bool,
    /// Left key held down.
    pub held: bool,
    pub hovered: bool,
}

pub struct Canvas<'a> {
    pub ui: &'a mut Ui,
    pub palette: Palette,
    /// Fields do not react while a menu or an adjustment has the mouse.
    pub modal: bool,
    origin: Pos2,
    scale: f32,
    /// Mouse keys offered by the field under the cursor.
    offered: Option<Keys>,
}

impl<'a> Canvas<'a> {
    /// Fits the grid in the middle of the space left in `ui`.
    pub fn new(ui: &'a mut Ui, palette: Palette, modal: bool) -> Self {
        let space = ui.available_rect_before_wrap().shrink(4.0);
        let scale = (space.width() / SIZE.x).min(space.height() / SIZE.y);
        Self {
            origin: space.center() - SIZE * scale / 2.0,
            ui,
            palette,
            modal,
            scale,
            offered: None,
        }
    }

    pub fn scale(&self) -> f32 {
        self.scale
    }

    pub fn to_screen(&self, p: Pos2) -> Pos2 {
        self.origin + p.to_vec2() * self.scale
    }

    pub fn on_grid(&self, p: Pos2) -> Pos2 {
        ((p - self.origin) / self.scale).to_pos2()
    }

    fn rect(&self, r: Rect) -> Rect {
        Rect::from_min_max(self.to_screen(r.min), self.to_screen(r.max))
    }

    /// Mouse position on the grid, possibly outside the screen.
    pub fn pointer(&self) -> Option<Pos2> {
        let position = self.ui.input(|i| i.pointer.latest_pos())?;
        Some(self.on_grid(position))
    }

    pub fn painter(&self) -> &Painter {
        self.ui.painter()
    }

    pub fn frame(&self, r: Rect, colour: Color32) {
        let stroke = Stroke::new((1.6 * self.scale).max(1.0), colour);
        self.painter()
            .rect_stroke(self.rect(r), 0.0, stroke, StrokeKind::Middle);
    }

    pub fn fill(&self, r: Rect, colour: Color32) {
        self.painter().rect_filled(self.rect(r), 0.0, colour);
    }

    pub fn text(&self, at: Pos2, align: Align2, text: &str, size: f32, colour: Color32) {
        let font = FontId::new(size * self.scale, FontFamily::Name(FONT.into()));
        self.painter()
            .text(self.to_screen(at), align, text, font, colour);
    }

    pub fn centred(&self, r: Rect, text: &str, size: f32, colour: Color32) {
        self.text(r.center(), Align2::CENTER_CENTER, text, size, colour);
    }

    /// Framed text that does nothing when clicked.
    pub fn label(&self, r: Rect, text: &str, size: f32) {
        self.frame(r, self.palette.text);
        self.centred(r, text, size, self.palette.text);
    }

    /// Makes a part of the screen react to the mouse. `name` must be unique.
    pub fn react(&mut self, name: &str, r: Rect, keys: Keys) -> Clicks {
        if self.modal {
            return Clicks::default();
        }
        let id = self.ui.scope_id().with(name);
        let response = self.ui.interact(self.rect(r), id, Sense::click());
        response.widget_info(|| WidgetInfo::labeled(egui::Role::Button, true, name));
        if response.hovered() {
            self.offered = Some(keys);
        }
        Clicks {
            left: keys != Keys::Right && response.clicked(),
            right: keys != Keys::Left && response.secondary_clicked(),
            held: response.is_pointer_button_down_on(),
            hovered: response.hovered(),
        }
    }

    /// Area of the picture that can be clicked. The cursor shown there has no
    /// room for the mouse keys.
    pub fn click_area(&mut self, name: &str, r: Rect) -> Clicks {
        let offered = self.offered;
        let clicks = self.react(name, r, Keys::Both);
        self.offered = offered;
        clicks
    }

    /// Something round that can be dragged. Returns where the mouse takes it.
    pub fn drag(&mut self, name: &str, centre: Pos2, radius: f32) -> Option<Pos2> {
        if self.modal {
            return None;
        }
        let id = self.ui.scope_id().with(name);
        let r = Rect::from_center_size(centre, Vec2::splat(2.0 * radius));
        let response = self.ui.interact(self.rect(r), id, Sense::drag());
        response.widget_info(|| WidgetInfo::labeled(egui::Role::Button, true, name));
        if response.dragged() {
            self.pointer()
        } else {
            None
        }
    }

    /// Area where the mouse can be dragged. Returns where it was pressed and
    /// where it is now.
    pub fn drag_area(&mut self, name: &str, r: Rect) -> Option<(Pos2, Pos2)> {
        if self.modal {
            return None;
        }
        let id = self.ui.scope_id().with(name);
        let response = self.ui.interact(self.rect(r), id, Sense::drag());
        response.widget_info(|| WidgetInfo::labeled(egui::Role::Button, true, name));
        if !response.dragged() {
            return None;
        }
        let start = self.ui.input(|i| i.pointer.press_origin())?;
        Some((self.on_grid(start), self.pointer()?))
    }

    /// Framed text that reacts to the mouse.
    pub fn key(&mut self, name: &str, r: Rect, text: &str, size: f32, keys: Keys) -> Clicks {
        let clicks = self.react(name, r, keys);
        let colour = self.text_colour(clicks.hovered);
        self.frame(r, colour);
        self.centred(r, text, size, colour);
        clicks
    }

    pub fn text_colour(&self, hovered: bool) -> Color32 {
        if hovered {
            self.palette.highlight
        } else {
            self.palette.text
        }
    }

    /// Line of a menu: a caption on the left, its value on the right.
    pub fn line(&mut self, name: &str, r: Rect, value: &str, keys: Keys) -> Clicks {
        let clicks = self.react(name, r, keys);
        let colour = self.text_colour(clicks.hovered);
        self.pair(r, name, value, colour);
        clicks
    }

    pub fn pair(&self, r: Rect, left: &str, right: &str, colour: Color32) {
        self.text(r.left_center(), Align2::LEFT_CENTER, left, 20.0, colour);
        self.text(r.right_center(), Align2::RIGHT_CENTER, right, 20.0, colour);
    }

    /// Control bar: solid while it is being adjusted, hatched otherwise.
    pub fn bar(&self, r: Rect, value: f32, active: bool) {
        let mut filled = r.shrink(3.0);
        filled.set_width(filled.width() * value.clamp(0.0, 1.0));
        if active {
            self.fill(filled, self.palette.active);
            return;
        }
        let filled = self.rect(filled);
        let painter = self.painter().with_clip_rect(filled);
        let stroke = Stroke::new((1.4 * self.scale).max(0.7), self.palette.hatch);
        let height = filled.height();
        let step = 11.0 * self.scale;
        let mut x = filled.left() - height;
        while x < filled.right() {
            let (top, bottom) = (filled.top(), filled.bottom());
            painter.line_segment([pos2(x, bottom), pos2(x + height, top)], stroke);
            painter.line_segment([pos2(x, top), pos2(x + height, bottom)], stroke);
            x += step;
        }
    }

    /// Shows beside the arrow which mouse keys the field answers to.
    pub fn draw_offered_keys(&self) {
        let (Some(keys), Some(pointer)) = (self.offered, self.ui.input(|i| i.pointer.hover_pos()))
        else {
            return;
        };
        let white = self.palette.highlight;
        for (index, lit) in [keys != Keys::Right, keys != Keys::Left]
            .into_iter()
            .enumerate()
        {
            let min = pointer + vec2(12.0 + 7.0 * index as f32, 12.0);
            let r = Rect::from_min_size(min, vec2(5.0, 7.0));
            if lit {
                self.painter().rect_filled(r, 0.0, white);
            }
            let stroke = Stroke::new(1.0, white);
            self.painter()
                .rect_stroke(r, 0.0, stroke, StrokeKind::Middle);
        }
    }

    pub fn add(&self, shape: impl Into<Shape>) {
        self.painter().add(shape);
    }

    pub fn hide_mouse(&self) {
        self.ui.ctx().set_cursor_icon(egui::CursorIcon::None);
    }
}
