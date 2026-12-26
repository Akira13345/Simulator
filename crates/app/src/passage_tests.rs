//! The passage from A to B, played on the screens.

use eframe::egui::accesskit::Role;
use eframe::egui::{Event, Modifiers, PointerButton, vec2};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use sim::geo::NM;
use sim::{Conduct, ShipModel, Vec2};

use crate::exercise::file;
use crate::exercise::library::READY;
use crate::simulator::{Screen, Simulator};
use crate::testing::{harness, harness_with, screenshot};

const TITLE: &str = "Traversée : de Calais à Douvres";
const SEA: &str = "Carte de l'instructeur";

fn passage(screen: Screen) -> Simulator {
    let ready = READY
        .into_iter()
        .find(|make| make(ShipModel::Ferry).title == TITLE);
    let exercise = ready.expect("it is in the list")(ShipModel::Ferry);
    let mut sim = Simulator {
        screen,
        world: exercise.world.clone(),
        exercise,
        ..Simulator::default()
    };
    sim.radar.settings.transmitting = true;
    sim
}

fn click(h: &mut Harness<'static, Simulator>, name: &str) {
    let first = h.get_all_by_label(name).next();
    first.expect("it is on the screen").click();
    h.run();
}

fn wait(h: &mut Harness<'static, Simulator>, minutes: u32) {
    for _ in 0..minutes * 240 {
        h.state_mut().advance(0.25);
    }
    h.run();
}

#[test]
fn the_others_follow_the_rules_or_not_as_chosen() {
    let mut h = harness(Simulator {
        screen: Screen::Instructor,
        paused: true,
        ..Simulator::default()
    });
    h.set_size(vec2(1470.0, 890.0));
    h.run();
    assert!(h.query_by_label("Respectent le RIPAM").is_none());
    h.get_all_by_label(TITLE)
        .next()
        .expect("listed")
        .scroll_to_me();
    h.run();
    click(&mut h, TITLE);
    click(&mut h, "Ne respectent pas le RIPAM");
    screenshot(&mut h, "passage_choice");
    click(&mut h, "Commencer");
    let s = h.state();
    assert_eq!(s.screen, Screen::Bridge);
    let targets = &s.world.targets;
    assert!(targets.iter().all(|t| t.conduct == Conduct::Careless));
    // Another ship keeps the choice.
    h.state_mut().restart(ShipModel::Tug);
    assert!(!h.state().exercise.is_lawful());
    h.state_mut().screen = Screen::Instructor;
    h.run();
    click(&mut h, "Respectent le RIPAM");
    click(&mut h, "Commencer");
    let targets = &h.state().world.targets;
    assert!(targets.iter().all(|t| t.conduct == Conduct::Rules));
}

#[test]
fn the_chart_is_beside_the_view_during_a_passage() {
    let mut h = harness(passage(Screen::Bridge));
    h.set_size(vec2(1470.0, 890.0));
    wait(&mut h, 2);
    screenshot(&mut h, "passage_bridge");
    let border = h.get_by_label("Chart border").rect();
    assert!(h.get_by_label("Whole route").rect().left() > border.left());
    // With the view on another monitor, the chart takes its place.
    h.state_mut().second.screen = Some(Screen::Outside);
    h.run();
    assert!(h.query_by_label("Chart border").is_none());
    let mut sim = std::mem::take(h.state_mut());
    sim.second.screen = Some(Screen::Outside);
    let mut h = harness_with(sim, Simulator::ui);
    h.set_size(vec2(1470.0, 890.0));
    h.run();
    h.get_by_label("Whole route").click();
    h.run();
    screenshot(&mut h, "passage_two_windows");
    // Without a route, the bridge is as before.
    let h = harness(Simulator::default());
    assert!(h.query_by_label("Chart border").is_none());
}

