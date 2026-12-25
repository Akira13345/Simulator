use eframe::egui::accesskit::Role;
use eframe::egui::{Event, Modifiers, PointerButton, Pos2, vec2};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use sim::geo::{KNOT, NM};
use sim::{Condition, Conduct, Plan, ShipModel, Vec2};

use super::Selection;
use crate::simulator::{Screen, Simulator};
use crate::testing::{harness, screenshot};

type Test = Harness<'static, Simulator>;

fn instructor() -> Test {
    let mut h = harness(Simulator {
        screen: Screen::Instructor,
        paused: true,
        ..Simulator::default()
    });
    h.set_size(vec2(1470.0, 890.0));
    h.run();
    h
}

fn click(h: &mut Test, label: &str) {
    // The list comes first, then the title of what was picked in it.
    let first = h.get_all_by_label(label).next();
    first.expect("it is on the screen").click();
    h.run();
}

/// Place of a point of the sea on the screen, when own ship is followed.
fn on_chart(h: &Test, east: f64, north: f64) -> Pos2 {
    // The left and right panels, the tools and the table surround the chart.
    let left = h.get_by_label("Suivre mon navire").rect().left() - 8.0;
    let top = h.get_by_label("Suivre mon navire").rect().bottom() + 4.0;
    // The first tab, not the title of the first column.
    let names = h.get_all_by_label("Navire").map(|n| n.rect().left());
    let right = names.fold(0.0, f32::max) - 8.0;
    let bottom = h.get_by_label("Au plus près").rect().top() - 5.0;
    let centre = Pos2::new((left + right) / 2.0, (top + bottom) / 2.0);
    let scale = (right - left).min(bottom - top) / 2.0 / 7.0;
    centre + vec2(east as f32, -north as f32) * scale
}

fn drag(h: &mut Test, from: Pos2, to: Pos2) {
    h.hover_at(from);
    h.run();
    h.drag_at(from);
    h.run();
    for part in 1..=4 {
        h.hover_at(from + (to - from) * part as f32 / 4.0);
        h.run();
    }
    h.drop_at(to);
    h.run();
}

fn press(h: &mut Test, pos: Pos2, button: PointerButton) {
    for pressed in [true, false] {
        h.event(Event::PointerButton {
            pos,
            button,
            pressed,
            modifiers: Modifiers::NONE,
        });
        h.run();
    }
}

fn miles(h: &Test, target: usize) -> (f64, f64) {
    let world = &h.state().world;
    let offset = world.targets[target].position() - world.own.position();
    (offset.x / NM, offset.y / NM)
}

#[test]
fn an_exercise_starts_on_the_bridge() {
    let mut h = instructor();
    screenshot(&mut h, "instructor");
    click(&mut h, "Règle 15 : croisement par tribord");
    click(&mut h, "Commencer");
    let s = h.state();
    assert_eq!(s.screen, Screen::Bridge);
    assert!(!s.paused && s.radar.settings.transmitting);
    assert_eq!(s.world.targets[0].name, "Traversier");
    let approach = s.world.approach(&s.world.targets[0]);
    assert!(approach.cpa < 0.1 * NM && approach.tcpa < 780.0);
    click(&mut h, "Exercice");
    screenshot(&mut h, "exercise_window");
    click(&mut h, "Corrigé");
    for _ in 0..110 {
        h.state_mut().world.advance(20.0);
    }
    h.run();
    screenshot(&mut h, "debrief");
    let closest = h.state().world.targets[0].closest().unwrap().0;
    assert!(closest < NM);
    assert!(h.query_by_label("trop près").is_some());
}

#[test]
fn changes_made_before_the_start_are_kept() {
    let mut h = instructor();
    click(&mut h, "Règle 14 : routes opposées");
    click(&mut h, "Préparer");
    assert!(h.state().paused);
    assert_eq!(h.state().screen, Screen::Instructor);
    h.state_mut().world.environment.visibility = 2.0 * NM;
    h.run();
    click(&mut h, "Reprendre");
    h.state_mut().advance(0.2);
    h.state_mut().world.environment.visibility = 9.0 * NM;
    click(&mut h, "Recommencer");
    let world = &h.state().world;
    assert_eq!(world.time(), 0.0);
    assert_eq!(world.environment.visibility, 2.0 * NM);
    assert_eq!(world.targets.len(), 1);
}

