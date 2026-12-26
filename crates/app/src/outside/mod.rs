//! What is seen from the bridge, without the bridge itself.

mod camera;
mod coast;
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
    Ui, pos2, vec2,
};
use sim::geo::wrap_tau;
use sim::{Vec2, World};

use crate::format;
use crate::instructor::weather;
use camera::Eye;
use light::{Light, Rgb};
use waves::Sea;

pub use camera::{Camera, Place, bridge as eyes, roll};
pub use gpu::install;

/// A dark object disappears when 2 % of the contrast is left.
const CONTRAST_LEFT: f64 = 3.912;
/// The clouds are the same after this distance, in metres: a multiple of the
/// sizes in `common.wgsl`.
const CLOUD_TILE: f64 = 32_000.0;
/// Height of the clouds in fair weather, then under a covered sky, in metres.
const CLOUD_BASE: (f64, f64) = (1100.0, 650.0);
/// Width of the readings in the bar, in points.
const READINGS: f32 = 270.0;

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
fn scene(world: &World, eye: &Eye, sea: &Sea, picture_height: f64) -> gpu::Scene {
    let environment = &world.environment;
    let sun = world.sun();
    let light = Light::at(sun.altitude);
    let level = Vec2::from_bearing(sun.azimuth, sun.altitude.cos());
    let above = eye.position - environment.wind() * (world.time() * 1.5);
    let downwind = Vec2::from_bearing(environment.wind().bearing(), 1.0);
    let mut rain = 0f64;
    let mut showers = [[0.0; 4]; gpu::SHOWERS];
    for (place, shower) in showers.iter_mut().zip(&world.showers) {
        let from_eye = shower.position - eye.position;
        let haze = rain_haze(shower.rate);
        let away = from_eye.length() / shower.radius;
        rain = rain.max((shower.rate / 15.0).min(1.0) * (1.0 - away * away));
        *place = [from_eye.x, from_eye.y, shower.radius, haze].map(|v| v as f32);
    }
    // Repeated far away so that the numbers stay precise.
    let near = |v: f64| v.rem_euclid(CLOUD_TILE);
    let base = CLOUD_BASE.0 + (CLOUD_BASE.1 - CLOUD_BASE.0) * environment.clouds;
    gpu::Scene {
        right: narrow(eye.right, eye.tangents[0]),
        up: narrow(eye.up, eye.tangents[1]),
        forward: narrow(eye.forward, eye.height),
        sun: narrow([level.x, level.y, sun.altitude.sin()], light.stars.into()),
        sun_colour: with(light.sun, environment.clouds as f32),
        zenith: with(light.zenith, world.time().rem_euclid(3600.0) as f32),
        horizon: with(light.horizon, rain.max(0.0) as f32),
        water: with(light.water, foam(environment.wind_speed) as f32),
        haze: [
            CONTRAST_LEFT / environment.visibility,
            2.0 * eye.tangents[1] / picture_height,
            sea.roughness,
            environment.wave_height(),
        ]
        .map(|v| v as f32),
        fan: eye.fan().map(|v| v as f32),
        clouds: [near(above.x), near(above.y), base, sea.steepness].map(|v| v as f32),
        drift: [0.0, 0.0, downwind.x, downwind.y].map(|v| v as f32),
        cascades: sea.squares(eye.position),
        groups: sea.groups(eye.position),
        showers,
    }
}

impl OutsideView {
    /// Takes the binoculars.
    #[cfg(test)]
    pub fn look_closer(&mut self) {
        self.camera.take_binoculars(true);
    }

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
                    weather(world, ui);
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
            // Beside the chart, a small window leaves no room for the name.
            let name = if ui.available_width() > 90.0 {
                "Conditions"
            } else {
                "…"
            };
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.toggle_value(&mut self.conditions, name)
                    .on_hover_text("Conditions de l'exercice");
                // The conning display gives them too.
                if ui.available_width() > READINGS {
                    ui.label(RichText::new(readings(world)).monospace());
                }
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

        let world = &world.between_steps();
        let aspect = f64::from(rect.width() / rect.height());
        self.camera.aspect = aspect;
        let eye = self.camera.eye(world, aspect, f64::from(rate));
        let height = gpu::picture_size(rect, ui.ctx().pixels_per_point())[1];
        let sea = Sea::new(&world.environment, world.time());
        let scene = scene(world, &eye, &sea, f64::from(height));
        let fleet = fleet::fleet(world, &eye, &self.camera, &sea);
        painter.add(gpu::view(rect, scene, sea, fleet));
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
