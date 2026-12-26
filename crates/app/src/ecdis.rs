//! Small electronic chart: the route, own ship and the ships heard on the AIS.
//!
//! Its labels are in English, as on board, with explanations in French.

use eframe::egui::{
    Align2, Button, Color32, FontId, Frame, Grid, Painter, Panel, PointerButton, Rect, Response,
    RichText, ScrollArea, Sense, Shape, Stroke, Ui, WidgetInfo, vec2,
};
use sim::geo::{KNOT, NM};
use sim::{Approach, Route, Target, Vec2, World};

use crate::format;
use crate::route_plan::{self, CORRIDOR, HELP, Planner};
use crate::sea_chart::{Colours, LandCache, VECTOR_TIME, View, text};

/// Limits of the scale, in nautical miles from the centre to the nearest side.
const CLOSEST: f64 = 0.25;
const WIDEST: f64 = 24.0;
/// Magnification of one click on a button.
const ZOOM: f64 = 1.5;
/// How close to a ship a click must be, in points.
const REACH: f32 = 14.0;
/// Width of the column of figures, left out of a chart too narrow.
const FIGURES: f32 = 188.0;
const NARROW: f32 = 420.0;
/// A ship that will pass closer than this, and sooner, is shown in red.
const DANGER_RANGE: f64 = 0.5 * NM;
const DANGER_TIME: f64 = 12.0 * 60.0;

const DAY: Colours = Colours {
    sea: Color32::from_rgb(206, 226, 236),
    land: Color32::from_rgb(208, 190, 128),
    coast: Color32::from_rgb(94, 84, 52),
    lanes: Color32::from_rgb(196, 84, 190),
    text: Color32::from_rgb(40, 54, 66),
};
const NIGHT: Colours = Colours {
    sea: Color32::from_rgb(8, 18, 30),
    land: Color32::from_rgb(58, 52, 34),
    coast: Color32::from_rgb(120, 110, 76),
    lanes: Color32::from_rgb(124, 58, 122),
    text: Color32::from_rgb(130, 150, 164),
};

/// Colours of what moves, by day and at night.
struct Ink {
    own: Color32,
    ship: Color32,
    danger: Color32,
    route: Color32,
}

const DAY_INK: Ink = Ink {
    own: Color32::from_rgb(10, 10, 10),
    ship: Color32::from_rgb(12, 108, 60),
    danger: Color32::from_rgb(214, 20, 20),
    route: Color32::from_rgb(224, 74, 20),
};
const NIGHT_INK: Ink = Ink {
    own: Color32::from_rgb(214, 214, 214),
    ship: Color32::from_rgb(70, 170, 110),
    danger: Color32::from_rgb(255, 84, 74),
    route: Color32::from_rgb(214, 92, 40),
};

pub struct Ecdis {
    /// Centre of the chart; own ship when it is not set.
    centre: Option<Vec2>,
    /// Miles from the centre to the nearest side.
    range: f64,
    /// Ship whose data are shown.
    chosen: Option<usize>,
    /// Set while the route is being changed.
    planner: Option<Planner>,
    land: LandCache,
}

impl Default for Ecdis {
    fn default() -> Self {
        Self {
            centre: None,
            range: 3.0,
            chosen: None,
            planner: None,
            land: LandCache::default(),
        }
    }
}

/// Ships whose messages are received, with their rank.
fn heard(world: &World) -> impl Iterator<Item = (usize, &Target)> {
    let works = !world.own.faults.ais;
    let targets = world.targets.iter().enumerate();
    targets.filter(move |(_, target)| works && target.ais.is_some())
}

fn is_dangerous(approach: &Approach) -> bool {
    approach.cpa < DANGER_RANGE && (0.0..DANGER_TIME).contains(&approach.tcpa)
}

impl Ecdis {
    /// Forgets what belonged to the previous exercise.
    pub fn restart(&mut self) {
        *self = Self {
            land: std::mem::take(&mut self.land),
            ..Self::default()
        };
    }

