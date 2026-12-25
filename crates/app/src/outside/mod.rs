//! What is seen from the bridge, without the bridge itself.

mod camera;
mod fleet;
mod gpu;
mod light;
mod models;
#[cfg(test)]
mod tests;
mod waves;

use std::f64::consts::{FRAC_PI_2, PI};

use eframe::egui::{
    self, Align, Align2, Color32, FontId, Key, Layout, Painter, Panel, Pos2, Rect, RichText, Sense,
    Slider, Ui, pos2, vec2,
};
use sim::geo::{KNOT, NM, wrap_tau};
use sim::{Condition, Vec2, World};

use crate::format;
use camera::Eye;
use light::{Light, Rgb};
use waves::Sea;

pub use camera::{Camera, Place, bridge as eyes, roll};
pub use gpu::install;

/// A dark object disappears when 2 % of the contrast is left.
const CONTRAST_LEFT: f64 = 3.912;
/// Size of the pattern of foam, repeated over the sea.
const PATCH: f64 = 4096.0;
/// Part of the sky covered by clouds.
const CLOUDS: f32 = 0.42;

/// Directions offered by the bar, from the bow.
const FACES: [(&str, f64); 4] = [
    ("Avant", 0.0),
    ("Tribord", FRAC_PI_2),
    ("Arrière", PI),
    ("Bâbord", -FRAC_PI_2),
];
const PLACES: [(&str, Place); 3] = [
    ("Aileron bâbord", Place::PortWing),
    ("Passerelle", Place::Centre),
    ("Aileron tribord", Place::StarboardWing),
];

#[derive(Debug, Default)]
pub struct OutsideView {
    pub camera: Camera,
    /// Whether the weather can be changed.
    conditions: bool,
    /// Mean time between two pictures, in seconds.
    pace: f32,
}

fn with(colour: Rgb, last: f32) -> [f32; 4] {
    [colour[0], colour[1], colour[2], last]
}

fn narrow(direction: camera::Vec3, last: f64) -> [f32; 4] {
    [direction[0], direction[1], direction[2], last].map(|v| v as f32)
}

/// Haze per metre inside heavy rain, in millimetres per hour.
fn rain_haze(rate: f64) -> f64 {
    0.248e-3 * rate.powf(0.67)
}

/// Part of the sea covered with foam.
fn foam(wind: f64) -> f64 {
    (3.84e-6 * wind.powf(3.41)).min(0.3)
}

/// Gathers what the graphics card needs to know.
fn scene(world: &World, eye: &Eye, picture_height: f64) -> gpu::Scene {
    let environment = &world.environment;
    let sun = world.sun();
    let light = Light::at(sun.altitude);
    let sea = Sea::new(environment, eye.position, world.time());
    let level = Vec2::from_bearing(sun.azimuth, sun.altitude.cos());
    let drift = environment.wind() * (world.time() * -1.5);
    let mut showers = [[0.0; 4]; gpu::SHOWERS];
    for (place, shower) in showers.iter_mut().zip(&world.showers) {
        let from_eye = shower.position - eye.position;
        let haze = rain_haze(shower.rate);
        *place = [from_eye.x, from_eye.y, shower.radius, haze].map(|v| v as f32);
    }
    // Repeated far away so that the numbers stay precise.
    let near = |v: f64| v.rem_euclid(PATCH);
    gpu::Scene {
        right: narrow(eye.right, eye.tangents[0]),
        up: narrow(eye.up, eye.tangents[1]),
        forward: narrow(eye.forward, eye.height),
        sun: narrow([level.x, level.y, sun.altitude.sin()], light.stars.into()),
        sun_colour: with(light.sun, CLOUDS),
        zenith: with(light.zenith, 0.0),
        horizon: with(light.horizon, 0.0),
        water: with(light.water, 0.0),
        haze: [
            CONTRAST_LEFT / environment.visibility,
            2.0 * eye.tangents[1] / picture_height,
            f64::from(sea.roughness),
            foam(environment.wind_speed),
        ]
        .map(|v| v as f32),
        drift: [drift.x, drift.y, near(eye.position.x), near(eye.position.y)].map(|v| v as f32),
        showers,
        waves: sea.waves,
    }
}

