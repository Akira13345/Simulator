//! Bar shown under every screen: which screen, and how the exercise plays.

use eframe::egui::{Align, ComboBox, Layout, Panel, Ui};
use sim::ShipModel;

use crate::format;
use crate::instructor::model_name;
use crate::simulator::{RATES, Screen, Simulator};
use crate::windows::Window;

const SCREENS: [(Screen, &str, &str); 5] = [
    (Screen::Bridge, "Passerelle", "B"),
    (Screen::Outside, "Vue", "V"),
    (Screen::Conning, "Conduite", "C"),
    (Screen::Radar, "Radar", "R"),
    (Screen::Instructor, "Instructeur", "I"),
];

/// Width taken by the position and what follows it.
const ROOM: f32 = 600.0;

pub fn show(sim: &mut Simulator, ui: &mut Ui) {
    Panel::bottom("session").show(ui, |ui| contents(sim, ui));
}

fn contents(sim: &mut Simulator, ui: &mut Ui) {
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        for (screen, name, key) in SCREENS {
            let button = ui
                .selectable_label(sim.screen == screen, name)
                .on_hover_text(format!("Touche {key}"));
            if button.clicked() {
                sim.choose(Window::Main, screen, ui.ctx());
            }
        }
        let is_open = sim.second.screen.is_some();
        let button = ui.selectable_label(is_open, "2 écrans").on_hover_text(
            "Touche D : le radar dans une deuxième fenêtre, la navigation dans celle-ci",
        );
        if button.clicked() {
            sim.toggle_second_window();
        }
        ui.separator();
        let label = if sim.paused { "Reprendre" } else { "Pause" };
        if ui.button(label).clicked() {
            sim.paused = !sim.paused;
        }
        for rate in RATES {
            ui.selectable_value(&mut sim.rate, rate, format!("×{rate}"));
        }
        ui.separator();
        ui.toggle_value(&mut sim.debrief.open, "Exercice")
            .on_hover_text("Consigne, bilan et corrigé");
        ui.monospace(format::clock(sim.world.time()));
        // The position goes first when the window is narrow.
        if ui.available_width() > ROOM {
            ui.separator();
            let position = sim.world.frame.to_geo(sim.world.own.position());
            ui.monospace(format::position(position));
        }

        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let current = sim.world.own.model();
            let mut chosen = current;
            if ui.button("Recommencer").clicked() {
                sim.restart(current);
            }
            ComboBox::from_id_salt("own ship")
                .selected_text(model_name(current))
                .show_ui(ui, |ui| {
                    for model in ShipModel::ALL {
                        ui.selectable_value(&mut chosen, model, model_name(model));
                    }
                })
                .response
                .on_hover_text("Changer de navire recommence l'exercice");
            if chosen != current {
                sim.restart(chosen);
            }
        });
    });
    ui.add_space(4.0);
}
