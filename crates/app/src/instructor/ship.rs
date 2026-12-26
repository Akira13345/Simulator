//! Properties of the ship selected.

use std::fmt::Debug;

use eframe::egui::{ComboBox, DragValue, Grid, Id, TextEdit, Ui};
use sim::ais::Identity;
use sim::geo::{KNOT, NM};
use sim::{
    Condition, Conduct, EngineOrder, OwnShip, Plan, SteeringMode, Target, Vec2, VesselKind, World,
};

use super::model_name;
use crate::format;

pub fn kind_name(kind: VesselKind) -> &'static str {
    match kind {
        VesselKind::Container => "Porte-conteneurs",
        VesselKind::Bulk => "Vraquier",
        VesselKind::Tanker => "Pétrolier",
        VesselKind::Ferry => "Ferry",
        VesselKind::Fishing => "Pêcheur",
        VesselKind::Sailing => "Voilier",
        VesselKind::Tug => "Remorqueur",
        VesselKind::Coaster => "Caboteur",
        VesselKind::Vlcc => "Pétrolier géant",
        VesselKind::Gas => "Méthanier",
        VesselKind::Cruise => "Paquebot",
        VesselKind::CarCarrier => "Roulier",
        VesselKind::Supply => "Ravitailleur",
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

fn engine_name(order: EngineOrder) -> &'static str {
    match order {
        EngineOrder::FullAstern => "Arrière toute",
        EngineOrder::HalfAstern => "Arrière demie",
        EngineOrder::SlowAstern => "Arrière lente",
        EngineOrder::DeadSlowAstern => "Arrière très lente",
        EngineOrder::Stop => "Stop",
        EngineOrder::DeadSlowAhead => "Avant très lente",
        EngineOrder::SlowAhead => "Avant lente",
        EngineOrder::HalfAhead => "Avant demie",
        EngineOrder::FullAhead => "Avant toute",
    }
}

/// List to choose from; returns whether the choice changed.
fn choose<T: Copy + PartialEq + Debug>(
    ui: &mut Ui,
    label: &str,
    value: &mut T,
    all: &[T],
    name: fn(T) -> &'static str,
) -> bool {
    let before = *value;
    let title = ui.label(label);
    ComboBox::from_id_salt(label)
        .width(170.0)
        .height(420.0)
        .selected_text(name(before))
        .show_ui(ui, |ui| {
            for &item in all {
                ui.selectable_value(value, item, name(item));
            }
        })
        .response
        .labelled_by(title.id);
    ui.end_row();
    *value != before
}

/// Heading that can be dragged round and round.
fn heading(ui: &mut Ui, title: Id, radians: f64) -> Option<f64> {
    let mut degrees = (radians.to_degrees() * 10.0).round() / 10.0;
    let field = DragValue::new(&mut degrees)
        .speed(0.5)
        .max_decimals(1)
        .suffix("°");
    let changed = ui.add(field).labelled_by(title).changed();
    changed.then(|| sim::geo::wrap_tau(degrees.to_radians()))
}

pub fn own(world: &mut World, ui: &mut Ui) {
    ui.strong("Votre navire");
    ui.label(model_name(world.own.model()));
    ui.add_space(4.0);
    let own = &world.own;
    if world.time() > 0.0 {
        ui.label(format!(
            "Cap {}, {}",
            format::bearing(own.heading()),
            format::knots(own.speed_through_water())
        ));
        ui.weak("Le cap et l'allure de départ se règlent avant de lancer l'exercice.");
        return;
    }
    let mut start = (own.heading(), own.engine);
    let mut changed = false;
    Grid::new("own").num_columns(2).show(ui, |ui| {
        let title = ui.label("Cap").id;
        if let Some(chosen) = heading(ui, title, start.0) {
            start.0 = chosen;
            changed = true;
        }
        ui.end_row();
        changed |= choose(ui, "Allure", &mut start.1, &EngineOrder::ALL, engine_name);
    });
    if changed {
        let mut ship = OwnShip::new(own.model(), own.position(), start.0, start.1);
        ship.signals = own.signals.clone();
        ship.faults = own.faults;
        if matches!(own.steering, SteeringMode::Autopilot { .. }) {
            ship.steering = SteeringMode::Autopilot { heading: start.0 };
        }
        world.own = ship;
    }
    ui.add_space(4.0);
    ui.weak("Glisser le navire sur la carte pour le déplacer.");
}

