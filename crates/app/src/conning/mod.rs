//! Conning display: controls and instruments of the ship under command.
//!
//! The upper part and the telegraph are always there. Buttons at the bottom
//! call the other panels, as on the simulators used in schools.

mod alarms;
mod autopilot;
mod board;
mod compass;
mod help;
mod info_card;
mod log;
mod man_info;
mod signals;
mod telegraph;
#[cfg(test)]
mod tests;

use eframe::egui::{Align2, Color32, Frame, Rect, Ui, pos2, vec2};
use sim::geo::{KNOT, NM, wrap_tau};
use sim::{OwnShip, SteeringMode, World, compass as magnetic};

use crate::format;
use crate::outside::{Camera, Place, roll};
use alarms::Alarms;
use board::{BLUE, Board, INK, STARBOARD, Tone, area};
use info_card::InfoCard;
use log::Log;
use signals::Signals;

pub use compass::relative_wind;

/// Part of the display where the panels appear.
const PANEL: Rect = area(0.0, 278.0, 738.0, 712.0);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum Page {
    Help,
    InfoCard,
    #[default]
    ManInfo,
    Autopilot,
    Log,
    Signals,
    Alarms,
}

/// Name, explanation and page of the buttons at the bottom.
const PAGES: [(&str, &str, Page); 6] = [
    ("Help", "Aide", Page::Help),
    ("Info\nCard", "Fiche du navire", Page::InfoCard),
    (
        "Man.\nInfo",
        "Cadrans et appareil à gouverner",
        Page::ManInfo,
    ),
    ("Instrum", "Pilote automatique et loch", Page::Autopilot),
    ("Signals", "Feux, marques et sifflet", Page::Signals),
    ("Alarms", "Alarmes", Page::Alarms),
];
const INSTRUMENTS: [(&str, &str, Page); 2] = [
    ("Auto", "Pilote automatique", Page::Autopilot),
    ("Log", "Loch", Page::Log),
];

/// What the display remembers from one frame to the next.
#[derive(Debug, Default)]
pub struct Conning {
    page: Page,
    /// Whether the compass gives way to the places to look from.
    advanced_view: bool,
    /// Whether directions are read on the magnetic compass.
    is_magnetic: bool,
    /// Steps of the panel lighting and of the brightness of the indicators.
    light: usize,
    dimmer: usize,
    card: InfoCard,
    log: Log,
    signals: Signals,
    alarms: Alarms,
}

/// Lights of the panels, then of the indicators.
const LIGHTS: [f32; 4] = [1.0, 0.6, 0.32, 0.14];
const DIMMERS: [f32; 4] = [1.0, 0.65, 0.4, 0.22];

/// How the exercise is played.
#[derive(Debug, Clone, Copy)]
pub struct Playing {
    pub paused: bool,
    pub rate: u32,
}

impl Conning {
    /// Watches the alarms and gives the sound signals, whatever the screen.
    pub fn update(&mut self, world: &World, playing: Playing) {
        self.alarms.watch(world, &self.log, playing);
        self.signals.sound(world, playing);
    }

    /// Forgets what belonged to the previous exercise.
    pub fn restart(&mut self) {
        self.log = Log::default();
        self.signals = Signals::default();
        self.alarms.restart();
    }

    pub fn show(&mut self, world: &mut World, camera: &mut Camera, playing: Playing, ui: &mut Ui) {
        let (light, dimmer) = (LIGHTS[self.light], DIMMERS[self.dimmer]);
        let back = Color32::from_gray((70.0 * light) as u8);
        Frame::NONE.fill(back).show(ui, |ui| {
            let space = ui.available_rect_before_wrap();
            ui.painter().rect_filled(space, 0.0, back);
            let mut board = Board::new(ui, light, dimmer);
            let b = &mut board;
            motion(b, world);
            if self.advanced_view {
                self.places(b, camera);
            } else {
                self.compass(b, world, camera);
            }
            self.look(b, world, camera);
            speeds(b, world);
            steering_mode(b, world);
            rudder(b, world);
            thruster(b, world);
            telegraph::show(b, world, roll(world, f64::from(playing.rate)));
            b.plate(PANEL);
            match self.page {
                Page::Help => help::show(b),
                Page::InfoCard => self.card.show(b, world),
                Page::ManInfo => man_info::show(b, world, camera, &mut self.is_magnetic),
                Page::Autopilot => autopilot::show(b, world),
                Page::Log => self.log.show(b, world),
                Page::Signals => self.signals.show(b, world),
                Page::Alarms => self.alarms.show(b),
            }
            self.pages(b);
            status(b, world, playing);
            // The whole space belongs to the display.
            ui.allocate_rect(space, eframe::egui::Sense::hover());
        });
    }

