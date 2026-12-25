use eframe::egui::{Event, Key, Pos2, pos2, vec2};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use radar::{Band, Presentation, Pulse, TargetId};
use sim::Vec2;
use sim::geo::{KNOT, NM};

use super::theme::{Level, Part};
use super::{Page, RadarScreen, video};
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

/// Radar transmitting, without the data received by radio.
fn transmitting() -> Test {
    let mut h = standby();
    h.state_mut().radar.ais.on = false;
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
    click(&mut h, "LEVEL");
    assert_eq!(screen(&h).brilliance.level, Level::Night1);
    click(&mut h, "BRILLIANCE -");
    click(&mut h, "BRILL CURSOR");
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
        h.hover_at(start + vec2(0.0, 20.0 * step as f32));
        h.run();
    }
    h.drop_at(start + vec2(0.0, 100.0));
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
    h.event(Event::Text("2,5".to_owned()));
    h.key_press(Key::Enter);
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
    h.hover_at(at + vec2(60.0, 0.0));
    h.run();
    let speed = h.state().radar.speed.manual / KNOT;
    assert!((5.0..12.0).contains(&speed), "{speed}");
}

/// Clicks a bar, moves the mouse to a part of its width, clicks again.
fn set_bar(h: &mut Test, name: &str, part: f32) {
    let bar = h.get_by_label(name).rect();
    let at = bar.left_center() + vec2(bar.width() * part, 0.0);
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
    h.hover_at(at + vec2(40.0, 0.0));
    h.run();
    assert!(h.state().radar.settings.tuning > before + 0.05);
}

/// Drags from one point of the window to another.
fn drag(h: &mut Test, from: Pos2, to: Pos2) {
    h.hover_at(from);
    h.drag_at(from);
    h.run();
    for step in 1..=4 {
        h.hover_at(from + (to - from) * (step as f32 / 4.0));
        h.run();
    }
    h.drop_at(to);
    h.run();
}

/// Point of the window at a place given in radii from the centre, right and
/// up, while own ship is at the centre.
fn in_circle(h: &Test, right: f32, up: f32) -> Pos2 {
    let own = h.get_by_label("OWN SHIP").rect();
    // The handle has a radius of 14 on a grid where the circle has 535.
    let radius = own.width() / 28.0 * 535.0;
    own.center() + vec2(right, -up) * radius
}

fn click_at(h: &mut Test, at: Pos2) {
    h.hover_at(at);
    h.drag_at(at);
    h.drop_at(at);
    h.run();
}

#[test]
fn bearing_line_and_marker_are_dragged_together() {
    let mut h = transmitting();
    click(&mut h, "EBL 1");
    assert!(
        h.query_by_label("VRM 1 VALUE").is_some(),
        "ERBL has a range"
    );
    let from = h.get_by_label("EBL 1 HANDLE").rect().center();
    let to = in_circle(&h, 0.5, 0.0);
    drag(&mut h, from, to);
    let marker = screen(&h).tools.markers[0];
    assert!((marker.bearing.to_degrees() - 90.0).abs() < 0.5);
    assert!(
        (marker.range / NM - 3.0).abs() < 0.03,
        "{}",
        marker.range / NM
    );
    click(&mut h, "VRM 1");
    click(&mut h, "VRM 2");
    click(&mut h, "EBL 2");
    screenshot(&mut h, "markers");

    click(&mut h, "STBY");
    assert!(!screen(&h).tools.markers[0].is_on());
}

#[test]
fn markers_are_set_from_their_fields() {
    let mut h = transmitting();
    click(&mut h, "VRM 1");
    right_click(&mut h, "VRM 1 VALUE");
    h.event(Event::Text("1.25".to_owned()));
    h.key_press(Key::Enter);
    h.run();
    assert!((screen(&h).tools.markers[0].range / NM - 1.25).abs() < 1e-9);
    click(&mut h, "EBL 1");
    let at = h.get_by_label("EBL 1 VALUE").rect().center();
    click(&mut h, "EBL 1 VALUE");
    h.hover_at(at - vec2(40.0, 0.0));
    h.run();
    let bearing = screen(&h).tools.markers[0].bearing.to_degrees();
    assert!(
        (340.0..360.0).contains(&bearing),
        "through north: {bearing}"
    );
}

#[test]
fn second_marker_is_dropped_at_sea() {
    let mut h = transmitting();
    click(&mut h, "PRESENTATION");
    click(&mut h, "VRM 2");
    let at = in_circle(&h, 0.5, 0.5);
    choose(&mut h, "VRM 2", "OFF CENTRE");
    click_at(&mut h, at);
    let origin = screen(&h).tools.origin.expect("the origin was moved");
    assert!((origin - Vec2::new(3.0 * NM, 3.0 * NM)).length() < 60.0);
    choose(&mut h, "VRM 2", "DROP");
    sail(&mut h, 60.0);
    let after = screen(&h).tools.origin.expect("still there");
    let moved = (origin - after).y / NM;
    assert!((moved - 14.3 / 60.0).abs() < 0.02, "{moved}");
    screenshot(&mut h, "dropped");
}

