//! Radar screen, laid out like a BridgeMaster E.

mod canvas;
mod gpu;
mod menu;
#[cfg(test)]
mod tests;
mod theme;
mod video;

use eframe::egui::{Align2, CentralPanel, Color32, Frame, Rect, Ui, pos2};
use radar::settings::RANGE_SCALES;
use radar::{Band, Pulse, Scanner};
use sim::geo::{KNOT, NM, wrap_tau};
use sim::{Vec2, World};

use crate::format;
use canvas::{Canvas, Keys, area};
use gpu::{Colours, Placement, Uploads};
use menu::{Hold, Item, Menu, Value};
use theme::{Brilliance, Level, Part};
use video::Chart;

pub use canvas::install_font;
pub use gpu::install;

/// Fixed menu shown above the soft keys.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum Page {
    #[default]
    None,
    Brilliance,
    Navigation,
    System,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum UserData {
    WindAndDepth,
    OwnPosition,
}

impl UserData {
    const ALL: [Self; 2] = [Self::WindAndDepth, Self::OwnPosition];

    fn name(self) -> &'static str {
        match self {
            Self::WindAndDepth => "WIND AND DEPTH",
            Self::OwnPosition => "OWN POSITION",
        }
    }
}

/// What the box replacing the soft keys says about the cursor.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CursorData {
    Both,
    LatLon,
    RangeBearing,
}

impl CursorData {
    const ALL: [Self; 3] = [Self::RangeBearing, Self::LatLon, Self::Both];

    fn name(self) -> &'static str {
        match self {
            Self::Both => "BOTH",
            Self::LatLon => "LAT/LON",
            Self::RangeBearing => "RANGE/BRG",
        }
    }
}

const MENU: Rect = area(1196.0, 393.0, 1487.0, 733.0);

/// What the screen remembers from one frame to the next.
pub struct RadarScreen {
    uploads: Uploads,
    brilliance: Brilliance,
    hold: Hold,
    page: Page,
    rings: bool,
    user_data: UserData,
    cursor_data: CursorData,
    /// Heading line and all other drawings hidden while HL is held down.
    synthetics_hidden: bool,
}

impl Default for RadarScreen {
    fn default() -> Self {
        Self {
            uploads: Uploads::default(),
            brilliance: Brilliance::default(),
            hold: Hold::None,
            page: Page::None,
            rings: true,
            user_data: UserData::WindAndDepth,
            cursor_data: CursorData::Both,
            synthetics_hidden: false,
        }
    }
}

impl RadarScreen {
    /// Draws the screen. Returns true when the user leaves it.
    pub fn show(&mut self, world: &World, radar: &mut Scanner, ui: &mut Ui) -> bool {
        self.uploads.collect(radar);
        CentralPanel::default()
            .frame(Frame::NONE.fill(Color32::BLACK))
            .show(ui, |ui| {
                let palette = self.brilliance.palette();
                let mut canvas = Canvas::new(ui, palette, !self.hold.is_free());
                self.contents(&mut canvas, world, radar)
            })
            .inner
    }

    fn contents(&mut self, c: &mut Canvas, world: &World, radar: &mut Scanner) -> bool {
        let held = self.hold;
        if let Some((value, level)) = self.hold.follow(c) {
            self.adjust(value, level, radar);
        }

        let chart = Chart {
            // Head-up: the ship's heading is at the top.
            top: world.own.heading(),
            range: radar.settings.range_metres(),
            own: Vec2::ZERO,
        };
        self.picture(c, &chart, world, radar);
        self.transceiver_fields(c, radar);
        self.receiver_fields(c, radar);
        self.navigation_fields(c, world);
        let exit = self.menu_page(c);

        let cursor = c
            .pointer()
            .filter(|&p| held.is_free() && video::inside(p) && c.ui.ui_contains_pointer());
        match cursor {
            Some(at) => {
                c.hide_mouse();
                video::cursor(c, at);
                self.cursor_box(c, &chart, at, world);
            }
            None => self.soft_keys(c),
        }

        if let Hold::Menu { menu, at } = held {
            let items = self.items(menu, radar);
            let (chosen, close) = menu::drop_down(c, at, &items);
            if let Some(index) = chosen {
                self.choose(menu, index, radar);
            }
            if close {
                self.hold = Hold::None;
            }
        }
        c.draw_offered_keys();
        exit
    }