impl OutsideView {
    pub fn show(&mut self, world: &mut World, rate: u32, ui: &mut Ui) {
        if ui.input(|i| i.key_pressed(Key::J)) && !ui.ctx().egui_wants_keyboard_input() {
            let taken = !self.camera.binoculars();
            self.camera.take_binoculars(taken);
        }
        self.pace += (ui.input(|i| i.stable_dt) - self.pace) * 0.05;
        Panel::top("look").show(ui, |ui| self.bar(world, ui));
        egui::CentralPanel::default()
            .frame(egui::Frame::NONE)
            .show(ui, |ui| self.picture(world, rate, ui));
        if self.conditions {
            egui::Window::new("Conditions de l'exercice")
                .open(&mut self.conditions)
                .anchor(Align2::RIGHT_TOP, vec2(-12.0, 72.0))
                .resizable(false)
                .collapsible(false)
                .show(ui.ctx(), |ui| {
                    conditions(world, ui);
                    ui.separator();
                    ui.weak(format!("{:.0} images par seconde", 1.0 / self.pace));
                });
        }
    }

    fn bar(&mut self, world: &mut World, ui: &mut Ui) {
        ui.add_space(3.0);
        ui.horizontal(|ui| {
            for (name, yaw) in FACES {
                if ui.button(name).clicked() {
                    self.camera.face(yaw);
                }
            }
            ui.separator();
            for (name, place) in PLACES {
                ui.selectable_value(&mut self.camera.place, place, name);
            }
            ui.separator();
            let name = format!("Jumelles ×{:.0}", self.camera.zoom());
            let button = ui
                .selectable_label(self.camera.binoculars(), name)
                .on_hover_text("Touche J ; la molette change le grossissement");
            if button.clicked() {
                self.camera.take_binoculars(!self.camera.binoculars());
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.toggle_value(&mut self.conditions, "Conditions");
                ui.label(RichText::new(readings(world)).monospace());
            });
        });
        ui.add_space(3.0);
    }

    fn picture(&mut self, world: &World, rate: u32, ui: &mut Ui) {
        let (response, painter) = ui.allocate_painter(ui.available_size(), Sense::click_and_drag());
        let rect = response.rect;
        if rect.width() < 1.0 || rect.height() < 1.0 {
            return;
        }
        // The sea follows the hand, as if it was grabbed.
        let per_point = self.camera.angle() / f64::from(rect.height());
        let moved = response.drag_delta();
        self.camera.turn(
            -f64::from(moved.x) * per_point,
            f64::from(moved.y) * per_point,
        );
        if response.hovered() && self.camera.binoculars() {
            let wheel = ui.input(|i| i.smooth_scroll_delta().y);
            self.camera.change_zoom((f64::from(wheel) / 300.0).exp());
        }

        let aspect = f64::from(rect.width() / rect.height());
        self.camera.aspect = aspect;
        let eye = self.camera.eye(world, aspect, f64::from(rate));
        let height = gpu::picture_size(rect, ui.ctx().pixels_per_point())[1];
        let scene = scene(world, &eye, f64::from(height));
        painter.add(gpu::view(
            rect,
            scene,
            fleet::fleet(world, &eye, &self.camera),
        ));
        let heading = world.own.heading();
        bearing_scale(&painter, rect, heading, heading + self.camera.yaw(), &eye);
    }
}

/// Heading, speed and rudder, since the keys still steer the ship here.
fn readings(world: &World) -> String {
    let own = &world.own;
    format!(
        "Cap {}  {}  Barre {}",
        format::bearing(own.heading()),
        format::knots(own.speed_through_water()),
        format::sided(own.rudder().to_degrees(), "°"),
    )
}

