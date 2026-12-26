//! Information card: what the ship is and how she manoeuvres.
//!
//! The tracks are played with the model that moves the ship, so the card
//! always tells the truth about her.

use std::collections::HashMap;

use eframe::egui::{Align2, Pos2, Rect, pos2, vec2};
use sim::geo::{KNOT, NM};
use sim::manoeuvres::{self, Point};
use sim::ship::MAX_RUDDER;
use sim::{EngineOrder, ShipModel, World, compass};

use super::board::{BLUE, Board, GLOW, GREEN, INK, PORT, SHADE, STARBOARD, Tone, WINDOW, area};
use super::telegraph::names;
use crate::format;
use crate::outside::eyes;

/// A tenth of a nautical mile.
const CABLE: f64 = NM / 10.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum Tab {
    #[default]
    Particulars,
    TurningCircles,
    Emergency,
    Stopping,
    Deviation,
    Sensors,
}

const TABS: [(&str, &str, Tab); 6] = [
    ("Particulars", "Caractéristiques", Tab::Particulars),
    (
        "Turning Circles",
        "Courbes de giration",
        Tab::TurningCircles,
    ),
    ("Emergency", "Manœuvres d'urgence", Tab::Emergency),
    ("Stopping Tracks", "Distances d'arrêt", Tab::Stopping),
    (
        "Mag. Deviation",
        "Déviation du compas magnétique",
        Tab::Deviation,
    ),
    ("Sensors", "Position des capteurs", Tab::Sensors),
];

const SPEEDS: [EngineOrder; 3] = [
    EngineOrder::FullAhead,
    EngineOrder::HalfAhead,
    EngineOrder::SlowAhead,
];

/// Manoeuvre of a ship: orders before and after, and rudder in degrees. The
/// same order twice is a full circle.
type Manoeuvre = (EngineOrder, EngineOrder, i32);

#[derive(Debug, Default)]
pub struct InfoCard {
    tab: Tab,
    speed: usize,
    /// Tracks already played for the present ship.
    tracks: HashMap<Manoeuvre, Vec<Point>>,
    ship: Option<ShipModel>,
}

impl InfoCard {
    pub fn show(&mut self, b: &mut Board, world: &World) {
        let model = world.own.model();
        if self.ship != Some(model) {
            self.ship = Some(model);
            self.tracks.clear();
        }
        for (i, (label, help, tab)) in TABS.into_iter().enumerate() {
            let left = 6.0 + 121.0 * i as f32;
            let r = area(left, 283.0, left + 119.0, 307.0);
            if b.button(label, help, r, (label, Tone::Grey, self.tab == tab)) {
                self.tab = tab;
            }
        }
        match self.tab {
            Tab::Particulars => particulars(b, world),
            Tab::TurningCircles => self.turning_circles(b, model),
            Tab::Emergency => self.emergency(b, model),
            Tab::Stopping => self.stopping(b, model),
            Tab::Deviation => deviation(b, model),
            Tab::Sensors => sensors(b, world),
        }
    }

    fn track(&mut self, model: ShipModel, manoeuvre: Manoeuvre) -> &[Point] {
        self.tracks.entry(manoeuvre).or_insert_with(|| {
            let (from, to, degrees) = manoeuvre;
            let rudder = f64::from(degrees).to_radians();
            if from == to {
                manoeuvres::turning_circle(model, from, rudder)
            } else {
                manoeuvres::stopping(model, [from, to], rudder)
            }
        })
    }

    /// Speed before the manoeuvre.
    fn speeds(&mut self, b: &mut Board, model: ShipModel) -> EngineOrder {
        for (i, order) in SPEEDS.into_iter().enumerate() {
            let left = 12.0 + 112.0 * i as f32;
            let r = area(left, 314.0, left + 108.0, 338.0);
            let speed = manoeuvres::speed(model, order) / KNOT;
            let name = names(order).0;
            let short = name.split(' ').next().unwrap_or(name);
            let label = format!("{short} {speed:.1} kt");
            let help = "Vitesse au début de la manœuvre";
            let button = format!("From {name}");
            if b.button(&button, help, r, (&label, Tone::Orange, self.speed == i)) {
                self.speed = i;
            }
        }
        SPEEDS[self.speed]
    }

