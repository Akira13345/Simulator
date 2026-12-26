//! The passage from A to B, played on the screens.

use eframe::egui::vec2;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use sim::geo::NM;
use sim::{Conduct, ShipModel, Vec2};

use crate::exercise::library::READY;
use crate::simulator::{Screen, Simulator};
use crate::testing::{harness, harness_with, screenshot};

const TITLE: &str = "Traversée : de Calais à Douvres";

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
