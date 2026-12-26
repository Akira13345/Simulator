//! The display used like a trainee would.

use std::f64::consts::FRAC_PI_2;

use eframe::egui::Key;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use sim::autopilot::{Control, TurnMode};
use sim::signals::ShapeKind;
use sim::{EngineOrder, Lamp, ShipModel};

use super::*;
use crate::simulator::{Screen, Simulator};
use crate::testing::{harness, screenshot};

type Test = Harness<'static, Simulator>;

fn display(model: ShipModel) -> Test {
    let mut simulator = Simulator {
        screen: Screen::Conning,
        ..Simulator::default()
    };
    simulator.restart(model);
    harness(simulator)
}

fn click(h: &mut Test, name: &str) {
    h.get_by_label(name).click();
    h.run();
}

/// Runs the exercise for some seconds.
fn sail(h: &mut Test, seconds: u32) {
    for _ in 0..seconds {
        h.state_mut().world.advance(1.0);
    }
    h.state_mut().advance(0.0);
    h.run();
}

fn course(h: &Test) -> f64 {
    match h.state().world.own.steering {
        SteeringMode::Autopilot { heading } => heading.to_degrees(),
        other => panic!("the autopilot is not engaged: {other:?}"),
    }
}

#[test]
fn telegraph_and_keys_give_engine_orders() {
    let mut h = display(ShipModel::Container);
    click(&mut h, "SLOW ASTERN");
    assert_eq!(h.state().world.own.engine, EngineOrder::SlowAstern);
    h.key_press(Key::ArrowUp);
    h.run();
    assert_eq!(h.state().world.own.engine, EngineOrder::DeadSlowAstern);
}

#[test]
fn the_helm_lever_orders_an_angle() {
    let mut h = display(ShipModel::Container);
    // A click in the middle of the right half of the scale.
    let lever = h.get_by_label("Helm").rect();
    h.event(eframe::egui::Event::PointerMoved(lever.center()));
    h.run();
    let at = pos2(lever.center().x + lever.width() / 4.0, lever.center().y);
    h.drag_at(at);
    h.run();
    h.drop_at(at);
    h.run();
    let SteeringMode::Manual { rudder } = h.state().world.own.steering else {
        panic!("the wheel is used");
    };
    assert!((16.0..20.0).contains(&rudder.to_degrees()), "{rudder}");
    sail(&mut h, 40);
    assert!(h.state().world.own.rate_of_turn() > 0.0);
    screenshot(&mut h, "conning_turn");
}

#[test]
fn the_tiller_works_in_its_own_mode_only() {
    let mut h = display(ShipModel::Container);
    let hold = |h: &mut Test| {
        let port = h.get_by_label("PORT").rect().center();
        h.drag_at(port);
        h.run();
        sail(h, 4);
        h.drop_at(port);
        h.run();
        sail(h, 20);
        h.state().world.own.rudder().to_degrees()
    };
    assert_eq!(hold(&mut h), 0.0);
    click(&mut h, "NonFollowUp");
    assert!((hold(&mut h) + 10.0).abs() < 0.5);
}

#[test]
fn the_autopilot_is_set_on_its_panel() {
    let mut h = display(ShipModel::Container);
    click(&mut h, "Instrum");
    click(&mut h, "Autopilot");
    click(&mut h, "Set course -10");
    assert!((course(&h) - 350.0).abs() < 1e-9);
    click(&mut h, "Course +");
    assert!((course(&h) - 351.0).abs() < 1e-9);
    click(&mut h, "Control COG");
    click(&mut h, "Turn Radius");
    click(&mut h, "Radius, NM -");
    click(&mut h, "Rudder Limit +");
    click(&mut h, "Off Course Limit -");
    let pilot = h.state().world.own.autopilot;
    assert_eq!(pilot.control, Control::CourseOverGround);
    assert_eq!(pilot.turn, TurnMode::Radius);
    assert!((pilot.radius / NM - 0.9).abs() < 1e-9);
    assert!((pilot.rudder_limit.to_degrees() - 21.0).abs() < 1e-9);
    assert!((pilot.off_course_limit.to_degrees() - 9.0).abs() < 1e-9);
    screenshot(&mut h, "conning_autopilot");

    // The wheel takes over.
    h.key_press(Key::ArrowRight);
    h.run();
    let steering = h.state().world.own.steering;
    assert!(matches!(steering, SteeringMode::Manual { rudder } if rudder > 0.0));
}

#[test]
fn the_log_counts_and_warns() {
    let mut h = display(ShipModel::Ferry);
    click(&mut h, "Instrum");
    click(&mut h, "Log panel");
    click(&mut h, ">>");
    click(&mut h, "BT");
    sail(&mut h, 100);
    assert!(!h.state().conning.alarms.is_active());
    screenshot(&mut h, "conning_log");
    sail(&mut h, 60);
    assert!(h.state().conning.alarms.is_calling());
    click(&mut h, "Ack distance");
    h.run();
    assert!(!h.state().conning.alarms.is_active());
}