#[test]
fn another_ship_meets_the_same_danger() {
    let mut h = instructor();
    click(&mut h, "Règle 14 : routes opposées");
    click(&mut h, "Commencer");
    h.state_mut().restart(ShipModel::Bulk);
    let world = &h.state().world;
    assert_eq!(world.own.model(), ShipModel::Bulk);
    assert!(world.approach(&world.targets[0]).cpa < 0.2 * NM);
    // Once changed by the instructor, the ships stay where they are.
    h.state_mut().world.targets[0].place(Vec2::new(NM, NM));
    h.state_mut().restart(ShipModel::Ferry);
    let world = &h.state().world;
    assert_eq!(world.own.model(), ShipModel::Ferry);
    assert_eq!(world.targets[0].position(), Vec2::new(NM, NM));
}

#[test]
fn ships_are_moved_with_the_mouse() {
    let mut h = instructor();
    let (east, north) = miles(&h, 1);
    let from = on_chart(&h, east, north);
    let to = on_chart(&h, -3.0, -2.0);
    drag(&mut h, from, to);
    let (east, north) = miles(&h, 1);
    assert!((east + 3.0).abs() < 0.2, "{east}");
    assert!((north + 2.0).abs() < 0.2, "{north}");
    assert_eq!(h.state().instructor.selection, Selection::Target(1));
    // Nothing else has moved.
    assert_eq!(h.state().world.own.position(), Vec2::ZERO);
}

#[test]
fn a_ship_is_added_on_a_collision_course() {
    let mut h = instructor();
    let before = h.state().world.targets.len();
    let at = on_chart(&h, 3.0, -1.5);
    h.hover_at(at);
    h.run();
    press(&mut h, at, PointerButton::Secondary);
    screenshot(&mut h, "instructor_menu");
    click(&mut h, "Ajouter un navire en route de collision");
    let world = &h.state().world;
    assert_eq!(world.targets.len(), before + 1);
    let approach = world.approach(world.targets.last().unwrap());
    assert!(approach.cpa < 0.05 * NM, "{}", approach.cpa);
    assert!((0.0..1300.0).contains(&approach.tcpa), "{}", approach.tcpa);
    screenshot(&mut h, "instructor_target");
    click(&mut h, "Supprimer ce navire");
    assert_eq!(h.state().world.targets.len(), before);
}

#[test]
fn a_target_is_changed_during_the_exercise() {
    let mut h = instructor();
    click(&mut h, "Traversier");
    h.state_mut().paused = false;
    h.state_mut().advance(0.2);
    h.get_by_role_and_label(Role::CheckBox, "Respecte les règles de barre")
        .click();
    h.run();
    assert_eq!(h.state().world.targets[1].conduct, Conduct::Rules);
    h.get_by_role_and_label(Role::CheckBox, "Transpondeur AIS")
        .click();
    h.run();
    assert_eq!(h.state().world.targets[1].ais, None);
    h.get_by_value("Au moteur").click();
    h.run();
    click(&mut h, "Au mouillage");
    let target = &h.state().world.targets[1];
    assert_eq!(target.condition(), Condition::AtAnchor);
    assert_eq!(target.speed(), 0.0);
}

#[test]
fn a_route_is_drawn_on_the_chart() {
    let mut h = instructor();
    click(&mut h, "Opposé");
    click(&mut h, "Tracer une route");
    for (east, north) in [(2.0, 5.0), (3.0, 1.0)] {
        let at = on_chart(&h, east, north);
        h.hover_at(at);
        h.run();
        press(&mut h, at, PointerButton::Primary);
    }
    click(&mut h, "Terminer");
    screenshot(&mut h, "instructor_route");
    let Plan::Route(points) = &h.state().world.targets[0].plan else {
        panic!("the target follows a route");
    };
    assert_eq!(points.len(), 2);
    assert!((points[1].x / NM - 3.0).abs() < 0.2);
    let from = on_chart(&h, 3.0, 1.0);
    let to = on_chart(&h, 4.0, 2.0);
    drag(&mut h, from, to);
    let Plan::Route(points) = &h.state().world.targets[0].plan else {
        panic!("the target still follows a route");
    };
    assert!((points[1].x / NM - 4.0).abs() < 0.2, "the point has moved");
}