/// Shows and changes a target; returns whether to remove her.
pub fn target(world: &mut World, index: usize, ui: &mut Ui) -> bool {
    let is_before_start = world.time() == 0.0;
    let own_position = world.own.position();
    let own_velocity = world.own.water_velocity();
    let number = free_number(&world.targets);
    let target = &mut world.targets[index];
    let mut changed = false;

    ui.push_id(index, |ui| {
        Grid::new("target").num_columns(2).show(ui, |ui| {
            let title = ui.label("Nom").id;
            let name = TextEdit::singleline(&mut target.name).char_limit(30);
            ui.add(name).labelled_by(title);
            ui.end_row();
            let mut kind = target.kind;
            if choose(ui, "Type", &mut kind, &VesselKind::ALL, kind_name) {
                target.kind = kind;
                target.set_condition(Condition::usual(kind));
                changed = true;
            }
            let mut condition = target.condition();
            if choose(ui, "État", &mut condition, &Condition::ALL, condition_name) {
                target.set_condition(condition);
                changed = true;
            }
            let title = ui.label("Cap").id;
            if let Plan::Heading(planned) = target.plan {
                if let Some(chosen) = heading(ui, title, planned) {
                    target.plan = Plan::Heading(chosen);
                    changed = true;
                }
            } else {
                ui.label(format::bearing(target.heading()));
            }
            ui.end_row();
            let title = ui.label("Vitesse").id;
            let mut knots = target.ordered_speed / KNOT;
            let speed = DragValue::new(&mut knots)
                .range(0.0..=30.0)
                .speed(0.1)
                .max_decimals(1)
                .suffix(" nd");
            if ui.add(speed).labelled_by(title).changed() {
                target.ordered_speed = knots * KNOT;
                changed = true;
            }
            ui.end_row();

            let offset = target.position() - own_position;
            let mut bearing = offset.bearing();
            let mut miles = offset.length() / NM;
            let title = ui.label("Relèvement").id;
            let turned = heading(ui, title, bearing);
            bearing = turned.unwrap_or(bearing);
            ui.end_row();
            let title = ui.label("Distance").id;
            let range = DragValue::new(&mut miles)
                .range(0.2..=50.0)
                .speed(0.05)
                .max_decimals(2)
                .suffix(" NM");
            if ui.add(range).labelled_by(title).changed() || turned.is_some() {
                target.place(own_position + Vec2::from_bearing(bearing, miles * NM));
                changed = true;
            }
            ui.end_row();
        });
    });

    if let Plan::Route(points) = &target.plan {
        ui.label(format!("Route : {} points", points.len()));
        if ui.button("Effacer la route").clicked() {
            target.plan = Plan::Heading(target.heading());
        }
    }
    let mut obeys = target.conduct == Conduct::Rules;
    let obeys_changed = ui
        .checkbox(&mut obeys, "Respecte les règles de barre")
        .on_hover_text("Sinon, il garde sa route quoi qu'il arrive")
        .changed();
    if obeys_changed {
        target.conduct = if obeys {
            Conduct::Rules
        } else {
            Conduct::Passive
        };
    }
    if target.conduct == Conduct::Careless {
        ui.weak("Il évite les autres navires, mais jamais vous.");
    }
    let mut speaks = target.ais.is_some();
    if ui.checkbox(&mut speaks, "Transpondeur AIS").changed() {
        target.ais = speaks.then(|| {
            let mut identity = Identity::imaginary(number);
            identity.status = target.condition().nav_status();
            identity
        });
    }
    if target.is_avoiding() {
        ui.weak("Il manœuvre pour s'écarter.");
    }

    ui.add_space(6.0);
    let course = target.collision_heading(own_position, own_velocity);
    let button = eframe::egui::Button::new("Mettre en route de collision");
    if ui
        .add_enabled(course.is_some(), button)
        .on_hover_text("Choisit le cap qui mène droit sur vous")
        .on_disabled_hover_text("Il est trop lent pour vous rejoindre d'ici")
        .clicked()
        && let Some(course) = course
    {
        target.plan = Plan::Heading(course);
        changed = true;
    }
    if changed && is_before_start {
        target.settle();
    }
    ui.button("Supprimer ce navire").clicked()
}

/// A number no transponder uses yet.
pub fn free_number(targets: &[Target]) -> u32 {
    let is_free = |number: &u32| {
        let mmsi = Identity::imaginary(*number).mmsi;
        targets
            .iter()
            .all(|t| t.ais.as_ref().is_none_or(|a| a.mmsi != mmsi))
    };
    (1..).find(is_free).unwrap_or(1)
}