    fn compass(&mut self, b: &mut Board, world: &World, camera: &mut Camera) {
        b.plate(area(0.0, 36.0, 206.0, 276.0));
        self.view_buttons(b);
        let heading = self.reading(world, world.own.heading());
        let place = (pos2(103.0, 148.0), 80.0);
        compass::card(b, place, "Compass", heading, camera, world);

        let green = |b: &Board, r, text: &str| b.coloured_window(r, text, STARBOARD);
        let environment = &world.environment;
        let set = whole_degrees(environment.current_set.to_degrees());
        green(b, area(4.0, 234.0, 64.0, 253.0), &set);
        let drift = format!("{:.1} kt", environment.current_drift / KNOT);
        green(b, area(4.0, 255.0, 64.0, 274.0), &drift);
        b.caption(pos2(103.0, 243.0), "Cur.  Wind");
        let blue = |b: &Board, r, text: &str| b.coloured_window(r, text, BLUE);
        let (from, speed) = compass::relative_wind(world);
        let from = whole_degrees(wrap_tau(from).to_degrees());
        blue(b, area(142.0, 234.0, 202.0, 253.0), &from);
        let speed = format!("{speed:.0} m/s");
        blue(b, area(142.0, 255.0, 202.0, 274.0), &speed);
        if camera.binoculars() {
            let focal = area(74.0, 255.0, 132.0, 274.0);
            let zoom = format!("×{:.0}", camera.zoom());
            let change = b.arrows("Magnification", "Grossissement", focal, &zoom, ["▼", "▲"]);
            camera.change_zoom(1.25f64.powf(change));
        }
    }

    fn view_buttons(&mut self, b: &mut Board) {
        let faces = [("Default view", false), ("Advanced view", true)];
        for (i, (label, advanced)) in faces.into_iter().enumerate() {
            let left = 4.0 + 100.0 * i as f32;
            let r = area(left, 40.0, left + 97.0, 60.0);
            let help = "Compas, ou choix du point de vue";
            let lit = self.advanced_view == advanced;
            if b.button(label, help, r, (label, Tone::Orange, lit)) {
                self.advanced_view = advanced;
            }
        }
    }

    /// Plan of the ship with the places to look from.
    fn places(&mut self, b: &mut Board, camera: &mut Camera) {
        b.plate(area(0.0, 36.0, 206.0, 276.0));
        self.view_buttons(b);
        let hull = [
            pos2(103.0, 66.0),
            pos2(146.0, 104.0),
            pos2(146.0, 246.0),
            pos2(60.0, 246.0),
            pos2(60.0, 104.0),
        ];
        b.polygon(&hull, b.paint(Color32::from_gray(112)), b.paint(INK));
        let places = [
            (
                "Port wing",
                "Aileron bâbord",
                Tone::Red,
                Place::PortWing,
                64.0,
            ),
            ("Bridge", "Passerelle", Tone::Orange, Place::Centre, 91.0),
            (
                "Starboard wing",
                "Aileron tribord",
                Tone::Green,
                Place::StarboardWing,
                118.0,
            ),
        ];
        for (name, help, tone, place, left) in places {
            let r = area(left, 162.0, left + 24.0, 186.0);
            if b.button(name, help, r, ("", tone, camera.place == place)) {
                camera.place = place;
            }
        }
        let sides = [
            (
                "Ahead",
                "Regarder devant",
                0.0,
                area(76.0, 112.0, 130.0, 132.0),
            ),
            (
                "Astern",
                "Regarder derrière",
                180.0,
                area(76.0, 216.0, 130.0, 236.0),
            ),
            (
                "Port",
                "Regarder à bâbord",
                -90.0,
                area(4.0, 164.0, 56.0, 184.0),
            ),
            (
                "Stbd",
                "Regarder à tribord",
                90.0,
                area(150.0, 164.0, 202.0, 184.0),
            ),
        ];
        for (label, help, angle, r) in sides {
            let name = format!("Look {}", label.to_lowercase());
            if b.button(&name, help, r, (label, Tone::Grey, false)) {
                camera.face(f64::to_radians(angle));
            }
        }
        let done = area(64.0, 251.0, 142.0, 272.0);
        if b.button(
            "Done",
            "Revenir au compas",
            done,
            ("Done", Tone::Grey, false),
        ) {
            self.advanced_view = false;
        }
    }