#[test]
fn the_compass_turns_the_eyes() {
    let mut h = display(ShipModel::Ferry);
    let card = h.get_by_label("Compass").rect();
    let right = pos2(card.right() - 4.0, card.center().y);
    h.drag_at(right);
    h.run();
    h.drop_at(right);
    h.run();
    let yaw = h.state().outside.camera.yaw();
    assert!((yaw - FRAC_PI_2).abs() < 0.05, "{yaw}");
    click(&mut h, "Bearing -");
    let turned = yaw - h.state().outside.camera.yaw();
    assert!((turned.to_degrees() - 10.0).abs() < 1e-6);
    click(&mut h, "Compass: binoculars");
    assert!(h.state().outside.camera.binoculars());
    click(&mut h, "Advanced view");
    click(&mut h, "Port wing");
    assert_eq!(h.state().outside.camera.place, Place::PortWing);
    click(&mut h, "Look astern");
    screenshot(&mut h, "conning_places");
    click(&mut h, "Done");
    h.get_by_label("Compass");
}

#[test]
fn ships_with_a_bow_thruster_have_its_lever() {
    let mut h = display(ShipModel::Container);
    assert!(h.query_by_label("Bow thruster").is_none());
    h.state_mut().restart(ShipModel::Ferry);
    h.run();
    h.get_by_label("Bow thruster");
    screenshot(&mut h, "conning_ferry");
}

#[test]
fn pumps_and_emergency_stop_raise_alarms() {
    let mut h = display(ShipModel::Bulk);
    screenshot(&mut h, "conning_man_info");
    click(&mut h, "Magnetic");
    let yaw = h.state().outside.camera.yaw();
    assert_eq!(yaw, 0.0, "the button lies outside the card");
    click(&mut h, "Pump 2");
    click(&mut h, "Emergency Stop");
    h.run();
    assert!(h.state().conning.alarms.is_calling());
    click(&mut h, "Alarms");
    click(&mut h, "MOB Alarm");
    screenshot(&mut h, "conning_alarms");
    click(&mut h, "Alarm Ackn.");
    let alarms = &h.state().conning.alarms;
    assert!(alarms.is_active() && !alarms.is_calling());
    sail(&mut h, 120);
    assert_eq!(h.state().world.own.rpm(), 0.0);
}

#[test]
fn lights_and_shapes_are_chosen_by_hand() {
    let mut h = display(ShipModel::Container);
    click(&mut h, "Signals");
    click(&mut h, "Navigation lights");
    click(&mut h, "Red 1");
    click(&mut h, "Red 2");
    click(&mut h, "Masthead forward");
    for shape in ["Ball", "Diamond", "Ball", "Cylinder"] {
        click(&mut h, shape);
    }
    click(&mut h, "Fog: one long, two short");
    let signals = &h.state().world.own.signals;
    assert!(signals.is_lit(Lamp::Stern) && !signals.is_lit(Lamp::ForeMasthead));
    assert_eq!(
        signals.shapes,
        [ShapeKind::Ball, ShapeKind::Diamond, ShapeKind::Ball]
    );
    // The test of the lights gives them back as they were.
    let before = signals.lamps.clone();
    screenshot(&mut h, "conning_signals");
    let test = h.get_by_label("Test lights").rect().center();
    h.drag_at(test);
    h.run();
    assert!(h.state().world.own.signals.lamps.len() > 10);
    h.drop_at(test);
    h.run();
    h.run();
    assert_eq!(h.state().world.own.signals.lamps, before);
    click(&mut h, "Lights Off");
    assert!(h.state().world.own.signals.lamps.is_empty());
}

#[test]
fn every_page_of_the_card_can_be_read() {
    for (model, pictured) in [(ShipModel::Container, true), (ShipModel::Ferry, false)] {
        let mut h = display(model);
        click(&mut h, "Info Card");
        for (page, name) in [
            ("Particulars", "particulars"),
            ("Turning Circles", "circles"),
            ("Emergency", "emergency"),
            ("Stopping Tracks", "stopping"),
            ("Mag. Deviation", "deviation"),
            ("Sensors", "sensors"),
        ] {
            click(&mut h, page);
            if pictured {
                screenshot(&mut h, &format!("conning_{name}"));
            }
        }
        click(&mut h, "Help");
        if pictured {
            screenshot(&mut h, "conning_help");
        }
    }
}

#[test]
fn panels_get_darker_at_night() {
    let mut h = display(ShipModel::Container);
    for _ in 0..2 {
        click(&mut h, "Light");
        click(&mut h, "Dimmer");
    }
    screenshot(&mut h, "conning_night");
}

#[test]
fn drives_are_turned_right_round_from_the_display() {
    let mut h = display(ShipModel::Tug);
    screenshot(&mut h, "conning_tug");
    let r = h.get_by_label("Helm").rect();
    // Near the starboard end of the scale.
    let at = pos2(r.right() - r.width() * 0.05, r.top() + 0.24 * r.height());
    h.hover_at(at);
    h.drag_at(at);
    h.run();
    h.drop_at(at);
    h.run();
    let SteeringMode::Manual { rudder } = h.state().world.own.steering else {
        panic!("she is steered by hand");
    };
    assert!(rudder.to_degrees() > 150.0, "{}", rudder.to_degrees());
    h.state_mut().restart(ShipModel::Supply);
    h.run();
    h.get_by_label("Bow thruster");
    screenshot(&mut h, "conning_supply");
}
