//! Drawing surface of the conning display: a fixed grid scaled to the space
//! left, with the buttons, windows and levers of a console.

use std::ops::RangeInclusive;
use std::time::Duration;

use eframe::egui::{
    self, Align2, Color32, FontFamily, FontId, Painter, Pos2, Rect, Response, Sense, Shape, Stroke,
    StrokeKind, Ui, Vec2, WidgetInfo, pos2, vec2,
};

use crate::radar_screen::FONT;

/// Size of the grid.
pub const SIZE: Vec2 = vec2(1024.0, 768.0);

pub const INK: Color32 = Color32::from_rgb(16, 18, 20);
pub const FACE: Color32 = Color32::from_rgb(142, 145, 147);
pub const SHADE: Color32 = Color32::from_rgb(92, 95, 98);
pub const GLOW: Color32 = Color32::from_rgb(196, 199, 201);
pub const WINDOW: Color32 = Color32::from_rgb(236, 238, 238);
pub const TEAL: Color32 = Color32::from_rgb(76, 140, 142);
pub const RED: Color32 = Color32::from_rgb(214, 30, 30);
pub const GREEN: Color32 = Color32::from_rgb(24, 200, 48);
pub const BLUE: Color32 = Color32::from_rgb(20, 40, 190);
pub const PORT: Color32 = Color32::from_rgb(150, 16, 20);
pub const STARBOARD: Color32 = Color32::from_rgb(0, 96, 28);
/// Dark glass behind luminous digits, and the digits.
pub const GLASS: Color32 = Color32::from_rgb(34, 10, 10);
pub const DIGITS: Color32 = Color32::from_rgb(255, 62, 44);

/// Rectangle on the grid from its left, top, right and bottom edges.
pub const fn area(left: f32, top: f32, right: f32, bottom: f32) -> Rect {
    Rect {
        min: pos2(left, top),
        max: pos2(right, bottom),
    }
}

/// Colour of a button, off then lit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    Grey,
    Orange,
    Green,
    Red,
    Yellow,
}

impl Tone {
    fn colour(self, lit: bool) -> Color32 {
        let [off, on] = match self {
            Self::Grey => [[166, 169, 171], [250, 250, 236]],
            Self::Orange => [[176, 98, 18], [255, 172, 34]],
            Self::Green => [[22, 104, 34], [54, 238, 74]],
            Self::Red => [[134, 22, 22], [255, 58, 46]],
            Self::Yellow => [[158, 154, 84], [255, 250, 178]],
        };
        let [r, g, b] = if lit { on } else { off };
        Color32::from_rgb(r, g, b)
    }

    fn ink(self, lit: bool) -> Color32 {
        match self {
            Self::Green | Self::Red if !lit => Color32::from_gray(236),
            _ => INK,
        }
    }
}

pub struct Board<'a> {
    pub ui: &'a mut Ui,
    origin: Pos2,
    scale: f32,
    /// Light on the panels and brightness of the indicators, from 0 to 1.
    light: f32,
    dimmer: f32,
}

impl<'a> Board<'a> {
    /// Fits the grid in the middle of the space left in `ui`.
    pub fn new(ui: &'a mut Ui, light: f32, dimmer: f32) -> Self {
        let space = ui.available_rect_before_wrap();
        let scale = (space.width() / SIZE.x)
            .min(space.height() / SIZE.y)
            .max(0.05);
        Self {
            origin: space.center() - SIZE * scale / 2.0,
            ui,
            scale,
            light,
            dimmer,
        }
    }

    pub fn at(&self, p: Pos2) -> Pos2 {
        self.origin + p.to_vec2() * self.scale
    }

    fn rect(&self, r: Rect) -> Rect {
        Rect::from_min_max(self.at(r.min), self.at(r.max))
    }

    fn on_grid(&self, p: Pos2) -> Pos2 {
        ((p - self.origin) / self.scale).to_pos2()
    }

    fn painter(&self) -> &Painter {
        self.ui.painter()
    }

