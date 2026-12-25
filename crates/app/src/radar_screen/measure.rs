//! Fields, menus and drawings of the measuring tools.

use eframe::egui::{Align2, Color32, Pos2, Rect, Stroke, vec2};
use radar::Scanner;
use sim::Vec2;
use sim::geo::{NM, wrap_tau};

use super::canvas::{Canvas, Keys, area};
use super::menu::{Item, Menu, Value};
use super::tools::{MOST_MARKS, turned};
use super::video::{self, Chart};
use super::{Page, RadarScreen};
use crate::format;

/// Shortest range scale with index lines, in nautical miles.
const INDEX_FROM: f64 = 0.25;
/// How close the mouse must be to take hold of something, on the grid.
pub const GRAB: f32 = 12.0;
/// Time a message stays on the screen, in seconds.
const PROMPT_TIME: f64 = 5.0;

/// What the next click in the video circle is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pick {
    MarkerOrigin,
    AddMark,
    DeleteMark,
}

/// Part of an index line or a guard zone taken with the mouse.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Grab {
    Pivot,
    Line,
    Start,
    Stop,
    Inner,
    Outer,
    /// The mouse was pressed away from everything.
    Nothing,
}

/// Lines of the menu of the second marker.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Placing {
    Centre,
    OffCentre,
    Drop,
    Carry,
}

impl Placing {
    fn available(stabilised: bool) -> &'static [Self] {
        if stabilised {
            &[Self::Centre, Self::OffCentre, Self::Drop, Self::Carry]
        } else {
            &[Self::Centre, Self::OffCentre, Self::Carry]
        }
    }
}

/// Angle to add to the bearings of the tools to make them true.
pub fn reference(radar: &Scanner, heading: f64) -> f64 {
    if radar.view.is_stabilised() {
        0.0
    } else {
        heading
    }
}

fn bearing_kind(radar: &Scanner) -> &'static str {
    if radar.view.is_stabilised() { "T" } else { "R" }
}

impl RadarScreen {
    pub(super) fn prompt(&mut self, c: &Canvas, text: &'static str) {
        self.prompt = Some((text, c.ui.input(|i| i.time) + PROMPT_TIME));
    }

    /// Whether a tool needs all the clicks on the picture.
    pub(super) fn picture_is_taken(&self) -> bool {
        self.picking.is_some() || self.tools.editing.is_some() || self.edited_zone.is_some()
    }

    pub(super) fn draw_prompt(&mut self, c: &Canvas) {
        let help = match self.picking {
            Some(Pick::MarkerOrigin) => Some("CLICK ON THE NEW ORIGIN"),
            Some(Pick::AddMark) => Some("CLICK TO ADD A MARK"),
            Some(Pick::DeleteMark) => Some("CLICK ON THE MARK TO DELETE"),
            None if self.picture_is_taken() => Some("IN EDIT MODE"),
            None => None,
        };
        let time = c.ui.input(|i| i.time);
        self.prompt = self.prompt.filter(|&(_, until)| time < until);
        if let Some(text) = self.prompt.map(|(text, _)| text).or(help) {
            let at = Pos2::new(1316.0, 1096.0);
            c.text(at, Align2::CENTER_CENTER, text, 18.0, c.palette.warning);
        }
    }

