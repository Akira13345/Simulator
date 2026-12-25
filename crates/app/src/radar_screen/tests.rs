use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use radar::{Band, Presentation, Pulse};
use sim::Vec2;
use sim::geo::KNOT;

use super::theme::{Level, Part};
use super::{Page, RadarScreen};
use crate::simulator::{Screen, Simulator};
use crate::testing::{harness, screenshot};

type Test = Harness<'static, Simulator>;

/// Radar screen in standby.
fn standby() -> Test {
    let mut h = harness(Simulator {
        screen: Screen::Radar,
        ..Simulator::default()
    });
    h.run();
    h
}

fn transmitting() -> Test {
    let mut h = standby();
    click(&mut h, "TRANSMIT");
    h
}

fn click(h: &mut Test, name: &str) {
    h.get_by_label(name).click();
    h.run();
}

fn right_click(h: &mut Test, name: &str) {
    h.get_by_label(name).click_secondary();
    h.run();
}

fn screen(h: &Test) -> &RadarScreen {
    &h.state().radar_screen
}

/// Pixels of the screen that satisfy a condition.
fn count(h: &mut Test, wanted: fn([u8; 4]) -> bool) -> usize {
    let image = h.render().expect("the screen can be drawn");
    image.pixels().filter(|p| wanted(p.0)).count()
}

fn is_echo(p: [u8; 4]) -> bool {
    p[0] > 200 && p[1] > 200 && p[2] < 130
}

#[test]
fn starts_in_standby_and_paints_echoes_when_transmitting() {
    let mut h = standby();
    screenshot(&mut h, "standby");
    assert_eq!(count(&mut h, is_echo), 0);
    assert!(h.query_by_label("PULSE").is_none());

    click(&mut h, "TRANSMIT");
    screenshot(&mut h, "transmit");
    let sea = count(&mut h, |p| p[2] > 80 && p[0] < 40);
    assert!(sea > 500_000, "{sea} blue pixels");
    let echoes = count(&mut h, is_echo);
    assert!(echoes > 100, "{echoes} bright pixels");

    click(&mut h, "STBY");
    assert_eq!(count(&mut h, is_echo), 0);
}

#[test]
fn range_changes_with_the_keys_and_the_menu() {
    let mut h = transmitting();
    let scale = |h: &Test| h.state().radar.settings.range_scale();
    click(&mut h, "+");
    assert_eq!(scale(&h), 12.0);
    click(&mut h, "-");
    click(&mut h, "-");
    assert_eq!(scale(&h), 3.0);
    click(&mut h, "RANGE");
    screenshot(&mut h, "range_menu");
    assert!(h.query_by_label("STBY").is_none(), "the menu has the mouse");
    click(&mut h, "menu 24 NM");
    assert_eq!(scale(&h), 24.0);
    assert!(h.query_by_label("menu 24 NM").is_none(), "menu closed");
}

#[test]
fn right_click_closes_a_menu_without_choosing() {
    let mut h = transmitting();
    right_click(&mut h, "PULSE");
    right_click(&mut h, "menu LP");
    assert!(h.query_by_label("menu LP").is_none());
    assert_eq!(h.state().radar.settings.pulse(), Pulse::Medium);
    click(&mut h, "PULSE");
    assert_eq!(h.state().radar.settings.pulse(), Pulse::Long);
}

#[test]
fn transceiver_is_chosen_in_standby_only() {
    let mut h = standby();
    click(&mut h, "TX");
    assert_eq!(h.state().radar.settings.band, Band::S);
    click(&mut h, "TRANSMIT");
    assert!(h.query_by_label("TX").is_none());
}

#[test]
fn gain_bar_follows_the_mouse_until_the_next_click() {
    let mut h = transmitting();
    let bar = h.get_by_label("GAIN").rect();
    let gain = |h: &Test| h.state().radar.settings.gain();
    click(&mut h, "GAIN");
    let at = |part: f32| bar.left_center() + bar.width() * part * eframe::egui::Vec2::X;
    h.hover_at(at(0.7));
    h.run();
    assert!((gain(&h) - 0.7).abs() < 0.01, "{}", gain(&h));
    screenshot(&mut h, "gain");
    h.drag_at(at(0.7));
    h.drop_at(at(0.7));
    h.run();
    h.hover_at(at(0.2));
    h.run();
    assert!((gain(&h) - 0.7).abs() < 0.01, "released: {}", gain(&h));
}

