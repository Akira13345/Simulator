//! Windows about the exercise: what is asked, how it went, and the accidents.

use eframe::egui::{Align2, Context, Grid, RichText, Window, vec2};
use sim::World;
use sim::geo::NM;

use crate::exercise::Exercise;
use crate::format;

/// Passing distance under which a manoeuvre was not wide enough.
const WIDE_ENOUGH: f64 = NM;

#[derive(Debug, Default)]
pub struct Debrief {
    /// Whether the window about the exercise is open.
    pub open: bool,
    /// Whether the collision was already announced.
    collision_seen: bool,
    /// Same for the stranding.
    aground_seen: bool,
}

/// What to do after an accident.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum After {
    Restart,
    Continue,
}

impl Debrief {
    /// Forgets what belonged to the previous exercise.
    pub fn restart(&mut self) {
        self.collision_seen = false;
        self.aground_seen = false;
    }

    pub fn show(&mut self, world: &World, exercise: &Exercise, ctx: &Context) -> Option<After> {
        if self.open {
            Window::new("Exercice en cours")
                .open(&mut self.open)
                .default_width(380.0)
                .default_pos([24.0, 80.0])
                .show(ctx, |ui| {
                    ui.strong(&exercise.title);
                    ui.label(&exercise.briefing);
                    ui.separator();
                    ui.strong("Bilan : passage au plus près");
                    Grid::new("closest").show(ui, |ui| {
                        for target in &world.targets {
                            let Some((range, time)) = target.closest() else {
                                continue;
                            };
                            let is_past = world.approach(target).tcpa < 0.0;
                            let verdict = match (is_past, range < WIDE_ENOUGH) {
                                (false, _) => "se rapproche encore",
                                (true, true) => "trop près",
                                (true, false) => "paré",
                            };
                            ui.label(&target.name);
                            ui.monospace(format!("{:.2} NM", range / NM));
                            ui.monospace(format::clock(time));
                            ui.label(verdict);
                            ui.end_row();
                        }
                    });
                    if !exercise.answer.is_empty() {
                        ui.separator();
                        ui.collapsing("Corrigé", |ui| ui.label(&exercise.answer));
                    }
                });
        }
        let collision = world.collision().filter(|_| !self.collision_seen);
        let aground = world.aground().filter(|_| !self.aground_seen);
        let (title, text, seen) = if let Some(collision) = collision {
            let time = format::clock(collision.time);
            let text = format!("Vous avez abordé « {} » à {time}.", collision.name);
            ("Abordage", text, &mut self.collision_seen)
        } else {
            let text = format!("Vous avez touché la côte à {}.", format::clock(aground?));
            ("Échouement", text, &mut self.aground_seen)
        };
        let mut after = None;
        Window::new(title)
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, vec2(0.0, 0.0))
            .show(ctx, |ui| {
                ui.label(RichText::new(text).strong());
                ui.horizontal(|ui| {
                    if ui.button("Recommencer l'exercice").clicked() {
                        after = Some(After::Restart);
                    }
                    if ui.button("Continuer quand même").clicked() {
                        after = Some(After::Continue);
                    }
                });
            });
        *seen = after.is_some();
        after
    }
}