    /// Bearing lines and range markers, on the right of the screen.
    pub(super) fn marker_fields(&mut self, c: &mut Canvas, radar: &Scanner) {
        for index in 0..2 {
            let marker = self.tools.markers[index];
            let number = index + 1;
            let row = |line: usize| 213.0 + 29.0 * (2 * index + line) as f32;
            let caption = |line| area(1182.0, row(line), 1334.0, row(line) + 29.0);
            let value = |line| area(1334.0, row(line), 1487.0, row(line) + 29.0);

            let keys = if index == 1 && marker.is_on() {
                Keys::Both
            } else {
                Keys::Left
            };
            let name = if marker.ebl && !marker.vrm {
                "ERBL"
            } else {
                "EBL"
            };
            let place = match (index, self.tools.origin, self.tools.origin_dropped) {
                (1, Some(_), true) if marker.is_on() => " (D)",
                (1, Some(_), false) if marker.is_on() => " (C)",
                _ => "",
            };
            let texts = [format!("{name} {number}{place}"), format!("VRM {number}")];
            for (line, text) in texts.iter().enumerate() {
                let id = format!("{} {number}", ["EBL", "VRM"][line]);
                let clicks = c.key(&id, caption(line), text, 20.0, keys);
                let marker = &mut self.tools.markers[index];
                if clicks.left {
                    let on = [&mut marker.ebl, &mut marker.vrm];
                    for (_, on) in on.into_iter().enumerate().filter(|(i, _)| *i == line) {
                        *on = !*on;
                    }
                }
                if clicks.right {
                    self.hold.open(Menu::Marker, c);
                }
            }

            if marker.ebl {
                let degrees = format::bearing(marker.bearing);
                let text = format!("{degrees} {}", bearing_kind(radar));
                let id = format!("EBL {number} VALUE");
                self.number_field(c, &id, value(0), &text, 20.0, Value::Ebl(index));
            } else {
                c.label(value(0), "OFF", 20.0);
            }
            if marker.is_on() {
                let text = format!("{:.2} NM", marker.range / NM);
                let id = format!("VRM {number} VALUE");
                self.number_field(c, &id, value(1), &text, 20.0, Value::Vrm(index));
            } else {
                c.label(value(1), "OFF", 20.0);
            }
        }
    }

    pub(super) fn marker_items(&self, radar: &Scanner) -> Vec<Item> {
        let tools = &self.tools;
        Placing::available(radar.view.is_stabilised())
            .iter()
            .map(|placing| match placing {
                Placing::Centre => Item::new("CENTRE", tools.origin.is_none()),
                Placing::OffCentre => Item::new("OFF CENTRE", tools.origin.is_some()),
                Placing::Drop => Item::new("DROP", tools.origin_dropped),
                Placing::Carry => Item::new("CARRY", !tools.origin_dropped),
            })
            .collect()
    }

    pub(super) fn choose_placing(&mut self, index: usize, radar: &Scanner) {
        match Placing::available(radar.view.is_stabilised())[index] {
            Placing::Centre => self.tools.origin = None,
            Placing::OffCentre => self.picking = Some(Pick::MarkerOrigin),
            Placing::Drop => self.tools.origin_dropped = true,
            Placing::Carry => self.tools.origin_dropped = false,
        }
    }

    /// Tools that take the whole picture for themselves. Must come before the
    /// fields, some of which reach into the square around the circle.
    pub(super) fn use_picture(&mut self, c: &mut Canvas, chart: &Chart, turn: f64) {
        let locate = |at: Pos2| turned(chart.locate(at), -turn);
        let circle = video::circle_area();

        if let Some(pick) = self.picking {
            let clicks = c.click_area("VIDEO", circle);
            if clicks.right {
                self.picking = None;
            }
            let Some(at) = c.pointer().filter(|&p| clicks.left && video::inside(p)) else {
                return;
            };
            match pick {
                Pick::MarkerOrigin => {
                    self.tools.origin = Some(locate(at));
                    self.picking = None;
                }
                Pick::AddMark => {
                    if !self.tools.add_mark(locate(at)) {
                        self.prompt(c, "ALL MARKS ARE NOW ALLOCATED");
                        self.picking = None;
                    }
                }
                Pick::DeleteMark => {
                    self.tools.remove_mark(locate(at), chart.range);
                    self.picking = None;
                }
            }
            return;
        }

        if self.tools.editing.is_some() {
            let Some((start, now)) = c.drag_area("INDEX LINE", circle) else {
                self.grab = None;
                return;
            };
            let grab = self.grab;
            let Some(line) = self.tools.edited_line() else {
                return;
            };
            let grab = grab.unwrap_or_else(|| {
                let pivot = chart.place(turned(line.pivot(), turn));
                let out = chart.direction(line.bearing + turn);
                let from_pivot = start - pivot;
                if from_pivot.length() < GRAB {
                    Grab::Pivot
                } else if (from_pivot.x * out.y - from_pivot.y * out.x).abs() < GRAB {
                    Grab::Line
                } else {
                    Grab::Nothing
                }
            });
            match grab {
                Grab::Pivot => line.slide_to(locate(now)),
                Grab::Line => line.turn_to(locate(now)),
                _ => {}
            }
            self.grab = Some(grab);
        }
    }