    fn turning_circles(&mut self, b: &mut Board, model: ShipModel) {
        let order = self.speeds(b, model);
        let end = MAX_RUDDER.to_degrees().round() as i32;
        let rudders = [-end, -15, 15, end];
        let tracks: Vec<Vec<Point>> = rudders
            .iter()
            .map(|&rudder| self.track(model, (order, order, rudder)).to_vec())
            .collect();
        let colours = [PORT, PORT, STARBOARD, STARBOARD];
        graph(b, &tracks, &colours);

        let mut rows = vec![row(["Rudder", "", "35°", "15°"])];
        // Both sides turn alike: the table is about starboard.
        let sides = [&tracks[3], &tracks[2]];
        let find = |track: &[Point], degrees: f64| {
            let turned = |p: &&Point| p.turned.abs() >= degrees.to_radians();
            track.iter().find(turned).copied()
        };
        let mut add = |name: &str, unit: &str, value: &dyn Fn(&[Point]) -> Option<String>| {
            let [hard, soft] = sides.map(|t| value(t).unwrap_or("---".to_owned()));
            rows.push(vec![name.to_owned(), unit.to_owned(), hard, soft]);
        };
        let cables = |metres: f64| format!("{:.1}", metres / CABLE);
        add("Advance", "cable", &|t| {
            Some(cables(find(t, 90.0)?.position.y))
        });
        add("Transfer", "cable", &|t| {
            Some(cables(find(t, 90.0)?.position.x))
        });
        add("Tact. diameter", "cable", &|t| {
            Some(cables(find(t, 180.0)?.position.x))
        });
        for angle in [90.0, 180.0, 270.0, 360.0] {
            add(&format!("Time {angle:.0}°"), "min:s", &|t| {
                // The last point closes the circle.
                Some(minutes(find(t, angle - 0.01)?.time))
            });
        }
        add("Final speed", "kt", &|t| Some(knots(t.last()?.speed)));
        b.table(
            area(430.0, 350.0, 728.0, 600.0),
            &[2.2, 1.0, 1.1, 1.1],
            &rows,
        );
        note(b, "Calm deep water, loaded");
    }

    fn emergency(&mut self, b: &mut Board, model: ShipModel) {
        let order = self.speeds(b, model);
        let end = MAX_RUDDER.to_degrees().round() as i32;
        let astern = EngineOrder::FullAstern;
        let manoeuvres = [
            ("Port 35°, astern", (order, astern, -end), PORT),
            ("Midship, astern", (order, astern, 0), BLUE),
            ("Stbd 35°, astern", (order, astern, end), STARBOARD),
            ("Midship, stop", (order, EngineOrder::Stop, 0), SHADE),
        ];
        let tracks: Vec<Vec<Point>> = manoeuvres
            .iter()
            .map(|&(_, manoeuvre, _)| self.track(model, manoeuvre).to_vec())
            .collect();
        graph(b, &tracks[..3], &manoeuvres.map(|(.., colour)| colour));
        let mut rows = vec![row(["Manoeuvre", "min:s", "Ahead", "Aside"])];
        for ((name, ..), track) in manoeuvres.iter().zip(&tracks) {
            let Some(last) = track.last() else { continue };
            rows.push(vec![
                (*name).to_owned(),
                minutes(last.time),
                format!("{:.1}", last.position.y / CABLE),
                format!("{:.1}", last.position.x.abs() / CABLE),
            ]);
        }
        b.table(
            area(400.0, 350.0, 730.0, 500.0),
            &[2.1, 0.9, 0.9, 0.9],
            &rows,
        );
        let ink = b.paint(INK);
        let unit = "Distances in cables";
        b.text(pos2(565.0, 516.0), Align2::CENTER_CENTER, unit, 14.0, ink);
        note(b, "Full astern until stopped; stop engine until 4 kt");
    }

