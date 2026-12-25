//! Control panel of the log.

use eframe::egui::{Color32, pos2, vec2};
use sim::World;
use sim::geo::{KNOT, NM};

use super::board::{Board, INK, Tone, area};

#[derive(Debug, Default)]
pub struct Log {
    /// Speeds over the bottom instead of through the water.
    over_bottom: bool,
    in_metres: bool,
    /// Distance already run when the counter was reset.
    trip_start: f64,
    /// Total distance that raises the alert.
    alert: Option<f64>,
}

impl Log {
    /// Whether the distance set by the trainee has been run.
    pub fn is_arrived(&self, world: &World) -> bool {
        self.alert.is_some_and(|d| world.own.distance() >= d)
    }

    pub fn show(&mut self, b: &mut Board, world: &World) {
        let own = &world.own;
        let hull = [
            pos2(230.0, 290.0),
            pos2(330.0, 330.0),
            pos2(330.0, 620.0),
            pos2(130.0, 620.0),
            pos2(130.0, 330.0),
        ];
        b.polygon(&hull, b.paint(Color32::from_gray(116)), b.paint(INK));
        let unit = if self.in_metres { 1.0 } else { KNOT };
        let shown = |v: f64| format!("{:.2}", v.abs() / unit);
        let half = own.particulars().length / 2.0;
        let [ground, bow] = own.velocity_at(half);
        let [_, stern] = own.velocity_at(-half);
        let along = if self.over_bottom {
            ground
        } else {
            own.speed_through_water()
        };
        // The log only measures sideways movements over the bottom.
        for (speed, y) in [(bow, 370.0), (stern, 580.0)] {
            let text = if self.over_bottom {
                shown(speed)
            } else {
                "----".to_owned()
            };
            b.digits(area(166.0, y - 20.0, 294.0, y + 20.0), &text);
            for side in [-1.0f32, 1.0] {
                let lit = self.over_bottom && f64::from(side) * speed > 0.005;
                arrow(b, pos2(230.0 + side * 84.0, y), vec2(side, 0.0), lit);
            }
        }
        b.digits(area(166.0, 455.0, 294.0, 495.0), &shown(along));
        arrow(b, pos2(230.0, 434.0), vec2(0.0, -1.0), along > 0.005);
        arrow(b, pos2(230.0, 516.0), vec2(0.0, 1.0), along < -0.005);

        b.caption(pos2(550.0, 306.0), "Total distance, NM");
        let total = format!("{:.2}", own.distance() / NM);
        b.digits(area(460.0, 318.0, 640.0, 360.0), &total);
        b.caption(pos2(550.0, 386.0), "Trip, NM");
        let trip = (own.distance() - self.trip_start).max(0.0) / NM;
        b.digits(area(460.0, 398.0, 640.0, 440.0), &format!("{trip:.2}"));
        let r = area(650.0, 402.0, 718.0, 436.0);
        if b.button(
            "Reset trip",
            "Remettre à zéro",
            r,
            ("Reset", Tone::Grey, false),
        ) {
            self.trip_start = own.distance();
        }

        b.caption(pos2(550.0, 470.0), "Distance to run, NM");
        let left = self.alert.map(|d| ((d - own.distance()) / NM).max(0.0));
        let text = left.map_or("OFF".to_owned(), |d| format!("{d:.1}"));
        b.digits(area(460.0, 482.0, 640.0, 524.0), &text);
        for (name, change, x) in [("<<", -0.5, 414.0), (">>", 0.5, 650.0)] {
            let r = area(x, 486.0, x + 40.0, 520.0);
            let help = "Distance au bout de laquelle une alarme prévient";
            if b.button(name, help, r, (name, Tone::Grey, false)) {
                let next = ((left.unwrap_or(0.0) / 0.5).round() * 0.5 + change).min(99.0);
                self.alert = (next > 0.0).then(|| own.distance() + next * NM);
            }
        }
        let arrived = self.is_arrived(world);
        b.lamp(pos2(500.0, 556.0), 9.0, Tone::Red, arrived);
        let r = area(524.0, 540.0, 604.0, 572.0);
        if b.button("Ack distance", "Acquitter", r, ("Ack", Tone::Grey, false)) && arrived {
            self.alert = None;
        }

        let choices = [
            ("BT", "Vitesse par rapport au fond", true, true),
            ("WT", "Vitesse par rapport à l'eau", true, false),
            ("knots", "En nœuds", false, false),
            ("m/s", "En mètres par seconde", false, true),
        ];
        for (i, (label, help, is_track, value)) in choices.into_iter().enumerate() {
            let left = 130.0 + 74.0 * i as f32;
            let current = if is_track {
                &mut self.over_bottom
            } else {
                &mut self.in_metres
            };
            b.lamp(pos2(left + 33.0, 648.0), 7.0, Tone::Red, *current == value);
            let r = area(left, 662.0, left + 66.0, 692.0);
            if b.button(label, help, r, (label, Tone::Grey, false)) {
                *current = value;
            }
        }
    }
}

fn arrow(b: &Board, at: eframe::egui::Pos2, towards: eframe::egui::Vec2, lit: bool) {
    let colour = if lit {
        b.shine(super::board::DIGITS)
    } else {
        b.paint(Color32::from_rgb(88, 30, 28))
    };
    b.pointer(at, towards, 10.0, colour);
}