#[test]
fn brilliance_menu_dims_the_display() {
    let mut h = transmitting();
    click(&mut h, "BRILL");
    assert_eq!(screen(&h).page, Page::Brilliance);
    click(&mut h, "DAY");
    assert_eq!(screen(&h).brilliance.level, Level::Night1);
    click(&mut h, "BRILLIANCE -");
    click(&mut h, "CURSOR");
    let bar = h.get_by_label_contains("Radar").rect();
    h.hover_at(bar.center());
    h.run();
    screenshot(&mut h, "brilliance");
    let level = *h.state_mut().radar_screen.brilliance.part(Part::Cursor);
    assert_eq!(level, 0.0);
    // The first click only lets go of the bar.
    h.drag_at(bar.center());
    h.drop_at(bar.center());
    h.run();
    click(&mut h, "EXIT BRILLIANCE");
    assert_eq!(screen(&h).page, Page::None);
}

#[test]
fn system_menu_leaves_the_radar() {
    let mut h = standby();
    click(&mut h, "SYSTEM");
    click(&mut h, "EXIT");
    assert_eq!(h.state().screen, Screen::Conning);
}

#[test]
fn cursor_box_replaces_the_soft_keys_inside_the_circle() {
    let mut h = transmitting();
    h.hover_at([600.0, 300.0].into());
    h.run();
    assert!(h.query_by_label("BRILL").is_none());
    screenshot(&mut h, "cursor");
}

/// Lets the exercise run for some seconds.
fn sail(h: &mut Test, seconds: f64) {
    let steps = (seconds / 0.25).ceil() as usize;
    for _ in 0..steps {
        h.state_mut().advance(0.25);
    }
    h.run();
}

fn choose(h: &mut Test, field: &str, item: &str) {
    right_click(h, field);
    click(h, &format!("menu {item}"));
}

#[test]
fn presentation_goes_through_the_stabilised_modes() {
    let mut h = transmitting();
    let mode = |h: &Test| h.state().radar.view.presentation();
    assert!(h.query_by_label("MOTION").is_none(), "head-up is relative");
    click(&mut h, "PRESENTATION");
    assert_eq!(mode(&h), Presentation::NorthUp);
    click(&mut h, "PRESENTATION");
    assert_eq!(mode(&h), Presentation::CourseUp);
    click(&mut h, "PRESENTATION");
    assert_eq!(mode(&h), Presentation::NorthUp);
    choose(&mut h, "PRESENTATION", "H UP");
    assert_eq!(mode(&h), Presentation::HeadUp);
}

#[test]
fn own_ship_moves_in_true_motion_and_leaves_trails() {
    let mut h = transmitting();
    click(&mut h, "PRESENTATION");
    choose(&mut h, "MOTION", "TM");
    click(&mut h, "TRAILS");
    click(&mut h, "menu LONG");
    sail(&mut h, 170.0);
    let own = h.state().radar.view.own();
    // 14 knots for 170 s is 0.67 mile, on a scale of 6 miles.
    assert!((own.y - 0.112).abs() < 0.01, "{own:?}");
    screenshot(&mut h, "true_motion");

    let is_trail = |p: [u8; 4]| p[2] > 130 && p[2] < 235 && p[0] < 130 && p[1] > p[0] + 15;
    let trails = count(&mut h, is_trail);
    assert!(trails > 500, "{trails}");
    right_click(&mut h, "TRAILS");
    let hidden = count(&mut h, is_trail);
    assert!(hidden < trails / 4, "{hidden} left of {trails}");
}