    /// Applies a level from 0 to 1 to the value being adjusted.
    fn adjust(&mut self, value: Value, level: f32, radar: &mut Scanner) {
        match value {
            Value::Gain => radar.settings.gain = f64::from(level),
            Value::Brilliance(part) => *self.brilliance.part(part) = level,
        }
    }

    fn items(&self, menu: Menu, radar: &Scanner) -> Vec<Item> {
        let settings = &radar.settings;
        match menu {
            Menu::Range => RANGE_SCALES
                .iter()
                .enumerate()
                .map(|(i, scale)| Item::new(format!("{scale} NM"), i == settings.range_index()))
                .collect(),
            Menu::Pulse => Pulse::available(settings.range_scale())
                .iter()
                .map(|&p| Item::new(pulse_name(p), p == settings.pulse()))
                .collect(),
            Menu::Band => [Band::X, Band::S]
                .map(|b| Item::new(band_name(b), b == settings.band))
                .into(),
            Menu::UserData => UserData::ALL
                .map(|d| Item::new(d.name(), d == self.user_data))
                .into(),
            Menu::Level => Level::ALL
                .map(|l| Item::new(l.name(), l == self.brilliance.level))
                .into(),
            Menu::CursorData => CursorData::ALL
                .map(|d| Item::new(d.name(), d == self.cursor_data))
                .into(),
        }
    }

    fn choose(&mut self, menu: Menu, index: usize, radar: &mut Scanner) {
        let settings = &mut radar.settings;
        match menu {
            Menu::Range => settings.set_range_index(index),
            Menu::Pulse => settings.set_pulse(Pulse::available(settings.range_scale())[index]),
            Menu::Band => settings.band = [Band::X, Band::S][index],
            Menu::UserData => self.user_data = UserData::ALL[index],
            Menu::Level => self.brilliance.level = Level::ALL[index],
            Menu::CursorData => self.cursor_data = CursorData::ALL[index],
        }
    }

    fn picture(&self, c: &Canvas, chart: &Chart, world: &World, radar: &Scanner) {
        let placement = Placement {
            centre: c.to_screen(video::CENTRE),
            radius: video::RADIUS * c.scale(),
            top: chart.top as f32,
            own: [chart.own.x as f32, chart.own.y as f32],
        };
        let colours = Colours {
            sea: c.palette.sea,
            faint: c.palette.faint,
            bright: c.palette.bright,
        };
        c.add(gpu::picture(placement, colours, &self.uploads));
        video::rim(c);
        video::bearing_scale(c, 0.0);
        if radar.settings.transmitting && !self.synthetics_hidden {
            if self.rings {
                let count = video::ring_count(radar.settings.range_scale());
                video::rings(c, chart, count);
            }
            video::heading_line(c, chart, world.own.heading());
        }
    }

