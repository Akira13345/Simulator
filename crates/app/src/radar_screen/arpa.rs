//! Targets followed by the radar: acquisition, symbols and data.

use std::time::Duration;

use eframe::egui::{Align2, Pos2, Rect, Stroke, pos2, vec2};
use radar::{Alarm, AlarmKind, Contact, Refusal, Scanner, TargetId, Track};
use sim::geo::{KNOT, NM};
use sim::{Vec2, World};

use super::ais;
use super::canvas::{Canvas, Keys, area};
use super::menu::{Item, Limit, Menu, Value};
use super::video::{self, Chart};
use super::{MENU, Page, RadarScreen, one_decimal};
use crate::format;
use crate::sound::{Alarm as Sound, Buzzer};

/// How close to a target the mouse must be, on the grid.
const REACH: f32 = 16.0;
/// Least distance searched for an echo around the cursor, in metres.
const SHORTEST_REACH: f64 = 250.0;
/// Vectors that do not match the motion go back to normal after this long.
const VECTOR_TIMEOUT: f64 = 30.0;
/// Most acknowledged alarms listed.
const MOST_LISTED: usize = 6;
/// Times that can separate past positions, in seconds.
pub const PAST_INTERVALS: [(&str, f64); 7] = [
    ("15 SEC", 15.0),
    ("30 SEC", 30.0),
    ("1 MIN", 60.0),
    ("2 MIN", 120.0),
    ("4 MIN", 240.0),
    ("8 MIN", 480.0),
    ("16 MIN", 960.0),
];
/// Longest vectors, in minutes. Data beyond this are not shown either.
pub const LONGEST_TIME: f64 = 99.0;

/// Choices of the operator about targets.
#[derive(Debug, Clone)]
pub struct Arpa {
    /// Everything about targets is drawn.
    pub shown: bool,
    /// Numbers are written beside the targets.
    pub numbers: bool,
    pub true_vectors: bool,
    /// Movement shown by the vectors, in minutes.
    pub vector_time: f64,
    /// Dots are drawn where the targets were.
    pub past: bool,
    /// Time between the dots, among [`PAST_INTERVALS`].
    pub past_interval: usize,
    /// Target whose data are shown.
    pub selected: Option<TargetId>,
    /// The box shows what the ship says about itself, not its movement.
    pub identity: bool,
    /// Vectors go back by themselves to the kind that suits the motion.
    pub vector_timeout: bool,
    /// Time from which the vectors have not matched the motion.
    mismatch_since: Option<f64>,
    /// Alarms are heard until they are acknowledged.
    pub buzzer: bool,
    /// Alarms already heard.
    heard: u64,
    sound: Buzzer,
}

impl Default for Arpa {
    fn default() -> Self {
        Self {
            shown: true,
            numbers: true,
            true_vectors: false,
            vector_time: 6.0,
            past: false,
            past_interval: 2,
            selected: None,
            identity: false,
            vector_timeout: false,
            mismatch_since: None,
            buzzer: true,
            heard: 0,
            sound: Buzzer::default(),
        }
    }
}

fn refusal(reason: Refusal) -> &'static str {
    match reason {
        Refusal::WrongScale => "INVALID RANGE FOR ACQUISITION",
        Refusal::TooClose => "TARGET TOO CLOSE",
        Refusal::TooFar => "TARGET TOO FAR",
        Refusal::TracksFull => "TRACKS FULL",
        Refusal::Failure => "ARPA FAILURE",
    }
}

