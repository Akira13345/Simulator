//! Bar shown under every screen: which screen, and how the exercise plays.

use eframe::egui::{Align, ComboBox, Layout, Panel, Ui};
use sim::ShipModel;

use crate::format;
use crate::simulator::{RATES, Screen, Simulator};

const SCREENS: [(Screen, &str, &str); 5] = [
    (Screen::Bridge, "Passerelle", "B"),
    (Screen::Outside, "Vue", "V"),
    (Screen::Conning, "Conduite", "C"),
    (Screen::Radar, "Radar", "R"),
    (Screen::Instructor, "Instructeur", "I"),
];

pub fn show(sim: &mut Simulator, ui: &mut Ui) {
    Panel::bottom("session").show(ui, |ui| contents(sim, ui));
}

fn contents(sim: &mut Simulator, ui: &mut Ui) {
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        for (screen, name, key) in SCREENS {
            ui.selectable_value(&mut sim.screen, screen, name)
                .on_hover_text(format!("Touche {key}"));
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
        ui.monospace(format::clock(sim.world.time()));
        ui.separator();
        let position = sim.world.frame.to_geo(sim.world.own.position());
        ui.monospace(format::position(position));

        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let current = sim.world.own.model();
            let mut chosen = current;
            if ui.button("Recommencer").clicked() {
                sim.restart(current);
            }
            ComboBox::from_id_salt("own ship")
                .selected_text(ship_name(current))
                .show_ui(ui, |ui| {
                    for model in ShipModel::ALL {
                        ui.selectable_value(&mut chosen, model, ship_name(model));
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

fn ship_name(model: ShipModel) -> &'static str {
    match model {
        ShipModel::Container => "Porte-conteneurs 300 m",
        ShipModel::Bulk => "Vraquier 225 m",
        ShipModel::Ferry => "Ferry 185 m",
    }
}
