//! Compass card with the direction of the eyes, the wind and the current.

use std::f64::consts::TAU;

use eframe::egui::{Align2, Color32, Pos2, Rect, Vec2, pos2, vec2};
use sim::World;
use sim::geo::wrap_pi;

use super::board::{BLUE, Board, GREEN, INK, STARBOARD, TEAL, Tone, WINDOW};
use crate::outside::Camera;

/// Direction on the screen of an angle counted from the bow.
fn out(angle: f64) -> Vec2 {
    vec2(angle.sin() as f32, -angle.cos() as f32)
}

/// Draws the card, bow up. Pressing the card turns the eyes there.
pub fn card(
    b: &mut Board,
    (centre, radius): (Pos2, f32),
    name: &str,
    heading: f64,
    camera: &mut Camera,
    world: &World,
) {
    let around = Rect::from_center_size(centre, Vec2::splat(2.0 * radius));
    let help = "Tourner le regard : cliquer ou glisser sur le compas";
    if let Some(at) = b.grab(name, help, around) {
        // The corners around the card belong to other buttons.
        let start = b.press_origin().unwrap_or(at).distance(centre);
        let away = at - centre;
        if start <= radius && away.length() > 0.3 * radius {
            camera.face(f64::from(away.x.atan2(-away.y)));
        }
    }

    b.disc(centre, radius, b.paint(TEAL));
    b.disc(centre, radius * 0.72, b.shine(WINDOW));
    // Part of the horizon in sight.
    let (yaw, half) = (camera.yaw(), camera.half_width());
    let steps = 12;
    let edge = |from: f32| {
        (0..=steps).map(move |i| {
            let part = f64::from(i) / f64::from(steps) * 2.0 - 1.0;
            centre + out(yaw + part * half) * radius * from
        })
    };
    let (inner, outer): (Vec<Pos2>, Vec<Pos2>) = (edge(0.74).collect(), edge(0.99).collect());
    let lit = b.shine(GREEN);
    for i in 0..steps as usize {
        b.polygon(&[inner[i], outer[i], outer[i + 1], inner[i + 1]], lit, lit);
    }

    let ink = b.paint(Color32::from_gray(8));
    for step in 0..36 {
        let bearing = f64::from(step) / 36.0 * TAU;
        let direction = out(bearing - heading);
        let is_main = step % 3 == 0;
        let length = if is_main { 0.07 } else { 0.04 };
        let start = centre + direction * radius * 0.74;
        b.line(start, start + direction * radius * length, 1.2, ink);
        if is_main {
            let at = centre + direction * radius * 0.885;
            let size = (radius * 0.13).max(11.0);
            b.text(
                at,
                Align2::CENTER_CENTER,
                &format!("{}", step * 10),
                size,
                ink,
            );
        }
    }
    let top = centre - vec2(0.0, radius);
    b.pointer(
        top + vec2(0.0, 3.0),
        vec2(0.0, 1.0),
        5.0,
        b.shine(Color32::RED),
    );

    // Where the air and the water go, as felt on board.
    let own = &world.own;
    let environment = &world.environment;
    let arrow = |towards: f64, strength: f64, colour: Color32| {
        if strength < 0.05 {
            return;
        }
        let direction = out(towards - own.heading());
        let tip = centre + direction * radius * 0.68;
        b.line(centre + direction * radius * 0.3, tip, 2.5, b.shine(colour));
        b.pointer(tip - direction * 5.0, direction, 5.0, b.shine(colour));
    };
    let felt = environment.wind() - own.velocity();
    arrow(felt.bearing(), felt.length(), BLUE);
    arrow(
        environment.current_set,
        environment.current_drift,
        STARBOARD,
    );

    let square = Rect::from_center_size(centre, Vec2::splat((radius * 0.36).max(30.0)));
    let taken = camera.binoculars();
    let button = format!("{name}: binoculars");
    let help = "Jumelles (touche J)";
    if b.button(&button, help, square, ("", Tone::Green, taken)) {
        camera.take_binoculars(!taken);
    }
    glasses(b, square, taken);
}

/// Picture of binoculars.
fn glasses(b: &Board, r: Rect, lit: bool) {
    let ink = if lit { INK } else { WINDOW };
    let ink = if lit { b.shine(ink) } else { b.paint(ink) };
    let unit = r.width() / 10.0;
    let c = r.center();
    for side in [-1.0, 1.0] {
        let x = c.x + side * 2.0 * unit;
        let barrel = [
            pos2(x - 0.9 * unit, c.y - 2.6 * unit),
            pos2(x + 0.9 * unit, c.y - 2.6 * unit),
            pos2(x + 1.6 * unit, c.y + 2.6 * unit),
            pos2(x - 1.6 * unit, c.y + 2.6 * unit),
        ];
        b.polygon(&barrel, ink, ink);
    }
    b.fill(Rect::from_center_size(c, vec2(2.0 * unit, 1.5 * unit)), ink);
}

/// Relative direction and speed of the wind felt on board: from the bow,
/// positive to starboard.
pub fn relative_wind(world: &World) -> (f64, f64) {
    let own = &world.own;
    let felt = world.environment.wind() - own.velocity();
    if felt.length() < 0.05 {
        return (0.0, 0.0);
    }
    (wrap_pi((-felt).bearing() - own.heading()), felt.length())
}
