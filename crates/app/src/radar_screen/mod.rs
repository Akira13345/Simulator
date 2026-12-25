//! Radar screen, laid out like a BridgeMaster E.

mod ais;
mod arpa;
mod canvas;
mod gpu;
mod guard;
mod measure;
mod menu;
#[cfg(test)]
mod tests;
mod theme;
mod tools;
mod trial;
mod video;

use eframe::egui::{Align2, CentralPanel, Color32, Frame, Rect, Ui, pos2, vec2};
use radar::settings::RANGE_SCALES;
use radar::{
    AntiClutter, Band, Motion, Presentation, Pulse, Scanner, SpeedSource, TrailLength, Trails,
};
use sim::geo::{KNOT, NM, wrap_tau};
use sim::{Vec2, World};

use crate::format;
use arpa::{Arpa, PAST_INTERVALS};
use canvas::{Canvas, Keys, area};
use gpu::{Colours, Placement, Uploads};
use measure::{Grab, Pick};
use menu::{Change, Entry, Hold, Item, Limit, Menu, Value};
use theme::{Brilliance, Level, Part};
use tools::{IndexLine, Tools};
use video::Chart;

pub use canvas::{FONT, install_font};
pub use gpu::install;

/// Fixed menu shown above the soft keys.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum Page {
    #[default]
    None,
    Arpa,
    Brilliance,
    GuardZones,
    IndexLines,
    Limits,
    Navigation,
    System,
    Tools,
    Trial,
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
    tools: Tools,
    arpa: Arpa,
    /// Guard zone being edited.
    edited_zone: Option<usize>,
    /// Action waiting for a click in the video circle.
    picking: Option<Pick>,
    /// Index line held by the mouse.
    grab: Option<Grab>,
    /// Message for the operator, and when to remove it.
    prompt: Option<(&'static str, f64)>,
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
            tools: Tools::default(),
            arpa: Arpa::default(),
            edited_zone: None,
            picking: None,
            grab: None,
            prompt: None,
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
        let held = self.hold.clone();
        if let Some((value, change)) = self.hold.follow(c) {
            self.adjust(value, change, radar);
        }

        let transmitting = radar.settings.transmitting;
        let heading = world.own.heading();
        let stabilised = radar.view.is_stabilised();
        self.tools
            .follow(radar.travelled(), heading, stabilised, transmitting);
        if !stabilised && self.picking != Some(Pick::MarkerOrigin) {
            // Marks need a compass.
            self.picking = None;
        }
        let turn = measure::reference(radar, heading);
        let chart = Chart {
            top: radar.view.top(world.own.heading()),
            range: radar.settings.range_metres(),
            // In standby everything is measured from the centre.
            own: if transmitting {
                radar.view.own()
            } else {
                Vec2::ZERO
            },
        };
        self.picture(c, &chart, world, radar);
        // The picture comes first: whatever is drawn over it has priority.
        self.use_picture(c, &chart, turn);
        if transmitting {
            self.edit_zone(c, &chart, heading, radar);
            self.point_at_targets(c, &chart, world, radar);
        }
        self.transceiver_fields(c, radar);
        self.receiver_fields(c, world.time(), radar);
        self.navigation_fields(c, world, radar);
        if transmitting {
            self.off_centre(c, &chart, world, radar);
        }
        self.marker_fields(c, radar);
        self.use_handles(c, &chart, turn);
        if !self.synthetics_hidden {
            self.draw_tools(c, &chart, turn, radar);
            if transmitting {
                self.draw_zones(c, &chart, heading, radar);
                self.draw_targets(c, &chart, world, radar);
                self.draw_trial_warning(c, radar);
            }
        }
        let exit = self.menu_page(c, radar);
        if self.page == Page::None {
            self.target_box(c, world, radar);
        }
        self.draw_prompt(c);

        let cursor = c
            .pointer()
            .filter(|&p| held.is_free() && video::inside(p) && c.ui.ui_contains_pointer());
        match cursor {
            Some(at) => {
                c.hide_mouse();
                video::cursor(c, at);
                self.cursor_box(c, &chart, at, world);
            }
            None => self.soft_keys(c, world, radar),
        }

        match held {
            Hold::Menu { menu, at } => {
                let items = self.items(menu, radar);
                let (chosen, close) = menu::drop_down(c, at, &items);
                if close {
                    self.hold = Hold::None;
                }
                if let Some(index) = chosen {
                    self.choose(menu, index, c, world, radar);
                }
            }
            Hold::Keypad {
                value,
                at,
                mut text,
            } => match menu::keypad(c, at, value_title(value), &mut text) {
                Entry::Pending => self.hold = Hold::Keypad { value, at, text },
                Entry::Cancelled => {
                    // Cancelling is also how set and drift are removed.
                    match value {
                        Value::Set => radar.speed.set = None,
                        Value::Drift => radar.speed.drift = None,
                        _ => {}
                    }
                    self.hold = Hold::None;
                }
                Entry::Entered(number) => {
                    if let Some(number) = number {
                        self.set_number(value, number, radar);
                    }
                    self.hold = Hold::None;
                }
            },
            Hold::None | Hold::Adjust { .. } => {}
        }
        c.draw_offered_keys();
        exit
    }

    /// Applies a movement of the mouse to the value being adjusted.
    fn adjust(&mut self, value: Value, change: Change, radar: &mut Scanner) {
        match change {
            Change::Level(level) => match value {
                Value::Gain => radar.settings.set_gain(f64::from(level)),
                Value::Rain => radar.settings.rain = f64::from(level),
                Value::Sea => radar.settings.sea = f64::from(level),
                Value::Brilliance(part) => *self.brilliance.part(part) = level,
                _ => {}
            },
            Change::Shift(shift) => {
                let step = match value {
                    Value::ManualSpeed => 0.1,
                    Value::Tuning => 0.002,
                    Value::Ebl(_) | Value::IndexBearing => 0.2,
                    Value::VectorTime | Value::TrialDelay => 0.05,
                    Value::TrialCourse => 0.2,
                    Value::TrialSpeed => 0.05,
                    Value::Limit(limit) => {
                        if limit.is_time() {
                            0.05
                        } else {
                            0.01
                        }
                    }
                    Value::Vrm(_) | Value::IndexRange => radar.settings.range_scale() / 400.0,
                    _ => return,
                };
                let number = self.number(value, radar) + f64::from(shift) * step;
                self.set_number(value, number, radar);
            }
        }
    }

    /// Value of a numeric field, in the unit shown on the screen.
    fn number(&self, value: Value, radar: &Scanner) -> f64 {
        match value {
            Value::ManualSpeed => radar.speed.manual / KNOT,
            Value::Set => radar.speed.set.unwrap_or(0.0).to_degrees(),
            Value::Drift => radar.speed.drift.unwrap_or(0.0) / KNOT,
            Value::Tuning => radar.settings.tuning,
            Value::Ebl(i) => self.tools.markers[i].bearing.to_degrees(),
            Value::Vrm(i) => self.tools.markers[i].range / NM,
            Value::VectorTime => self.arpa.vector_time,
            Value::TrialCourse => radar.trial.course.to_degrees(),
            Value::TrialSpeed => radar.trial.speed / KNOT,
            Value::TrialDelay => radar.trial.time_left() / 60.0,
            Value::Limit(limit) => match limit {
                Limit::Cpa => radar.limits.cpa / NM,
                Limit::Tcpa => radar.limits.tcpa / 60.0,
                Limit::BowRange => radar.limits.bow_range / NM,
                Limit::BowTime => radar.limits.bow_time / 60.0,
            },
            Value::IndexRange => self.edited().map_or(0.0, |l| l.offset.abs() / NM),
            Value::IndexBearing => self.edited().map_or(0.0, |l| l.bearing.to_degrees()),
            Value::Gain | Value::Rain | Value::Sea | Value::Brilliance(_) => 0.0,
        }
    }

    fn edited(&self) -> Option<IndexLine> {
        self.tools.lines[self.tools.editing?]
    }

    fn set_number(&mut self, value: Value, number: f64, radar: &mut Scanner) {
        match value {
            Value::ManualSpeed => radar.speed.manual = number.clamp(0.0, 75.0) * KNOT,
            Value::Set => radar.speed.set = Some(wrap_tau(number.to_radians())),
            Value::Drift => radar.speed.drift = Some(number.clamp(0.0, 20.0) * KNOT),
            Value::Tuning => radar.settings.tuning = number.clamp(0.0, 1.0),
            Value::Ebl(i) => self.tools.markers[i].bearing = wrap_tau(number.to_radians()),
            Value::Vrm(i) => self.tools.markers[i].range = number.clamp(0.0, 99.0) * NM,
            Value::VectorTime => {
                self.arpa.vector_time = number.clamp(0.0, arpa::LONGEST_TIME);
            }
            Value::TrialCourse => radar.trial.course = wrap_tau(number.to_radians()),
            Value::TrialSpeed => radar.trial.speed = number.clamp(0.0, 75.0) * KNOT,
            Value::TrialDelay => radar.trial.set_delay(number * 60.0),
            Value::Limit(limit) => {
                let limits = &mut radar.limits;
                match limit {
                    Limit::Cpa => limits.cpa = number.clamp(0.0, 20.0) * NM,
                    Limit::Tcpa => limits.tcpa = number.clamp(0.0, 60.0) * 60.0,
                    Limit::BowRange => limits.bow_range = number.clamp(0.0, 20.0) * NM,
                    Limit::BowTime => limits.bow_time = number.clamp(0.0, 60.0) * 60.0,
                }
            }
            Value::IndexRange => {
                if let Some(line) = self.tools.edited_line() {
                    line.set_range(number.clamp(0.0, 99.0) * NM);
                }
            }
            Value::IndexBearing => {
                if let Some(line) = self.tools.edited_line() {
                    line.bearing = wrap_tau(number.to_radians());
                }
            }
            Value::Gain | Value::Rain | Value::Sea | Value::Brilliance(_) => {}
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
            Menu::Presentation => PRESENTATIONS
                .map(|p| Item::new(presentation_name(p), p == radar.view.presentation()))
                .into(),
            Menu::Motion => MOTIONS
                .map(|m| Item::new(motion_name(m), m == radar.view.motion()))
                .into(),
            Menu::Speed => {
                let speed = &radar.speed;
                let sources = SPEED_SOURCES.map(|s| Item::new(source_name(s), s == speed.source));
                let mut items = Vec::from(sources);
                // Ground speeds already include the movement of the water.
                if matches!(speed.source, SpeedSource::Manual | SpeedSource::LogWater) {
                    let set = speed.set.map_or("---".to_owned(), format::bearing);
                    let drift = speed
                        .drift
                        .map_or("---".to_owned(), |d| one_decimal(d / KNOT));
                    items.push(Item::new(format!("SET {set}"), false));
                    items.push(Item::new(format!("DRIFT {drift}"), false));
                }
                items
            }
            Menu::Trails => {
                let length = |(name, length)| Item::new(name, length == Some(radar.trails.length));
                TRAIL_MENU.map(length).into()
            }
            Menu::Centre => vec![Item::new("MAX VIEW", false)],
            Menu::Marker => self.marker_items(radar),
            Menu::Alarms => self.alarm_items(radar),
            Menu::PastPositions => PAST_INTERVALS
                .iter()
                .enumerate()
                .map(|(i, &(name, _))| Item::new(name, i == self.arpa.past_interval))
                .collect(),
        }
    }

    fn choose(&mut self, menu: Menu, index: usize, c: &Canvas, world: &World, radar: &mut Scanner) {
        let heading = world.own.heading();
        let settings = &mut radar.settings;
        match menu {
            Menu::Range => settings.set_range_index(index),
            Menu::Pulse => settings.set_pulse(Pulse::available(settings.range_scale())[index]),
            Menu::Band => settings.band = [Band::X, Band::S][index],
            Menu::UserData => self.user_data = UserData::ALL[index],
            Menu::Level => self.brilliance.level = Level::ALL[index],
            Menu::CursorData => self.cursor_data = CursorData::ALL[index],
            Menu::Presentation => {
                radar
                    .view
                    .select_presentation(PRESENTATIONS[index], heading);
            }
            Menu::Motion => radar.view.select_motion(MOTIONS[index]),
            Menu::Speed => match SPEED_SOURCES.get(index) {
                Some(&source) => radar.speed.select(source),
                None if index == SPEED_SOURCES.len() => self.hold.keypad(Value::Set, c),
                None => self.hold.keypad(Value::Drift, c),
            },
            Menu::Trails => match TRAIL_MENU[index].1 {
                Some(length) => radar.trails.length = length,
                None => radar.trails.reset(),
            },
            Menu::Centre => radar.view.look_ahead(heading, heading),
            Menu::Marker => self.choose_placing(index, radar),
            Menu::Alarms => self.choose_alarm(index, radar),
            Menu::PastPositions => {
                self.arpa.past_interval = index;
                self.arpa.past = true;
            }
        }
    }

    /// Own ship dragged across the circle, and the key that brings it back.
    fn off_centre(&mut self, c: &mut Canvas, chart: &Chart, world: &World, radar: &mut Scanner) {
        let own = chart.place(Vec2::ZERO);
        // Editing index lines needs the mouse for itself.
        if !self.picture_is_taken()
            && let Some(at) = c.drag("OWN SHIP", own, 14.0)
        {
            let place = (at - video::CENTRE) / video::RADIUS;
            radar
                .view
                .place_own(Vec2::new(f64::from(place.x), f64::from(-place.y)));
        }
        let r = area(964.0, 993.0, 1094.0, 1028.0);
        let clicks = c.key("CENTRE", r, "CENTRE", 25.0, Keys::Both);
        if clicks.left {
            radar.view.place_own(Vec2::ZERO);
        }
        if clicks.right {
            self.hold.open(Menu::Centre, c);
        }
        if chart.own != Vec2::ZERO && !self.synthetics_hidden {
            video::heading_mark(c, chart, world.own.heading());
        }
    }

    fn picture(&self, c: &Canvas, chart: &Chart, world: &World, radar: &Scanner) {
        let placement = Placement {
            centre: c.to_screen(video::CENTRE),
            radius: video::RADIUS * c.scale(),
            top: chart.top as f32,
            own: [chart.own.x as f32, chart.own.y as f32],
            trail_own: radar.trails.own_cell().map(|v| v as f32),
            trail_now: f32::from(radar.trails.now()),
            trail_age: trail_age(&radar.trails, radar.settings.range_scale()),
        };
        let colours = Colours {
            sea: c.palette.sea,
            faint: c.palette.faint,
            bright: c.palette.bright,
            trail: c.palette.trail,
        };
        c.add(gpu::picture(placement, colours, &self.uploads));
        video::rim(c);
        // Without a compass the scale shows bearings from the bow.
        let scale_top = if radar.view.is_stabilised() {
            chart.top
        } else {
            0.0
        };
        video::bearing_scale(c, scale_top);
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
    fn receiver_fields(&mut self, c: &mut Canvas, time: f64, radar: &mut Scanner) {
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

        let settings = &mut radar.settings;
        let enhanced = if settings.is_enhanced() {
            "ENH ON"
        } else {
            "ENH OFF"
        };
        let r = area(6.0, 912.0, 136.0, 947.0);
        if c.key("ENH", r, enhanced, 25.0, Keys::Left).left {
            settings.toggle_enhanced();
        }
        let gain = settings.gain() as f32;
        self.control_bar(c, "GAIN", area(6.0, 955.0, 158.0, 990.0), Value::Gain, gain);

        let rain = area(6.0, 999.0, 158.0, 1034.0);
        let sea = area(6.0, 1035.0, 158.0, 1070.0);
        let automatic = settings.anti_clutter == AntiClutter::Automatic;
        if automatic {
            c.label(rain, "RAIN", 25.0);
            c.label(sea, "SEA", 25.0);
        } else {
            self.control_bar(c, "RAIN", rain, Value::Rain, settings.rain as f32);
            self.control_bar(c, "SEA", sea, Value::Sea, settings.sea as f32);
        }
        let mode = if automatic { "AUTO" } else { "MAN" };
        let r = area(158.0, 999.0, 245.0, 1070.0);
        if c.key("ANTI-CLUTTER", r, mode, 29.0, Keys::Left).left {
            settings.anti_clutter = if automatic {
                AntiClutter::Manual
            } else {
                AntiClutter::Automatic
            };
        }

        // This bar shows how well the receiver is tuned, not the control.
        let tune = area(6.0, 1077.0, 158.0, 1112.0);
        let level = settings.tuning_level(time) as f32;
        if settings.afc {
            c.bar(tune, level, false);
            c.label(tune, "TUNE", 25.0);
        } else {
            self.control_bar(c, "TUNE", tune, Value::Tuning, level);
        }
        let mode = if settings.afc { "AFC" } else { "MAN" };
        let r = area(158.0, 1077.0, 245.0, 1112.0);
        if c.key("TUNING", r, mode, 25.0, Keys::Left).left {
            settings.afc = !settings.afc;
        }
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
            let bar = (value != Value::Tuning).then_some(r);
            self.hold.adjust(value, bar, c);
        }
    }

    /// Right side: heading, speed, alarms and own ship data.
    fn navigation_fields(&mut self, c: &mut Canvas, world: &World, radar: &mut Scanner) {
        let own = &world.own;
        self.mode_fields(c, world, radar);
        self.speed_fields(c, world, radar);
        if radar.settings.transmitting {
            self.vector_fields(c, radar);
            self.trail_field(c, radar);
        }

        c.label(area(1124.0, 0.0, 1240.0, 56.0), "HDG", 32.0);
        let heading = format::bearing(own.heading());
        c.label(area(1240.0, 0.0, 1385.0, 56.0), &heading, 32.0);
        let green = c.palette.text;
        self.alarm_box(c, radar);
        self.user_data_box(c, world);
        c.text(
            pos2(1317.0, 1061.0),
            Align2::CENTER_CENTER,
            &format::clock(world.time()),
            25.0,
            green,
        );
    }

    /// Motion and presentation modes.
    fn mode_fields(&mut self, c: &mut Canvas, world: &World, radar: &mut Scanner) {
        let heading = world.own.heading();
        let motion = radar.view.motion();
        let r = area(1007.0, 0.0, 1108.0, 56.0);
        if radar.view.is_stabilised() {
            let clicks = c.key("MOTION", r, motion_name(motion), 32.0, Keys::Both);
            if clicks.left {
                let present = MOTIONS.iter().position(|&m| m == motion).unwrap_or(0);
                radar
                    .view
                    .select_motion(MOTIONS[(present + 1) % MOTIONS.len()]);
            }
            if clicks.right {
                self.hold.open(Menu::Motion, c);
            }
        } else {
            c.label(r, motion_name(motion), 32.0);
        }

        let presentation = radar.view.presentation();
        let r = area(1022.0, 66.0, 1108.0, 101.0);
        let name = presentation_name(presentation);
        let clicks = c.key("PRESENTATION", r, name, 25.0, Keys::Both);
        if clicks.left {
            // Head-up is only reached through the menu, so that a
            // stabilised picture is not lost by accident.
            let next = match presentation {
                Presentation::HeadUp | Presentation::CourseUp => Presentation::NorthUp,
                Presentation::NorthUp => Presentation::CourseUp,
            };
            radar.view.select_presentation(next, heading);
        }
        if clicks.right {
            self.hold.open(Menu::Presentation, c);
        }
    }

    /// Speed through the water or over the ground, and where it comes from.
    fn speed_fields(&mut self, c: &mut Canvas, world: &World, radar: &mut Scanner) {
        let green = c.palette.text;
        let velocity = radar.speed.velocity(world);
        let knots = velocity.length() / KNOT;
        let ground = radar.speed.is_ground();

        let course = match ground {
            true if knots < 1.0 => "---.-°".to_owned(),
            true => format::bearing(velocity.bearing()),
            false => String::new(),
        };
        c.label(area(1385.0, 0.0, 1487.0, 56.0), &course, 27.0);
        let caption = if ground { "SOG" } else { "STW" };
        c.label(area(1124.0, 64.0, 1240.0, 121.0), caption, 32.0);

        let r = area(1240.0, 64.0, 1385.0, 121.0);
        let along = if ground {
            knots
        } else {
            // The log also shows sternway.
            velocity.dot(Vec2::from_bearing(world.own.heading(), 1.0)) / KNOT
        };
        let mut colour = green;
        if radar.speed.source == SpeedSource::Manual {
            colour = self.number_field(c, "SPEED", r, "", 32.0, Value::ManualSpeed);
        } else {
            c.frame(r, green);
        }
        let text = one_decimal(along);
        c.text(
            pos2(1284.0, 92.5),
            Align2::CENTER_CENTER,
            &text,
            32.0,
            colour,
        );
        c.text(
            pos2(1355.0, 95.0),
            Align2::CENTER_CENTER,
            "KT",
            22.0,
            colour,
        );

        let r = area(1385.0, 64.0, 1487.0, 121.0);
        let drifting = radar.speed.applied_drift().is_some();
        let clicks = c.key("SPEED MODE", r, "", 22.0, Keys::Left);
        let name = source_name(radar.speed.source);
        let middle = if drifting { 80.0 } else { 93.0 };
        let colour = c.text_colour(clicks.hovered);
        c.text(
            pos2(1436.0, middle),
            Align2::CENTER_CENTER,
            name,
            22.0,
            colour,
        );
        if drifting {
            let orange = c.palette.warning;
            c.text(
                pos2(1436.0, 106.0),
                Align2::CENTER_CENTER,
                "DRIFT",
                20.0,
                orange,
            );
        }
        if clicks.left {
            self.hold.open(Menu::Speed, c);
        }
    }

    /// Number changed by moving the mouse, or typed on a keypad. Returns the
    /// colour of its text.
    fn number_field(
        &mut self,
        c: &mut Canvas,
        name: &str,
        r: Rect,
        text: &str,
        size: f32,
        value: Value,
    ) -> Color32 {
        let clicks = c.react(name, r, Keys::Both);
        let colour = if self.hold.adjusts(value) {
            c.palette.active
        } else {
            c.text_colour(clicks.hovered)
        };
        c.frame(r, colour);
        c.centred(r, text, size, colour);
        if clicks.left {
            self.hold.adjust(value, None, c);
        }
        if clicks.right {
            self.hold.keypad(value, c);
        }
        colour
    }

    fn trail_field(&mut self, c: &mut Canvas, radar: &mut Scanner) {
        let trails = &mut radar.trails;
        let r = area(1160.0, 169.0, 1487.0, 197.0);
        let clicks = c.react("TRAILS", r, Keys::Both);
        let colour = c.text_colour(clicks.hovered);
        c.frame(r, colour);
        let caption = match (trails.length, trails.are_true()) {
            (TrailLength::Off, _) => "TRAILS",
            (_, true) => "T TRAILS",
            (_, false) => "R TRAILS",
        };
        let value = trail_time(trails, radar.settings.range_scale());
        c.pair(r.shrink2(vec2(15.0, 0.0)), caption, &value, colour);
        if clicks.left {
            self.hold.open(Menu::Trails, c);
        }
        if clicks.right {
            trails.hidden = !trails.hidden;
        }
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
    fn soft_keys(&mut self, c: &mut Canvas, world: &World, radar: &mut Scanner) {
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
        if self.page == Page::IndexLines {
            self.index_keys(c, place);
            return;
        }
        if self.page == Page::GuardZones {
            self.zone_keys(c, place, radar);
            return;
        }
        let range_scale = radar.settings.range_scale();
        self.tool_keys(c, place(1, 0), place(2, 0), range_scale);
        if c.key("AZ", place(0, 0), "AZ", 25.0, Keys::Left).left {
            self.page = Page::GuardZones;
        }
        let clicks = c.key("TRIAL", place(0, 2), "TRIAL", 25.0, Keys::Both);
        if clicks.left {
            self.open_trial(world, radar);
        }
        if clicks.right && self.page == Page::Trial {
            self.page = Page::None;
        }
        // Keys without a function yet are never highlighted.
        c.label(place(1, 2), "MAPS", 25.0);
        let clicks = c.key("ARPA", place(0, 1), "ARPA", 25.0, Keys::Both);
        if clicks.left {
            self.page = Page::Arpa;
        }
        if clicks.right {
            self.arpa.shown = !self.arpa.shown;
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
    fn menu_page(&mut self, c: &mut Canvas, radar: &mut Scanner) -> bool {
        let line = |row: usize| {
            let top = 433.0 + 27.0 * row as f32;
            area(1210.0, top, 1473.0, top + 26.0)
        };
        let (title, close) = match self.page {
            Page::None => return false,
            Page::Arpa => ("ARPA", "EXIT ARPA"),
            Page::Brilliance => ("BRILLIANCE", "EXIT BRILLIANCE"),
            Page::Navigation => ("NAVIGATION", "EXIT NAVIGATION"),
            Page::System => ("SYSTEM", "EXIT SYSTEM"),
            Page::IndexLines => ("EDIT INDEX LINES", "EXIT EDIT LINES"),
            Page::Tools => ("TOOLS", "EXIT TOOLS"),
            Page::GuardZones => ("GUARD ZONES", "EXIT GUARD ZONES"),
            Page::Limits => ("LIMITS & SETTINGS", "EXIT LIMITS"),
            Page::Trial => ("TRIAL MANOEUVRE", "EXIT TRIAL"),
        };
        // The keys of the ARPA menu are below its box.
        let below = self.page == Page::Arpa;
        let bottom = if below { 602.0 } else { MENU.bottom() };
        c.frame(MENU.with_max_y(bottom), c.palette.text);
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
            Page::Arpa => self.arpa_menu(c, line, radar),
            Page::GuardZones => self.zones_menu(c, line, radar),
            Page::Limits => self.limits_menu(c, line, radar),
            Page::Trial => self.trial_menu(c, line, radar),
            Page::Brilliance => {
                let clicks = c.react("LEVEL", line(0), Keys::Both);
                let colour = c.text_colour(clicks.hovered);
                c.pair(line(0), self.brilliance.level.name(), "", colour);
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
                    // Some parts are named like a soft key.
                    let clicks = c.react(&format!("BRILL {}", part.name()), r, Keys::Left);
                    c.pair(r, part.name(), "", c.text_colour(clicks.hovered));
                    if clicks.left {
                        self.hold.adjust(value, Some(r), c);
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
            Page::IndexLines => self.index_menu(c, line, radar),
            Page::Tools => self.tools_menu(c, line, radar),
            Page::System => exit = c.line("EXIT", line(0), "", Keys::Left).left,
        }
        let top = if below { 612.0 } else { MENU.bottom() - 34.0 };
        let r = area(MENU.left(), top, MENU.right(), top + 34.0);
        if c.key(close, r, close, 23.0, Keys::Left).left || exit {
            self.page = if self.page == Page::Limits {
                Page::Arpa
            } else {
                Page::None
            };
            self.store_zone(radar);
            self.tools.editing = None;
            self.picking = None;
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

const PRESENTATIONS: [Presentation; 3] = [
    Presentation::HeadUp,
    Presentation::NorthUp,
    Presentation::CourseUp,
];
const MOTIONS: [Motion; 3] = [Motion::RelativeTrails, Motion::TrueTrails, Motion::True];
const SPEED_SOURCES: [SpeedSource; 4] = [
    SpeedSource::Manual,
    SpeedSource::Navigation,
    SpeedSource::LogWater,
    SpeedSource::LogGround,
];
/// Lines of the trails menu; the first one clears the trails.
const TRAIL_MENU: [(&str, Option<TrailLength>); 5] = [
    ("RESET", None),
    ("SHORT", Some(TrailLength::Short)),
    ("LONG", Some(TrailLength::Long)),
    ("PERM", Some(TrailLength::Permanent)),
    ("OFF", Some(TrailLength::Off)),
];

fn presentation_name(presentation: Presentation) -> &'static str {
    match presentation {
        Presentation::HeadUp => "H UP",
        Presentation::NorthUp => "N UP",
        Presentation::CourseUp => "C UP",
    }
}

fn motion_name(motion: Motion) -> &'static str {
    match motion {
        Motion::RelativeTrails => "RM(R)",
        Motion::TrueTrails => "RM(T)",
        Motion::True => "TM",
    }
}

fn source_name(source: SpeedSource) -> &'static str {
    match source {
        SpeedSource::Manual => "MANUAL",
        SpeedSource::LogWater => "LOG W",
        SpeedSource::LogGround => "LOG G",
        SpeedSource::Navigation => "NAV",
    }
}

/// Title under the numeric keypad.
fn value_title(value: Value) -> &'static str {
    match value {
        Value::ManualSpeed | Value::TrialSpeed => "SPEED",
        Value::Set => "SET",
        Value::Drift => "DRIFT",
        Value::Ebl(_) | Value::IndexBearing => "BEARING",
        Value::Vrm(_) | Value::IndexRange => "RANGE",
        Value::VectorTime | Value::TrialDelay => "MINUTES",
        Value::TrialCourse => "COURSE",
        Value::Limit(limit) => limit.name(),
        Value::Gain | Value::Rain | Value::Sea | Value::Tuning | Value::Brilliance(_) => "",
    }
}

/// Longest trail age to draw, in time stamps.
fn trail_age(trails: &Trails, range_scale: f64) -> f32 {
    match trails.duration(range_scale) {
        _ if trails.hidden => 0.0,
        Some(seconds) => Trails::stamps_shown(seconds) as f32,
        None => f32::from(u16::MAX),
    }
}

/// Length of the trails as written in their field.
fn trail_time(trails: &Trails, range_scale: f64) -> String {
    if trails.hidden {
        return "HIDDEN".to_owned();
    }
    let name = match trails.length {
        TrailLength::Off => return "OFF".to_owned(),
        TrailLength::Short => "SHORT",
        TrailLength::Long => "LONG",
        TrailLength::Permanent => "PERM",
    };
    match (trails.duration(range_scale), trails.age()) {
        (Some(seconds), _) if seconds < 60.0 || seconds == 90.0 => {
            format!("{name} {seconds} SEC")
        }
        (Some(seconds), _) => format!("{name} {} MIN", seconds / 60.0),
        (None, Some(minutes)) => format!("{name} {minutes} MIN"),
        (None, None) => name.to_owned(),
    }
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