#[test]
fn weather_and_faults_have_their_tabs() {
    let mut h = instructor();
    click(&mut h, "Météo");
    screenshot(&mut h, "instructor_weather");
    let showers = h.state().world.showers.len();
    click(&mut h, "Ajouter une averse");
    assert_eq!(h.state().world.showers.len(), showers + 1);
    click(&mut h, "Pannes");
    click(&mut h, "Machine arrêtée");
    click(&mut h, "Interférences");
    screenshot(&mut h, "instructor_faults");
    let faults = h.state().world.own.faults;
    assert!(faults.engine && faults.interference && !faults.arpa);
    click(&mut h, "Tout réparer");
    assert_eq!(h.state().world.own.faults, sim::Faults::default());
}

#[test]
fn an_exercise_is_saved_loaded_and_deleted() {
    let mut h = instructor();
    h.state_mut().world.targets.truncate(1);
    h.state_mut().world.targets[0].ordered_speed = 7.0 * KNOT;
    h.state_mut().world.targets[0].settle();
    let name = "Essai 1";
    h.get_by_role(Role::TextInput).focus();
    h.run();
    h.get_by_role(Role::TextInput).type_text(name);
    h.run();
    click(&mut h, "Enregistrer");
    assert!(h.query_by_label("Mes exercices").is_some());
    screenshot(&mut h, "instructor_saved");

    // The list shows the name, and so does the preview.
    click(&mut h, "Règle 14 : routes opposées");
    click(&mut h, "Préparer");
    click(&mut h, name);
    click(&mut h, "Préparer");
    let targets = &h.state().world.targets;
    assert_eq!(targets.len(), 1);
    assert!((targets[0].speed() - 7.0 * KNOT).abs() < 1e-3);

    click(&mut h, "Supprimer cet exercice");
    click(&mut h, "Oui");
    assert!(h.query_by_label("Mes exercices").is_none());
}

#[test]
fn a_collision_stops_the_exercise() {
    let mut h = harness(Simulator::default());
    h.state_mut().world.targets[0].place(Vec2::new(0.0, 400.0));
    for _ in 0..400 {
        h.state_mut().advance(0.25);
    }
    h.run();
    screenshot(&mut h, "collision");
    assert!(h.state().paused);
    click(&mut h, "Recommencer l'exercice");
    assert!(!h.state().paused);
    assert!(h.state().world.collision().is_none());
    assert!(h.query_by_label("Recommencer l'exercice").is_none());
}

#[test]
fn radar_faults_are_seen_on_the_radar() {
    for (name, faults) in [
        (
            "fault_interference",
            sim::Faults {
                interference: true,
                ..Default::default()
            },
        ),
        (
            "fault_noise",
            sim::Faults {
                noise: true,
                ..Default::default()
            },
        ),
    ] {
        let mut simulator = Simulator {
            screen: Screen::Radar,
            ..Simulator::default()
        };
        simulator.world.own.faults = faults;
        simulator.radar.settings.transmitting = true;
        let mut h = harness(simulator);
        h.run();
        screenshot(&mut h, name);
    }
}

#[test]
fn the_lights_of_the_night_exercise_can_be_told_apart() {
    let mut h = instructor();
    click(&mut h, "Règle 18 de nuit : reconnaître les feux");
    click(&mut h, "Commencer");
    h.state_mut().screen = Screen::Outside;
    let conditions: Vec<_> = h
        .state()
        .world
        .targets
        .iter()
        .map(|t| t.condition())
        .collect();
    assert_eq!(conditions[0], Condition::NotUnderCommand);
    assert_eq!(conditions[1], Condition::RestrictedManoeuvrability);
    assert_eq!(conditions[2], Condition::Towing { long: true });
    for i in 0..3 {
        let s = h.state_mut();
        let bearing = (s.world.targets[i].position() - s.world.own.position()).bearing();
        s.outside.camera.face(bearing);
        s.outside.camera.take_binoculars(true);
        s.outside.camera.change_zoom(4.0);
        h.run();
        screenshot(&mut h, &format!("night_lights_{i}"));
    }
}