    /// Colour of something painted, under the light of the bridge.
    pub fn paint(&self, colour: Color32) -> Color32 {
        fade(colour, self.light)
    }

    /// Colour of something that shines.
    pub fn shine(&self, colour: Color32) -> Color32 {
        fade(colour, self.dimmer)
    }

    pub fn fill(&self, r: Rect, colour: Color32) {
        self.painter().rect_filled(self.rect(r), 0.0, colour);
    }

    pub fn stroke(&self, width: f32, colour: Color32) -> Stroke {
        Stroke::new((width * self.scale).max(0.6), colour)
    }

    pub fn line(&self, from: Pos2, to: Pos2, width: f32, colour: Color32) {
        let stroke = self.stroke(width, colour);
        self.painter()
            .line_segment([self.at(from), self.at(to)], stroke);
    }

    pub fn path(&self, points: impl Iterator<Item = Pos2>, width: f32, colour: Color32) {
        let points = points.map(|p| self.at(p)).collect();
        self.painter()
            .add(Shape::line(points, self.stroke(width, colour)));
    }

    pub fn polygon(&self, points: &[Pos2], colour: Color32, edge: Color32) {
        let points = points.iter().map(|&p| self.at(p)).collect();
        let stroke = self.stroke(1.0, edge);
        self.painter()
            .add(Shape::convex_polygon(points, colour, stroke));
    }

    pub fn disc(&self, centre: Pos2, radius: f32, colour: Color32) {
        self.painter()
            .circle_filled(self.at(centre), radius * self.scale, colour);
    }

    pub fn circle(&self, centre: Pos2, radius: f32, width: f32, colour: Color32) {
        let stroke = self.stroke(width, colour);
        self.painter()
            .circle_stroke(self.at(centre), radius * self.scale, stroke);
    }

    pub fn text(&self, at: Pos2, align: Align2, text: &str, size: f32, colour: Color32) {
        let font = FontId::new(size * self.scale, FontFamily::Name(FONT.into()));
        self.painter().text(self.at(at), align, text, font, colour);
    }

    /// Engraved caption, centred.
    pub fn caption(&self, at: Pos2, text: &str) {
        let ink = self.paint(INK);
        self.text(at, Align2::CENTER_CENTER, text, 14.0, ink);
    }

    /// Raised plate of the console.
    pub fn plate(&self, r: Rect) {
        self.fill(r, self.paint(FACE));
        self.bevel(r, true);
    }

    fn bevel(&self, r: Rect, raised: bool) {
        let [lit, dark] = [self.paint(GLOW), self.paint(SHADE)];
        let [first, last] = if raised { [lit, dark] } else { [dark, lit] };
        self.line(r.left_bottom(), r.left_top(), 1.5, first);
        self.line(r.left_top(), r.right_top(), 1.5, first);
        self.line(r.right_top(), r.right_bottom(), 1.5, last);
        self.line(r.right_bottom(), r.left_bottom(), 1.5, last);
    }

    /// White window with a value.
    pub fn window(&self, r: Rect, value: &str) {
        self.coloured_window(r, value, INK);
    }

    pub fn coloured_window(&self, r: Rect, value: &str, colour: Color32) {
        self.fill(r, self.shine(WINDOW));
        self.bevel(r, false);
        let size = (r.height() * 0.78).min(19.0);
        let colour = self.shine(colour);
        self.text(r.center(), Align2::CENTER_CENTER, value, size, colour);
    }

    /// Red digits behind a dark glass.
    pub fn digits(&self, r: Rect, value: &str) {
        self.fill(r, GLASS);
        self.bevel(r, false);
        let size = r.height() * 0.76;
        let colour = self.shine(DIGITS);
        self.text(r.center(), Align2::CENTER_CENTER, value, size, colour);
    }

    pub fn lamp(&self, centre: Pos2, radius: f32, tone: Tone, lit: bool) {
        let colour = tone.colour(lit);
        let colour = if lit {
            self.shine(colour)
        } else {
            self.paint(fade(colour, 0.6))
        };
        self.disc(centre, radius, colour);
        self.circle(centre, radius, 1.2, self.paint(SHADE));
    }

