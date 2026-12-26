//! Weather, showers and failures.

use eframe::egui::{Slider, TextEdit, Ui};
use sim::geo::{KNOT, NM};
use sim::{Faults, Shower, Vec2, World};

use crate::exercise::{Exercise, chart_name, set_lawful};

/// Slider for a value kept in other units than the ones shown.
fn slider(ui: &mut Ui, value: &mut f64, unit: f64, most: f64, (suffix, name): (&str, &str)) {
    let mut shown = *value / unit;
    let slider = Slider::new(&mut shown, 0.0..=most)
        .max_decimals(1)
        .suffix(suffix)
        .text(name);
    if ui.add(slider).changed() {
        *value = shown * unit;
    }
}

/// Slider for a direction.
fn direction(ui: &mut Ui, value: &mut f64, name: &str) {
    let mut degrees = value.to_degrees().round();
    let slider = Slider::new(&mut degrees, 0.0..=359.0)
        .fixed_decimals(0)
        .suffix("°")
        .text(name);
    if ui.add(slider).changed() {
        *value = degrees.to_radians();
    }
}

/// What is told to the officer, and what concerns the whole exercise.
pub fn exercise(world: &mut World, exercise: &mut Exercise, ui: &mut Ui) {
    ui.label(format!(
        "Carte : {}",
        chart_name(world.area.map(|area| area.kind))
    ));
    ui.add_space(4.0);
    for (name, text, rows) in [
        ("Consigne", &mut exercise.briefing, 6),
        ("Corrigé", &mut exercise.answer, 4),
    ] {
        let title = ui.strong(name).id;
        let field = TextEdit::multiline(text)
            .desired_rows(rows)
            .desired_width(f32::INFINITY)
            .char_limit(2000);
        ui.add(field).labelled_by(title);
        ui.add_space(4.0);
    }
    ui.strong(format!("Autres navires : {}", world.targets.len()));
    ui.add_enabled_ui(!world.targets.is_empty(), |ui| {
        if ui
            .button("Tous respectent le RIPAM")
            .on_hover_text("Ils s'écartent quand la règle le demande")
            .clicked()
        {
            set_lawful(world, true);
        }
        if ui
            .button("Aucun ne s'écarte de moi")
            .on_hover_text("Ils s'évitent entre eux, mais jamais vous")
            .clicked()
        {
            set_lawful(world, false);
        }
        if ui.button("Enlever tous les navires").clicked() {
            world.targets.clear();
        }
    });
    ui.add_space(4.0);
    ui.strong("Ma route");
    let Some(route) = &world.route else {
        ui.weak("Aucune : « Tracer ma route », au-dessus de la carte, ou sur l'ECDIS.");
        return;
    };
    let count = route.points().len();
    ui.label(format!("{count} points, {:.1} NM", route.length() / NM));
    if ui.button("Effacer ma route").clicked() {
        world.route = None;
    }
}

/// Weather and time, everywhere at once.
pub fn weather(world: &mut World, ui: &mut Ui) {
    ui.spacing_mut().slider_width = 120.0;
    let mut hour = world.time_of_day() / 3600.0;
    let clock = |hour: f64, _| {
        let minutes = (hour * 60.0).round() as u32;
        format!("{:02} h {:02}", minutes / 60, minutes % 60)
    };
    let time = Slider::new(&mut hour, 0.0..=23.99)
        .custom_formatter(clock)
        .text("Heure UTC");
    if ui.add(time).changed() {
        world.start_time = hour * 3600.0 - world.time();
    }
    let env = &mut world.environment;
    let mut miles = env.visibility / NM;
    let visibility = Slider::new(&mut miles, 0.1..=30.0)
        .logarithmic(true)
        .max_decimals(1)
        .suffix(" NM")
        .text("Visibilité");
    if ui.add(visibility).changed() {
        env.visibility = miles * NM;
    }
    slider(ui, &mut env.clouds, 0.01, 100.0, (" %", "Nuages"));
    slider(ui, &mut env.wind_speed, KNOT, 55.0, (" nd", "Vent"));
    direction(ui, &mut env.wind_from, "Vent venant du");
    slider(ui, &mut env.current_drift, KNOT, 6.0, (" nd", "Courant"));
    direction(ui, &mut env.current_set, "Courant portant au");
    ui.weak(format!(
        "Vagues de {:.1} m, selon le vent",
        env.wave_height()
    ));
}

pub fn showers(world: &mut World, ui: &mut Ui) {
    ui.strong("Averses");
    let mut removed = None;
    for (i, shower) in world.showers.iter_mut().enumerate() {
        ui.push_id(i, |ui| {
            ui.horizontal(|ui| {
                ui.label(format!("Averse {}", i + 1));
                if ui.small_button("Enlever").clicked() {
                    removed = Some(i);
                }
            });
            slider(ui, &mut shower.rate, 1.0, 60.0, (" mm/h", "Pluie"));
            let mut miles = shower.radius / NM;
            let radius = Slider::new(&mut miles, 0.2..=5.0).suffix(" NM");
            if ui.add(radius.max_decimals(1).text("Rayon")).changed() {
                shower.radius = miles * NM;
            }
        });
    }
    if let Some(i) = removed {
        world.showers.remove(i);
    }
    if ui
        .button("Ajouter une averse")
        .on_hover_text("Elle apparaît au vent, et se déplace sur la carte à la souris")
        .clicked()
    {
        let upwind = Vec2::from_bearing(world.environment.wind_from, 3.0 * NM);
        world.showers.push(Shower {
            position: world.own.position() + upwind,
            radius: NM,
            rate: 20.0,
        });
    }
}

pub fn faults(faults: &mut Faults, ui: &mut Ui) {
    ui.label("Pannes de votre navire, tout de suite et tant que la case est cochée.");
    ui.add_space(4.0);
    ui.strong("Navire");
    let row = |ui: &mut Ui, on: &mut bool, name: &str, help: &str| {
        ui.checkbox(on, name).on_hover_text(help);
    };
    row(
        ui,
        &mut faults.engine,
        "Machine arrêtée",
        "La machine stoppe et ne repart pas",
    );
    row(
        ui,
        &mut faults.steering,
        "Barre bloquée",
        "Plus de pompe : le safran reste où il est",
    );
    ui.add_space(4.0);
    ui.strong("Radar");
    row(
        ui,
        &mut faults.radar_signal,
        "Pas de signal",
        "L'émetteur est en panne : plus aucun écho",
    );
    row(
        ui,
        &mut faults.arpa,
        "Panne ARPA",
        "Les cibles suivies sont perdues et ne peuvent plus être acquises",
    );
    row(
        ui,
        &mut faults.interference,
        "Interférences",
        "Spirales de points dues au radar d'un autre navire",
    );
    row(
        ui,
        &mut faults.noise,
        "Bruit",
        "Le récepteur est bruyant : il faut baisser le gain",
    );
    row(
        ui,
        &mut faults.ais,
        "Panne AIS",
        "Plus aucun message des autres navires",
    );
    ui.add_space(6.0);
    if ui.button("Tout réparer").clicked() {
        *faults = Faults::default();
    }
}