    #[cfg(test)]
    pub fn edit_route(&mut self) {
        self.planner = Some(Planner::default());
    }

    #[cfg(test)]
    pub fn has_chosen(&self) -> bool {
        self.chosen.is_some()
    }

    pub fn show(&mut self, world: &mut World, ui: &mut Ui) {
        if self
            .chosen
            .is_some_and(|i| heard(world).all(|(h, _)| h != i))
        {
            self.chosen = None;
        }
        if ui.available_width() > NARROW {
            Panel::right("figures")
                .exact_size(FIGURES)
                .resizable(false)
                .show(ui, |ui| {
                    if self.planner.is_some() {
                        plan(world, ui);
                    } else {
                        figures(world, ui);
                    }
                });
        }
        Frame::NONE.show(ui, |ui| self.chart(world, ui));
    }

    fn chart(&mut self, world: &mut World, ui: &mut Ui) {
        let (response, painter) = ui.allocate_painter(ui.available_size(), Sense::click_and_drag());
        response.widget_info(|| WidgetInfo::labeled(eframe::egui::Role::Image, true, "Chart"));
        let rect = response.rect;
        if rect.width() < 40.0 || rect.height() < 40.0 {
            return;
        }
        let is_night = world.sun().altitude < -0.05;
        let (colours, ink) = if is_night {
            (&NIGHT, &NIGHT_INK)
        } else {
            (&DAY, &DAY_INK)
        };
        self.mouse(world, rect, colours, &response);
        let view = self.view(world, rect, colours);
        self.draw(world, &view, ink, &painter);
        if self.planner.is_some() {
            let at = rect.center_bottom() + vec2(0.0, -28.0);
            let font = FontId::proportional(13.0);
            let line = painter.layout(HELP.to_owned(), font, Color32::WHITE, rect.width() - 30.0);
            let place = Align2::CENTER_BOTTOM.anchor_size(at, line.size());
            painter.rect_filled(place.expand(5.0), 3.0, Color32::from_black_alpha(190));
            painter.galley(place.min, line, Color32::WHITE);
        }
        let corner = Rect::from_min_max(rect.min + vec2(6.0, 6.0), rect.max);
        ui.scope_builder(eframe::egui::UiBuilder::new().max_rect(corner), |ui| {
            ui.horizontal_wrapped(|ui| self.buttons(world, rect, ui));
        });
    }

    fn view(&self, world: &World, rect: Rect, colours: &'static Colours) -> View {
        View {
            rect,
            origin: self.centre.unwrap_or(world.own.position()),
            points_per_metre: rect.width().min(rect.height()) / 2.0 / (self.range * NM) as f32,
            colours,
        }
    }

    fn zoom(&mut self, factor: f64) {
        self.range = (self.range * factor).clamp(CLOSEST, WIDEST);
    }

    fn buttons(&mut self, world: &mut World, rect: Rect, ui: &mut Ui) {
        let button = |ui: &mut Ui, name: &str, help: &str| {
            let button = ui.add(Button::new(name).small());
            button.on_hover_text(help).clicked()
        };
        if button(ui, "Zoom in", "Agrandir (ou la molette)") {
            self.zoom(1.0 / ZOOM);
        }
        if button(ui, "Zoom out", "Réduire (ou la molette)") {
            self.zoom(ZOOM);
        }
        if button(ui, "Own ship", "Garder mon navire au centre") {
            self.centre = None;
        }
        if let Some(route) = &world.route
            && button(ui, "Whole route", "Voir toute la route")
        {
            self.fit(route, rect);
        }
        let name = if self.planner.is_some() {
            "Done"
        } else {
            "Edit route"
        };
        if button(ui, name, "Tracer ou modifier la route à suivre") {
            self.planner = match self.planner {
                Some(_) => None,
                None => Some(Planner::default()),
            };
        }
        if self.planner.is_some()
            && world.route.is_some()
            && button(ui, "Clear route", "Effacer toute la route")
        {
            world.route = None;
        }
    }