impl RadarScreen {
    /// Acquires, selects and cancels targets by clicking on the picture.
    pub(super) fn point_at_targets(
        &mut self,
        c: &mut Canvas,
        chart: &Chart,
        world: &World,
        radar: &mut Scanner,
    ) {
        if self.picture_is_taken() {
            return;
        }
        let clicks = c.click_area("VIDEO", video::circle_area());
        let Some(at) = c.pointer().filter(|&p| video::inside(p)) else {
            return;
        };
        if !clicks.left && !clicks.right {
            return;
        }
        let distance = |track: &Track| {
            let place = radar.contact(track, world).position;
            chart.place(place).distance(at)
        };
        let shown = self.arpa.shown;
        let tracks = radar.tracker.tracks().iter().filter(|_| shown);
        let track = nearest(tracks.map(|t| (distance(t), t.number())));
        let ships = radar.ais.targets().iter().filter(|_| shown);
        let ship = nearest(ships.map(|t| {
            let place = t.contact(world).position;
            (chart.place(place).distance(at), t.number())
        }));
        if clicks.right {
            match (track, ship) {
                (Some(number), _) => radar.tracker.cancel(number),
                (None, Some(number)) => radar.ais.activate(number, false),
                (None, None) => {}
            }
            return;
        }

        // The radio target comes first. The next clicks go to the echo under
        // it, then back and forth.
        let selected = self.arpa.selected;
        let asleep = |&number: &usize| radar.ais.get(number).is_some_and(|t| !t.active);
        let next = match (track.map(TargetId::Track), ship.map(TargetId::Ais)) {
            (_, Some(id)) if ship.as_ref().is_some_and(asleep) => Some(id),
            (Some(id), Some(other)) if selected == Some(id) => Some(other),
            (Some(id), _) => Some(id),
            (None, Some(id)) if selected != Some(id) => Some(id),
            (None, _) => None,
        };
        match next {
            Some(id) => {
                if let TargetId::Ais(number) = id {
                    radar.ais.activate(number, true);
                }
                self.arpa.selected = Some(id);
            }
            None => {
                let reach = f64::from(REACH / video::RADIUS) * chart.range;
                let place = chart.locate(at);
                match radar.acquire(place, reach.max(SHORTEST_REACH)) {
                    Ok(number) => {
                        self.arpa.selected = Some(TargetId::Track(number));
                        self.arpa.shown = true;
                    }
                    Err(reason) => self.prompt(c, refusal(reason)),
                }
            }
        }
    }

    pub(super) fn draw_targets(&self, c: &Canvas, chart: &Chart, world: &World, radar: &Scanner) {
        if !self.arpa.shown {
            return;
        }
        let green = Stroke::new(1.3, c.palette.target);
        let red = Stroke::new(1.3, c.palette.danger);
        let lit = blink(c);
        let own = radar.speed.velocity(world);
        let seconds = self.arpa.vector_time * 60.0;
        let trial = Some(&radar.trial).filter(|trial| trial.is_running());
        if self.arpa.true_vectors {
            let path = match trial {
                Some(trial) => trial.own_path(own, seconds),
                None => [own * seconds; 2],
            };
            draw_vector(c, chart, Vec2::ZERO, path, green, false);
        }
        self.draw_ais(c, chart, world, radar, lit);
        for track in radar.tracker.tracks() {
            let contact = radar.contact(track, world);
            let at = chart.place(contact.position);
            let id = TargetId::Track(track.number());
            let alarm = radar.alarms.of(id);
            let is_danger = [AlarmKind::Approach, AlarmKind::BowCrossing]
                .iter()
                .any(|&kind| radar.alarms.has(kind, Some(id)));
            let stroke = if is_danger { red } else { green };
            if track.is_settled() {
                self.draw_movement(c, chart, &contact, radar, world, stroke, false);
            }
            if self.arpa.past {
                let interval = PAST_INTERVALS[self.arpa.past_interval].1;
                for place in radar.past_positions(track, interval) {
                    let at = chart.place(place);
                    if video::inside(at) {
                        let radius = 2.2 * c.scale();
                        c.painter()
                            .circle_filled(c.to_screen(at), radius, stroke.color);
                    }
                }
            }
            if !video::inside(at) {
                continue;
            }
            // The symbol blinks until the alarm is acknowledged.
            if let Some(alarm) = alarm.filter(|alarm| alarm.acknowledged || lit) {
                draw_alarm(c, at, alarm.kind, red);
            }
            if track.is_settled() {
                video::circle(c, at, 2.5, stroke);
            } else if !track.is_lost() {
                let square = Rect::from_center_size(at, vec2(22.0, 22.0));
                let corners = [
                    square.left_top(),
                    square.right_top(),
                    square.right_bottom(),
                    square.left_bottom(),
                ];
                video::outline(c, &corners, stroke, true);
            }
            if self.arpa.numbers {
                let label = track.number().to_string();
                let place = at + vec2(14.0, 14.0);
                c.text(place, Align2::LEFT_TOP, &label, 16.0, stroke.color);
            }
        }
    }

    /// Vector of a target, bent by the trial manoeuvre if there is one.
    #[expect(clippy::too_many_arguments)]
    pub(super) fn draw_movement(
        &self,
        c: &Canvas,
        chart: &Chart,
        contact: &Contact,
        radar: &Scanner,
        world: &World,
        stroke: Stroke,
        dashed: bool,
    ) {
        let seconds = self.arpa.vector_time * 60.0;
        let from = contact.position;
        let path = if self.arpa.true_vectors {
            [from + contact.velocity * seconds; 2]
        } else if radar.trial.is_running() {
            let own = radar.speed.velocity(world);
            radar.trial.relative_path(contact, own, seconds)
        } else {
            [from + contact.relative * seconds; 2]
        };
        draw_vector(c, chart, from, path, stroke, dashed);
    }

