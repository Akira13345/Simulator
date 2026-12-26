//! Looks at the strait on every screen.

use egui_kittest::kittest::Queryable;
use sim::geo::LatLon;
use sim::{AreaKind, EngineOrder, OwnShip, ShipModel, World};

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
        h.state_mut().world.environment.visibility = 20.0 * sim::geo::NM;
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
