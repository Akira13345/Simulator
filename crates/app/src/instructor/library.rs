//! List of exercises, to start, prepare, save and delete them.

use std::path::{Path, PathBuf};

use eframe::egui::{Button, RichText, ScrollArea, TextEdit, Ui};
use sim::{AreaKind, World};

use super::Request;
use crate::exercise::{Exercise, chart_name, file, library};

/// Exercise picked in the list.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Choice {
    Ready(usize),
    Surprise,
    /// An empty chart.
    Blank,
    Saved(PathBuf),
}

pub struct Library {
    folder: PathBuf,
    saved: Vec<PathBuf>,
    choice: Choice,
    /// The exercise picked, or why it cannot be read.
    preview: Option<Result<Exercise, String>>,
    /// Number of surprises drawn since the start.
    draws: u64,
    /// Chart of a new exercise.
    area: Option<AreaKind>,
    title: String,
    /// What happened to the latest file.
    message: String,
    /// File to delete, once confirmed.
    doomed: Option<PathBuf>,
}

impl Default for Library {
    fn default() -> Self {
        // Tests must not touch the exercises of the user.
        let folder = if cfg!(test) {
            std::env::temp_dir().join(format!("simulator-tests-{}", std::process::id()))
        } else {
            file::folder()
        };
        Self::new(folder)
    }
}

/// Whether the other ships will give way during a passage.
fn traffic_choice(exercise: &mut Exercise, ui: &mut Ui) {
    let before = exercise.is_lawful();
    let mut is_lawful = before;
    ui.strong("Les autres navires");
    ui.radio_value(&mut is_lawful, true, "Respectent le RIPAM")
        .on_hover_text("Ils s'écartent quand la règle le demande, et tiennent leur route sinon");
    ui.radio_value(&mut is_lawful, false, "Ne respectent pas le RIPAM")
        .on_hover_text("Ils s'évitent entre eux, mais ne s'écartent jamais de vous");
    if is_lawful != before {
        exercise.set_lawful(is_lawful);
    }
    ui.add_space(4.0);
}

impl Library {
    pub fn new(folder: PathBuf) -> Self {
        Self {
            saved: file::list(&folder),
            folder,
            choice: Choice::Ready(0),
            preview: None,
            draws: 0,
            area: None,
            title: String::new(),
            message: String::new(),
            doomed: None,
        }
    }

    pub fn show(&mut self, world: &World, current: &Exercise, ui: &mut Ui) -> Option<Request> {
        ui.add_space(6.0);
        let mut picked = None;
        let height = (ui.available_height() - 330.0).max(120.0);
        ScrollArea::vertical()
            .id_salt("list")
            .max_height(height)
            .auto_shrink([false, true])
            .show(ui, |ui| picked = self.list(world, ui));
        if let Some(choice) = picked {
            if choice == Choice::Surprise {
                self.draws += 1;
            }
            self.choice = choice;
            self.preview = None;
            self.doomed = None;
        }

        ui.separator();
        let mut request = None;
        let below = 92.0;
        ScrollArea::vertical()
            .id_salt("preview")
            .max_height((ui.available_height() - below).max(80.0))
            .auto_shrink([false, true])
            .show(ui, |ui| request = self.preview(world, ui));
        ui.separator();
        self.keep(world, current, ui);
        request
    }

    fn list(&self, world: &World, ui: &mut Ui) -> Option<Choice> {
        let mut picked = None;
        let mut row = |ui: &mut Ui, choice: Choice, name: &str| {
            let is_chosen = self.choice == choice;
            let button = Button::selectable(is_chosen, name).truncate();
            if ui.add(button).clicked() {
                picked = Some(choice);
            }
        };
        row(ui, Choice::Blank, "Nouvel exercice");
        ui.add_space(4.0);
        // The person's own come first, or they would be below the edge.
        if !self.saved.is_empty() {
            ui.strong("Mes exercices");
            for path in &self.saved {
                row(ui, Choice::Saved(path.clone()), &file::name(path));
            }
            ui.add_space(4.0);
        }
        ui.strong("Exercices prêts");
        for (i, ready) in library::READY.into_iter().enumerate() {
            row(ui, Choice::Ready(i), &ready(world.own.model()).title);
        }
        row(ui, Choice::Surprise, "Exercice surprise");
        picked
    }

    /// The exercise picked, made for the ship under command.
    fn open(&self, world: &World) -> Result<Exercise, String> {
        let model = world.own.model();
        match &self.choice {
            Choice::Ready(i) => Ok(library::READY[*i](model)),
            Choice::Surprise => {
                let now = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map_or(0, |t| t.as_millis() as u64);
                Ok(library::surprise(model, now + self.draws))
            }
            Choice::Blank => Ok(library::blank(self.area, model)),
            Choice::Saved(path) => file::load(path),
        }
    }