    /// Direction of the eyes.
    fn look(&self, b: &mut Board, world: &World, camera: &mut Camera) {
        b.plate(area(208.0, 36.0, 470.0, 92.0));
        b.caption(pos2(339.0, 48.0), "Visual Controls");
        let bearing = self.reading(world, world.own.heading() + camera.yaw());
        let across = b.arrows(
            "Bearing",
            "Tourner le regard de 10°",
            area(214.0, 60.0, 336.0, 84.0),
            &format::bearing(bearing),
            ["◀", "▶"],
        );
        let up = b.arrows(
            "Elevation",
            "Lever ou baisser les yeux",
            area(342.0, 60.0, 464.0, 84.0),
            &format!("{:.1}°", camera.pitch().to_degrees()),
            ["▼", "▲"],
        );
        if across != 0.0 || up != 0.0 {
            camera.turn((across * 10.0).to_radians(), (up * 2.0).to_radians());
        }
    }

    /// Direction read on the compass in use, from a true one.
    fn reading(&self, world: &World, direction: f64) -> f64 {
        if self.is_magnetic {
            let own = &world.own;
            let error = magnetic_heading(world) - own.heading();
            wrap_tau(direction + error)
        } else {
            wrap_tau(direction)
        }
    }

    fn pages(&mut self, b: &mut Board) {
        b.plate(area(0.0, 714.0, 738.0, 768.0));
        let is_instrument = matches!(self.page, Page::Autopilot | Page::Log);
        let mut left = 8.0;
        let mut place = || {
            let r = area(left, 719.0, left + 68.0, 763.0);
            left += 74.0;
            r
        };
        if is_instrument {
            if b.button(
                "Up",
                "Retour aux panneaux",
                place(),
                ("Up", Tone::Yellow, false),
            ) {
                self.page = Page::ManInfo;
            }
            for (label, help, page) in INSTRUMENTS {
                let lit = self.page == page;
                let name = format!("{label} panel");
                if b.button(&name, help, place(), (label, Tone::Yellow, lit)) {
                    self.page = page;
                }
            }
        } else {
            for (label, help, page) in PAGES {
                let r = place();
                let mut lit = self.page == page;
                if page == Page::Alarms && self.alarms.is_calling() {
                    lit = b.blink();
                }
                let tone = if page == Page::Alarms && self.alarms.is_active() {
                    Tone::Red
                } else {
                    Tone::Yellow
                };
                let name = label.replace('\n', " ");
                if b.button(&name, help, r, (label, tone, lit)) {
                    self.page = page;
                }
            }
        }
        let steps = [
            ("Light", "Éclairage des panneaux", &mut self.light, 719.0),
            (
                "Dimmer",
                "Luminosité des indicateurs",
                &mut self.dimmer,
                742.0,
            ),
        ];
        for (label, help, step, top) in steps {
            let r = area(660.0, top, 730.0, top + 21.0);
            if b.button(label, help, r, (label, Tone::Grey, false)) {
                *step = (*step + 1) % LIGHTS.len();
            }
        }
    }
}

fn magnetic_heading(world: &World) -> f64 {
    let own = &world.own;
    magnetic::reading(own.model(), own.heading(), world.environment.variation)
}

fn whole_degrees(degrees: f64) -> String {
    format!("{:03.0}°", degrees.round().rem_euclid(360.0))
}

/// Motion of the ship along the top.
fn motion(b: &mut Board, world: &World) {
    b.plate(area(0.0, 0.0, 1024.0, 34.0));
    let own = &world.own;
    let ground = own.velocity();
    let drift = own.drift();
    let direction = |v: sim::Vec2| {
        if v.length() > 0.1 * KNOT {
            format::bearing(v.bearing())
        } else {
            "---.-°".to_owned()
        }
    };
    let knots = |speed: f64| format!("{:.1}", speed / KNOT + 0.0);
    let turn = own.rate_of_turn();
    let radius = ground.length() / turn.abs().max(1e-9) / NM;
    let radius = if radius < 20.0 {
        format!("{radius:.2}")
    } else {
        "----".to_owned()
    };
    let turn = (turn.to_degrees() * 60.0).round() + 0.0;
    let readouts = [
        ("HDG", format::bearing(own.heading())),
        ("MAG", format::bearing(magnetic_heading(world))),
        ("COG", direction(ground)),
        ("SOG", knots(ground.length())),
        ("SET", direction(drift)),
        ("DRIFT", knots(drift.length())),
        ("ROT", format!("{turn:.0}")),
        ("RAD", radius),
    ];
    for (i, (name, value)) in readouts.into_iter().enumerate() {
        let left = 4.0 + 127.5 * i as f32;
        let ink = b.paint(INK);
        let at = pos2(left + 46.0, 17.0);
        b.text(at, Align2::RIGHT_CENTER, name, 14.5, ink);
        b.window(area(left + 50.0, 5.0, left + 122.0, 29.0), &value);
    }
}