    /// One column for each change of the telegraph, as high as the distance.
    fn stopping(&mut self, b: &mut Board, model: ShipModel) {
        let ends = [EngineOrder::FullAstern, EngineOrder::Stop];
        let columns = ends.map(|to| SPEEDS.map(|from| (from, to)));
        let tracks: Vec<(Manoeuvre, Vec<Point>)> = columns
            .iter()
            .flatten()
            .map(|&(from, to)| {
                let manoeuvre = (from, to, 0);
                (manoeuvre, self.track(model, manoeuvre).to_vec())
            })
            .collect();
        let distance = |track: &[Point]| track.last().map_or(0.0, |p| p.position.y) / CABLE;
        let longest = tracks.iter().map(|(_, t)| distance(t)).fold(1.0, f64::max);
        let step = round_step(longest / 6.0);
        let plot = area(60.0, 350.0, 726.0, 652.0);
        let height = |cables: f64| plot.bottom() - (cables / longest) as f32 * plot.height();
        let ink = b.paint(INK);
        for mark in 0..=(longest / step) as i32 {
            let y = height(f64::from(mark) * step);
            b.line(
                pos2(plot.left(), y),
                pos2(plot.right(), y),
                0.8,
                b.paint(SHADE),
            );
            let text = format!("{:.0}", f64::from(mark) * step);
            b.text(pos2(54.0, y), Align2::RIGHT_CENTER, &text, 13.0, ink);
        }
        b.text(pos2(10.0, 322.0), Align2::LEFT_CENTER, "Cables", 14.0, ink);
        for (i, ((from, to, _), track)) in tracks.iter().enumerate() {
            let x = plot.left() + 62.0 + 111.0 * i as f32;
            let top = height(distance(track));
            let bar = area(x - 8.0, top, x + 8.0, plot.bottom());
            let colour = if *to == EngineOrder::Stop { BLUE } else { PORT };
            b.fill(bar, b.paint(colour));
            let Some((first, last)) = track.first().zip(track.last()) else {
                continue;
            };
            // Speed on the left and time on the right, at each quarter of the
            // way slowed down.
            for part in [0.75, 0.5, 0.25] {
                let slower = |p: &&Point| p.speed <= first.speed * part;
                let Some(p) = track.iter().find(slower) else {
                    continue;
                };
                let y = height(p.position.y / CABLE);
                if y - top < 14.0 {
                    continue;
                }
                let speed = knots(p.speed);
                let time = format!("{:.0} s", p.time);
                b.text(pos2(x - 12.0, y), Align2::RIGHT_CENTER, &speed, 12.0, ink);
                b.text(pos2(x + 12.0, y), Align2::LEFT_CENTER, &time, 12.0, ink);
            }
            let above = pos2(x, top - 9.0);
            let text = format!("{:.1} / {}", distance(track), minutes(last.time));
            b.text(above, Align2::CENTER_CENTER, &text, 13.0, ink);
            let short = |order| {
                names(order)
                    .0
                    .replace(" AHEAD", "")
                    .replace("ASTERN", "AST.")
            };
            let below = pos2(x, 666.0);
            b.text(below, Align2::CENTER_CENTER, &short(*from), 13.0, ink);
            let below = pos2(x, 682.0);
            let text = format!("to {}", short(*to));
            b.text(below, Align2::CENTER_CENTER, &text, 13.0, ink);
        }
        let text = "Distance, cables / time, min:s.  Left: speed, kt.  Stop engine: until 4 kt";
        b.text(pos2(393.0, 701.0), Align2::CENTER_CENTER, text, 13.0, ink);
    }
}

fn row<const N: usize>(cells: [&str; N]) -> Vec<String> {
    cells.map(str::to_owned).into()
}

fn minutes(seconds: f64) -> String {
    let s = seconds.round() as u32;
    format!("{}:{:02}", s / 60, s % 60)
}

fn knots(speed: f64) -> String {
    format!("{:.1}", (speed / KNOT * 10.0).round() / 10.0 + 0.0)
}

fn note(b: &Board, text: &str) {
    let ink = b.paint(INK);
    b.text(pos2(565.0, 690.0), Align2::CENTER_CENTER, text, 14.0, ink);
}