#[test]
fn index_line_is_edited_with_the_mouse() {
    let mut h = transmitting();
    click(&mut h, "PI");
    click(&mut h, "LINE 1");
    let (centre, below) = (video::CENTRE, 0.5);
    let bar = h.get_by_label("RANGE").rect();
    // The range field is 204 wide on the grid, and its corner is at (6, 0).
    let scale = bar.width() / 204.0;
    let window = move |p: Pos2| bar.min + (p - pos2(6.0, 0.0)) * scale;
    let at = move |right: f32, up: f32| window(centre + vec2(right, -up) * video::RADIUS);
    drag(&mut h, at(0.0, 0.0), at(0.1, -below));
    let line = screen(&h).tools.lines[0].expect("the line exists");
    assert!(
        (line.offset / NM - 3.0).abs() < 0.03,
        "{}",
        line.offset / NM
    );
    drag(&mut h, at(0.6, -below), at(0.6, 0.2));
    screenshot(&mut h, "index_line");
    let line = screen(&h).tools.lines[0].expect("the line exists");
    assert!((line.offset / NM - 3.0).abs() < 0.03, "same distance");
    assert!(line.bearing.to_degrees() < 60.0);

    right_click(&mut h, "INDEX RANGE");
    h.event(Event::Text("2".to_owned()));
    h.key_press(Key::Enter);
    h.run();
    let line = screen(&h).tools.lines[0].expect("the line exists");
    assert!((line.offset / NM - 2.0).abs() < 1e-9);
    click(&mut h, "DELETE");
    assert_eq!(screen(&h).tools.lines[0], None);
    click(&mut h, "EXIT EDIT LINES");
    assert_eq!(screen(&h).page, Page::None);
}

#[test]
fn marks_are_added_and_deleted_by_pointing() {
    let mut h = transmitting();
    click(&mut h, "TOOLS");
    assert!(h.query_by_label("ADD").is_none(), "marks need a compass");
    click(&mut h, "PRESENTATION");
    let places = [(0.4, 0.4), (-0.5, 0.2), (0.3, -0.6)].map(|(x, y)| in_circle(&h, x, y));
    click(&mut h, "ADD");
    for place in places {
        click_at(&mut h, place);
    }
    right_click(&mut h, "VIDEO");
    click(&mut h, "CURSOR DISPLAY");
    screenshot(&mut h, "marks");
    assert_eq!(screen(&h).tools.marks.len(), 3);
    click(&mut h, "DELETE MARK");
    click_at(&mut h, places[1]);
    assert_eq!(screen(&h).tools.marks.len(), 2);
    click(&mut h, "DELETE ALL");
    assert!(screen(&h).tools.marks.is_empty());
}

#[test]
fn rotating_cursor_turns_by_its_end() {
    let mut h = transmitting();
    click(&mut h, "TOOLS");
    click(&mut h, "CURSOR DISPLAY");
    click(&mut h, "CURSOR TYPE");
    let from = h.get_by_label("CURSOR END").rect().center();
    let to = in_circle(&h, 0.6, 0.6);
    drag(&mut h, from, to);
    let bearing = screen(&h).tools.cursor.bearing.to_degrees();
    assert!((bearing - 45.0).abs() < 1.0, "{bearing}");
    screenshot(&mut h, "rotating_cursor");
}

/// Point of the window over a target of the exercise, while own ship is at
/// the centre and the display is north-up or heading north.
fn over_target(h: &Test, name: &str) -> Pos2 {
    let world = &h.state().world;
    let target = world.targets.iter().find(|t| t.name == name);
    let from_own = target.expect("the target exists").position() - world.own.position();
    let place = from_own * (1.0 / h.state().radar.settings.range_metres());
    in_circle(h, place.x as f32, place.y as f32)
}

fn acquire(h: &mut Test, name: &str) {
    let at = over_target(h, name);
    click_at(h, at);
}

