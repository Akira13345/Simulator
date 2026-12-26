//! Chart of the instructor, north up, where ships are placed with the mouse.

use std::collections::VecDeque;

use eframe::egui::{
    Align2, Color32, CursorIcon, FontId, Painter, Panel, PointerButton, Pos2, Rect, Response, Role,
    Sense, Stroke, Ui, WidgetInfo, vec2,
};
use sim::ais::Identity;
use sim::geo::{KNOT, NM};
use sim::{Approach, Conduct, Plan, Target, Vec2, VesselKind, World};

use crate::route_plan::{self, Planner};
use crate::sea_chart::{Colours, LandCache, VECTOR_TIME, View, text};

use super::Selection;
use super::ship::free_number;
use super::table::{DANGER, is_dangerous, miles, minutes};

/// Limits of the scale, in nautical miles from the centre to the nearest side.
const CLOSEST: f64 = 0.5;
const WIDEST: f64 = 48.0;
/// How close to something a click must be, in points.
const REACH: f32 = 14.0;
/// Longest wait shown for a closest approach, in seconds.
const LONGEST_WAIT: f64 = 3600.0;

/// Ships added on a collision course arrive within this time, if they can.
const SOON: f64 = 20.0 * 60.0;

const COLOURS: Colours = Colours {
    sea: Color32::from_rgb(10, 30, 48),
    land: Color32::from_rgb(92, 84, 58),
    coast: Color32::from_rgb(190, 174, 122),
    lanes: Color32::from_rgb(178, 92, 178),
    text: TEXT,
};
const GRID: Color32 = Color32::from_rgb(44, 74, 98);
const TEXT: Color32 = Color32::from_rgb(150, 178, 198);
const OWN: Color32 = Color32::from_rgb(240, 240, 240);
const TARGET: Color32 = Color32::from_rgb(240, 196, 80);
const RAIN: Color32 = Color32::from_rgb(96, 150, 190);

/// Something held by the mouse.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Grab {
    Object(Selection),
    /// Point of the route of a target.
    Point(usize, usize),
    Sea,
}

pub struct Chart {
    /// Centre of the chart; own ship when it is not set.
    centre: Option<Vec2>,
    /// Miles from the centre to the nearest side.
    range: f64,
    grab: Option<Grab>,
    /// Target whose route is being drawn.
    route: Option<usize>,
    /// Set while the route of own ship is being drawn.
    planner: Option<Planner>,
    /// Place where the menu was opened, and what is there.
    menu: (Vec2, Option<Grab>),
    tracks: bool,
    land: LandCache,
}

impl Default for Chart {
    fn default() -> Self {
        Self {
            centre: None,
            range: 7.0,
            grab: None,
            route: None,
            planner: None,
            menu: (Vec2::ZERO, None),
            tracks: true,
            land: LandCache::default(),
        }
    }
}

impl Chart {
    /// Keeps own ship in the middle again.
    pub fn follow(&mut self) {
        self.centre = None;
        self.route = None;
        self.planner = None;
        self.grab = None;
    }

    /// Returns what was selected.
    pub fn show(
        &mut self,
        world: &mut World,
        selection: Selection,
        ui: &mut Ui,
    ) -> Option<Selection> {
        if self.route.is_some_and(|i| i >= world.targets.len()) {
            self.route = None;
        }
        Panel::top("tools").show(ui, |ui| self.tools(world, selection, ui));
        let (response, painter) = ui.allocate_painter(ui.available_size(), Sense::click_and_drag());
        response.widget_info(|| WidgetInfo::labeled(Role::Image, true, "Carte de l'instructeur"));
        let rect = response.rect;
        if rect.width() < 40.0 || rect.height() < 40.0 {
            return None;
        }
        if response.hovered() {
            let wheel = f64::from(ui.input(|i| i.smooth_scroll_delta().y));
            self.range = (self.range * (-wheel / 300.0).exp()).clamp(CLOSEST, WIDEST);
        }
        let mut view = self.view(world, rect);
        let mut chosen = None;
        if let Some(planner) = &mut self.planner {
            if let Some(shift) = planner.mouse(world, &view, &response) {
                self.centre = Some(view.origin - shift);
            }
        } else {
            chosen = self.mouse(world, selection, &view, &response);
            response.context_menu(|ui| {
                if let Some(selection) = self.menu(world, ui) {
                    chosen = Some(selection);
                }
            });
        }
        view = self.view(world, rect);
        self.draw(world, chosen.unwrap_or(selection), &view, &painter);
        chosen
    }

