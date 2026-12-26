//! Manoeuvring information: round instruments and steering gear.

use eframe::egui::{Color32, pos2};
use sim::World;
use sim::geo::KNOT;
use sim::ship::MAX_RUDDER;

use super::board::{Board, Scale, Tone, area};
use super::{compass, magnetic_heading, turn_scale};
use crate::format;
use crate::outside::Camera;

pub fn show(b: &mut Board, world: &mut World, camera: &mut Camera, is_magnetic: &mut bool) {
    let own = &world.own;
    let p = own.particulars();
    // Round ends of the scales.
    let rpm = (p.full_rpm / 40.0).ceil() * 40.0;
    let knots = (p.full_speed / KNOT / 5.0).ceil() * 5.0;
    let signed = |end: f64, mark: f64, reading: String| Scale {
        range: -end..=end,
        mark,
        reading,
    };
    let rudder = own.rudder().to_degrees();
    let turn = own.rate_of_turn().to_degrees() * 60.0;
    let speed = own.speed_through_water() / KNOT;
    let (name, limit, mark) = if p.azimuth.is_some() {
        ("Drive Angle", 180.0, 45.0)
    } else {
        ("Rudder Angle", MAX_RUDDER.to_degrees() + 5.0, 10.0)
    };
    let fastest = turn_scale(own);
    b.dial(
        pos2(108.0, 388.0),
        94.0,
        "RPM",
        own.rpm(),
        &signed(rpm, rpm / 4.0, format!("{:.0}", own.rpm().round() + 0.0)),
    );
    b.dial(
        pos2(108.0, 600.0),
        94.0,
        "Log, kt",
        speed,
        &Scale {
            range: -10.0..=knots,
            mark: 5.0,
            reading: format!("{:.1}", (speed * 10.0).round() / 10.0 + 0.0),
        },
    );
    b.dial(
        pos2(630.0, 388.0),
        94.0,
        name,
        rudder,
        &signed(limit, mark, format!("{:.0}°", rudder.abs())),
    );
    b.dial(
        pos2(630.0, 600.0),
        94.0,
        "RateOfTurn, °/min",
        turn,
        &signed(fastest, fastest / 3.0, format!("{:.0}", turn.abs())),
    );

    let (true_heading, magnetic) = (own.heading(), magnetic_heading(world));
    let heading = if *is_magnetic { magnetic } else { true_heading };
    let place = (pos2(369.0, 424.0), 122.0);
    compass::card(b, place, "Large compass", heading, camera, world);
    b.window(area(319.0, 282.0, 419.0, 302.0), &format::bearing(heading));
    for (name, label, side, r) in [
        ("Look left", "◀", -1.0, area(216.0, 286.0, 258.0, 312.0)),
        ("Look right", "▶", 1.0, area(480.0, 286.0, 522.0, 312.0)),
    ] {
        if b.button(name, "Tourner le regard de 10°", r, ("", Tone::Grey, false)) {
            camera.turn(f64::to_radians(side * 10.0), 0.0);
        }
        b.mark(r.center(), label);
    }
    for (label, help, magnetic, r) in [
        (
            "Gyro",
            "Compas gyroscopique : cap vrai",
            false,
            area(216.0, 520.0, 278.0, 546.0),
        ),
        (
            "Magnetic",
            "Compas magnétique : déclinaison et déviation non corrigées",
            true,
            area(454.0, 520.0, 522.0, 546.0),
        ),
    ] {
        if b.button(
            label,
            help,
            r,
            (label, Tone::Green, *is_magnetic == magnetic),
        ) {
            *is_magnetic = magnetic;
        }
    }

    let own = &mut world.own;
    b.caption(pos2(369.0, 566.0), "Steering gear pumps");
    for (i, label) in ["Pump 1", "Pump 2", "Standby"].into_iter().enumerate() {
        let left = 222.0 + 102.0 * i as f32;
        b.lamp(
            pos2(left + 45.0, 586.0),
            7.0,
            Tone::Green,
            own.working_pumps()[i],
        );
        let r = area(left, 598.0, left + 90.0, 624.0);
        let help = "Deux pompes donnent la vitesse normale du safran, une seule la moitié";
        if b.button(label, help, r, (label, Tone::Orange, own.pumps[i])) {
            own.pumps[i] = !own.pumps[i];
        }
    }
    let r = area(299.0, 648.0, 439.0, 692.0);
    let face = ("Emergency\nStop", Tone::Red, own.emergency_stop);
    let help = "Coupe le combustible, quel que soit l'ordre du télégraphe. Recliquer pour réarmer";
    b.fill(r.expand(5.0), b.paint(Color32::from_rgb(196, 168, 30)));
    if b.button("Emergency Stop", help, r, face) {
        own.emergency_stop = !own.emergency_stop;
    }
}