    /// Part of the console that answers the mouse. `name` must be unique, and
    /// `help` explains it in French.
    fn react(&mut self, name: &str, help: &str, r: Rect, sense: Sense, lit: bool) -> Response {
        let id = self.ui.scope_id().with(name);
        let response = self.ui.interact(self.rect(r), id, sense);
        response.widget_info(|| WidgetInfo::selected(egui::Role::Button, true, lit, name));
        if help.is_empty() {
            response
        } else {
            response.on_hover_text(help)
        }
    }

    fn key(&mut self, name: &str, help: &str, r: Rect, face: (&str, Tone, bool)) -> Response {
        let (label, tone, lit) = face;
        let response = self.react(name, help, r, Sense::click(), lit);
        let down = response.is_pointer_button_down_on();
        let colour = tone.colour(lit);
        let colour = if lit {
            self.shine(colour)
        } else {
            self.paint(colour)
        };
        self.fill(r, colour);
        self.bevel(r, !down);
        if response.hovered() {
            let edge = self.stroke(1.5, Color32::WHITE);
            self.painter()
                .rect_stroke(self.rect(r), 0.0, edge, StrokeKind::Inside);
        }
        let ink = if lit {
            self.shine(tone.ink(lit))
        } else {
            self.paint(tone.ink(lit))
        };
        let longest = label.lines().map(str::len).max().unwrap_or(1) as f32;
        let lines = label.lines().count().max(1) as f32;
        let size = ((r.width() - 6.0) / longest * 1.75)
            .min(r.height() / lines * 0.72)
            .min(15.0);
        for (i, line) in label.lines().enumerate() {
            let down = (i as f32 - (lines - 1.0) / 2.0) * size * 1.12;
            let at = r.center() + vec2(0.0, down);
            self.text(at, Align2::CENTER_CENTER, line, size, ink);
        }
        response
    }

    /// Button. Returns whether it was clicked.
    pub fn button(&mut self, name: &str, help: &str, r: Rect, face: (&str, Tone, bool)) -> bool {
        self.key(name, help, r, face).clicked()
    }

    /// Button that acts as long as it is held down.
    pub fn held(&mut self, name: &str, help: &str, r: Rect, face: (&str, Tone, bool)) -> bool {
        self.key(name, help, r, face).is_pointer_button_down_on()
    }

    /// Flat part that answers clicks and draws nothing.
    pub fn touch(&mut self, name: &str, help: &str, r: Rect, lit: bool) -> bool {
        self.react(name, help, r, Sense::click(), lit).clicked()
    }

    /// Whether something that blinks is lit now. Goes on when the exercise is
    /// paused.
    pub fn blink(&self) -> bool {
        let half = 0.5;
        let time = self.ui.input(|i| i.time);
        let left = Duration::from_secs_f64(half - time % half);
        self.ui.ctx().request_repaint_after(left);
        (time / half) as u64 % 2 == 0
    }

    /// Two arrows around a window. Returns -1, 0 or 1.
    pub fn stepper(&mut self, name: &str, help: &str, r: Rect, value: &str) -> f64 {
        self.arrows(name, help, r, value, ["◀", "▶"])
    }

    pub fn arrows(
        &mut self,
        name: &str,
        help: &str,
        r: Rect,
        value: &str,
        [less, more]: [&str; 2],
    ) -> f64 {
        let width = (r.width() * 0.2).min(26.0);
        let left = r.with_max_x(r.left() + width);
        let right = r.with_min_x(r.right() - width);
        let middle = area(left.right() + 2.0, r.top(), right.left() - 2.0, r.bottom());
        self.window(middle, value);
        let mut change = 0.0;
        for (sign, arrow, side) in [(-1.0, less, left), (1.0, more, right)] {
            let which = if sign < 0.0 { "-" } else { "+" };
            let name = format!("{name} {which}");
            if self.button(&name, help, side, ("", Tone::Grey, false)) {
                change = sign;
            }
            self.mark(side.center(), arrow);
        }
        change
    }