    /// Top left: range scale, transceiver and pulse length.
    fn transceiver_fields(&mut self, c: &mut Canvas, radar: &mut Scanner) {
        let scale = radar.settings.range_scale();
        let index = radar.settings.range_index();
        let transmitting = radar.settings.transmitting;

        let range = area(6.0, 0.0, 210.0, 85.0);
        let clicks = c.react("RANGE", range, Keys::Left);
        let colour = c.text_colour(clicks.hovered);
        c.frame(range, colour);
        c.text(
            pos2(107.0, 20.0),
            Align2::CENTER_CENTER,
            "RANGE",
            25.0,
            colour,
        );
        let value = format!("{scale} NM");
        c.text(
            pos2(111.0, 64.0),
            Align2::CENTER_CENTER,
            &value,
            31.0,
            colour,
        );
        if clicks.left {
            self.hold.open(Menu::Range, c);
        }
        let plus = area(210.0, 0.0, 259.0, 42.0);
        if c.key("+", plus, "+", 42.0, Keys::Left).left {
            radar.settings.set_range_index(index + 1);
        }
        let minus = area(210.0, 42.0, 259.0, 85.0);
        if c.key("-", minus, "-", 42.0, Keys::Left).left {
            radar.settings.set_range_index(index.saturating_sub(1));
        }

        let transceiver = area(6.0, 130.0, 151.0, 165.0);
        let name = band_name(radar.settings.band);
        if transmitting {
            let rings = if self.rings {
                let step = scale / f64::from(video::ring_count(scale));
                format!("RR   {step} NM")
            } else {
                "RINGS OFF".to_owned()
            };
            let r = area(6.0, 85.0, 210.0, 121.0);
            if c.key("RINGS", r, &rings, 25.0, Keys::Left).left {
                self.rings = !self.rings;
            }
            c.label(transceiver, name, 25.0);
        } else {
            // The transceiver can only be changed in standby.
            let clicks = c.key("TX", transceiver, name, 25.0, Keys::Both);
            if clicks.left {
                radar.settings.band = match radar.settings.band {
                    Band::X => Band::S,
                    Band::S => Band::X,
                };
            }
            if clicks.right {
                self.hold.open(Menu::Band, c);
            }
        }
        c.label(area(6.0, 165.0, 122.0, 201.0), "MASTER", 25.0);
        if !transmitting {
            return;
        }

        let standby = area(6.0, 210.0, 107.0, 245.0);
        if c.key("STBY", standby, "STBY", 25.0, Keys::Left).left {
            radar.settings.transmitting = false;
        }
        let pulse = radar.settings.pulse();
        let r = area(6.0, 253.0, 78.0, 303.0);
        let clicks = c.key("PULSE", r, pulse_name(pulse), 33.0, Keys::Both);
        if clicks.left {
            let allowed = Pulse::available(scale);
            let present = allowed.iter().position(|&p| p == pulse).unwrap_or(0);
            radar
                .settings
                .set_pulse(allowed[(present + 1) % allowed.len()]);
        }
        if clicks.right {
            self.hold.open(Menu::Pulse, c);
        }
    }

    /// Bottom left: heading line and receiver controls.
    fn receiver_fields(&mut self, c: &mut Canvas, radar: &mut Scanner) {
        if !radar.settings.transmitting {
            self.synthetics_hidden = false;
            let transmit = area(6.0, 975.0, 192.0, 1011.0);
            if c.key("TRANSMIT", transmit, "TRANSMIT", 25.0, Keys::Left)
                .left
            {
                radar.settings.transmitting = true;
            }
            c.label(area(6.0, 1020.0, 216.0, 1056.0), "INITIALISATION", 25.0);
            return;
        }
        let r = area(6.0, 824.0, 63.0, 860.0);
        self.synthetics_hidden = c.key("HL", r, "HL", 25.0, Keys::Left).held;

        let gain = radar.settings.gain as f32;
        self.control_bar(c, "GAIN", area(6.0, 955.0, 158.0, 990.0), Value::Gain, gain);
    }

    /// Bar set by clicking it, moving the mouse, then clicking again.
    fn control_bar(&mut self, c: &mut Canvas, name: &str, r: Rect, value: Value, level: f32) {
        let active = self.hold.adjusts(value);
        c.bar(r, level, active);
        let clicks = c.key(name, r, name, 25.0, Keys::Left);
        if active {
            c.frame(r, c.palette.highlight);
        }
        if clicks.left {
            self.hold.adjust_bar(value, r, c);
        }
    }

    /// Right side: heading, speed, alarms and own ship data.
    fn navigation_fields(&mut self, c: &mut Canvas, world: &World) {
        let own = &world.own;
        c.label(area(1007.0, 0.0, 1108.0, 56.0), "RM(R)", 32.0);
        c.label(area(1022.0, 66.0, 1108.0, 101.0), "H UP", 25.0);

        c.label(area(1124.0, 0.0, 1240.0, 56.0), "HDG", 32.0);
        let heading = format::bearing(own.heading());
        c.label(area(1240.0, 0.0, 1385.0, 56.0), &heading, 32.0);
        c.label(area(1385.0, 0.0, 1487.0, 56.0), "", 25.0);
        c.label(area(1124.0, 64.0, 1240.0, 121.0), "STW", 32.0);
        c.label(area(1240.0, 64.0, 1385.0, 121.0), "", 32.0);
        let speed = one_decimal(own.speed_through_water() / KNOT);
        let green = c.palette.text;
        c.text(
            pos2(1284.0, 92.5),
            Align2::CENTER_CENTER,
            &speed,
            32.0,
            green,
        );
        c.text(pos2(1355.0, 95.0), Align2::CENTER_CENTER, "KT", 22.0, green);
        c.label(area(1385.0, 64.0, 1487.0, 121.0), "LOG W", 22.0);

        c.label(area(1196.0, 343.0, 1487.0, 384.0), "NO ALARMS", 31.0);
        self.user_data_box(c, world);
        c.text(
            pos2(1317.0, 1061.0),
            Align2::CENTER_CENTER,
            &format::clock(world.time()),
            25.0,
            green,
        );
    }

