//! Screen of the instructor: choosing, preparing and watching an exercise.

mod chart;
mod library;
mod settings;
mod ship;
mod table;
#[cfg(test)]
mod tests;

use eframe::egui::{CentralPanel, Frame, Panel, Ui};
use sim::{ShipModel, World};

use crate::exercise::{Exercise, Ready};
use chart::Chart;
use library::Library;

pub use settings::weather;

/// What the instructor is looking at.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum Selection {
    #[default]
    Own,
    Target(usize),
    Shower(usize),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum Tab {
    #[default]
    Ship,
    Weather,
    Faults,
    Exercise,
}

/// What the instructor asked for.
pub enum Request {
    /// Load an exercise, and play it at once or only prepare it. A built-in
    /// one can be made again for another ship.
    Load {
        exercise: Box<Exercise>,
        source: Option<Ready>,
        play: bool,
    },
}

#[derive(Default)]
pub struct Instructor {
    chart: Chart,
    library: Library,
    selection: Selection,
    tab: Tab,
}

impl Instructor {
    /// Forgets what belonged to the previous exercise.
    pub fn restart(&mut self) {
        self.selection = Selection::Own;
        self.chart.follow();
    }

    pub fn show(
        &mut self,
        world: &mut World,
        exercise: &mut Exercise,
        ui: &mut Ui,
    ) -> Option<Request> {
        // The ship may have been removed, or another exercise loaded.
        let exists = match self.selection {
            Selection::Own => true,
            Selection::Target(i) => i < world.targets.len(),
            Selection::Shower(i) => i < world.showers.len(),
        };
        if !exists {
            self.selection = Selection::Own;
        }

        let mut request = None;
        Panel::left("exercises")
            .default_size(270.0)
            .size_range(220.0..=380.0)
            .show(ui, |ui| {
                request = self.library.show(world, exercise, ui);
            });
        Panel::right("properties")
            .default_size(290.0)
            .size_range(260.0..=380.0)
            .show(ui, |ui| self.properties(world, exercise, ui));
        Panel::bottom("targets")
            .default_size(170.0)
            .size_range(70.0..=400.0)
            .resizable(true)
            .show(ui, |ui| {
                let clicked = table::show(world, self.selection, ui);
                self.select(clicked);
            });
        CentralPanel::default().frame(Frame::NONE).show(ui, |ui| {
            let chosen = self.chart.show(world, self.selection, ui);
            self.select(chosen);
        });
        request
    }

    fn select(&mut self, chosen: Option<Selection>) {
        if let Some(selection) = chosen {
            self.selection = selection;
            self.tab = match selection {
                Selection::Shower(_) => Tab::Weather,
                _ => Tab::Ship,
            };
        }
    }

    fn properties(&mut self, world: &mut World, exercise: &mut Exercise, ui: &mut Ui) {
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            for (tab, name) in [
                (Tab::Ship, "Navire"),
                (Tab::Weather, "Météo"),
                (Tab::Faults, "Pannes"),
                (Tab::Exercise, "Consigne"),
            ] {
                ui.selectable_value(&mut self.tab, tab, name);
            }
        });
        ui.separator();
        eframe::egui::ScrollArea::vertical().show(ui, |ui| match self.tab {
            Tab::Ship => match self.selection {
                Selection::Target(index) => {
                    if ship::target(world, index, ui) {
                        world.targets.remove(index);
                        self.selection = Selection::Own;
                    }
                }
                _ => ship::own(world, ui),
            },
            Tab::Weather => {
                settings::weather(world, ui);
                ui.separator();
                settings::showers(world, ui);
            }
            Tab::Faults => settings::faults(&mut world.own.faults, ui),
            Tab::Exercise => settings::exercise(world, exercise, ui),
        });
    }
}

/// Name of a ship that can be commanded.
pub fn model_name(model: ShipModel) -> &'static str {
    match model {
        ShipModel::Container => "Porte-conteneurs 300 m",
        ShipModel::Bulk => "Vraquier 225 m",
        ShipModel::Ferry => "Ferry 185 m",
        ShipModel::Coaster => "Caboteur 90 m",
        ShipModel::Vlcc => "Pétrolier géant 333 m",
        ShipModel::Gas => "Méthanier 295 m",
        ShipModel::Cruise => "Paquebot 330 m",
        ShipModel::CarCarrier => "Roulier 200 m",
        ShipModel::Tug => "Remorqueur 32 m",
        ShipModel::Supply => "Ravitailleur 85 m",
    }
}