#[test]
fn the_chart_shows_ships_and_the_route() {
    let mut h = harness(passage(Screen::Chart));
    h.run();
    wait(&mut h, 1);
    click(&mut h, "Zoom out");
    // The ship nearest to own ship among those with a transponder.
    let chart = h.get_by_label("Chart").rect();
    let centre = chart.center();
    let world = &h.state().world;
    let own = world.own.position();
    let offset = |t: &sim::Target| t.position() - own;
    let ships = world.targets.iter().filter(|t| t.ais.is_some());
    let near = ships.min_by(|a, b| offset(a).length().total_cmp(&offset(b).length()));
    let away: Vec2 = offset(near.expect("ships"));
    let least = f64::from(chart.width().min(chart.height()));
    let scale = least / 2.0 / (4.5 * NM);
    let at = centre + vec2((away.x * scale) as f32, (-away.y * scale) as f32);
    h.hover_at(at);
    h.drag_at(at);
    h.run();
    h.drop_at(at);
    h.run();
    screenshot(&mut h, "passage_chosen");
    assert!(h.state().ecdis.has_chosen());
    click(&mut h, "Whole route");
    screenshot(&mut h, "passage_chart");
    // At night the chart must not dazzle, and without AIS it is empty.
    h.state_mut().world.start_time = 1.0 * 3600.0;
    h.state_mut().world.own.faults.ais = true;
    h.run();
    screenshot(&mut h, "passage_night");
    assert!(!h.state().ecdis.has_chosen());
}

#[test]
fn the_arrival_is_announced_once() {
    let mut h = harness(passage(Screen::Bridge));
    wait(&mut h, 1);
    let world = &mut h.state_mut().world;
    let route = world.route.as_ref().expect("a route");
    let places: Vec<Vec2> = route.points().iter().map(|p| p.place).collect();
    for place in places {
        h.state_mut().world.own.place(place);
        h.state_mut().advance(0.2);
    }
    assert!(h.state().paused);
    h.run();
    h.get_by_label("Arrivée");
    screenshot(&mut h, "passage_arrival");
    click(&mut h, "Continuer");
    assert!(h.query_by_label("Arrivée").is_none());
    wait(&mut h, 1);
    assert!(!h.state().paused);
}

/// Time taken by a picture of the bridge, and by a second of the simulation:
/// `cargo test --release -p simulator passage_cost -- --ignored --nocapture`.
#[test]
#[ignore = "measures the computer, not the code"]
fn passage_cost() {
    let mut names = ["at sea", "passage"].into_iter();
    for sim in [Simulator::default(), passage(Screen::Bridge)] {
        let mut h = harness(sim);
        h.set_size(vec2(1470.0, 890.0));
        h.run();
        let mut best = f64::MAX;
        for _ in 0..5 {
            let start = std::time::Instant::now();
            for _ in 0..30 {
                h.step();
                h.render().expect("the bridge can be drawn");
            }
            best = best.min(start.elapsed().as_secs_f64() * 1000.0 / 30.0);
        }
        let start = std::time::Instant::now();
        h.state_mut().world.advance(20.0);
        let second = start.elapsed().as_secs_f64() * 1000.0 / 20.0;
        let name = names.next().unwrap_or_default();
        println!("{name}: picture {best:.1} ms, second of simulation {second:.2} ms");
    }
}

/// Clicks a place of the chart, given in points from its centre.
fn press(h: &mut Harness<'static, Simulator>, chart: &str, button: PointerButton, away: Vec2) {
    let at = h.get_by_label(chart).rect().center() + vec2(away.x as f32, away.y as f32);
    h.hover_at(at);
    h.run();
    for pressed in [true, false] {
        h.event(Event::PointerButton {
            pos: at,
            button,
            pressed,
            modifiers: Modifiers::NONE,
        });
        h.run();
    }
}

fn names(h: &Harness<'static, Simulator>) -> Vec<String> {
    let route = h.state().world.route.iter();
    route
        .flat_map(|r| r.points().iter().map(|p| p.name.clone()))
        .collect()
}

