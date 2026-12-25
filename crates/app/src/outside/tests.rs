use eframe::egui::{Key, vec2};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use sim::geo::{KNOT, NM};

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
    for round in 0..3 {
        let times = views.each_mut().map(|h| {
            let start = std::time::Instant::now();
            for _ in 0..30 {
                // A picture that did not change would not be drawn again.
                h.step();
                h.render().expect("the view can be drawn");
            }
            start.elapsed().as_secs_f64() * 1000.0 / 30.0
        });
        println!(
            "{round}: without the view {:.1} ms, with it {:.1} ms",
            times[0], times[1]
        );
    }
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
    h.key_press(Key::Escape);
    h.run();
    h.get_by_label("Recommencer").click();
    h.run();
    assert_eq!(h.state().world.environment.visibility, 2.0 * NM);
}