    fn preview(&mut self, world: &World, ui: &mut Ui) -> Option<Request> {
        // Another ship changes the built-in exercises.
        let model = world.own.model();
        let is_saved = matches!(self.choice, Choice::Saved(_));
        let is_current = match &self.preview {
            Some(Ok(exercise)) => is_saved || exercise.world.own.model() == model,
            Some(Err(_)) => true,
            None => false,
        };
        if !is_current {
            let was_unlawful = matches!(&self.preview, Some(Ok(before)) if !before.is_lawful());
            let mut opened = self.open(world);
            if let Ok(exercise) = &mut opened
                && was_unlawful
            {
                exercise.set_lawful(false);
            }
            self.preview = Some(opened);
        }
        let exercise = match self.preview.as_mut()? {
            Ok(exercise) => exercise,
            Err(reason) => {
                let text = format!("Ce fichier ne peut pas être lu : {reason}");
                ui.colored_label(ui.visuals().error_fg_color, text);
                return None;
            }
        };

        ui.label(RichText::new(&exercise.title).strong());
        if !exercise.briefing.is_empty() {
            ui.label(&exercise.briefing);
        }
        ui.add_space(4.0);
        if self.choice == Choice::Blank {
            ui.label(
                "Une carte vide, avec votre navire. «\u{a0}Préparer\u{a0}», puis clic droit sur la carte.",
            );
            ui.strong("Carte");
            let before = self.area;
            for area in std::iter::once(None).chain(AreaKind::ALL.map(Some)) {
                ui.radio_value(&mut self.area, area, chart_name(area));
            }
            if self.area != before {
                self.preview = None;
                return None;
            }
            ui.add_space(4.0);
        } else if exercise.world.route.is_some() {
            traffic_choice(exercise, ui);
        }
        let mut play = None;
        ui.horizontal(|ui| {
            let start = Button::new("Commencer").fill(ui.visuals().selection.bg_fill);
            if ui
                .add(start)
                .on_hover_text("Lance l'exercice sur la passerelle, radar en marche")
                .clicked()
            {
                play = Some(true);
            }
            if ui
                .button("Préparer")
                .on_hover_text("Charge l'exercice en pause, pour le modifier avant")
                .clicked()
            {
                play = Some(false);
            }
        });
        let source = match self.choice {
            Choice::Ready(i) => Some(library::READY[i]),
            _ => None,
        };
        let request = play.map(|play| Request::Load {
            exercise: Box::new(exercise.clone()),
            source,
            play,
        });
        if let Choice::Saved(path) = self.choice.clone() {
            self.delete(&path, ui);
        }
        request
    }

    fn delete(&mut self, path: &Path, ui: &mut Ui) {
        if self.doomed.as_deref() != Some(path) {
            if ui.small_button("Supprimer cet exercice").clicked() {
                self.doomed = Some(path.to_owned());
            }
            return;
        }
        ui.horizontal(|ui| {
            ui.label("Supprimer pour de bon ?");
            if ui.button("Oui").clicked() {
                self.message = match std::fs::remove_file(path) {
                    Ok(()) => "Exercice supprimé".to_owned(),
                    Err(error) => format!("Suppression impossible : {error}"),
                };
                self.saved = file::list(&self.folder);
                self.choice = Choice::Ready(0);
                self.preview = None;
                self.doomed = None;
            }
            if ui.button("Non").clicked() {
                self.doomed = None;
            }
        });
    }

    /// Saves the present situation as a new exercise.
    fn keep(&mut self, world: &World, current: &Exercise, ui: &mut Ui) {
        let title = ui.strong("Enregistrer la situation actuelle").id;
        ui.horizontal(|ui| {
            let hint = TextEdit::singleline(&mut self.title)
                .hint_text("Nom de l'exercice")
                .char_limit(60)
                .desired_width(ui.available_width() - 90.0);
            ui.add(hint).labelled_by(title);
            let is_named = !self.title.trim().is_empty();
            let path = file::path(&self.folder, &self.title);
            let label = if self.saved.contains(&path) {
                "Remplacer"
            } else {
                "Enregistrer"
            };
            if ui.add_enabled(is_named, Button::new(label)).clicked() {
                let exercise = Exercise {
                    title: self.title.trim().to_owned(),
                    world: world.clone(),
                    ..current.clone()
                };
                self.message = match file::save(&path, &exercise) {
                    Ok(()) => "Exercice enregistré".to_owned(),
                    Err(error) => format!("Enregistrement impossible : {error}"),
                };
                self.saved = file::list(&self.folder);
                self.choice = Choice::Saved(path);
                self.preview = None;
            }
        });
        ui.weak(&self.message);
    }
}