    fn user_data_box(&mut self, c: &mut Canvas, world: &World) {
        c.frame(area(1196.0, 741.0, 1487.0, 867.0), c.palette.text);
        let title = area(1196.0, 741.0, 1487.0, 775.0);
        let clicks = c.react("USER DATA", title, Keys::Both);
        let colour = c.text_colour(clicks.hovered);
        c.centred(title, self.user_data.name(), 23.0, colour);
        if clicks.left {
            self.user_data = match self.user_data {
                UserData::WindAndDepth => UserData::OwnPosition,
                UserData::OwnPosition => UserData::WindAndDepth,
            };
        }
        if clicks.right {
            self.hold.open(Menu::UserData, c);
        }

        let own = &world.own;
        let green = c.palette.text;
        let left = |y, text: &str| c.text(pos2(1225.0, y), Align2::LEFT_CENTER, text, 21.0, green);
        let value =
            |y, text: &str| c.text(pos2(1405.0, y), Align2::RIGHT_CENTER, text, 21.0, green);
        let unit = |y, text: &str| c.text(pos2(1426.0, y), Align2::LEFT_CENTER, text, 21.0, green);
        match self.user_data {
            UserData::WindAndDepth => {
                let wind = world.environment.wind() - own.velocity();
                let from = wrap_tau((wind * -1.0).bearing() - own.heading());
                left(800.0, "REL WIND");
                value(800.0, &one_decimal(wind.length() / KNOT));
                unit(800.0, "KT");
                value(822.0, format::bearing(from).trim_end_matches('°'));
                unit(822.0, "°R");
                // The open sea has no soundings yet.
                left(845.0, "DEPTH");
                value(845.0, "---");
                unit(845.0, "M");
            }
            UserData::OwnPosition => {
                let p = world.frame.to_geo(own.position());
                left(805.0, "LAT");
                left(838.0, "LON");
                let right = |y, text: &str| {
                    c.text(pos2(1465.0, y), Align2::RIGHT_CENTER, text, 21.0, green)
                };
                right(805.0, &format::latitude(p.lat));
                right(838.0, &format::longitude(p.lon));
            }
        }
    }

    /// The nine soft keys, or those of the open menu.
    fn soft_keys(&mut self, c: &mut Canvas) {
        let place = |column: usize, row: usize| {
            let (x, y) = (1145.0 + 116.5 * column as f32, 879.0 + 52.3 * row as f32);
            area(x, y, x + 109.0, y + 43.0)
        };
        if self.page == Page::Brilliance {
            let wide =
                |row: usize| area(1145.0, place(0, row).top(), 1487.0, place(0, row).bottom());
            if c.key("DEFAULT BRILL", wide(0), "DEFAULT BRILL", 25.0, Keys::Left)
                .left
            {
                self.brilliance.reset();
            }
            if c.key("BRILLIANCE +", wide(1), "BRILLIANCE +", 25.0, Keys::Left)
                .left
            {
                self.brilliance.shift(-1);
            }
            if c.key("BRILLIANCE -", wide(2), "BRILLIANCE -", 25.0, Keys::Left)
                .left
            {
                self.brilliance.shift(1);
            }
            return;
        }
        // Keys without a function yet are never highlighted.
        for (column, row, name) in [
            (0, 0, "AZ"),
            (1, 0, "PI"),
            (2, 0, "TOOLS"),
            (0, 1, "ARPA"),
            (0, 2, "TRIAL"),
            (1, 2, "MAPS"),
        ] {
            c.label(place(column, row), name, 25.0);
        }
        if c.key("SYSTEM", place(1, 1), "SYSTEM", 25.0, Keys::Left)
            .left
        {
            self.page = Page::System;
        }
        if c.key("NAV", place(2, 1), "NAV", 25.0, Keys::Left).left {
            self.page = Page::Navigation;
        }
        let clicks = c.key("BRILL", place(2, 2), "BRILL", 25.0, Keys::Both);
        if clicks.left {
            self.page = Page::Brilliance;
        }
        if clicks.right {
            self.hold.open(Menu::Level, c);
        }
    }

