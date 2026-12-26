//! Windows about the exercise: what is asked, how it went, and the accidents.

use eframe::egui::{Align2, Context, Grid, RichText, Window, vec2};
use sim::World;
use sim::geo::NM;

use crate::exercise::Exercise;
use crate::format;

/// Passing distance under which a manoeuvre was not wide enough.
const WIDE_ENOUGH: f64 = NM;
/// Passing distance counted as a near miss on arrival.
const NEAR_MISS: f64 = 0.5 * NM;
/// Most ships in the list: the closest ones.
const LISTED: usize = 15;

#[derive(Debug, Default)]
pub struct Debrief {
    /// Whether the window about the exercise is open.
    pub open: bool,
    /// Whether the collision was already announced.
    collision_seen: bool,
    /// Same for the stranding.
    aground_seen: bool,
    /// Last arrival announced: the route can be made longer afterwards.
    arrival_seen: Option<f64>,
}

/// What to do after an accident or an arrival.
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
        self.arrival_seen = None;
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
                    if exercise.world.route.is_some() {
                        ui.label(if exercise.is_lawful() {
                            "Les autres navires respectent le RIPAM."
                        } else {
                            "Les autres navires ne respectent pas le RIPAM."
                        });
                    }
                    ui.separator();
                    ui.strong("Bilan : passage au plus près");
                    Grid::new("closest").show(ui, |ui| {
                        let targets = world.targets.iter();
                        let mut passed: Vec<_> =
                            targets.filter_map(|t| Some((t, t.closest()?))).collect();
                        if passed.len() > LISTED {
                            passed.sort_by(|a, b| a.1.0.total_cmp(&b.1.0));
                            passed.truncate(LISTED);
                        }
                        for (target, (range, time)) in passed {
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
        let arrival = world.route.as_ref().and_then(|route| route.arrived());
        let arrival = arrival.filter(|_| self.arrival_seen != arrival);
        let (title, text) = if let Some(collision) = collision {
            let time = format::clock(collision.time);
            let text = format!("Vous avez abordé « {} » à {time}.", collision.name);
            ("Abordage", text)
        } else if let Some(time) = aground {
            let text = format!("Vous avez touché la côte à {}.", format::clock(time));
            ("Échouement", text)
        } else {
            ("Arrivée", arrived(world, arrival?))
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
                    let go_on = if title == "Arrivée" {
                        "Continuer"
                    } else {
                        "Continuer quand même"
                    };
                    if ui.button(go_on).clicked() {
                        after = Some(After::Continue);
                    }
                });
            });
        if after.is_some() {
            match title {
                "Abordage" => self.collision_seen = true,
                "Échouement" => self.aground_seen = true,
                _ => self.arrival_seen = arrival,
            }
        }
        after
    }
}

/// How the passage went.
fn arrived(world: &World, time: f64) -> String {
    let targets = world.targets.iter();
    let passed: Vec<_> = targets
        .filter_map(|t| Some((t.closest()?.0, &t.name)))
        .collect();
    let mut text = format!("Vous êtes arrivé en {}.", format::clock(time));
    if let Some((range, name)) = passed.iter().min_by(|a, b| a.0.total_cmp(&b.0)) {
        text += &format!(
            "\nPassage le plus serré : {:.2} NM, « {name} ».",
            range / NM
        );
    }
    let near = passed.iter().filter(|p| p.0 < NEAR_MISS).count();
    text += &match near {
        0 => "\nAucun navire à moins d'un demi-mille.".to_owned(),
        1 => "\nUn navire à moins d'un demi-mille.".to_owned(),
        _ => format!("\n{near} navires à moins d'un demi-mille."),
    };
    if world.collision().is_some() {
        text += "\nMais il y a eu un abordage.";
    }
    if world.aground().is_some() {
        text += "\nMais vous avez touché la côte.";
    }
    text
}
