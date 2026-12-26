//! Looks at the strait on every screen.

use egui_kittest::kittest::Queryable;
use sim::geo::{LatLon, NM};
use sim::{AreaKind, EngineOrder, MarkKind, OwnShip, ShipModel, Vec2, World};

use crate::exercise::library;
use crate::simulator::{Screen, Simulator};
use crate::testing::{harness, screenshot};

fn at(lat: f64, lon: f64, heading: f64, screen: Screen) -> Simulator {
    let area = AreaKind::DoverStrait.area();
    let place = area.frame.to_local(LatLon { lat, lon });
    let own = OwnShip::new(
        ShipModel::Container,
        place,
        heading.to_radians(),
        EngineOrder::HalfAhead,
    );
    let mut state = Simulator {
        screen,
        world: World::within(area, own),
        ..Simulator::default()
    };
    state.radar.settings.transmitting = true;
    state
}

#[test]
fn the_coast_shows_on_the_radar() {
    for (name, lat, lon, heading, wider) in [
        ("dover_radar", 51.02, 1.48, 40.0, 1),
        ("calais_radar", 51.02, 1.78, 100.0, 0),
    ] {
        let mut h = harness(at(lat, lon, heading, Screen::Radar));
        let settings = &mut h.state_mut().radar.settings;
        settings.set_range_index(settings.range_index() + wider);
        h.run();
        screenshot(&mut h, name);
    }
}

#[test]
fn the_instructor_sees_the_land_and_the_lanes() {
    let mut h = harness(at(50.98, 1.48, 40.0, Screen::Instructor));
    h.run();
    screenshot(&mut h, "dover_chart");
}

#[test]
fn the_coast_is_seen_from_the_bridge() {
    for (name, lat, lon, heading) in [
        ("cliffs", 51.10, 1.40, 330.0),
        ("gris_nez", 50.90, 1.50, 115.0),
        ("calais", 50.99, 1.79, 130.0),
        ("far", 51.0, 1.45, 330.0),
    ] {
        let mut h = harness(at(lat, lon, heading, Screen::Outside));
        h.state_mut().world.environment.visibility = 20.0 * NM;
        h.run();
        screenshot(&mut h, &format!("view_{name}"));
    }
}

#[test]
fn running_aground_stops_the_exercise() {
    let mut h = harness(at(50.8690, 1.5650, 90.0, Screen::Bridge));
    let mut minutes = 0;
    while !h.state().paused {
        assert!(minutes < 10, "still afloat");
        for _ in 0..240 {
            h.state_mut().advance(0.25);
        }
        minutes += 1;
    }
    h.run();
    h.get_by_label("Échouement");
    screenshot(&mut h, "aground");
    h.get_by_label("Continuer quand même").click();
    h.run();
    assert!(h.query_by_label("Échouement").is_none());
}

#[test]
fn marks_are_recognised_by_day_and_by_night() {
    for (i, kind) in MarkKind::ALL.into_iter().enumerate() {
        let mut state = at(51.0, 1.5, 0.0, Screen::Outside);
        let area = state.world.area.expect("the strait");
        let mark = area
            .marks
            .iter()
            .find(|m| m.kind == kind && m.light.is_some());
        let mark = mark.expect("one of each kind");
        let distance = if mark.kind.floats() { 900.0 } else { 1500.0 };
        state
            .world
            .own
            .place(mark.position - Vec2::new(0.0, distance));
        state.outside.look_closer();
        let mut h = harness(state);
        h.run();
        screenshot(&mut h, &format!("mark_{i:02}"));
    }
}

#[test]
fn lights_of_the_strait_flash_at_night() {
    let mut state = at(50.98, 1.68, 40.0, Screen::Outside);
    state.world.start_time = 23.0 * 3600.0;
    state.world.environment.visibility = 12.0 * NM;
    let mut h = harness(state);
    let mut bright = Vec::new();
    for i in 0..6 {
        h.state_mut().world.advance(0.7);
        h.run();
        screenshot(&mut h, &format!("night_{i}"));
        let image = h.render().expect("the view can be drawn");
        let sky = image
            .enumerate_pixels()
            .filter(|(_, y, _)| (200..900).contains(y));
        bright.push(
            sky.filter(|(_, _, p)| p.0[..3].iter().max() > Some(&140))
                .count(),
        );
    }
    let (least, most) = (bright.iter().min(), bright.iter().max());
    assert!(least < most, "nothing flashes: {bright:?}");
}

#[test]
fn the_strait_is_busy() {
    for (i, name, screen, minutes) in [
        (11, "strait_bridge", Screen::Bridge, 1),
        (12, "strait_night", Screen::Outside, 1),
        (13, "strait_radar", Screen::Radar, 1),
        (16, "strait_chart", Screen::Instructor, 0),
    ] {
        let exercise = library::READY[i](ShipModel::Container);
        let mut state = Simulator {
            screen,
            world: exercise.world.clone(),
            exercise,
            ..Simulator::default()
        };
        state.radar.settings.transmitting = true;
        let mut h = harness(state);
        for _ in 0..minutes * 240 {
            h.state_mut().advance(0.25);
        }
        h.run();
        screenshot(&mut h, name);
        assert!(h.state().world.targets.len() > 12);
    }
}

#[test]
fn the_varne_can_be_found_at_night() {
    let exercise = library::READY[12](ShipModel::Container);
    let mut state = Simulator {
        screen: Screen::Outside,
        world: exercise.world.clone(),
        exercise,
        ..Simulator::default()
    };
    state.outside.look_closer();
    let mut h = harness(state);
    let mut red = Vec::new();
    for i in 0..12 {
        h.state_mut().world.advance(0.5);
        h.run();
        let image = h.render().expect("the view can be drawn");
        let count = image.enumerate_pixels().filter(|(_, y, p)| {
            (200..1100).contains(y) && p.0[0] > 110 && p.0[1] < 90 && p.0[2] < 90
        });
        red.push(count.count());
        if red[i] > red[..i].iter().copied().max().unwrap_or(0) {
            screenshot(&mut h, "varne");
        }
    }
    let (least, most) = (red.iter().min(), red.iter().max());
    assert!(least < most, "no red flash: {red:?}");
}
