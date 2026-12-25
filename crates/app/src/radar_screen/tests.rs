use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use radar::{Band, Pulse};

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
    let gain = |h: &Test| h.state().radar.settings.gain;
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