    /// Arrow on a button.
    pub fn mark(&self, centre: Pos2, which: &str) {
        let turn = match which {
            "▲" => vec2(0.0, -1.0),
            "▼" => vec2(0.0, 1.0),
            "◀" => vec2(-1.0, 0.0),
            _ => vec2(1.0, 0.0),
        };
        let ink = self.paint(INK);
        self.pointer(centre, turn, 5.0, ink);
    }

    /// Small triangle pointing somewhere.
    pub fn pointer(&self, centre: Pos2, towards: Vec2, size: f32, colour: Color32) {
        let side = towards.rot90();
        let points = [
            centre + towards * size,
            centre - towards * size + side * size,
            centre - towards * size - side * size,
        ];
        self.polygon(&points, colour, colour);
    }

    /// Place under the mouse while it is pressed or dragged on a part of the
    /// console.
    pub fn grab(&mut self, name: &str, help: &str, r: Rect) -> Option<Pos2> {
        let response = self.react(name, help, r, Sense::click_and_drag(), false);
        let held = response.is_pointer_button_down_on() || response.clicked();
        let at = response.interact_pointer_pos().filter(|_| held)?;
        Some(self.on_grid(at))
    }

    /// Where the mouse key now down was pressed.
    pub fn press_origin(&self) -> Option<Pos2> {
        let at = self.ui.input(|i| i.pointer.press_origin())?;
        Some(self.on_grid(at))
    }

    /// Lever above a scale, port in red and starboard in green. `range` goes
    /// from zero to the end of the scale. Returns the place it is moved to.
    pub fn lever(
        &mut self,
        name: &str,
        help: &str,
        r: Rect,
        value: f64,
        (end, mark): (f64, f64),
    ) -> Option<f64> {
        let slot = pos2(r.center().x, r.top() + 11.0);
        let half = r.width() / 2.0 - 14.0;
        let grabbed = self.grab(name, help, r);
        let across = |v: f64| slot.x + (v / end) as f32 * half;
        let groove = Rect::from_center_size(slot, vec2(2.0 * half + 16.0, 6.0));
        self.fill(groove, self.paint(SHADE));
        self.bevel(groove, false);
        self.scale(
            area(r.left(), slot.y + 12.0, r.right(), r.bottom()),
            end,
            mark,
        );
        let knob = Rect::from_center_size(pos2(across(value), slot.y), vec2(14.0, 22.0));
        self.fill(knob, self.paint(GLOW));
        self.bevel(knob, true);
        self.line(
            knob.center_top(),
            knob.center_bottom(),
            1.5,
            self.paint(INK),
        );
        let at = grabbed?;
        Some((f64::from((at.x - slot.x) / half) * end).clamp(-end, end))
    }

    /// Marks and numbers on both sides of zero.
    pub fn scale(&self, r: Rect, end: f64, mark: f64) {
        let half = r.width() / 2.0 - 14.0;
        let ink = self.paint(INK);
        let fine = (end / mark * 5.0).round() as i32;
        for step in -fine..=fine {
            let value = f64::from(step) * mark / 5.0;
            let x = r.center().x + (value / end) as f32 * half;
            let is_main = step % 5 == 0;
            let length = if is_main { 8.0 } else { 4.0 };
            let colour = match step {
                0 => ink,
                s if s < 0 => self.paint(PORT),
                _ => self.paint(STARBOARD),
            };
            let top = pos2(x, r.top());
            self.line(top, top + vec2(0.0, length), 1.2, colour);
            if is_main {
                let number = format!("{:.0}", value.abs());
                let below = top + vec2(0.0, 8.0);
                self.text(below, Align2::CENTER_TOP, &number, 12.0, colour);
            }
        }
    }