/// Speeds over the ground at the bow, along the ship and at the stern.
fn speeds(b: &mut Board, world: &World) {
    b.plate(area(208.0, 94.0, 340.0, 276.0));
    b.caption(pos2(274.0, 106.0), "Speed, kt");
    let own = &world.own;
    let half = own.particulars().length / 2.0;
    let [along, bow] = own.velocity_at(half);
    let [_, stern] = own.velocity_at(-half);
    let shown = |v: f64| format!("{:.2}", v.abs() / KNOT);
    let least = 0.005 * KNOT;
    for (speed, y) in [(bow, 130.0), (stern, 254.0)] {
        b.window(area(238.0, y - 12.0, 310.0, y + 12.0), &shown(speed));
        for (side, lit) in [(-1.0, speed < -least), (1.0, speed > least)] {
            let tone = if side < 0.0 { board::RED } else { board::GREEN };
            let colour = if lit {
                b.shine(tone)
            } else {
                b.paint(dark(tone))
            };
            let at = pos2(274.0 + side * 51.0, y);
            b.pointer(at, vec2(side, 0.0), 9.0, colour);
        }
    }
    b.window(area(238.0, 180.0, 310.0, 204.0), &shown(along));
    for (side, lit) in [(-1.0, along > least), (1.0, along < -least)] {
        let tone = if side < 0.0 { board::GREEN } else { board::RED };
        let colour = if lit {
            b.shine(tone)
        } else {
            b.paint(dark(tone))
        };
        let at = pos2(274.0, 192.0 + side * 25.0);
        b.pointer(at, vec2(0.0, side), 9.0, colour);
    }
}

fn dark(colour: Color32) -> Color32 {
    let [r, g, b, _] = colour.to_array();
    Color32::from_rgb(r / 3, g / 3, b / 3)
}

/// Who moves the rudder, and the course to steer.
fn steering_mode(b: &mut Board, world: &mut World) {
    b.plate(area(342.0, 94.0, 470.0, 276.0));
    let own = &mut world.own;
    let is_auto = matches!(own.steering, SteeringMode::Autopilot { .. });
    let modes = [
        ("Auto", "Pilote automatique, sur le cap actuel", is_auto),
        (
            "FollowUp",
            "Barre : le safran va à l'angle demandé",
            matches!(own.steering, SteeringMode::Manual { .. }),
        ),
        (
            "NonFollowUp",
            "Tiller : le safran bouge tant qu'on appuie sur PORT ou STBD",
            matches!(own.steering, SteeringMode::NonFollowUp { .. }),
        ),
    ];
    for (i, (label, help, lit)) in modes.into_iter().enumerate() {
        let top = 102.0 + 34.0 * i as f32;
        let r = area(349.0, top, 441.0, top + 26.0);
        if b.button(label, help, r, (label, Tone::Orange, lit)) && !lit {
            own.steering = match i {
                0 => SteeringMode::Autopilot {
                    heading: own.heading(),
                },
                1 => SteeringMode::Manual {
                    rudder: own.rudder(),
                },
                _ => SteeringMode::NonFollowUp { tiller: 0.0 },
            };
        }
    }
    b.lamp(pos2(455.0, 115.0), 7.0, Tone::Green, is_auto);
    b.caption(pos2(406.0, 214.0), "Set Course");
    course_window(b, world, area(349.0, 226.0, 463.0, 250.0), "Course");
    let own = &world.own;
    if is_auto && own.autopilot.is_off_course() {
        let ink = b.shine(board::RED);
        let at = pos2(406.0, 263.0);
        b.text(at, Align2::CENTER_CENTER, "OFF COURSE", 14.0, ink);
    }
}

/// Course kept by the autopilot, with arrows to change it.
fn course_window(b: &mut Board, world: &mut World, r: Rect, name: &str) {
    let steering = &mut world.own.steering;
    let shown = match steering {
        SteeringMode::Autopilot { heading } => whole_degrees(heading.to_degrees()),
        _ => "---".to_owned(),
    };
    let change = b.stepper(name, "Changer la route de 1°", r, &shown);
    change_course(steering, change);
}

