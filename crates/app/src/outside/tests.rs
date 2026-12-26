use std::f64::consts::FRAC_PI_2;

use eframe::egui::{Key, vec2};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use sim::geo::{KNOT, NM};
use sim::target::Plan;
use sim::{Condition, ShipModel, Target, Vec2, VesselKind};

use crate::simulator::{Screen, Simulator};
use crate::testing::{harness, screenshot};

type Test = Harness<'static, Simulator>;

fn outside(change: impl FnOnce(&mut Simulator)) -> Test {
    let mut simulator = Simulator {
        screen: Screen::Outside,
        ..Simulator::default()
    };
    change(&mut simulator);
    let mut h = harness(simulator);
    h.run();
    h
}

/// Vessel without a name at some distance ahead of own ship.
fn vessel(kind: VesselKind, ahead: f64, aside: f64, heading: f64) -> Target {
    let place = Vec2::new(aside, ahead);
    Target::new(
        format!("{kind:?}"),
        kind,
        place,
        Plan::Heading(heading.to_radians()),
        6.0,
    )
}

#[test]
fn each_type_has_its_silhouette() {
    let kinds = [
        (VesselKind::Container, 900.0, -620.0),
        (VesselKind::Tanker, 1000.0, -200.0),
        (VesselKind::Bulk, 900.0, 190.0),
        (VesselKind::Ferry, 900.0, 520.0),
        (VesselKind::Fishing, 420.0, -30.0),
        (VesselKind::Tug, 420.0, 60.0),
        (VesselKind::Sailing, 380.0, 130.0),
    ];
    let mut h = outside(|s| {
        s.restart(ShipModel::Ferry);
        s.world.targets = kinds
            .map(|(kind, ahead, aside)| vessel(kind, ahead, aside, 80.0))
            .into();
    });
    screenshot(&mut h, "outside_fleet");
    for (name, yaw) in [("left", -30f64), ("right", 22.0)] {
        let camera = &mut h.state_mut().outside.camera;
        camera.face(yaw.to_radians());
        camera.take_binoculars(true);
        camera.change_zoom(0.3);
        h.run();
        screenshot(&mut h, &format!("outside_fleet_{name}"));
    }
}

#[test]
fn merchant_ships_are_seen_from_close() {
    // Distance abeam for each ship to fill about the same part of the view.
    for (kind, away, name) in [
        (VesselKind::Coaster, 95.0, "coaster"),
        (VesselKind::Vlcc, 330.0, "vlcc"),
        (VesselKind::Gas, 300.0, "gas"),
        (VesselKind::Cruise, 330.0, "cruise"),
        (VesselKind::CarCarrier, 210.0, "car_carrier"),
        (VesselKind::Supply, 90.0, "supply"),
    ] {
        let mut h = outside(|s| {
            s.restart(ShipModel::Ferry);
            s.world.environment.clouds = 0.2;
            s.world.start_time = 16.0 * 3600.0;
            s.world.targets = vec![vessel(kind, 47.0, away, 325.0)];
        });
        h.state_mut().outside.camera.face(FRAC_PI_2);
        h.run();
        screenshot(&mut h, &format!("outside_ship_{name}"));
        h.state_mut().world.targets = vec![vessel(kind, 47.0, away, 145.0)];
        h.run();
        screenshot(&mut h, &format!("outside_ship_{name}_other"));
    }
}

#[test]
fn own_ship_is_seen_from_her_bridge() {
    for (model, name) in [
        (ShipModel::Container, "container"),
        (ShipModel::Bulk, "bulk"),
        (ShipModel::Ferry, "ferry"),
        (ShipModel::Coaster, "coaster"),
        (ShipModel::Vlcc, "vlcc"),
        (ShipModel::Gas, "gas"),
        (ShipModel::Cruise, "cruise"),
        (ShipModel::CarCarrier, "car_carrier"),
        (ShipModel::Tug, "tug"),
        (ShipModel::Supply, "supply"),
    ] {
        let mut h = outside(|s| s.restart(model));
        screenshot(&mut h, &format!("outside_own_{name}"));
        if model == ShipModel::Container {
            h.get_by_label("Aileron tribord").click();
        }
        h.get_by_label("Arrière").click();
        h.run();
        screenshot(&mut h, &format!("outside_own_{name}_aft"));
    }
}