    /// Handles of the tools inside the video circle.
    pub(super) fn use_handles(&mut self, c: &mut Canvas, chart: &Chart, turn: f64) {
        if self.picture_is_taken() {
            return;
        }
        let locate = |at: Pos2| turned(chart.locate(at), -turn);
        if self.tools.cursor.shown {
            let own = chart.place(Vec2::ZERO);
            let out = chart.direction(self.tools.cursor.bearing + turn);
            if let Some((back, ahead)) = video::chord(own, out) {
                for (name, distance, opposite) in [
                    ("CURSOR END", ahead, 0.0),
                    ("CURSOR OTHER END", back, std::f64::consts::PI),
                ] {
                    if opposite > 0.0 && !self.tools.cursor.full {
                        continue;
                    }
                    if let Some(at) = c.drag(name, own + out * distance, GRAB) {
                        self.tools.cursor.bearing = wrap_tau(locate(at).bearing() + opposite);
                    }
                }
            }
        }

        for index in 0..2 {
            let marker = self.tools.markers[index];
            if !marker.ebl {
                continue;
            }
            let origin = self.origin(index);
            let place = origin + Vec2::from_bearing(marker.bearing, marker.range);
            let at = chart.place(turned(place, turn));
            if !video::inside(at) {
                continue;
            }
            let name = format!("EBL {} HANDLE", index + 1);
            if let Some(at) = c.drag(&name, at, GRAB) {
                let line = locate(at) - origin;
                let marker = &mut self.tools.markers[index];
                marker.bearing = wrap_tau(line.bearing());
                marker.range = line.length();
            }
        }
    }

    /// Origin of a marker from own ship.
    fn origin(&self, index: usize) -> Vec2 {
        match index {
            1 => self.tools.origin.unwrap_or(Vec2::ZERO),
            _ => Vec2::ZERO,
        }
    }

    pub(super) fn draw_tools(&self, c: &Canvas, chart: &Chart, turn: f64, radar: &Scanner) {
        let scale = radar.settings.range_scale();
        let white = Stroke::new(1.0, c.palette.tool);
        let tools = &self.tools;
        if tools.lines_shown && scale >= INDEX_FROM {
            for (index, line) in tools.lines.iter().enumerate() {
                let Some(line) = line else { continue };
                let pivot = chart.place(turned(line.pivot(), turn));
                let out = chart.direction(line.bearing + turn);
                if let Some((from, to)) = video::chord(pivot, out) {
                    let ends = [pivot + out * from, pivot + out * to];
                    video::line(c, ends, white, line.dashed);
                }
                if tools.editing == Some(index) && video::inside(pivot) {
                    video::circle(c, pivot, 5.0, white);
                }
            }
        }
        if tools.cursor.shown {
            self.draw_rotating_cursor(c, chart, turn, scale, white);
        }
        let colours = [c.palette.marker_1, c.palette.marker_2];
        for (index, colour) in colours.into_iter().enumerate() {
            self.draw_marker(c, chart, turn, index, colour);
        }
        if tools.marks_shown && radar.settings.transmitting {
            for &mark in &tools.marks {
                let at = chart.place(turned(mark, turn));
                if video::inside(at) {
                    draw_mark(c, at, white);
                }
            }
        }
    }

    fn draw_marker(&self, c: &Canvas, chart: &Chart, turn: f64, index: usize, colour: Color32) {
        let marker = self.tools.markers[index];
        let stroke = Stroke::new(1.3, colour);
        let origin = chart.place(turned(self.origin(index), turn));
        let radius = (marker.range / chart.range) as f32 * video::RADIUS;
        if marker.vrm {
            video::circle(c, origin, radius, stroke);
        }
        if marker.ebl {
            let out = chart.direction(marker.bearing + turn);
            if let Some((from, to)) = video::chord(origin, out)
                && to > 0.0
            {
                let ends = [origin + out * from.max(0.0), origin + out * to];
                video::line(c, ends, stroke, false);
            }
            let end = origin + out * radius;
            if !marker.vrm && video::inside(end) {
                video::circle(c, end, 6.0, stroke);
            }
        }
        if marker.is_on() && index == 1 && self.tools.origin.is_some() && video::inside(origin) {
            draw_cross(c, origin, 5.0, stroke);
        }
    }

