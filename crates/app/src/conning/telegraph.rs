//! Engine telegraph and inclination of the ship.

use eframe::egui::{Align2, Color32, pos2, vec2};
use sim::{EngineOrder, World};

use super::board::{Board, GLOW, INK, SHADE, Tone, area};

/// Name on the telegraph, and explanation.
pub fn names(order: EngineOrder) -> (&'static str, &'static str) {
    match order {
        EngineOrder::FullAhead => ("FULL AHEAD", "En avant toute"),
        EngineOrder::HalfAhead => ("HALF AHEAD", "En avant demie"),
        EngineOrder::SlowAhead => ("SLOW AHEAD", "En avant lente"),
        EngineOrder::DeadSlowAhead => ("D.SLOW AHEAD", "En avant très lente"),
        EngineOrder::Stop => ("STOP", "Stop"),
        EngineOrder::DeadSlowAstern => ("D.SLOW ASTERN", "En arrière très lente"),
        EngineOrder::SlowAstern => ("SLOW ASTERN", "En arrière lente"),
        EngineOrder::HalfAstern => ("HALF ASTERN", "En arrière demie"),
        EngineOrder::FullAstern => ("FULL ASTERN", "En arrière toute"),
    }
}

/// Height of the first position, and distance to the next.
const TOP: f32 = 388.0;
const NOTCH: f32 = 30.0;

/// `roll` is positive when leaning to starboard.
pub fn show(b: &mut Board, world: &mut World, roll: f64) {
    b.plate(area(740.0, 278.0, 1024.0, 712.0));
    clinometer(b, roll);

    let own = &mut world.own;
    let twin = own.particulars().screws > 1;
    let ready = !own.emergency_stop && !own.faults.engine;
    b.lamp(pos2(808.0, 338.0), 7.0, Tone::Green, ready);
    b.lamp(pos2(956.0, 338.0), 7.0, Tone::Green, ready);
    let state = if ready { "Engine ready" } else { "Emerg. stop" };
    b.caption(pos2(882.0, 338.0), state);

    let frame = area(802.0, 358.0, 962.0, 658.0);
    b.fill(frame, b.paint(GLOW));
    let glass = area(812.0, 368.0, 952.0, 648.0);
    b.fill(glass, Color32::from_rgb(24, 26, 28));
    // The whole telegraph takes the handle along.
    let around = area(764.0, 360.0, 1000.0, 656.0);
    let help = "Télégraphe : glisser la poignée ou cliquer sur un ordre";
    if let Some(at) = b.grab("Telegraph", help, around) {
        let step = ((at.y - TOP) / NOTCH).round().clamp(0.0, 8.0) as usize;
        own.engine = EngineOrder::ALL[8 - step];
    }
    for (i, order) in EngineOrder::ALL.into_iter().rev().enumerate() {
        let y = TOP + NOTCH * i as f32;
        let (name, help) = names(order);
        let row = area(814.0, y - 14.0, 950.0, y + 14.0);
        if b.touch(name, help, row, own.engine == order) {
            own.engine = order;
        }
        let colour = match order {
            EngineOrder::Stop => Color32::from_rgb(255, 214, 40),
            o if o > EngineOrder::Stop => Color32::from_rgb(40, 226, 80),
            _ => Color32::from_rgb(255, 84, 70),
        };
        let faint = if own.engine == order { 1.0 } else { 0.55 };
        let colour = b.shine(colour.gamma_multiply(faint));
        b.text(row.center(), Align2::CENTER_CENTER, name, 14.5, colour);
    }

    let y = TOP + NOTCH * (8 - own.engine as usize) as f32;
    let bar = b.paint(INK);
    for side in [-1.0f32, 1.0] {
        if side < 0.0 && !twin {
            continue;
        }
        let edge = 882.0 + side * 80.0;
        let knob = pos2(882.0 + side * 104.0, y);
        b.line(pos2(edge - side * 10.0, y), knob, 7.0, b.paint(SHADE));
        b.disc(knob, 15.0, bar);
        b.disc(knob - vec2(4.0, 5.0), 4.0, b.paint(Color32::from_gray(130)));
    }
    for line in [y - 14.0, y + 14.0] {
        let colour = b.shine(Color32::WHITE);
        b.line(pos2(814.0, line), pos2(950.0, line), 1.5, colour);
    }

    b.caption(pos2(882.0, 688.0), "RPM");
    let rpm = format!("{:03.0}", own.rpm().abs().round());
    let sign = if own.rpm() < -0.5 { "-" } else { "" };
    let rpm = format!("{sign}{rpm}");
    b.window(area(922.0, 675.0, 992.0, 701.0), &rpm);
    if twin {
        b.window(area(772.0, 675.0, 842.0, 701.0), &rpm);
    }
}

/// Inclination in degrees, with a ball that rolls to the low side.
fn clinometer(b: &Board, roll: f64) {
    b.caption(pos2(792.0, 298.0), "Clinometer");
    let r = area(842.0, 284.0, 1018.0, 306.0);
    b.scale(r, 20.0, 10.0);
    b.strip(area(856.0, 309.0, 1004.0, 317.0), roll.to_degrees(), 20.0);
}