    fn view(&self, world: &World, rect: Rect) -> View {
        View {
            rect,
            origin: self.centre.unwrap_or(world.own.position()),
            points_per_metre: rect.width().min(rect.height()) / 2.0 / (self.range * NM) as f32,
            colours: &COLOURS,
        }
    }

    fn tools(&mut self, world: &mut World, selection: Selection, ui: &mut Ui) {
        ui.add_space(3.0);
        ui.horizontal(|ui| {
            if ui
                .selectable_label(self.centre.is_none(), "Suivre mon navire")
                .clicked()
            {
                self.centre = None;
            }
            ui.toggle_value(&mut self.tracks, "Traces")
                .on_hover_text("Chemin parcouru par chaque navire");
            if let Some(i) = self.route {
                let name = &world.targets[i].name;
                ui.label(format!("Route de {name} : cliquer les points un par un"));
                if ui.button("Terminer").clicked() {
                    self.route = None;
                }
            } else if self.planner.is_some() {
                if ui.button("Terminer").clicked() {
                    self.planner = None;
                }
                ui.label("Ma route").on_hover_text(route_plan::HELP);
                ui.weak(route_plan::HELP);
            } else if let Selection::Target(i) = selection {
                if ui
                    .button("Tracer une route")
                    .on_hover_text("Le navire sélectionné suivra les points cliqués sur la carte")
                    .clicked()
                {
                    self.route = Some(i);
                }
            } else {
                if ui
                    .button("Tracer ma route")
                    .on_hover_text("Route à suivre par votre navire, montrée sur l'ECDIS")
                    .clicked()
                {
                    self.planner = Some(Planner::default());
                }
                ui.weak("Clic droit : ajouter un navire");
            }
        });
        ui.add_space(3.0);
    }

    fn mouse(
        &mut self,
        world: &mut World,
        selection: Selection,
        view: &View,
        response: &Response,
    ) -> Option<Selection> {
        let pointer = response.interact_pointer_pos().or(response.hover_pos())?;
        let mut chosen = None;
        if response.drag_started_by(PointerButton::Primary) {
            // Where the button went down, not where the pointer is by now.
            let origin = response.ctx.input(|i| i.pointer.press_origin());
            let found = find(world, selection, view, origin.unwrap_or(pointer));
            self.grab = Some(found.unwrap_or(Grab::Sea));
            if let Some(Grab::Object(selection)) = found {
                chosen = Some(selection);
            }
        }
        if response.dragged_by(PointerButton::Primary)
            && let Some(grab) = self.grab
        {
            let moved = response.drag_delta();
            let shift = Vec2::new(f64::from(moved.x), -f64::from(moved.y))
                * (1.0 / f64::from(view.points_per_metre));
            self.drag(world, grab, shift, view);
        }
        if response.drag_stopped() {
            self.grab = None;
        }
        if response.clicked() {
            if let Some(i) = self.route {
                let is_new = world_is_new(world);
                add_point(&mut world.targets[i], view.to_sea(pointer), is_new);
            } else if let Some(Grab::Object(selection)) = find(world, selection, view, pointer) {
                chosen = Some(selection);
            }
        }
        if response.secondary_clicked() {
            self.menu = (view.to_sea(pointer), find(world, selection, view, pointer));
        }
        if response.hovered() && self.route.is_some() {
            response.ctx.set_cursor_icon(CursorIcon::Crosshair);
        }
        chosen
    }

    fn drag(&mut self, world: &mut World, grab: Grab, shift: Vec2, view: &View) {
        match grab {
            Grab::Sea => self.centre = Some(view.origin - shift),
            Grab::Object(Selection::Own) => {
                // The chart must not move under the ship.
                self.centre = Some(view.origin);
                world.own.place(world.own.position() + shift);
            }
            Grab::Object(Selection::Target(i)) => {
                let is_new = world_is_new(world);
                if let Some(target) = world.targets.get_mut(i) {
                    target.place(target.position() + shift);
                    if is_new && matches!(target.plan, Plan::Route(_)) {
                        target.settle();
                    }
                }
            }
            Grab::Object(Selection::Shower(i)) => {
                if let Some(shower) = world.showers.get_mut(i) {
                    shower.position += shift;
                }
            }
            Grab::Point(i, number) => {
                let is_new = world_is_new(world);
                if let Some(target) = world.targets.get_mut(i) {
                    if let Plan::Route(points) = &mut target.plan
                        && let Some(point) = points.get_mut(number)
                    {
                        *point += shift;
                    }
                    if is_new {
                        target.settle();
                    }
                }
            }
        }
    }