    pub(super) fn vectors_name(&self) -> &'static str {
        if self.arpa.true_vectors {
            "T VECTORS"
        } else {
            "R VECTORS"
        }
    }

    /// Kind and length of the vectors.
    pub(super) fn vector_fields(&mut self, c: &mut Canvas, radar: &Scanner) {
        let r = area(1160.0, 137.0, 1320.0, 165.0);
        let clicks = c.react("VECTORS", r, Keys::Left);
        // A reminder that vectors and trails do not show the same movement.
        let mismatch = self.arpa.true_vectors != radar.trails.are_true();
        let colour = if mismatch && !clicks.hovered {
            c.palette.warning
        } else {
            c.text_colour(clicks.hovered)
        };
        c.frame(r, colour);
        c.centred(r, self.vectors_name(), 20.0, colour);
        if clicks.left {
            self.arpa.true_vectors = !self.arpa.true_vectors;
        }
        let time = c.ui.input(|i| i.time);
        let since = *self.arpa.mismatch_since.get_or_insert(time);
        if !mismatch {
            self.arpa.mismatch_since = None;
        } else if self.arpa.vector_timeout && time - since > VECTOR_TIMEOUT {
            self.arpa.true_vectors = radar.trails.are_true();
        }
        let r = area(1320.0, 137.0, 1487.0, 165.0);
        let time = format!("{:.1} MIN", self.arpa.vector_time);
        self.number_field(c, "VECTOR TIME", r, &time, 20.0, Value::VectorTime);
    }

    /// Data of the selected target, unless a menu needs the place.
    pub(super) fn target_box(&mut self, c: &mut Canvas, world: &World, radar: &Scanner) {
        let heading = world.own.heading();
        match self.arpa.selected {
            Some(TargetId::Track(number)) => {
                let Some(track) = radar.tracker.get(number) else {
                    self.arpa.selected = None;
                    return;
                };
                box_title(c, &format!("TARGET ( {number} )"));
                let contact = radar.contact(track, world);
                let ground = radar.speed.is_ground();
                contact_box(c, &contact, track.is_settled(), ground, heading);
            }
            Some(TargetId::Ais(number)) => {
                let Some(target) = radar.ais.get(number) else {
                    self.arpa.selected = None;
                    return;
                };
                if c.react("TARGET DATA", MENU, Keys::Left).left {
                    self.arpa.identity = !self.arpa.identity;
                }
                box_title(c, &format!("TARGET (     {number} )"));
                ais::title_mark(c, pos2(MENU.center().x + 39.0, 414.0));
                if self.arpa.identity {
                    ais::identity_box(c, target);
                } else {
                    contact_box(c, &target.contact(world), true, true, heading);
                }
            }
            None => {}
        }
    }

    pub(super) fn arpa_menu(
        &mut self,
        c: &mut Canvas,
        line: impl Fn(usize) -> Rect,
        radar: &mut Scanner,
    ) {
        let shown = if self.arpa.shown { "ON" } else { "OFF" };
        if c.line("ARPA DATA", line(0), shown, Keys::Left).left {
            self.arpa.shown = !self.arpa.shown;
        }
        let interval = PAST_INTERVALS[self.arpa.past_interval].0;
        let past = if self.arpa.past { interval } else { "OFF" };
        let clicks = c.line("PAST POSN", line(1), past, Keys::Both);
        if clicks.left {
            self.arpa.past = !self.arpa.past;
        }
        if clicks.right {
            self.hold.open(Menu::PastPositions, c);
        }
        let numbers = if self.arpa.numbers { "NUMBER" } else { "OFF" };
        if c.line("TARGET ID", line(2), numbers, Keys::Left).left {
            self.arpa.numbers = !self.arpa.numbers;
        }
        let received = if radar.ais.on { "ON" } else { "OFF" };
        if c.line("AIS DATA", line(3), received, Keys::Left).left {
            radar.ais.on = !radar.ais.on;
        }
        let count = radar.tracker.tracks().len().to_string();
        c.pair(line(5), "TRK TARGETS", &count, c.palette.text);
        let r = area(MENU.left(), 658.0, MENU.right(), 688.0);
        let name = "CANCEL ALL TARGETS";
        if c.key(name, r, name, 21.0, Keys::Left).left {
            radar.tracker.cancel_all();
        }
        let r = area(MENU.left(), 696.0, MENU.right(), 726.0);
        let name = "LIMITS & SETTINGS";
        if c.key(name, r, name, 21.0, Keys::Left).left {
            self.page = Page::Limits;
        }
    }

    pub(super) fn limits_menu(
        &mut self,
        c: &mut Canvas,
        line: impl Fn(usize) -> Rect,
        radar: &mut Scanner,
    ) {
        let on_off = |on| if on { "ON" } else { "OFF" };
        if c.line("AUTODROP", line(0), on_off(radar.autodrop), Keys::Left)
            .left
        {
            radar.autodrop = !radar.autodrop;
        }
        let timeout = on_off(self.arpa.vector_timeout);
        if c.line("VECTOR TIMEOUT", line(1), timeout, Keys::Left).left {
            self.arpa.vector_timeout = !self.arpa.vector_timeout;
        }
        for (row, limit) in Limit::ALL.into_iter().enumerate() {
            let unit = if limit.is_time() { "MIN" } else { "NM" };
            let value = Value::Limit(limit);
            let text = format!("{:.1} {unit}", self.number(value, radar));
            self.number_line(c, limit.name(), line(row + 3), limit.name(), &text, value);
        }
    }

    /// Sounds the alarms, whatever the screen shown.
    pub fn listen(&mut self, radar: &Scanner) {
        let raised = radar.alarms.raised();
        let is_new = raised > std::mem::replace(&mut self.arpa.heard, raised);
        let calls = self.arpa.buzzer && radar.alarms.pending().is_some();
        let alarm = calls.then_some(Sound::Radar);
        self.arpa.sound.update(alarm, is_new);
    }

    /// Most important alarm, which a click acknowledges.
    pub(super) fn alarm_box(&mut self, c: &mut Canvas, radar: &mut Scanner) {
        let r = area(1196.0, 343.0, 1487.0, 384.0);
        let clicks = c.react("ALARMS", r, Keys::Both);
        let pending = radar.alarms.pending();
        let acknowledged = radar.alarms.acknowledged().next().is_some();
        let (text, colour) = match pending {
            Some(alarm) => (alarm_name(alarm), c.palette.alarm),
            None if acknowledged => ("ALARMS".to_owned(), c.palette.alarm),
            None => ("NO ALARMS".to_owned(), c.palette.text),
        };
        c.frame(r, c.text_colour(clicks.hovered));
        if pending.is_none() || blink(c) {
            let size = if text.len() > 13 { 25.0 } else { 31.0 };
            c.centred(r, &text, size, colour);
        }
        if clicks.left {
            radar.alarms.acknowledge();
        }
        if clicks.right {
            self.hold.open(Menu::Alarms, c);
        }
    }

    pub(super) fn alarm_items(&self, radar: &Scanner) -> Vec<Item> {
        let listed = radar.alarms.acknowledged().take(MOST_LISTED);
        let mut items: Vec<Item> = listed
            .map(|alarm| Item::new(alarm_name(alarm), false))
            .collect();
        let buzzer = if self.arpa.buzzer { "ON" } else { "OFF" };
        items.push(Item::new(format!("BUZZER {buzzer}"), false));
        items
    }

    /// Shows the target of an alarm, or switches the buzzer.
    pub(super) fn choose_alarm(&mut self, index: usize, radar: &Scanner) {
        let alarm = radar.alarms.acknowledged().take(MOST_LISTED).nth(index);
        match alarm {
            Some(alarm) => self.arpa.selected = alarm.target.or(self.arpa.selected),
            None => self.arpa.buzzer = !self.arpa.buzzer,
        }
    }
}