    /// Axis through own ship, and lines across it as far apart as the rings.
    fn draw_rotating_cursor(
        &self,
        c: &Canvas,
        chart: &Chart,
        turn: f64,
        range_scale: f64,
        stroke: Stroke,
    ) {
        let cursor = self.tools.cursor;
        let own = chart.place(Vec2::ZERO);
        let out = chart.direction(cursor.bearing + turn);
        let across = vec2(-out.y, out.x);
        let Some((back, ahead)) = video::chord(own, out) else {
            return;
        };
        let back = if cursor.full { back } else { 0.0 };
        video::line(c, [own + out * back, own + out * ahead], stroke, false);
        let step = video::RADIUS / video::ring_count(range_scale) as f32;
        let first = (back / step).ceil() as i32;
        let last = (ahead / step).floor() as i32;
        for number in (first..=last).filter(|&n| n != 0) {
            let middle = own + out * step * number as f32;
            if let Some((from, to)) = video::chord(middle, across) {
                let ends = [middle + across * from, middle + across * to];
                video::line(c, ends, stroke, false);
            }
        }
        let mut ends = vec![ahead];
        if cursor.full {
            ends.push(back);
        }
        for distance in ends {
            // Only the half inside the video circle is drawn.
            video::circle(c, own + out * distance, 9.0, stroke);
        }
    }

    /// Soft key that opens a menu of tools. `PI` also hides its lines.
    pub(super) fn tool_keys(
        &mut self,
        c: &mut Canvas,
        index_key: Rect,
        tools_key: Rect,
        scale: f64,
    ) {
        let clicks = c.key("PI", index_key, "PI", 25.0, Keys::Both);
        if (clicks.left || clicks.right) && scale < INDEX_FROM {
            self.prompt(c, "INVALID RANGE FOR INDEX LINES");
        } else if clicks.left {
            self.page = Page::IndexLines;
        } else if clicks.right {
            self.tools.lines_shown = !self.tools.lines_shown;
        }
        if c.key("TOOLS", tools_key, "TOOLS", 25.0, Keys::Left).left {
            self.page = Page::Tools;
        }
    }

    /// Soft keys under the index line menu.
    pub(super) fn index_keys(&mut self, c: &mut Canvas, place: impl Fn(usize, usize) -> Rect) {
        if self.tools.editing.is_some() {
            if c.key("DELETE", place(0, 0), "DELETE", 25.0, Keys::Left)
                .left
                && let Some(index) = self.tools.editing.take()
            {
                self.tools.lines[index] = None;
            }
        } else {
            c.label(place(0, 0), "DELETE", 25.0);
        }
        for (index, (column, row)) in [(1, 0), (2, 0), (1, 1), (2, 1)].into_iter().enumerate() {
            let name = format!("LINE {}", index + 1);
            if c.key(&name, place(column, row), &name, 25.0, Keys::Left)
                .left
            {
                self.tools.edit_line(index);
            }
        }
    }

    pub(super) fn index_menu(
        &mut self,
        c: &mut Canvas,
        line: impl Fn(usize) -> Rect,
        radar: &Scanner,
    ) {
        let kind = bearing_kind(radar);
        let green = c.palette.text;
        let caption = format!("{kind} BRG");
        let number = self.tools.editing.map(|index| (index + 1).to_string());
        let edited = self.tools.edited_line().copied();
        c.pair(
            line(7),
            "EDIT LINE",
            number.as_deref().unwrap_or("--"),
            green,
        );
        let Some(edited) = edited else {
            c.pair(line(0), "RANGE", "--.-- NM", green);
            c.pair(line(1), &caption, "---.-°", green);
            c.pair(line(2), "RECIP", "", green);
            c.pair(line(3), &caption, "---.-°", green);
            c.pair(line(5), "TYPE", "", green);
            return;
        };

        let range = format!("{:.2} NM", edited.offset.abs() / NM);
        self.number_line(
            c,
            "INDEX RANGE",
            line(0),
            "RANGE",
            &range,
            Value::IndexRange,
        );
        let bearing = format::bearing(edited.bearing);
        self.number_line(
            c,
            "INDEX BRG",
            line(1),
            &caption,
            &bearing,
            Value::IndexBearing,
        );
        c.pair(line(2), "RECIP", "", green);
        let back = format::bearing(edited.bearing + std::f64::consts::PI);
        c.pair(line(3), &caption, &back, green);
        let kind = if edited.dashed { "DASHED" } else { "SOLID" };
        if c.line("TYPE", line(5), kind, Keys::Left).left
            && let Some(line) = self.tools.edited_line()
        {
            line.dashed = !line.dashed;
        }
    }