    fn menu(&mut self, world: &mut World, ui: &mut Ui) -> Option<Selection> {
        let (place, what) = self.menu;
        let mut chosen = None;
        match what {
            Some(Grab::Object(Selection::Target(i))) if i < world.targets.len() => {
                ui.strong(&world.targets[i].name);
                if ui.button("Tracer une route").clicked() {
                    self.route = Some(i);
                    chosen = Some(Selection::Target(i));
                }
                if ui.button("Dupliquer").clicked() {
                    chosen = Some(duplicate(world, i));
                }
                if ui.button("Supprimer").clicked() {
                    world.targets.remove(i);
                    self.route = None;
                    chosen = Some(Selection::Own);
                }
            }
            Some(Grab::Object(Selection::Shower(i))) if i < world.showers.len() => {
                if ui.button("Enlever l'averse").clicked() {
                    world.showers.remove(i);
                    chosen = Some(Selection::Own);
                }
            }
            _ => {
                if ui.button("Ajouter un navire ici").clicked() {
                    chosen = Some(add_ship(world, place, false));
                }
                if ui
                    .button("Ajouter un navire en route de collision")
                    .clicked()
                {
                    chosen = Some(add_ship(world, place, true));
                }
                if ui.button("Placer mon navire ici").clicked() {
                    world.own.place(place);
                    chosen = Some(Selection::Own);
                }
            }
        }
        chosen
    }

    fn draw(&mut self, world: &World, selection: Selection, view: &View, painter: &Painter) {
        let rect = view.rect;
        self.land.draw(world, view, painter);
        let own = &world.own;

        // Rings around own ship.
        let step = ring_step(self.range);
        let centre = view.to_screen(own.position());
        for ring in 1..=4 {
            let miles = step * f64::from(ring);
            let radius = (miles * NM) as f32 * view.points_per_metre;
            painter.circle_stroke(centre, radius, Stroke::new(1.0, GRID));
            let label = format!("{miles} NM");
            text(painter, centre + vec2(4.0, -radius), &label, 11.0, TEXT);
        }

        for (i, shower) in world.showers.iter().enumerate() {
            let radius = shower.radius as f32 * view.points_per_metre;
            let at = view.to_screen(shower.position);
            painter.circle_filled(at, radius, RAIN.gamma_multiply(0.25));
            let is_chosen = selection == Selection::Shower(i);
            let line = if is_chosen { 2.5 } else { 1.0 };
            painter.circle_stroke(at, radius, Stroke::new(line, RAIN));
        }

        if self.tracks {
            view.track(painter, world.own_track(), own.position(), OWN);
            for target in &world.targets {
                view.track(painter, target.track(), target.position(), TARGET);
            }
        }

        for (i, target) in world.targets.iter().enumerate() {
            let is_chosen = selection == Selection::Target(i);
            let approach = world.approach(target);
            let colour = if is_dangerous(&approach) {
                DANGER
            } else {
                TARGET
            };
            if let Plan::Route(points) = &target.plan {
                let colour = TARGET.gamma_multiply(if is_chosen { 1.0 } else { 0.5 });
                view.route(painter, target.position(), points, colour);
            }
            let (length, beam) = target.kind.dimensions();
            let hull = (length, beam, target.heading());
            let at = target.position();
            view.ship(painter, at, target.velocity(), hull, colour);
            text(
                painter,
                view.to_screen(at) + vec2(12.0, 8.0),
                &target.name,
                12.0,
                colour,
            );
            if is_chosen {
                painter.circle_stroke(view.to_screen(at), 16.0, Stroke::new(1.5, OWN));
                // Where both ships will be at the closest approach.
                if (1.0..LONGEST_WAIT).contains(&approach.tcpa) {
                    let mine = view.to_screen(own.position() + own.velocity() * approach.tcpa);
                    let hers = view.to_screen(at + target.velocity() * approach.tcpa);
                    painter.line_segment([mine, hers], Stroke::new(2.0, colour));
                    painter.circle_filled(mine, 3.0, OWN);
                    painter.circle_filled(hers, 3.0, colour);
                    let label = format!("{} dans {}", miles(approach.cpa), minutes(approach.tcpa));
                    text(painter, hers + vec2(8.0, -16.0), &label, 12.0, colour);
                }
            }
        }

        route_plan::draw(world, view, (OWN, DANGER), painter);
        let p = own.particulars();
        let hull = (p.length, p.beam, own.heading());
        view.ship(painter, own.position(), own.velocity(), hull, OWN);
        if selection == Selection::Own {
            painter.circle_stroke(centre, 16.0, Stroke::new(1.5, OWN));
        }
        painter.text(
            rect.left_bottom() + vec2(10.0, -8.0),
            Align2::LEFT_BOTTOM,
            format!("Vecteurs {:.0} min · Molette : échelle", VECTOR_TIME / 60.0),
            FontId::proportional(12.0),
            TEXT,
        );
    }
}