#[test]
fn a_click_acquires_a_target_and_shows_its_data() {
    let mut h = transmitting();
    acquire(&mut h, "Rattrapé");
    acquire(&mut h, "Pêcheur");
    assert_eq!(h.state().radar.tracker.tracks().len(), 2);
    assert_eq!(screen(&h).arpa.selected, Some(TargetId::Track(2)));
    sail(&mut h, 10.0);
    screenshot(&mut h, "acquired");
    sail(&mut h, 110.0);
    acquire(&mut h, "Rattrapé");
    assert_eq!(h.state().radar.tracker.tracks().len(), 2, "only selected");
    assert_eq!(screen(&h).arpa.selected, Some(TargetId::Track(1)));
    screenshot(&mut h, "tracked");

    let at = over_target(&h, "Pêcheur");
    h.hover_at(at);
    let secondary = eframe::egui::PointerButton::Secondary;
    for pressed in [true, false] {
        h.event(Event::PointerButton {
            pos: at,
            button: secondary,
            pressed,
            modifiers: Default::default(),
        });
        h.run();
    }
    assert!(h.state().radar.tracker.get(2).is_none());
}

#[test]
fn vectors_are_true_or_relative() {
    let mut h = transmitting();
    acquire(&mut h, "Rattrapé");
    sail(&mut h, 60.0);
    click(&mut h, "VECTORS");
    assert!(screen(&h).arpa.true_vectors);
    right_click(&mut h, "VECTOR TIME");
    h.event(Event::Text("12".to_owned()));
    h.key_press(Key::Enter);
    h.run();
    assert_eq!(screen(&h).arpa.vector_time, 12.0);
    screenshot(&mut h, "true_vectors");
}

#[test]
fn arpa_menu_counts_and_cancels_targets() {
    let mut h = transmitting();
    acquire(&mut h, "Rattrapé");
    click(&mut h, "ARPA");
    screenshot(&mut h, "arpa_menu");
    click(&mut h, "TARGET ID");
    assert!(!screen(&h).arpa.numbers);
    click(&mut h, "CANCEL ALL TARGETS");
    assert!(h.state().radar.tracker.tracks().is_empty());
    click(&mut h, "EXIT ARPA");
    right_click(&mut h, "ARPA");
    assert!(!screen(&h).arpa.shown);
}

#[test]
fn guard_zones_are_edited_with_the_mouse() {
    let mut h = transmitting();
    let own = h.get_by_label("OWN SHIP").rect();
    let at = move |bearing: f32, radii: f32| {
        let radius = own.width() / 28.0 * 535.0 * radii;
        let (sin, cos) = bearing.to_radians().sin_cos();
        own.center() + vec2(sin, -cos) * radius
    };
    click(&mut h, "AZ");
    click(&mut h, "EDIT 2");
    // From 2 to 3 miles on the 6 mile scale: outer arc, start, then all.
    drag(&mut h, at(20.0, 0.5), at(20.0, 0.75));
    drag(&mut h, at(270.0, 0.5), at(315.0, 0.5));
    drag(&mut h, at(40.0, 1.0 / 3.0), at(40.0, 0.25));
    screenshot(&mut h, "zone_edit");
    let zone = h.state().radar.zones[1];
    assert!(!zone.on, "not while it is being edited");
    assert!((zone.inner() / NM - 1.5).abs() < 0.03);
    assert!((zone.outer() / NM - 4.0).abs() < 0.03);
    assert!((zone.start.to_degrees() - 315.0).abs() < 0.5);
    click(&mut h, "EXIT GUARD ZONES");
    assert!(h.state().radar.zones[1].on);
    assert!(
        h.state().radar.tracker.tracks().is_empty(),
        "clicks were edits"
    );

    sail(&mut h, 60.0);
    screenshot(&mut h, "zone_alarm");
    let alarms = &h.state().radar.alarms;
    assert!(alarms.has(radar::AlarmKind::ZoneEntry, Some(TargetId::Track(1))));
}

#[test]
fn alarms_are_acknowledged_and_listed() {
    let mut h = transmitting();
    // Meets own ship almost bow to bow.
    h.state_mut().radar.settings.set_range_index(7);
    h.run();
    acquire(&mut h, "Opposé");
    h.state_mut().radar.limits.tcpa = 3600.0;
    h.state_mut().radar.limits.bow_range = 0.0;
    sail(&mut h, 60.0);
    assert!(h.state().radar.alarms.pending().is_some());
    screenshot(&mut h, "alarm");
    click(&mut h, "ALARMS");
    assert!(h.state().radar.alarms.pending().is_none());
    right_click(&mut h, "ALARMS");
    screenshot(&mut h, "alarm_list");
    click(&mut h, "menu CPA/TCPA 1");
    assert_eq!(screen(&h).arpa.selected, Some(TargetId::Track(1)));
}