    /// Shows the whole route.
    fn fit(&mut self, route: &Route, rect: Rect) {
        let places = || route.points().iter().map(|p| p.place);
        let first = route.points()[0].place;
        let (low, high) = places().fold((first, first), |(low, high), p| {
            (
                Vec2::new(low.x.min(p.x), low.y.min(p.y)),
                Vec2::new(high.x.max(p.x), high.y.max(p.y)),
            )
        });
        self.centre = Some((low + high) * 0.5);
        let size = (high - low) * (0.62 / NM);
        let least = f64::from(rect.width().min(rect.height()));
        let across = size.x * least / f64::from(rect.width());
        let along = size.y * least / f64::from(rect.height());
        self.range = across.max(along).clamp(CLOSEST, WIDEST);
    }

    fn mouse(
        &mut self,
        world: &mut World,
        rect: Rect,
        colours: &'static Colours,
        response: &Response,
    ) {
        if response.hovered() {
            let wheel = f64::from(response.ctx.input(|i| i.smooth_scroll_delta().y));
            self.zoom((-wheel / 300.0).exp());
        }
        let view = self.view(world, rect, colours);
        if let Some(planner) = &mut self.planner {
            if let Some(shift) = planner.mouse(world, &view, response) {
                self.centre = Some(view.origin - shift);
            }
            return;
        }
        if response.dragged_by(PointerButton::Primary) {
            let moved = response.drag_delta();
            let shift = Vec2::new(f64::from(moved.x), -f64::from(moved.y))
                * (1.0 / f64::from(view.points_per_metre));
            self.centre = Some(view.origin - shift);
        }
        if response.clicked()
            && let Some(at) = response.interact_pointer_pos()
        {
            let away = |t: &Target| view.to_screen(t.position()).distance(at);
            self.chosen = heard(world)
                .map(|(i, t)| (i, away(t)))
                .filter(|(_, away)| *away < REACH)
                .min_by(|a, b| a.1.total_cmp(&b.1))
                .map(|(i, _)| i);
        }
    }

    fn draw(&mut self, world: &World, view: &View, ink: &Ink, painter: &Painter) {
        self.land.draw(world, view, painter);
        route_plan::draw(world, view, (ink.route, ink.danger), painter);
        let own = &world.own;
        view.track(painter, world.own_track(), own.position(), ink.own);
        for (i, target) in heard(world) {
            let approach = world.approach(target);
            let colour = if is_dangerous(&approach) {
                ink.danger
            } else {
                ink.ship
            };
            let at = view.to_screen(target.position());
            if !view.rect.expand(60.0).contains(at) {
                continue;
            }
            let end = view.to_screen(target.position() + target.velocity() * VECTOR_TIME);
            painter.line_segment([at, end], Stroke::new(1.0, colour));
            triangle(painter, at, target.heading(), colour);
            if self.chosen == Some(i) {
                let around = Rect::from_center_size(at, vec2(26.0, 26.0));
                painter.rect_stroke(
                    around,
                    0.0,
                    Stroke::new(1.5, ink.own),
                    eframe::egui::StrokeKind::Middle,
                );
                // Where both ships will be at the closest approach.
                if (1.0..3600.0).contains(&approach.tcpa) {
                    let later = |place: Vec2, velocity: Vec2| {
                        view.to_screen(place + velocity * approach.tcpa)
                    };
                    let mine = later(own.position(), own.velocity());
                    let hers = later(target.position(), target.velocity());
                    painter.line_segment([mine, hers], Stroke::new(2.0, colour));
                }
            }
        }
        // Own ship is two circles, as on a real chart, or her hull from close.
        let at = view.to_screen(own.position());
        let p = own.particulars();
        if p.length as f32 * view.points_per_metre > 24.0 {
            let hull = (p.length, p.beam, own.heading());
            view.ship(painter, own.position(), own.velocity(), hull, ink.own);
        } else {
            let end = view.to_screen(own.position() + own.velocity() * VECTOR_TIME);
            painter.line_segment([at, end], Stroke::new(2.0, ink.own));
            painter.circle_stroke(at, 8.0, Stroke::new(1.5, ink.own));
            painter.circle_stroke(at, 4.0, Stroke::new(1.5, ink.own));
        }
        if let Some(target) = self.chosen.and_then(|i| world.targets.get(i)) {
            card(world, target, view.rect, painter);
        }
        let scale = format!(
            "{:.1} NM  ·  vectors {:.0} min",
            self.range,
            VECTOR_TIME / 60.0
        );
        painter.text(
            view.rect.left_bottom() + vec2(10.0, -8.0),
            Align2::LEFT_BOTTOM,
            scale,
            FontId::proportional(12.0),
            view.colours.text,
        );
    }
}