    /// Fixed menu above the soft keys. Returns true to leave the radar.
    fn menu_page(&mut self, c: &mut Canvas) -> bool {
        let line = |row: usize| {
            let top = 433.0 + 27.0 * row as f32;
            area(1210.0, top, 1473.0, top + 26.0)
        };
        let (title, close) = match self.page {
            Page::None => return false,
            Page::Brilliance => ("BRILLIANCE", "EXIT BRILLIANCE"),
            Page::Navigation => ("NAVIGATION", "EXIT NAVIGATION"),
            Page::System => ("SYSTEM", "EXIT SYSTEM"),
        };
        c.frame(MENU, c.palette.text);
        c.text(
            pos2(1341.0, 412.0),
            Align2::CENTER_CENTER,
            title,
            23.0,
            c.palette.text,
        );

        let mut exit = false;
        match self.page {
            Page::None => {}
            Page::Brilliance => {
                let clicks = c.line(self.brilliance.level.name(), line(0), "", Keys::Both);
                if clicks.left {
                    self.brilliance.cycle_night();
                }
                if clicks.right {
                    self.hold.open(Menu::Level, c);
                }
                for (row, part) in Part::ALL.into_iter().enumerate() {
                    let r = line(row + 1);
                    let value = Value::Brilliance(part);
                    c.bar(r, *self.brilliance.part(part), self.hold.adjusts(value));
                    if c.line(part.name(), r, "", Keys::Left).left {
                        self.hold.adjust_bar(value, r, c);
                    }
                }
            }
            Page::Navigation => {
                let clicks = c.line("CURSOR DISP", line(0), self.cursor_data.name(), Keys::Both);
                if clicks.left {
                    let next = self.cursor_data as usize + 1;
                    self.cursor_data = [
                        CursorData::Both,
                        CursorData::LatLon,
                        CursorData::RangeBearing,
                    ][next % CursorData::ALL.len()];
                }
                if clicks.right {
                    self.hold.open(Menu::CursorData, c);
                }
            }
            Page::System => exit = c.line("EXIT", line(0), "", Keys::Left).left,
        }
        let bottom = area(
            MENU.left(),
            MENU.bottom() - 34.0,
            MENU.right(),
            MENU.bottom(),
        );
        if c.key(close, bottom, close, 23.0, Keys::Left).left || exit {
            self.page = Page::None;
        }
        exit
    }

    /// Position of the cursor, shown instead of the soft keys.
    fn cursor_box(&self, c: &Canvas, chart: &Chart, at: eframe::egui::Pos2, world: &World) {
        let r = area(1145.0, 879.0, 1487.0, 1027.0);
        let green = c.palette.text;
        c.frame(r, green);
        c.text(
            pos2(1316.0, 896.0),
            Align2::CENTER_CENTER,
            "CURSOR",
            23.0,
            green,
        );
        let from_own = chart.locate(at);
        let line = |row: usize, name: &str, value: &str| {
            let top = 912.0 + 27.0 * row as f32;
            c.pair(area(1165.0, top, 1467.0, top + 26.0), name, value, green);
        };
        if self.cursor_data != CursorData::LatLon {
            line(0, "RANGE", &format!("{:.2} NM", from_own.length() / NM));
            line(
                1,
                "BEARING",
                &format!("{} T", format::bearing(from_own.bearing())),
            );
        }
        if self.cursor_data != CursorData::RangeBearing {
            let p = world.frame.to_geo(world.own.position() + from_own);
            line(2, "LAT", &format::latitude(p.lat));
            line(3, "LON", &format::longitude(p.lon));
        }
    }
}

fn one_decimal(value: f64) -> String {
    // Adding zero turns "-0.0" into "0.0".
    format!("{:.1}", (value * 10.0).round() / 10.0 + 0.0)
}

fn pulse_name(pulse: Pulse) -> &'static str {
    match pulse {
        Pulse::Short => "SP",
        Pulse::Medium => "MP",
        Pulse::Long => "LP",
    }
}

fn band_name(band: Band) -> &'static str {
    match band {
        Band::X => "TX A (X)",
        Band::S => "TX A (S)",
    }
}