/// Orders are carried out at once as long as the exercise has not started.
fn world_is_new(world: &World) -> bool {
    world.time() == 0.0
}

fn add_ship(world: &mut World, place: Vec2, on_collision: bool) -> Selection {
    let number = free_number(&world.targets);
    let count = world.targets.len() + 1;
    // Meets own ship on the opposite course, unless asked otherwise.
    let opposite = sim::geo::wrap_tau(world.own.heading() + std::f64::consts::PI);
    let plan = Plan::Heading(opposite);
    let name = format!("Navire {count}");
    let mut target = Target::new(name, VesselKind::Bulk, place, plan, 12.0 * KNOT)
        .with_ais(Identity::imaginary(number))
        .with_conduct(Conduct::Rules);
    if on_collision {
        let (own, velocity) = (world.own.position(), world.own.water_velocity());
        // From astern, she has to go faster to catch up in a reasonable time.
        while target.ordered_speed <= 30.0 * KNOT {
            if let Some(heading) = target.collision_heading(own, velocity) {
                target.plan = Plan::Heading(heading);
                target.settle();
                let closing = target.velocity() - velocity;
                if Approach::new(place - own, closing).tcpa < SOON {
                    break;
                }
            }
            target.ordered_speed += KNOT;
        }
        target.settle();
    }
    world.targets.push(target);
    Selection::Target(count - 1)
}

/// Adds a ship like another one, half a mile to the east.
fn duplicate(world: &mut World, index: usize) -> Selection {
    let count = world.targets.len() + 1;
    let model = &world.targets[index];
    let place = model.position() + Vec2::new(0.5 * NM, 0.0);
    let (plan, speed) = (model.plan.clone(), model.ordered_speed);
    let mut target = Target::new(format!("Navire {count}"), model.kind, place, plan, speed)
        .with_conduct(model.conduct);
    if model.ais.is_some() {
        target = target.with_ais(Identity::imaginary(free_number(&world.targets)));
    }
    target.set_condition(model.condition());
    target.settle();
    world.targets.push(target);
    Selection::Target(count - 1)
}

fn add_point(target: &mut Target, place: Vec2, is_new: bool) {
    if let Plan::Route(points) = &mut target.plan {
        points.push_back(place);
    } else {
        target.plan = Plan::Route(VecDeque::from([place]));
    }
    if is_new {
        target.settle();
    }
}

/// What is under the pointer, the selection first.
fn find(world: &World, selection: Selection, view: &View, at: Pos2) -> Option<Grab> {
    let near = |place: Vec2| {
        let distance = view.to_screen(place).distance(at);
        (distance < REACH).then_some(distance)
    };
    if let Selection::Target(i) = selection
        && let Some(target) = world.targets.get(i)
        && let Plan::Route(points) = &target.plan
        && let Some(number) = points.iter().position(|&point| near(point).is_some())
    {
        return Some(Grab::Point(i, number));
    }
    let own = (Selection::Own, world.own.position());
    let targets = world.targets.iter().enumerate();
    let targets = targets.map(|(i, t)| (Selection::Target(i), t.position()));
    let ship = std::iter::once(own)
        .chain(targets)
        .filter_map(|(what, place)| near(place).map(|distance| (what, distance)))
        .min_by(|a, b| a.1.total_cmp(&b.1));
    if let Some((what, _)) = ship {
        return Some(Grab::Object(what));
    }
    let place = view.to_sea(at);
    let is_inside = |s: &sim::Shower| (s.position - place).length() < s.radius;
    let shower = world.showers.iter().position(is_inside)?;
    Some(Grab::Object(Selection::Shower(shower)))
}

/// Distance between rings, for about three of them on the chart.
fn ring_step(range: f64) -> f64 {
    [0.25, 0.5, 1.0, 2.0, 3.0, 6.0, 12.0]
        .into_iter()
        .find(|step| range / step < 4.0)
        .unwrap_or(24.0)
}