/// Movement expected during the vector time, in two parts when own ship would
/// manoeuvre in the meantime.
fn draw_vector(
    c: &Canvas,
    chart: &Chart,
    from: Vec2,
    path: [Vec2; 2],
    stroke: Stroke,
    dashed: bool,
) {
    let [from, turn, end] = [from, path[0], path[1]].map(|place| chart.place(place));
    video::segment(c, [from, turn], stroke, dashed);
    if turn != end {
        video::segment(c, [turn, end], stroke, dashed);
    }
}

fn alarm_name(alarm: Alarm) -> String {
    let name = match alarm.kind {
        AlarmKind::BowCrossing => "BOW CROSS",
        AlarmKind::Approach => "CPA/TCPA",
        AlarmKind::ZoneEntry => "GZ ALARM",
        AlarmKind::LostTarget => "LOST TARGET",
        AlarmKind::TracksFull => "TRACKS FULL",
    };
    match alarm.target {
        Some(TargetId::Track(number)) => format!("{name} {number}"),
        Some(TargetId::Ais(number)) => format!("{name} AIS {number}"),
        None => name.to_owned(),
    }
}

/// Whether blinking things are visible now. Keeps the screen moving even
/// when the exercise is paused.
fn blink(c: &Canvas) -> bool {
    let half = 0.5;
    let time = c.ui.input(|i| i.time);
    c.ui.ctx()
        .request_repaint_after(Duration::from_secs_f64(half - time % half));
    (time / half) as u64 % 2 == 0
}