    /// Strip lit from its middle to a value: red to port, green to starboard.
    pub fn strip(&self, r: Rect, value: f64, end: f64) {
        self.fill(r, self.shine(WINDOW));
        let half = r.width() / 2.0;
        let x = r.center().x + (value / end).clamp(-1.0, 1.0) as f32 * half;
        let (left, right) = (x.min(r.center().x), x.max(r.center().x));
        let colour = if value < 0.0 { RED } else { GREEN };
        self.fill(area(left, r.top(), right, r.bottom()), self.shine(colour));
        self.line(r.center_top(), r.center_bottom(), 1.5, self.shine(INK));
        self.bevel(r, false);
    }

    /// Round instrument with a needle. The scale covers 270 degrees; port or
    /// astern is red.
    pub fn dial(&self, centre: Pos2, radius: f32, name: &str, value: f64, scale: &Scale) {
        self.disc(centre, radius + 5.0, self.paint(SHADE));
        self.disc(centre, radius, self.shine(WINDOW));
        let (start, end) = (*scale.range.start(), *scale.range.end());
        let place = |v: f64| {
            let part = ((v - start) / (end - start)).clamp(0.0, 1.0);
            let angle = (-135.0 + 270.0 * part).to_radians();
            vec2(angle.sin() as f32, -angle.cos() as f32)
        };
        let marks = ((end - start) / scale.mark).round() as i32;
        for step in 0..=marks * 5 {
            let v = start + f64::from(step) * scale.mark / 5.0;
            let out = place(v);
            let is_main = step % 5 == 0;
            let colour = match v {
                v if v < -1e-9 => PORT,
                v if v > 1e-9 => STARBOARD,
                _ => INK,
            };
            let colour = self.shine(colour);
            let inner = if is_main { 0.84 } else { 0.91 };
            self.line(
                centre + out * radius * inner,
                centre + out * radius * 0.97,
                1.3,
                colour,
            );
            if is_main {
                let number = format!("{:.0}", v.abs());
                let at = centre + out * radius * 0.70;
                self.text(at, Align2::CENTER_CENTER, &number, 13.0, colour);
            }
        }
        let ink = self.shine(INK);
        let below = centre + vec2(0.0, radius * 0.26);
        self.text(below, Align2::CENTER_CENTER, name, 12.0, ink);
        let below = centre + vec2(0.0, radius * 0.72);
        self.text(below, Align2::CENTER_CENTER, &scale.reading, 17.0, ink);
        let out = place(value);
        self.line(
            centre - out * radius * 0.15,
            centre + out * radius * 0.8,
            3.0,
            ink,
        );
        self.disc(centre, radius * 0.09, ink);
    }

    /// Columns of a table, with a darker first line.
    pub fn table(&self, r: Rect, widths: &[f32], rows: &[Vec<String>]) {
        let height = r.height() / rows.len().max(1) as f32;
        let total: f32 = widths.iter().sum();
        let ink = self.paint(INK);
        for (i, row) in rows.iter().enumerate() {
            let top = r.top() + height * i as f32;
            let mut left = r.left();
            for (width, text) in widths.iter().zip(row) {
                let right = left + width / total * r.width();
                let cell = area(left, top, right, top + height);
                let face = if i == 0 { SHADE } else { GLOW };
                self.fill(cell.shrink(0.7), self.paint(face));
                let ink = if i == 0 {
                    self.paint(Color32::WHITE)
                } else {
                    ink
                };
                let size = (height * 0.68).min(14.0);
                self.text(cell.center(), Align2::CENTER_CENTER, text, size, ink);
                left = right;
            }
        }
    }
}

/// Scale of a round instrument.
pub struct Scale {
    pub range: RangeInclusive<f64>,
    /// Distance between two numbers.
    pub mark: f64,
    /// Value written under the needle.
    pub reading: String,
}

fn fade(colour: Color32, light: f32) -> Color32 {
    let [r, g, b, a] = colour.to_array();
    let dim = |v: u8| (f32::from(v) * light) as u8;
    egui::Color32::from_rgba_premultiplied(dim(r), dim(g), dim(b), a)
}
