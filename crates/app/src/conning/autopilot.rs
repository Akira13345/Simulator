//! Control panel of the autopilot.

use eframe::egui::{Align2, Color32, pos2};
use sim::autopilot::{Control, TurnMode};
use sim::geo::NM;
use sim::{SteeringMode, World};

use super::board::{Board, Tone, area};
use super::{change_course, whole_degrees};
use crate::format;

const PLATE: Color32 = Color32::from_rgb(58, 63, 68);

pub fn show(b: &mut Board, world: &mut World) {
    b.fill(area(10.0, 288.0, 728.0, 702.0), b.paint(PLATE));
    let label = |b: &Board, x: f32, y: f32, text: &str| {
        let ink = b.paint(Color32::from_gray(228));
        b.text(pos2(x, y), Align2::CENTER_CENTER, text, 15.0, ink);
    };
    let own = &mut world.own;
    let is_auto = matches!(own.steering, SteeringMode::Autopilot { .. });
    let is_heading = own.autopilot.control == Control::Heading;

    // What is kept, and what is asked.
    let actual = if is_heading || own.velocity().length() < 0.2 {
        own.heading()
    } else {
        own.velocity().bearing()
    };
    label(b, 369.0, 304.0, if is_heading { "Heading" } else { "COG" });
    let shown = format::bearing(actual);
    b.digits(
        area(259.0, 316.0, 479.0, 372.0),
        shown.trim_end_matches('°'),
    );
    label(b, 369.0, 394.0, "Set Course");
    let course = match own.steering {
        SteeringMode::Autopilot { heading } => whole_degrees(heading.to_degrees()),
        _ => "---".to_owned(),
    };
    b.digits(
        area(299.0, 406.0, 439.0, 446.0),
        course.trim_end_matches('°'),
    );
    for (text, change, left) in [
        ("-10", -10.0, 167.0),
        ("-1", -1.0, 231.0),
        ("+1", 1.0, 447.0),
        ("+10", 10.0, 511.0),
    ] {
        let name = format!("Set course {text}");
        let r = area(left, 408.0, left + 60.0, 444.0);
        if b.button(&name, "Changer la route", r, (text, Tone::Grey, false)) {
            change_course(&mut own.steering, change);
        }
    }

    let pilot = &mut own.autopilot;
    label(b, 90.0, 304.0, "Control");
    let controls = [
        ("Heading", "Tient le cap", Control::Heading),
        (
            "COG",
            "Tient la route fond, en corrigeant la dérive",
            Control::CourseOverGround,
        ),
    ];
    for (i, (text, help, control)) in controls.into_iter().enumerate() {
        let top = 316.0 + 34.0 * i as f32;
        let r = area(35.0, top, 145.0, top + 28.0);
        let name = format!("Control {text}");
        if b.button(
            &name,
            help,
            r,
            (text, Tone::Green, pilot.control == control),
        ) {
            pilot.control = control;
        }
    }
    label(b, 648.0, 304.0, "Turn Mode");
    let turns = [
        ("R.O.T.", "Vire à un taux de giration", TurnMode::Rate),
        ("Radius", "Vire avec un rayon", TurnMode::Radius),
    ];
    for (i, (text, help, turn)) in turns.into_iter().enumerate() {
        let top = 316.0 + 34.0 * i as f32;
        let r = area(593.0, top, 703.0, top + 28.0);
        let name = format!("Turn {text}");
        if b.button(&name, help, r, (text, Tone::Green, pilot.turn == turn)) {
            pilot.turn = turn;
        }
    }

    // Each setting: name, help, value shown, and its new value for a step.
    let degrees = |v: f64| v.to_degrees().round();
    let rate = degrees(pilot.rate * 60.0);
    let radius = pilot.radius / NM;
    let rudder = degrees(pilot.rudder_limit);
    let off_course = degrees(pilot.off_course_limit);
    let settings = [
        ("R.O.T., °/min", "Taux de giration", format!("{rate:.0}")),
        ("Radius, NM", "Rayon de giration", format!("{radius:.1}")),
        (
            "Rudder Limit",
            "Angle de barre maximal",
            format!("{rudder:.0}°"),
        ),
        (
            "Off Course Limit",
            "Écart de cap qui déclenche l'alarme",
            format!("{off_course:.0}°"),
        ),
    ];
    for (i, (name, help, value)) in settings.into_iter().enumerate() {
        let (column, row) = ((i % 2) as f32, (i / 2) as f32);
        let (x, y) = (206.0 + 326.0 * column, 484.0 + 72.0 * row);
        label(b, x, y, name);
        let r = area(x - 85.0, y + 14.0, x + 85.0, y + 42.0);
        let change = b.stepper(name, help, r, &value);
        if change == 0.0 {
            continue;
        }
        match i {
            0 => pilot.rate = (rate + 2.0 * change).clamp(2.0, 60.0).to_radians() / 60.0,
            1 => pilot.radius = (radius + 0.1 * change).clamp(0.2, 5.0) * NM,
            2 => pilot.rudder_limit = (rudder + change).clamp(5.0, 35.0).to_radians(),
            _ => pilot.off_course_limit = (off_course + change).clamp(1.0, 30.0).to_radians(),
        }
    }

    let alarm = pilot.is_off_course();
    let lit = alarm && b.blink();
    b.lamp(pos2(150.0, 662.0), 9.0, Tone::Red, lit);
    label(b, 220.0, 662.0, "Off Course");
    let r = area(414.0, 640.0, 650.0, 684.0);
    let (text, help) = if is_auto {
        ("Autopilot ON", "Rendre la barre")
    } else {
        ("Autopilot OFF", "Engager sur le cap actuel")
    };
    if b.button("Autopilot", help, r, (text, Tone::Orange, is_auto)) {
        own.steering = if is_auto {
            SteeringMode::Manual { rudder: 0.0 }
        } else {
            SteeringMode::Autopilot {
                heading: own.heading(),
            }
        };
    }
}