/// Vessels abreast in several conditions, crossing or coming closer.
fn abreast(list: &[(VesselKind, Condition)], heading: f64) -> Vec<Target> {
    let middle = (list.len() as f64 - 1.0) / 2.0;
    let place = |(number, &(kind, condition)): (usize, &(VesselKind, Condition))| {
        let mut target = vessel(kind, 1100.0, (number as f64 - middle) * 260.0, heading);
        target.set_condition(condition);
        target
    };
    list.iter().enumerate().map(place).collect()
}

#[test]
fn lights_and_shapes_tell_the_condition() {
    let (bulk, tug) = (VesselKind::Bulk, VesselKind::Tug);
    let list = [
        (bulk, Condition::RestrictedManoeuvrability),
        (tug, Condition::Towing { long: true }),
        (bulk, Condition::ConstrainedByDraught),
        (VesselKind::Fishing, Condition::Trawling),
        (bulk, Condition::NotUnderCommand),
        (VesselKind::Tanker, Condition::Aground),
    ];
    for (name, hour, heading, side) in [
        ("ahead_left", 0.0, 180.0, -20f64),
        ("ahead_right", 0.0, 180.0, 20.0),
        ("abeam_left", 0.0, 90.0, -20.0),
        ("abeam_right", 0.0, 90.0, 20.0),
        ("astern_left", 0.0, 0.0, -20.0),
        ("dusk", 19.6, 200.0, -20.0),
        ("day_left", 14.0, 200.0, -20.0),
        ("day_right", 14.0, 200.0, 20.0),
    ] {
        let mut h = outside(|s| {
            s.restart(ShipModel::Ferry);
            s.world.start_time = hour * 3600.0;
            s.world.targets = abreast(&list, heading);
            s.outside.camera.face(side.to_radians());
            s.outside.camera.take_binoculars(true);
            s.outside.camera.change_zoom(0.1);
        });
        screenshot(&mut h, &format!("outside_signals_{name}"));
    }
}

#[test]
fn a_masthead_light_is_seen_as_far_as_required() {
    let seen_at = |miles: f64| {
        let picture = |lit: bool| {
            let mut h = outside(|s| {
                s.world.start_time = 0.0;
                let target = vessel(VesselKind::Tanker, miles * NM, 0.0, 180.0);
                s.world.targets = if lit { vec![target] } else { Vec::new() };
            });
            h.render().expect("the view can be drawn")
        };
        let (with, without) = (picture(true), picture(false));
        let mut pairs = with.pixels().zip(without.pixels());
        pairs.any(|(a, b)| a.0[1] > b.0[1].saturating_add(25))
    };
    assert!(seen_at(5.8));
    assert!(!seen_at(8.0));
}

/// Part of the picture that changes when a ship is added.
fn change_made_by(target: Target) -> f64 {
    let picture = |targets: Vec<Target>| {
        let mut h = outside(|s| {
            s.world.targets = targets;
            s.world.environment.visibility = 60.0 * NM;
            s.outside.camera.take_binoculars(true);
        });
        h.render().expect("the view can be drawn")
    };
    let (with, without) = (picture(vec![target]), picture(Vec::new()));
    let changed = with
        .pixels()
        .zip(without.pixels())
        .filter(|(a, b)| a.0 != b.0);
    changed.count() as f64 / f64::from(with.width() * with.height())
}

#[test]
fn ships_disappear_behind_the_horizon() {
    let near = change_made_by(vessel(VesselKind::Tanker, 5.0 * NM, 0.0, 90.0));
    let far = change_made_by(vessel(VesselKind::Tanker, 40.0 * NM, 0.0, 90.0));
    assert!(near > 0.0005, "{near}");
    assert_eq!(far, 0.0);
}