    /// Menu line whose value is a number. The name must differ from those of
    /// the fields outside the menu.
    pub(super) fn number_line(
        &mut self,
        c: &mut Canvas,
        name: &str,
        r: Rect,
        caption: &str,
        text: &str,
        value: Value,
    ) {
        let clicks = c.react(name, r, Keys::Both);
        let colour = if self.hold.adjusts(value) {
            c.palette.active
        } else {
            c.text_colour(clicks.hovered)
        };
        c.pair(r, caption, text, colour);
        if clicks.left {
            self.hold.adjust(value, None, c);
        }
        if clicks.right {
            self.hold.keypad(value, c);
        }
    }

    pub(super) fn tools_menu(
        &mut self,
        c: &mut Canvas,
        line: impl Fn(usize) -> Rect,
        radar: &Scanner,
    ) {
        let green = c.palette.text;
        let on_off = |on| if on { "ON" } else { "OFF" };
        let mut choice = |name: &str, row: usize, caption: &str, value: &str| {
            let clicks = c.react(name, line(row), Keys::Left);
            let colour = c.text_colour(clicks.hovered);
            c.pair(line(row), caption, value, colour);
            clicks.left
        };
        let cursor = &mut self.tools.cursor;
        if choice("CURSOR DISPLAY", 1, "DISPLAY", on_off(cursor.shown)) {
            cursor.shown = !cursor.shown;
        }
        let kind = if cursor.full { "FULL" } else { "HALF" };
        if choice("CURSOR TYPE", 2, "TYPE", kind) {
            cursor.full = !cursor.full;
        }

        // Marks need a compass.
        let stabilised = radar.view.is_stabilised();
        let mode = if self.tools.marks_dropped {
            "DROP"
        } else {
            "CARRY"
        };
        let mut refused = false;
        if stabilised {
            if choice(
                "MARKS DISPLAY",
                4,
                "DISPLAY",
                on_off(self.tools.marks_shown),
            ) {
                self.tools.marks_shown = !self.tools.marks_shown;
            }
            if choice("MARKS MODE", 5, "MODE", mode) {
                self.tools.toggle_mark_mode();
            }
            if choice("ADD", 6, "ADD", "") {
                refused = self.tools.marks.len() == MOST_MARKS;
                self.picking = (!refused).then_some(Pick::AddMark);
                self.tools.marks_shown = true;
            }
            if choice("DELETE MARK", 7, "DELETE", "") {
                self.picking = Some(Pick::DeleteMark);
            }
            if choice("DELETE ALL", 8, "DELETE ALL", "") {
                self.tools.marks.clear();
            }
        } else {
            c.pair(line(4), "DISPLAY", on_off(self.tools.marks_shown), green);
            c.pair(line(5), "MODE", mode, green);
            for (row, name) in [(6, "ADD"), (7, "DELETE"), (8, "DELETE ALL")] {
                c.pair(line(row), name, "", green);
            }
        }
        c.pair(line(0), "ROTATING CURSOR :", "", green);
        let marks = format!("     MARKS :  {}", self.tools.marks.len());
        c.pair(line(3), &marks, "", green);
        if refused {
            self.prompt(c, "ALL MARKS ARE NOW ALLOCATED");
        }
    }
}

fn draw_cross(c: &Canvas, at: Pos2, size: f32, stroke: Stroke) {
    for arm in [vec2(size, size), vec2(size, -size)] {
        video::line(c, [at - arm, at + arm], stroke, false);
    }
}

fn draw_mark(c: &Canvas, at: Pos2, stroke: Stroke) {
    video::circle(c, at, 6.0, stroke);
    draw_cross(c, at, 8.0, stroke);
}