#[test]
fn the_route_is_drawn_on_the_chart() {
    let mut sim = passage(Screen::Chart);
    sim.world.route = None;
    sim.world.targets.clear();
    let mut h = harness(sim);
    h.run();
    click(&mut h, "Zoom out");
    click(&mut h, "Edit route");
    for (x, y) in [(-150.0, 30.0), (-150.0, -150.0), (100.0, -150.0)] {
        press(&mut h, "Chart", PointerButton::Primary, Vec2::new(x, y));
    }
    assert_eq!(names(&h), ["WP 1", "WP 2", "WP 3", "WP 4"]);
    // On the leg from the second to the third.
    let middle = Vec2::new(-150.0, -60.0);
    press(&mut h, "Chart", PointerButton::Primary, middle);
    assert_eq!(names(&h), ["WP 1", "WP 2", "WP 5", "WP 3", "WP 4"]);
    // It is dragged aside, and the chart stays.
    let at = |h: &Harness<'static, Simulator>, x: f32| {
        h.get_by_label("Chart").rect().center() + vec2(x, -60.0)
    };
    let before = h.state().world.route.clone().expect("a route").points()[2].place;
    let (from, to) = (at(&h, -150.0), at(&h, -50.0));
    h.drag_at(from);
    h.run();
    h.hover_at(to);
    h.run();
    h.drop_at(to);
    h.run();
    let after = h.state().world.route.clone().expect("a route").points()[2].place;
    assert!(after.x - before.x > 0.5 * NM, "{before:?} {after:?}");
    screenshot(&mut h, "route_planning");
    h.get_by_label("Check: no land");
    // A leg across France is refused by the check.
    press(
        &mut h,
        "Chart",
        PointerButton::Primary,
        Vec2::new(250.0, 250.0),
    );
    screenshot(&mut h, "route_land");
    h.get_by_label("Check: land near leg to WP 6");
    press(
        &mut h,
        "Chart",
        PointerButton::Secondary,
        Vec2::new(250.0, 250.0),
    );
    assert_eq!(names(&h), ["WP 1", "WP 2", "WP 5", "WP 3", "WP 4"]);
    click(&mut h, "Done");
    press(
        &mut h,
        "Chart",
        PointerButton::Primary,
        Vec2::new(200.0, 0.0),
    );
    assert_eq!(names(&h).len(), 5, "no longer planning");
    // It is part of the exercise, and shown on the bridge.
    h.state_mut().restart(ShipModel::Ferry);
    assert_eq!(names(&h).len(), 5);
    click(&mut h, "Passerelle");
    h.get_by_label("Chart border");
    click(&mut h, "Edit route");
    click(&mut h, "Clear route");
    assert!(h.query_by_label("Chart border").is_none());
}

#[test]
fn an_exercise_is_made_from_an_empty_chart() {
    let mut h = harness(Simulator {
        screen: Screen::Instructor,
        paused: true,
        ..Simulator::default()
    });
    h.set_size(vec2(1470.0, 890.0));
    h.run();
    click(&mut h, "Nouvel exercice");
    click(&mut h, "Pas-de-Calais");
    click(&mut h, "Préparer");
    assert!(h.state().world.targets.is_empty());
    assert!(h.state().world.area.is_some());
    // A ship, then the same again.
    let ship = Vec2::new(0.0, -200.0);
    press(&mut h, SEA, PointerButton::Secondary, ship);
    click(&mut h, "Ajouter un navire ici");
    press(&mut h, SEA, PointerButton::Secondary, ship);
    click(&mut h, "Dupliquer");
    let targets = &h.state().world.targets;
    assert_eq!(targets.len(), 2);
    let mmsi = |i: usize| targets[i].ais.as_ref().map(|a| a.mmsi);
    assert_ne!(mmsi(0), mmsi(1));
    // The route of own ship.
    let own = Vec2::new(0.0, 0.0);
    press(&mut h, SEA, PointerButton::Primary, own);
    click(&mut h, "Tracer ma route");
    press(&mut h, SEA, PointerButton::Primary, Vec2::new(90.0, -110.0));
    press(&mut h, SEA, PointerButton::Primary, Vec2::new(90.0, -240.0));
    click(&mut h, "Terminer");
    assert_eq!(names(&h), ["WP 1", "WP 2", "WP 3"]);
    // What is told to the officer.
    click(&mut h, "Consigne");
    h.get_by_role_and_label(Role::MultilineTextInput, "Consigne")
        .focus();
    h.run();
    h.get_by_role_and_label(Role::MultilineTextInput, "Consigne")
        .type_text("Rejoindre le nord");
    h.run();
    click(&mut h, "Aucun ne s'écarte de moi");
    screenshot(&mut h, "exercise_made");
    let s = h.state();
    assert_eq!(s.exercise.briefing, "Rejoindre le nord");
    let targets = &s.world.targets;
    assert!(targets.iter().all(|t| t.conduct == Conduct::Careless));
    // It can be written and read again.
    h.state_mut().restart(ShipModel::Container);
    let text = file::write(&h.state().exercise);
    let read = file::read(&text).expect("it can be read");
    assert_eq!(read.briefing, "Rejoindre le nord");
    assert_eq!(read.world.targets.len(), 2);
    let count = read.world.route.expect("a route").points().len();
    assert_eq!(count, 3);
}