/// Symbol of a ship heard on the AIS.
fn triangle(painter: &Painter, at: eframe::egui::Pos2, heading: f64, colour: Color32) {
    let (sin, cos) = (heading as f32).sin_cos();
    let point =
        |ahead: f32, right: f32| at + vec2(ahead * sin + right * cos, -ahead * cos + right * sin);
    painter.add(Shape::convex_polygon(
        vec![point(9.0, 0.0), point(-5.0, 4.5), point(-5.0, -4.5)],
        colour.gamma_multiply(0.25),
        Stroke::new(1.5, colour),
    ));
}

/// Data of the ship chosen, in a corner of the chart.
fn card(world: &World, target: &Target, rect: Rect, painter: &Painter) {
    let approach = world.approach(target);
    let offset = target.position() - world.own.position();
    let tcpa = if approach.tcpa > 0.0 {
        minutes(approach.tcpa)
    } else {
        "passed".to_owned()
    };
    let lines = [
        target.name.clone(),
        format!("SOG {:.1} kt", target.velocity().length() / KNOT),
        format!("COG {}", format::bearing(target.velocity().bearing())),
        format!("BRG {}", format::bearing(offset.bearing())),
        format!("RNG {:.2} NM", offset.length() / NM),
        format!("CPA {:.2} NM", approach.cpa / NM),
        format!("TCPA {tcpa}"),
    ];
    let corner = rect.left_bottom() + vec2(6.0, -146.0);
    let place = Rect::from_min_size(corner, vec2(140.0, 116.0));
    painter.rect_filled(place, 3.0, Color32::from_black_alpha(190));
    let colour = if is_dangerous(&approach) {
        NIGHT_INK.danger
    } else {
        Color32::from_gray(230)
    };
    for (i, line) in lines.iter().enumerate() {
        let at = place.min + vec2(7.0, 5.0 + 15.0 * i as f32);
        text(painter, at, line, 12.0, colour);
    }
}

fn minutes(seconds: f64) -> String {
    let total = seconds.clamp(0.0, 99.0 * 60.0) as u32;
    format!("{}:{:02}", total / 60, total % 60)
}