/// Round distance between two lines of a graph.
fn round_step(least: f64) -> f64 {
    let steps = [0.5, 1.0, 2.0, 5.0, 10.0, 20.0, 50.0];
    steps.into_iter().find(|&s| s >= least).unwrap_or(100.0)
}

/// Tracks seen from above, with a grid in cables.
fn graph(b: &Board, tracks: &[Vec<Point>], colours: &[eframe::egui::Color32]) {
    let frame = area(12.0, 346.0, 392.0, 704.0);
    b.fill(frame, b.shine(WINDOW));
    let points = || tracks.iter().flatten().map(|p| p.position);
    let widest = points().map(|p| p.x.abs()).fold(100.0, f64::max);
    let top = points().map(|p| p.y).fold(100.0, f64::max);
    let bottom = points().map(|p| p.y).fold(0.0, f64::min);
    let inner = frame.shrink(16.0);
    let per_metre =
        (inner.width() / (2.0 * widest) as f32).min(inner.height() / (top - bottom) as f32);
    let middle = ((top + bottom) / 2.0) as f32;
    let place =
        |x: f64, y: f64| -> Pos2 { inner.center() + vec2(x as f32, middle - y as f32) * per_metre };
    let step = round_step(f64::from(inner.height() / per_metre) / CABLE / 7.0);
    let grid = b.shine(GLOW);
    let ink = b.shine(INK);
    let reach = (f64::from(frame.width().max(frame.height()) / per_metre) / CABLE / step) as i32;
    for i in -reach..=reach {
        let along = f64::from(i) * step * CABLE;
        let (x, y) = (place(along, 0.0).x, place(0.0, along).y);
        if frame.x_range().contains(x) {
            b.line(pos2(x, frame.top()), pos2(x, frame.bottom()), 0.8, grid);
        }
        if frame.y_range().contains(y) {
            b.line(pos2(frame.left(), y), pos2(frame.right(), y), 0.8, grid);
        }
    }
    let text = format!(
        "1 square = {step} cable{}",
        if step > 1.0 { "s" } else { "" }
    );
    let corner = frame.left_bottom() + vec2(6.0, -4.0);
    b.text(corner, Align2::LEFT_BOTTOM, &text, 13.0, ink);
    for (track, &colour) in tracks.iter().zip(colours) {
        let line = track.iter().map(|p| place(p.position.x, p.position.y));
        b.path(line, 2.0, b.shine(colour));
        if let Some(last) = track.last() {
            let at = place(last.position.x, last.position.y);
            b.disc(at, 3.5, b.shine(colour));
        }
    }
    b.disc(place(0.0, 0.0), 4.0, b.shine(GREEN));
}