/// Weather and time, until the instructor has a screen of their own.
fn conditions(world: &mut World, ui: &mut Ui) {
    ui.set_min_width(300.0);
    let mut hour = world.time_of_day() / 3600.0;
    let clock = |hour: f64, _| {
        let minutes = (hour * 60.0).round() as u32;
        format!("{:02} h {:02}", minutes / 60, minutes % 60)
    };
    let slider = Slider::new(&mut hour, 0.0..=23.99)
        .custom_formatter(clock)
        .text("Heure UTC");
    if ui.add(slider).changed() {
        world.start_time = hour * 3600.0 - world.time();
    }
    let environment = &mut world.environment;
    let mut miles = environment.visibility / NM;
    let slider = Slider::new(&mut miles, 0.1..=30.0)
        .logarithmic(true)
        .suffix(" NM")
        .text("Visibilité");
    if ui.add(slider).changed() {
        environment.visibility = miles * NM;
    }
    let mut knots = environment.wind_speed / KNOT;
    let slider = Slider::new(&mut knots, 0.0..=55.0)
        .fixed_decimals(0)
        .suffix(" nd")
        .text("Vent");
    if ui.add(slider).changed() {
        environment.wind_speed = knots * KNOT;
    }
    let mut from = environment.wind_from.to_degrees().round();
    let slider = Slider::new(&mut from, 0.0..=359.0)
        .fixed_decimals(0)
        .suffix("°")
        .text("Vent venant du");
    if ui.add(slider).changed() {
        environment.wind_from = from.to_radians();
    }

    ui.separator();
    for (number, target) in world.targets.iter_mut().enumerate() {
        let mut chosen = target.condition();
        egui::ComboBox::new(("status", number), &target.name)
            .width(210.0)
            .height(420.0)
            .selected_text(condition_name(chosen))
            .show_ui(ui, |ui| {
                for condition in Condition::ALL {
                    ui.selectable_value(&mut chosen, condition, condition_name(condition));
                }
            });
        if chosen != target.condition() {
            target.set_condition(chosen);
        }
    }
}

fn condition_name(condition: Condition) -> &'static str {
    match condition {
        Condition::UnderWay => "Au moteur",
        Condition::Sailing => "À la voile",
        Condition::Trawling => "En pêche au chalut",
        Condition::Fishing => "En pêche, autre engin",
        Condition::Towing { long: false } => "Remorque, 200 m ou moins",
        Condition::Towing { long: true } => "Remorque, plus de 200 m",
        Condition::Towed { long: false } => "Remorqué, 200 m ou moins",
        Condition::Towed { long: true } => "Remorqué, plus de 200 m",
        Condition::NotUnderCommand => "Non maître de sa manœuvre",
        Condition::RestrictedManoeuvrability => "Manœuvre restreinte",
        Condition::ConstrainedByDraught => "Handicapé par son tirant d'eau",
        Condition::AtAnchor => "Au mouillage",
        Condition::Aground => "Échoué",
    }
}

/// True bearings along the top of the view, to take a bearing by eye.
fn bearing_scale(painter: &Painter, rect: Rect, heading: f64, centre: f64, eye: &Eye) {
    let strip = rect.with_max_y(rect.top() + 26.0);
    painter.rect_filled(strip, 0.0, Color32::from_black_alpha(110));
    let half = eye.tangents[0].atan().to_degrees();
    let step = [0.5, 1.0, 5.0]
        .into_iter()
        .find(|step| half / step < 24.0)
        .unwrap_or(10.0);
    let across = |bearing: f64| {
        let (sin, cos) = bearing.sin_cos();
        let x = eye.project([sin, cos, 0.0]).map_or(f64::MAX, |at| at[0]);
        rect.center().x + x as f32 * rect.width() / 2.0
    };
    let colour = Color32::from_gray(225);
    let first = ((centre.to_degrees() - half) / step).ceil() as i32;
    let last = ((centre.to_degrees() + half) / step).floor() as i32;
    for mark in first..=last {
        let degrees = f64::from(mark) * step;
        let x = across(degrees.to_radians());
        let is_long = mark % 2 == 0;
        let length = if is_long { 7.0 } else { 4.0 };
        let ends = [pos2(x, strip.bottom() - length), pos2(x, strip.bottom())];
        painter.line_segment(ends, (1.0, colour));
        if is_long {
            let shown = wrap_tau(degrees.to_radians()).to_degrees();
            let text = if step < 1.0 {
                format!("{shown:05.1}")
            } else {
                format!("{:03.0}", shown.round() % 360.0)
            };
            let at: Pos2 = pos2(x, strip.top() + 2.0);
            painter.text(
                at,
                Align2::CENTER_TOP,
                text,
                FontId::monospace(12.0),
                colour,
            );
        }
    }
    // Direction of the bow.
    if (heading - centre).cos() > 0.2 {
        let x = across(heading);
        if rect.x_range().contains(x) {
            let tip = pos2(x, strip.bottom() + 9.0);
            let base = [vec2(-5.0, -9.0), vec2(5.0, -9.0)].map(|offset| tip + offset);
            let yellow = Color32::from_rgb(250, 200, 60);
            let points = vec![tip, base[0], base[1]];
            painter.add(egui::Shape::convex_polygon(points, yellow, (0.0, yellow)));
        }
    }
}