/// Column of figures beside the chart.
fn figures(world: &World, ui: &mut Ui) {
    let own = &world.own;
    let over_ground = own.velocity();
    let row = |ui: &mut Ui, name: &str, help: &str, value: RichText| {
        ui.weak(name).on_hover_text(help);
        ui.label(value.monospace().strong());
        ui.end_row();
    };
    let alarm = ui.visuals().error_fg_color;
    ui.add_space(2.0);
    ui.spacing_mut().item_spacing.y = 2.0;
    let plain = RichText::new;
    Grid::new("own figures").min_col_width(38.0).show(ui, |ui| {
        row(ui, "HDG", "Cap vrai", plain(format::bearing(own.heading())));
        let course = format::bearing(over_ground.bearing());
        row(ui, "COG", "Route sur le fond", plain(course));
        let speed = format!("{:.1} kt", over_ground.length() / KNOT);
        row(ui, "SOG", "Vitesse sur le fond", plain(speed));
    });
    ui.separator();
    let Some(route) = &world.route else {
        ui.weak("No route")
            .on_hover_text("Cet exercice n'a pas de route à suivre");
        return;
    };
    let position = own.position();
    if route.arrived().is_some() {
        ui.strong("ARRIVED").on_hover_text("La route est terminée");
        return;
    }
    let next = route.next_point();
    ui.label(RichText::new(format!("To {}", next.name)).strong())
        .on_hover_text("Prochain point de la route");
    Grid::new("route figures")
        .min_col_width(38.0)
        .show(ui, |ui| {
            let offset = next.place - position;
            let course = plain(format::bearing(route.course()));
            row(ui, "CRS", "Route du tronçon actuel", course);
            let bearing = plain(format::bearing(offset.bearing()));
            row(ui, "BRG", "Relèvement du prochain point", bearing);
            let away = plain(format!("{:.2} NM", offset.length() / NM));
            row(ui, "DIST", "Distance au prochain point", away);
            let xte = route.cross_track(position);
            let side = if xte < 0.0 { "port" } else { "stbd" };
            let mut value = plain(format!("{:.2} {side}", xte.abs() / NM));
            if xte.abs() > CORRIDOR {
                value = value.color(alarm);
            }
            let help = "Écart de route en milles : de quel côté de la route vous êtes";
            row(ui, "XTE", help, value);
        });
    ui.separator();
    let destination = &route.points()[route.points().len() - 1];
    ui.label(RichText::new(&destination.name).strong())
        .on_hover_text("Destination");
    Grid::new("arrival figures")
        .min_col_width(38.0)
        .show(ui, |ui| {
            let left = route.left(position);
            let help = "Distance à parcourir jusqu'à la destination";
            row(ui, "DTG", help, plain(format!("{:.1} NM", left / NM)));
            let speed = over_ground.length();
            let eta = if speed > 0.5 * KNOT {
                let time = world.time_of_day() + left / speed;
                format::clock(time.rem_euclid(24.0 * 3600.0))
            } else {
                "--:--:--".to_owned()
            };
            row(
                ui,
                "ETA",
                "Heure d'arrivée à la vitesse actuelle",
                plain(eta),
            );
        });
}

/// Waypoints with the courses and distances between them, while planning.
fn plan(world: &World, ui: &mut Ui) {
    ui.add_space(2.0);
    ui.strong("Route plan").on_hover_text("Points de la route");
    let Some(route) = &world.route else {
        ui.weak("No route")
            .on_hover_text("Le premier clic sur la carte trace une route depuis votre navire");
        return;
    };
    let alarm = ui.visuals().error_fg_color;
    let mut near_land = Vec::new();
    let height = (ui.available_height() - 110.0).max(60.0);
    ScrollArea::vertical().max_height(height).show(ui, |ui| {
        Grid::new("waypoints").spacing([8.0, 2.0]).show(ui, |ui| {
            ui.label(RichText::new(&route.points()[0].name).strong());
            ui.end_row();
            for leg in route.points().windows(2) {
                let offset = leg[1].place - leg[0].place;
                let is_near = route_plan::is_unsafe(world.area, leg[0].place, leg[1].place);
                let mut name = RichText::new(&leg[1].name).strong();
                if is_near {
                    name = name.color(alarm);
                    near_land.push(leg[1].name.as_str());
                }
                ui.label(name);
                ui.monospace(format::bearing(offset.bearing()));
                ui.monospace(format!("{:.1}", offset.length() / NM));
                ui.end_row();
            }
        });
    });
    ui.separator();
    ui.monospace(format!("Total {:.1} NM", route.length() / NM))
        .on_hover_text("Longueur de la route");
    let speed = world.own.velocity().length();
    if speed > 0.5 * KNOT {
        let time = format::clock(route.length() / speed);
        ui.monospace(format!("Time  {time}"))
            .on_hover_text("Durée à la vitesse actuelle");
    }
    let help = "Vérification de la route : la terre doit rester à plus de 0,2 mille. \
                Les profondeurs ne sont pas connues.";
    if near_land.is_empty() {
        ui.label("Check: no land").on_hover_text(help);
    } else {
        let text = format!("Check: land near leg to {}", near_land.join(", "));
        ui.colored_label(alarm, text).on_hover_text(help);
    }
}
