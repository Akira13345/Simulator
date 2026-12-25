//! Table of the other ships, with their closest approach.

use eframe::egui::{Color32, Grid, RichText, ScrollArea, Ui};
use sim::geo::NM;
use sim::{Approach, World};

use super::Selection;
use super::ship::kind_name;
use crate::format;

/// Approaches closer than this, and sooner, are shown in red.
pub const DANGER_RANGE: f64 = 1.0 * NM;
pub const DANGER_TIME: f64 = 15.0 * 60.0;
pub const DANGER: Color32 = Color32::from_rgb(255, 110, 100);

const COLUMNS: [&str; 9] = [
    "Navire",
    "Type",
    "Cap",
    "Vitesse",
    "Relèvement",
    "Distance",
    "CPA",
    "TCPA",
    "Au plus près",
];

pub fn is_dangerous(approach: &Approach) -> bool {
    approach.cpa < DANGER_RANGE && (0.0..DANGER_TIME).contains(&approach.tcpa)
}

pub fn miles(metres: f64) -> String {
    format!("{:.2} NM", metres / NM)
}

/// Minutes and seconds, with a sign once the closest approach has passed.
pub fn minutes(seconds: f64) -> String {
    let sign = if seconds < 0.0 { "-" } else { "" };
    let total = seconds.abs().min(99.0 * 60.0) as u32;
    format!("{sign}{}:{:02}", total / 60, total % 60)
}

/// Returns the ship clicked.
pub fn show(world: &World, selection: Selection, ui: &mut Ui) -> Option<Selection> {
    let mut clicked = None;
    ui.add_space(4.0);
    if world.targets.is_empty() {
        ui.weak("Aucun autre navire. Clic droit sur la carte pour en ajouter un.");
    }
    ScrollArea::both().auto_shrink(false).show(ui, |ui| {
        Grid::new("ships")
            .striped(true)
            .min_col_width(56.0)
            .show(ui, |ui| {
                for name in COLUMNS {
                    ui.weak(name);
                }
                ui.end_row();
                for (i, target) in world.targets.iter().enumerate() {
                    let this = Selection::Target(i);
                    ui.push_id(i, |ui| {
                        if ui
                            .selectable_label(selection == this, &target.name)
                            .clicked()
                        {
                            clicked = Some(this);
                        }
                    });
                    ui.label(kind_name(target.kind));
                    ui.monospace(format::bearing(target.heading()));
                    ui.monospace(format::knots(target.speed()));
                    let offset = target.position() - world.own.position();
                    ui.monospace(format::bearing(offset.bearing()));
                    ui.monospace(miles(offset.length()));
                    let approach = world.approach(target);
                    let colour = if is_dangerous(&approach) {
                        DANGER
                    } else {
                        ui.visuals().text_color()
                    };
                    for text in [miles(approach.cpa), minutes(approach.tcpa)] {
                        ui.label(RichText::new(text).monospace().color(colour));
                    }
                    let closest = target.closest().map_or_else(String::new, |(range, time)| {
                        format!("{} à {}", miles(range), format::clock(time))
                    });
                    ui.monospace(closest);
                    ui.end_row();
                }
            });
    });
    clicked
}