#[test]
fn limits_are_typed_in() {
    let mut h = transmitting();
    click(&mut h, "ARPA");
    click(&mut h, "LIMITS & SETTINGS");
    right_click(&mut h, "CPA LIMIT");
    h.event(Event::Text("0.5".to_owned()));
    h.key_press(Key::Enter);
    h.run();
    click(&mut h, "AUTODROP");
    screenshot(&mut h, "limits");
    assert_eq!(h.state().radar.limits.cpa, 0.5 * NM);
    assert!(h.state().radar.autodrop);
    click(&mut h, "EXIT LIMITS");
    assert_eq!(screen(&h).page, Page::Arpa);
}

#[test]
fn trial_manoeuvre_bends_the_vectors() {
    let mut h = transmitting();
    h.state_mut().radar.settings.set_range_index(7);
    h.run();
    acquire(&mut h, "Opposé");
    sail(&mut h, 60.0);
    click(&mut h, "TRIAL");
    assert!((h.state().radar.trial.speed / KNOT - 14.3).abs() < 0.3);
    right_click(&mut h, "TRIAL CSE");
    h.event(Event::Text("40".to_owned()));
    h.key_press(Key::Enter);
    h.run();
    right_click(&mut h, "TRIAL VECTOR TIME");
    h.event(Event::Text("15".to_owned()));
    h.key_press(Key::Enter);
    h.run();
    click(&mut h, "RUNNING");
    screenshot(&mut h, "trial_relative");
    click(&mut h, "TRIAL VECTORS");
    screenshot(&mut h, "trial_true");
    assert!(screen(&h).arpa.true_vectors);
    let heading = h.state().world.own.heading();
    sail(&mut h, 60.0);
    assert!((h.state().radar.trial.time_left() - 120.0).abs() < 1.0);
    assert!((h.state().world.own.heading() - heading).abs() < 0.01);
    right_click(&mut h, "TRIAL");
    assert_eq!(screen(&h).page, Page::None);
    assert!(h.state().radar.trial.is_running());
    sail(&mut h, 125.0);
    assert!(!h.state().radar.trial.is_running());
}

#[test]
fn past_positions_are_chosen_in_the_arpa_menu() {
    let mut h = transmitting();
    h.state_mut().radar.settings.set_range_index(7);
    h.run();
    acquire(&mut h, "Opposé");
    sail(&mut h, 300.0);
    click(&mut h, "ARPA");
    click(&mut h, "PAST POSN");
    assert!(screen(&h).arpa.past);
    screenshot(&mut h, "past_positions");
    right_click(&mut h, "PAST POSN");
    click(&mut h, "menu 2 MIN");
    assert_eq!(screen(&h).arpa.past_interval, 3);
    click(&mut h, "PAST POSN");
    assert!(!screen(&h).arpa.past);
}

#[test]
fn ais_targets_are_woken_up_then_plotted() {
    let mut h = transmitting();
    h.state_mut().radar.ais.on = true;
    h.state_mut().radar.limits.cpa = 0.0;
    h.state_mut().radar.settings.set_range_index(7);
    sail(&mut h, 15.0);
    assert_eq!(h.state().radar.ais.targets().len(), 3, "not the fisherman");
    screenshot(&mut h, "ais_asleep");
    acquire(&mut h, "Traversier");
    let Some(TargetId::Ais(number)) = screen(&h).arpa.selected else {
        panic!("the first click is for the radio target");
    };
    let target = h.state().radar.ais.get(number).expect("it is heard");
    assert!(target.active);
    screenshot(&mut h, "ais_awake");
    click(&mut h, "TARGET DATA");
    screenshot(&mut h, "ais_identity");

    // Next clicks acquire the echo, then go back and forth.
    acquire(&mut h, "Traversier");
    assert_eq!(screen(&h).arpa.selected, Some(TargetId::Track(1)));
    acquire(&mut h, "Traversier");
    assert_eq!(screen(&h).arpa.selected, Some(TargetId::Ais(number)));

    let silent = h.state_mut().world.targets.iter_mut();
    silent.for_each(|target| target.ais = None);
    sail(&mut h, 75.0);
    screenshot(&mut h, "ais_lost");
    assert!(h.state().radar.ais.targets()[0].is_lost());
    click(&mut h, "ARPA");
    click(&mut h, "AIS DATA");
    assert!(h.state().radar.ais.targets().is_empty());
}

#[test]
fn a_dangerous_ais_target_raises_an_alarm() {
    let mut h = transmitting();
    h.state_mut().radar.ais.on = true;
    h.state_mut().radar.limits.tcpa = 3600.0;
    h.state_mut().radar.settings.set_range_index(7);
    sail(&mut h, 15.0);
    screenshot(&mut h, "ais_danger");
    let alarm = h
        .state()
        .radar
        .alarms
        .pending()
        .expect("two ships are close");
    assert!(matches!(alarm.target, Some(TargetId::Ais(_))));
}