/// Symbol around a target, depending on its alarm.
fn draw_alarm(c: &Canvas, at: Pos2, kind: AlarmKind, stroke: Stroke) {
    let shape = |corners: &[(f32, f32)]| {
        let corners: Vec<Pos2> = corners.iter().map(|&(x, y)| at + vec2(x, y)).collect();
        video::outline(c, &corners, stroke, false);
    };
    match kind {
        AlarmKind::BowCrossing => {
            for offset in [-4.0, 4.0] {
                let ends = [at + vec2(offset, -15.0), at + vec2(offset, 15.0)];
                video::line(c, ends, stroke, false);
                let ends = [at + vec2(-15.0, offset), at + vec2(15.0, offset)];
                video::line(c, ends, stroke, false);
            }
        }
        AlarmKind::Approach => shape(&[(0.0, -18.0), (16.0, 11.0), (-16.0, 11.0)]),
        AlarmKind::ZoneEntry => shape(&[(0.0, 18.0), (16.0, -11.0), (-16.0, -11.0)]),
        AlarmKind::LostTarget => shape(&[(0.0, -17.0), (11.0, 0.0), (0.0, 17.0), (-11.0, 0.0)]),
        AlarmKind::TracksFull => {}
    }
}

/// Closest of the targets within reach of the mouse, given with their distance
/// on the grid.
fn nearest(targets: impl Iterator<Item = (f32, usize)>) -> Option<usize> {
    targets
        .filter(|&(distance, _)| distance < REACH)
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, number)| number)
}

fn box_title(c: &Canvas, title: &str) {
    let white = c.palette.highlight;
    c.frame(MENU, white);
    let at = pos2(MENU.center().x, 414.0);
    c.text(at, Align2::CENTER_CENTER, title, 25.0, white);
}

/// Position and movement of a target.
fn contact_box(c: &Canvas, contact: &Contact, is_settled: bool, ground: bool, heading: f64) {
    let white = c.palette.highlight;
    let row = |number: usize, name: &str, value: &str, unit: &str| {
        let y = 451.0 + 35.0 * number as f32;
        let text =
            |x: f32, align: Align2, text: &str| c.text(Pos2::new(x, y), align, text, 24.0, white);
        text(1212.0, Align2::LEFT_CENTER, name);
        text(1400.0, Align2::RIGHT_CENTER, value);
        text(1412.0, Align2::LEFT_CENTER, unit);
    };
    let degrees = |bearing| format::bearing(bearing).trim_end_matches('°').to_owned();
    let approach = contact.approach();
    let known = |value: String| {
        if is_settled { value } else { "**.*".to_owned() }
    };
    // Data of the past are negative.
    let sign = if approach.tcpa < 0.0 { -1.0 } else { 1.0 };
    let minutes = |seconds: f64| match seconds / 60.0 {
        m if m.abs() > LONGEST_TIME => "**.*".to_owned(),
        m => one_decimal(m),
    };
    let crossing = contact
        .bow_crossing(heading)
        .filter(|crossing| crossing.time.abs() / 60.0 <= LONGEST_TIME);
    let miles = |metres: f64| one_decimal(metres / NM);
    let missing = || "**.*".to_owned();

    row(0, "RANGE", &miles(contact.position.length()), "NM");
    row(1, "T BRG", &degrees(contact.position.bearing()), "°");
    row(2, "CPA", &known(miles(approach.cpa * sign)), "NM");
    row(3, "TCPA", &known(minutes(approach.tcpa)), "MIN");
    let (course, speed) = if ground {
        ("COG", "SOG")
    } else {
        ("CSE", "STW")
    };
    row(4, course, &known(degrees(contact.velocity.bearing())), "°");
    let knots = contact.velocity.length() / KNOT;
    row(5, speed, &known(one_decimal(knots)), "KT");
    let range = crossing.map_or_else(missing, |crossing| miles(crossing.range));
    row(6, "BCR", &known(range), "NM");
    let time = crossing.map_or_else(missing, |crossing| minutes(crossing.time));
    row(7, "BCT", &known(time), "MIN");
}