/// Turns the course to steer, when the autopilot has one.
fn change_course(steering: &mut SteeringMode, degrees: f64) {
    if let SteeringMode::Autopilot { heading } = steering
        && degrees != 0.0
    {
        let course = heading.to_degrees().round() + degrees;
        *heading = wrap_tau(course.to_radians());
    }
}

fn rudder(b: &mut Board, world: &mut World) {
    b.plate(area(472.0, 36.0, 1024.0, 186.0));
    let own = &mut world.own;
    let has_drives = own.particulars().azimuth.is_some();
    let end = own.largest_angle().to_degrees();
    let (caption, help, mark) = if has_drives {
        (
            "Azimuth Drives",
            "Propulseurs orientables, en mode FollowUp : 0° pousse vers l'avant, 90° fait \
             pivoter, 180° freine",
            45.0,
        )
    } else {
        ("Rudder", "Barre, en mode FollowUp", 5.0)
    };
    b.caption(pos2(748.0, 47.0), caption);
    let ordered = match own.steering {
        SteeringMode::Manual { rudder } => rudder,
        _ => own.rudder(),
    };
    let moved = b.lever(
        "Helm",
        help,
        area(490.0, 54.0, 1006.0, 100.0),
        ordered.to_degrees(),
        (end, mark),
    );
    if let (Some(angle), SteeringMode::Manual { rudder }) = (moved, &mut own.steering) {
        // Drives have a wide scale, on which round angles are easier.
        let step = if has_drives { 5.0 } else { 1.0 };
        *rudder = ((angle / step).round() * step).to_radians();
    }
    let actual = own.rudder().to_degrees();
    b.strip(area(504.0, 101.0, 992.0, 111.0), actual, end);

    let mut tiller = 0.0;
    let sides = [
        ("PORT", Tone::Red, -1.0, area(484.0, 124.0, 554.0, 154.0)),
        ("STBD", Tone::Green, 1.0, area(942.0, 124.0, 1012.0, 154.0)),
    ];
    for (name, tone, side, r) in sides {
        let help = "Tiller, en mode NonFollowUp : maintenir appuyé";
        if b.held(name, help, r, (name, tone, false)) {
            tiller = side;
        }
    }
    if let SteeringMode::NonFollowUp { tiller: held } = &mut own.steering {
        *held = tiller;
    }
    b.caption(pos2(748.0, 124.0), "Rate of Turn, °/min");
    let turn = own.rate_of_turn().to_degrees() * 60.0;
    let end = turn_scale(own);
    b.scale(area(576.0, 134.0, 920.0, 158.0), end, end / 3.0);
    b.strip(area(590.0, 160.0, 906.0, 170.0), turn, end);
}

/// End of the scales of the rate of turn, in degrees per minute.
fn turn_scale(own: &OwnShip) -> f64 {
    let fastest = own.particulars().full_turn_rate().to_degrees() * 60.0;
    [60.0, 120.0, 300.0]
        .into_iter()
        .find(|&end| fastest < 1.6 * end)
        .unwrap_or(600.0)
}

fn thruster(b: &mut Board, world: &mut World) {
    b.plate(area(472.0, 188.0, 1024.0, 276.0));
    let own = &mut world.own;
    if !own.has_thruster() {
        b.caption(pos2(748.0, 232.0), "No thruster");
        return;
    }
    b.caption(pos2(748.0, 199.0), "Bow Thruster, %");
    let moved = b.lever(
        "Bow thruster",
        "Propulseur d'étrave, efficace sous 5 nœuds",
        area(566.0, 208.0, 930.0, 254.0),
        own.thruster * 100.0,
        (100.0, 50.0),
    );
    if let Some(percent) = moved {
        own.thruster = (percent / 5.0).round() * 0.05;
    }
    b.strip(area(580.0, 257.0, 916.0, 267.0), own.thruster, 1.0);
}

/// Clock, depth and state of the exercise.
fn status(b: &mut Board, world: &World, playing: Playing) {
    b.plate(area(740.0, 714.0, 1024.0, 768.0));
    let clock = format!("{} UTC", format::clock(world.time_of_day()));
    b.window(area(748.0, 719.0, 884.0, 740.0), &clock);
    // No depth until there is a sea bed.
    b.window(area(888.0, 719.0, 1016.0, 740.0), "Depth ---");
    let state = match playing {
        Playing { paused: true, .. } => "Paused".to_owned(),
        Playing { rate: 1, .. } => "Running".to_owned(),
        Playing { rate, .. } => format!("Running ×{rate}"),
    };
    b.window(area(748.0, 743.0, 1016.0, 764.0), &state);
}
