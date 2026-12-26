//! Ships heard on the radio: symbols and data they send.

use eframe::egui::{Align2, Pos2, Shape, Stroke, Vec2, pos2, vec2};
use radar::{AisTarget, AlarmKind, Scanner, TargetId};
use sim::ais::NavStatus;
use sim::{VesselKind, World};

use super::canvas::Canvas;
use super::video::{self, Chart};
use super::{MENU, RadarScreen};
use crate::format;

/// Half of the base, then height of the triangle, asleep and awake.
const ASLEEP: (f32, f32) = (6.0, 18.0);
const AWAKE: (f32, f32) = (8.0, 24.0);
/// Heading line, from the tip of the triangle.
const HEADING_LINE: f32 = 26.0;
/// Mark at its end when the ship is turning.
const TURN_MARK: f32 = 8.0;

fn status_name(status: NavStatus) -> &'static str {
    match status {
        NavStatus::UnderWay => "UNDER WAY (ENGINE)",
        NavStatus::AtAnchor => "AT ANCHOR",
        NavStatus::NotUnderCommand => "NOT UNDER COMMAND",
        NavStatus::RestrictedManoeuvrability => "RESTRICTED MANOEUVR.",
        NavStatus::ConstrainedByDraught => "CONSTR. BY DRAUGHT",
        NavStatus::Moored => "MOORED",
        NavStatus::Aground => "AGROUND",
        NavStatus::Fishing => "ENGAGED IN FISHING",
        NavStatus::UnderSail => "UNDER WAY SAILING",
    }
}

/// Type of ship, as the radio messages classify it.
fn type_name(kind: VesselKind) -> &'static str {
    match kind {
        VesselKind::Container | VesselKind::Bulk | VesselKind::Coaster | VesselKind::CarCarrier => {
            "CARGO"
        }
        VesselKind::Tanker | VesselKind::Vlcc | VesselKind::Gas => "TANKER",
        VesselKind::Ferry | VesselKind::Cruise => "PASSENGER",
        VesselKind::Supply => "OFFSHORE",
        VesselKind::Fishing => "FISHING",
        VesselKind::Sailing => "SAILING",
        VesselKind::Tug => "TUG",
    }
}

/// Corners of a triangle whose centre is on the ship, the tip first.
fn triangle(at: Pos2, ahead: Vec2, (half, height): (f32, f32)) -> [Pos2; 3] {
    let right = vec2(-ahead.y, ahead.x);
    let back = at - ahead * (height / 3.0);
    [
        at + ahead * (height * 2.0 / 3.0),
        back + right * half,
        back - right * half,
    ]
}

impl RadarScreen {
    pub(super) fn draw_ais(
        &self,
        c: &Canvas,
        chart: &Chart,
        world: &World,
        radar: &Scanner,
        lit: bool,
    ) {
        for target in radar.ais.targets() {
            let id = TargetId::Ais(target.number());
            let contact = target.contact(world);
            let at = chart.place(contact.position);
            let ahead = chart.direction(target.heading());
            let is_danger = radar.alarms.has(AlarmKind::Approach, Some(id));
            let colour = if target.is_lost() {
                c.palette.lost
            } else if is_danger || radar.alarms.of(id).is_some() {
                c.palette.danger
            } else {
                c.palette.target
            };
            let stroke = Stroke::new(1.3, colour);
            // It blinks until the alarm is acknowledged.
            let hidden = radar.alarms.of(id).is_some_and(|a| !a.acknowledged) && !lit;
            if target.active && !target.is_lost() {
                self.draw_movement(c, chart, &contact, radar, world, stroke, true);
            }
            if hidden || !video::inside(at) {
                continue;
            }
            if target.active {
                draw_awake(c, at, ahead, target, stroke);
            } else {
                let corners = triangle(at, ahead, ASLEEP);
                video::outline(c, &corners, stroke, false);
            }
            if self.arpa.numbers {
                let label = target.number().to_string();
                let place = at + vec2(-14.0, 14.0);
                c.text(place, Align2::RIGHT_TOP, &label, 16.0, colour);
            }
        }
    }
}

fn draw_awake(c: &Canvas, at: Pos2, ahead: Vec2, target: &AisTarget, stroke: Stroke) {
    let corners = triangle(at, ahead, AWAKE);
    video::outline(c, &corners, stroke, false);
    let right = vec2(-ahead.y, ahead.x);
    if target.is_lost() {
        let across = right * AWAKE.1 * 0.7;
        video::segment(c, [at - across, at + across], stroke, false);
        return;
    }
    let end = corners[0] + ahead * HEADING_LINE;
    video::segment(c, [corners[0], end], stroke, false);
    if let Some(side) = target.turning() {
        let mark = end + right * (TURN_MARK * side as f32);
        video::segment(c, [end, mark], stroke, false);
    }
}

/// Second page of the target box: what the ship says about itself.
pub fn identity_box(c: &Canvas, target: &AisTarget) {
    let white = c.palette.highlight;
    let identity = target.identity();
    let row = |number: usize, name: &str, value: &str| {
        let y = 451.0 + 35.0 * number as f32;
        let left = pos2(MENU.left() + 16.0, y);
        c.text(left, Align2::LEFT_CENTER, name, 20.0, white);
        let right = pos2(MENU.right() - 14.0, y);
        c.text(right, Align2::RIGHT_CENTER, value, 20.0, white);
    };
    row(0, "MMSI", &format!("{:09}", identity.mmsi));
    row(1, "HEADING", &format::bearing(target.heading()));
    row(2, status_name(identity.status), "");
    row(3, "TYPE", type_name(target.kind()));
    row(4, "IMO NUM", &identity.imo.to_string());
    row(5, "CALL SIGN", &identity.call_sign);
    row(6, &identity.name, "");
    row(7, &identity.destination, "");
}

/// Sign, before its number, of a target heard on the radio.
pub fn title_mark(c: &Canvas, at: Pos2) {
    let corners = [vec2(-7.0, 0.0), vec2(6.0, -7.0), vec2(6.0, 7.0)].map(|corner| at + corner);
    let corners = corners.map(|corner| c.to_screen(corner)).to_vec();
    let stroke = Stroke::new(1.3, c.palette.highlight);
    c.add(Shape::closed_line(corners, stroke));
}