fn particulars(b: &mut Board, world: &World) {
    let model = world.own.model();
    let p = world.own.particulars();
    let name = match model {
        ShipModel::Container => "Container ship",
        ShipModel::Bulk => "Bulk carrier",
        ShipModel::Ferry => "Ro-ro ferry",
        ShipModel::Coaster => "General cargo ship",
        ShipModel::Vlcc => "Very large crude carrier",
        ShipModel::Gas => "LNG carrier",
        ShipModel::Cruise => "Cruise ship",
        ShipModel::CarCarrier => "Car carrier",
        ShipModel::Tug => "Azimuth drive tug",
        ShipModel::Supply => "Offshore supply vessel",
    };
    let metres = |v: f64| format!("{v:.1} m");
    let propellers = match (p.screws, p.azimuth) {
        (screws, Some(_)) => format!("{screws}, azimuth"),
        (screws, None) => format!("{screws}, fixed pitch"),
    };
    let largest = world.own.largest_angle().to_degrees();
    let end = MAX_RUDDER.to_degrees();
    // From one side to 30 degrees on the other, as the rules ask.
    let over = |pumps: f64| {
        let time = (end + 30.0) / (p.rudder_rate.to_degrees() * pumps / 2.0);
        format!("{time:.0} s")
    };
    let line = |name: &str, value: String| vec![name.to_owned(), value];
    let ship = [
        line(name, String::new()),
        line("Length", metres(p.length)),
        line("Breadth", metres(p.beam)),
        line("Draught", metres(p.draught)),
        line("Height of eye", metres(eyes(model).height)),
        line("Bow to bridge", metres(p.length / 2.0 - eyes(model).ahead)),
    ];
    b.table(area(12.0, 318.0, 340.0, 450.0), &[1.5, 1.0], &ship);
    let propulsion = [
        line("Propulsion", String::new()),
        line("Propellers", propellers),
        line("Stop to full ahead", format!("{:.0} s", p.engine_time)),
        line(
            "Bow thruster",
            if world.own.has_thruster() {
                "1"
            } else {
                "None"
            }
            .to_owned(),
        ),
    ];
    b.table(area(12.0, 460.0, 340.0, 548.0), &[1.5, 1.0], &propulsion);
    let steering = [
        line("Steering", String::new()),
        line(
            if p.azimuth.is_some() {
                "Drives, by hand"
            } else {
                "Maximum rudder angle"
            },
            format!("{largest:.0}°"),
        ),
        line("35° to 30°, one pump", over(1.0)),
        line("35° to 30°, two pumps", over(2.0)),
    ];
    b.table(area(12.0, 558.0, 340.0, 646.0), &[1.5, 1.0], &steering);

    let mut rows = vec![row(["Telegraph", "RPM", "Speed, kt"])];
    for order in EngineOrder::ALL.into_iter().rev() {
        rows.push(vec![
            names(order).0.to_owned(),
            format!("{:.0}", order.revolutions() * p.full_rpm),
            knots(manoeuvres::speed(model, order)),
        ]);
    }
    b.table(area(360.0, 318.0, 726.0, 548.0), &[1.8, 1.0, 1.0], &rows);
    note(b, "Calm deep water, loaded");
}

fn deviation(b: &mut Board, model: ShipModel) {
    let columns = 4;
    let widths = [1.0f32; 8];
    let mut rows = vec![row([
        "HDG", "Dev.", "HDG", "Dev.", "HDG", "Dev.", "HDG", "Dev.",
    ])];
    for i in 0..9 {
        let mut cells = Vec::new();
        for column in 0..columns {
            let degrees = (i + 9 * column) * 10;
            let error = compass::deviation(model, f64::from(degrees).to_radians());
            cells.push(format!("{degrees:03}°"));
            cells.push(format!("{:+.1}", error.to_degrees()));
        }
        rows.push(cells);
    }
    b.table(area(20.0, 324.0, 718.0, 664.0), &widths, &rows);
    let ink = b.paint(INK);
    let at = pos2(369.0, 688.0);
    let text = "Degrees, + to the east. Headings from magnetic north";
    b.text(at, Align2::CENTER_CENTER, text, 14.0, ink);
}

fn sensors(b: &mut Board, world: &World) {
    let bridge = eyes(world.own.model());
    let radar = world.own.particulars().antenna_height;
    let cells = |name: &str, [x, y, z]: [f64; 3]| {
        let mut cells = vec![name.to_owned()];
        cells.extend([x, y, z].map(|v| format!("{v:.1}")));
        cells
    };
    let rows = [
        row(["Sensor", "X, m", "Y, m", "Z, m"]),
        cells("GPS", [0.0; 3]),
        cells("Radar", [0.0, 0.0, radar]),
        cells("Bridge", [bridge.ahead, 0.0, bridge.height]),
    ];
    let place: Rect = area(60.0, 340.0, 678.0, 500.0);
    b.table(place, &[1.4, 1.0, 1.0, 1.0], &rows);
    let ink = b.paint(INK);
    for (i, text) in [
        "X: from the middle of the ship, + to the bow",
        "Y: from the centre line, + to starboard",
        "Z: from the waterline, + upwards",
    ]
    .into_iter()
    .enumerate()
    {
        let at = pos2(60.0, 530.0 + 24.0 * i as f32);
        b.text(at, Align2::LEFT_CENTER, text, 15.0, ink);
    }
    let own = world.frame.to_geo(world.own.position());
    let at = pos2(60.0, 616.0);
    let text = format!("Position: {}", format::position(own));
    b.text(at, Align2::LEFT_CENTER, &text, 15.0, ink);
}