/// Time to draw one picture, printed by
/// `cargo test --release -p simulator frame_cost -- --ignored --nocapture`.
#[test]
#[ignore = "measures the computer, not the code"]
fn frame_cost() {
    let mut views = [Screen::Conning, Screen::Outside].map(|screen| outside(|s| s.screen = screen));
    println!(
        "picture of {:?} pixels",
        views[1].render().expect("it is drawn").dimensions()
    );
    // The best of several rounds: the graphics card slows down when idle.
    let mut best = [f64::MAX; 2];
    for _ in 0..6 {
        for (h, best) in views.iter_mut().zip(&mut best) {
            let start = std::time::Instant::now();
            for _ in 0..40 {
                // A picture that did not change would not be drawn again.
                h.step();
                h.render().expect("the view can be drawn");
            }
            *best = best.min(start.elapsed().as_secs_f64() * 1000.0 / 40.0);
        }
    }
    let [without, with] = best;
    println!("without the view {without:.1} ms, with it {with:.1} ms");
}

/// Mean brightness of a band across the view, given from its top.
fn brightness(h: &mut Test, from: f32, to: f32) -> f64 {
    let image = h.render().expect("the view can be drawn");
    let (width, height) = image.dimensions();
    let rows = (height as f32 * from) as u32..(height as f32 * to) as u32;
    let mut sum = 0.0;
    for y in rows.clone() {
        for x in 0..width {
            sum += image.get_pixel(x, y).0[..3]
                .iter()
                .map(|&v| f64::from(v))
                .sum::<f64>();
        }
    }
    sum / f64::from(rows.len() as u32 * width * 3)
}

#[test]
fn sky_is_above_a_darker_sea() {
    let mut h = outside(|_| {});
    screenshot(&mut h, "outside_day");
    let (sky, sea) = (brightness(&mut h, 0.12, 0.35), brightness(&mut h, 0.6, 0.9));
    assert!(sky > sea + 20.0, "sky {sky}, sea {sea}");
}

#[test]
fn night_and_fog_change_the_light() {
    let at = |hour: f64| outside(|s| s.world.start_time = hour * 3600.0);
    let mut night = at(0.0);
    screenshot(&mut night, "outside_night");
    assert!(brightness(&mut night, 0.12, 0.9) < 30.0);
    let mut dusk = at(19.4);
    dusk.get_by_label("Bâbord").click();
    dusk.run();
    screenshot(&mut dusk, "outside_dusk");

    let mut fog = outside(|s| s.world.environment.visibility = 0.3 * NM);
    screenshot(&mut fog, "outside_fog");
    let contrast = brightness(&mut fog, 0.12, 0.3) - brightness(&mut fog, 0.5, 0.6);
    assert!(
        contrast.abs() < 12.0,
        "nothing is left of the horizon: {contrast}"
    );
}

#[test]
fn the_sun_shines_on_the_water() {
    let mut h = outside(|s| s.world.start_time = 17.6 * 3600.0);
    h.get_by_label("Bâbord").click();
    h.run();
    screenshot(&mut h, "outside_glitter");
}

#[test]
fn a_gale_whitens_the_sea() {
    let mut h = outside(|s| s.world.environment.wind_speed = 38.0 * KNOT);
    screenshot(&mut h, "outside_gale");
}

#[test]
fn the_view_turns_with_the_mouse_and_the_buttons() {
    let mut h = outside(|_| {});
    h.get_by_label("Tribord").click();
    h.run();
    let yaw = |h: &Test| h.state().outside.camera.yaw().to_degrees();
    assert!((yaw(&h) - 90.0).abs() < 1e-6);
    let middle = h.ctx.content_rect().center();
    h.hover_at(middle);
    h.drag_at(middle);
    h.run();
    h.hover_at(middle + vec2(200.0, 0.0));
    h.run();
    h.drop_at(middle + vec2(200.0, 0.0));
    h.run();
    assert!(yaw(&h) < 85.0, "pulled to the right: {}", yaw(&h));
}

#[test]
fn binoculars_are_a_key_away() {
    let mut h = outside(|_| {});
    h.key_press(Key::J);
    h.run();
    assert!(h.state().outside.camera.binoculars());
    screenshot(&mut h, "outside_binoculars");
}