#[test]
fn own_ship_is_dragged_then_centred() {
    let mut h = transmitting();
    let start = h.get_by_label("OWN SHIP").rect().center();
    h.drag_at(start);
    h.run();
    for step in 1..=5 {
        h.hover_at(start + eframe::egui::vec2(0.0, 20.0 * step as f32));
        h.run();
    }
    h.drop_at(start + eframe::egui::vec2(0.0, 100.0));
    h.run();
    screenshot(&mut h, "off_centre");
    let own = h.state().radar.view.own();
    assert!(own.y < -0.2, "{own:?}");
    click(&mut h, "CENTRE");
    assert_eq!(h.state().radar.view.own(), Vec2::ZERO);
    choose(&mut h, "CENTRE", "MAX VIEW");
    assert!((h.state().radar.view.own().y + 2.0 / 3.0).abs() < 1e-6);
}

#[test]
fn set_and_drift_are_typed_on_the_keypad() {
    let mut h = transmitting();
    click(&mut h, "SPEED MODE");
    click(&mut h, "menu SET ---");
    for key in ["9", "1", "<", "0"] {
        click(&mut h, &format!("keypad {key}"));
    }
    screenshot(&mut h, "keypad");
    click(&mut h, "keypad ENTER");
    assert!(!h.state().radar.speed.is_ground(), "no drift yet");
    click(&mut h, "SPEED MODE");
    click(&mut h, "menu DRIFT ---");
    h.event(eframe::egui::Event::Text("2,5".to_owned()));
    h.key_press(eframe::egui::Key::Enter);
    h.run();
    let drift = h.state().radar.speed.applied_drift().expect("both are set");
    assert!((drift - Vec2::new(2.5 * KNOT, 0.0)).length() < 1e-9);
    screenshot(&mut h, "drift");

    click(&mut h, "SPEED MODE");
    click(&mut h, "menu LOG G");
    assert!(h.state().radar.speed.set.is_none(), "already in the speed");
}

#[test]
fn manual_speed_follows_the_mouse() {
    let mut h = transmitting();
    click(&mut h, "SPEED MODE");
    click(&mut h, "menu MANUAL");
    let at = h.get_by_label("SPEED").rect().center();
    click(&mut h, "SPEED");
    h.hover_at(at + eframe::egui::vec2(60.0, 0.0));
    h.run();
    let speed = h.state().radar.speed.manual / KNOT;
    assert!((5.0..12.0).contains(&speed), "{speed}");
}

/// Clicks a bar, moves the mouse to a part of its width, clicks again.
fn set_bar(h: &mut Test, name: &str, part: f32) {
    let bar = h.get_by_label(name).rect();
    let at = bar.left_center() + eframe::egui::vec2(bar.width() * part, 0.0);
    click(h, name);
    h.hover_at(at);
    h.run();
    h.drag_at(at);
    h.drop_at(at);
    h.run();
}

#[test]
fn clutter_is_adjusted_by_hand_or_automatically() {
    let mut h = transmitting();
    let is_lit = |p: [u8; 4]| p[0] > 90 && p[1] > 90 && p[2] < 130;
    set_bar(&mut h, "SEA", 0.02);
    screenshot(&mut h, "clutter_raw");
    let raw = count(&mut h, is_lit);
    set_bar(&mut h, "SEA", 0.4);
    set_bar(&mut h, "RAIN", 0.6);
    screenshot(&mut h, "clutter_set");
    let set = count(&mut h, is_lit);
    assert!(set < raw / 3, "{set} against {raw}");

    click(&mut h, "ANTI-CLUTTER");
    assert!(h.query_by_label("SEA").is_none(), "not adjustable");
    screenshot(&mut h, "clutter_auto");
    let auto = count(&mut h, is_lit);
    assert!(auto < raw / 3, "{auto} against {raw}");
}

#[test]
fn tuning_is_automatic_until_changed() {
    let mut h = transmitting();
    assert!(h.query_by_label("TUNE").is_none());
    click(&mut h, "TUNING");
    let before = h.state().radar.settings.tuning;
    let at = h.get_by_label("TUNE").rect().center();
    click(&mut h, "TUNE");
    h.hover_at(at + eframe::egui::vec2(40.0, 0.0));
    h.run();
    assert!(h.state().radar.settings.tuning > before + 0.05);
}