#[test]
fn conditions_are_kept_when_starting_again() {
    let mut h = outside(|s| s.world.environment.visibility = 2.0 * NM);
    h.get_by_label("Conditions").click();
    h.run();
    assert!(h.query_all_by_label("Visibilité").count() > 0);
    screenshot(&mut h, "outside_conditions");
    h.get_by_label("Recommencer").click();
    h.run();
    assert_eq!(h.state().world.environment.visibility, 2.0 * NM);
}

#[test]
fn own_signals_are_seen_from_the_bridge() {
    use sim::signals::ShapeKind;
    // Part of the picture above the foremast changes with the signals.
    let look = |hour: f64, name: &str, shown: bool| {
        let mut h = outside(|s| {
            s.world.start_time = hour * 3600.0;
            s.world.targets.clear();
            if shown {
                s.world.own.signals.lamps = vec![sim::Lamp::BowAnchor];
                s.world.own.signals.hoist(ShapeKind::Ball);
            }
            s.outside.camera.take_binoculars(true);
            s.outside.camera.change_zoom(0.1);
        });
        if shown {
            screenshot(&mut h, name);
        }
        h.render().expect("the view can be drawn")
    };
    for (hour, name) in [
        (12.0, "outside_own_ball"),
        (0.0, "outside_own_anchor_light"),
    ] {
        let (with, without) = (look(hour, name, true), look(hour, name, false));
        let changed = with
            .pixels()
            .zip(without.pixels())
            .filter(|(a, b)| a.0.iter().zip(b.0).any(|(a, b)| a.abs_diff(b) > 40))
            .count();
        assert!(changed > 30, "{name}: {changed}");
    }
}

#[test]
fn the_weather_changes_the_whole_view() {
    let mut brightest = Vec::new();
    for (name, clouds, knots, hour, side) in [
        ("fair", 0.15, 8.0, 14.0, 0.0),
        ("scattered", 0.5, 16.0, 11.0, 40.0),
        ("covered", 1.0, 22.0, 13.0, 0.0),
        ("sunset", 0.35, 10.0, 18.9, -80.0),
        ("storm", 0.9, 50.0, 14.0, 60.0),
        ("astern", 0.3, 12.0, 15.0, 165.0),
    ] {
        let mut h = outside(|s| {
            s.restart(ShipModel::Ferry);
            s.world.showers.clear();
            s.world.start_time = hour * 3600.0;
            s.world.environment.clouds = clouds;
            s.world.environment.wind_speed = knots * KNOT;
            s.outside.camera.face(f64::to_radians(side));
            if name == "fair" {
                s.world.targets = vec![
                    vessel(VesselKind::Tug, 130.0, 20.0, 70.0),
                    vessel(VesselKind::Container, 420.0, 60.0, 300.0),
                ];
            }
            if name == "astern" {
                s.outside.camera.place = super::Place::StarboardWing;
            }
        });
        screenshot(&mut h, &format!("outside_weather_{name}"));
        brightest.push(brightness(&mut h, 0.3, 0.4));
    }
    assert!(brightest[2] < brightest[0], "a covered sky is darker");
}

#[test]
fn a_shower_hides_the_ships() {
    let mut h = outside(|s| {
        let shower = &mut s.world.showers[0];
        shower.position = Vec2::new(0.0, 600.0);
        shower.rate = 30.0;
    });
    screenshot(&mut h, "outside_rain");
}

#[test]
fn close_ships_have_shadows_and_lit_cabins() {
    let shown = |name: &str, hour: f64| {
        let mut h = outside(|s| {
            s.restart(ShipModel::Ferry);
            s.world.environment.clouds = 0.2;
            s.world.start_time = hour * 3600.0;
            s.world.targets = vec![
                vessel(VesselKind::Container, 0.0, 420.0, 325.0),
                vessel(VesselKind::Ferry, 170.0, 330.0, 200.0),
                vessel(VesselKind::Tug, 60.0, 110.0, 325.0),
            ];
        });
        h.state_mut().outside.camera.face(FRAC_PI_2);
        h.run();
        screenshot(&mut h, &format!("outside_close_{name}"));
        brightness(&mut h, 0.45, 0.6)
    };
    let (day, night) = (shown("day", 16.5), shown("night", 1.0));
    assert!(day > 4.0 * night, "{day} by day, {night} by night");
}
