//! Conning screen: ship controls and instruments.

use eframe::egui::{
    self, Align, Color32, ComboBox, DragValue, Layout, Panel, RichText, Slider, Ui,
};
use sim::geo::{KNOT, wrap_tau};
use sim::ship::MAX_RUDDER;
use sim::{EngineOrder, ShipModel, SteeringMode};

use crate::simulator::{RATES, Simulator};
use crate::{format, plan_view};

const AHEAD: Color32 = Color32::from_rgb(38, 110, 62);
const ASTERN: Color32 = Color32::from_rgb(140, 48, 44);
const STOP: Color32 = Color32::from_rgb(150, 116, 30);

pub fn show(sim: &mut Simulator, ui: &mut Ui) {
    Panel::top("instruments").show(ui, |ui| instruments(sim, ui));
    Panel::bottom("session").show(ui, |ui| session(sim, ui));
    Panel::right("controls")
        .resizable(false)
        .exact_size(250.0)
        .show(ui, |ui| {
            egui::ScrollArea::vertical().show(ui, |ui| {
                engine(sim, ui);
                ui.separator();
                steering(sim, ui);
                if sim.world.own.has_thruster() {
                    ui.separator();
                    thruster(sim, ui);
                }
            });
        });
    egui::CentralPanel::default()
        .frame(egui::Frame::NONE)
        .show(ui, |ui| plan_view::show(sim, ui));
}

fn instruments(sim: &Simulator, ui: &mut Ui) {
    let own = &sim.world.own;
    let ground = own.velocity();
    let course = if ground.length() > 0.2 * KNOT {
        format::bearing(ground.bearing())
    } else {
        "---.-°".to_owned()
    };
    let turn = own.rate_of_turn().to_degrees() * 60.0;
    let readouts = [
        ("HDG", "Cap", format::bearing(own.heading())),
        ("COG", "Route fond", course),
        ("SOG", "Vitesse fond", format::knots(ground.length())),
        (
            "STW",
            "Vitesse surface",
            format::knots(own.speed_through_water()),
        ),
        ("ROT", "Taux de giration", format::sided(turn, "°/min")),
        (
            "RUDDER",
            "Angle de barre",
            format::sided(own.rudder().to_degrees(), "°"),
        ),
        (
            "RPM",
            "Tours par minute",
            format!("{:.0}", own.rpm().round() + 0.0),
        ),
    ];
    ui.add_space(4.0);
    ui.columns(readouts.len(), |columns| {
        for (ui, (label, help, value)) in columns.iter_mut().zip(readouts) {
            ui.vertical_centered(|ui| {
                ui.label(RichText::new(label).small().weak())
                    .on_hover_text(help);
                ui.label(RichText::new(value).monospace().size(17.0).strong());
            });
        }
    });
    ui.add_space(4.0);
}

fn engine(sim: &mut Simulator, ui: &mut Ui) {
    ui.add_space(4.0);
    ui.heading("Machine");
    let own = &mut sim.world.own;
    ui.vertical_centered_justified(|ui| {
        for order in EngineOrder::ALL.into_iter().rev() {
            let (label, color) = telegraph(order);
            let selected = own.engine == order;
            let mut text = RichText::new(label);
            if selected {
                text = text.strong().color(Color32::WHITE);
            }
            let mut button = egui::Button::new(text);
            if selected {
                button = button.fill(color);
            }
            if ui.add(button).clicked() {
                own.engine = order;
            }
        }
    });
}

fn telegraph(order: EngineOrder) -> (&'static str, Color32) {
    match order {
        EngineOrder::FullAhead => ("Avant toute", AHEAD),
        EngineOrder::HalfAhead => ("Avant demie", AHEAD),
        EngineOrder::SlowAhead => ("Avant lente", AHEAD),
        EngineOrder::DeadSlowAhead => ("Avant très lente", AHEAD),
        EngineOrder::Stop => ("Stop", STOP),
        EngineOrder::DeadSlowAstern => ("Arrière très lente", ASTERN),
        EngineOrder::SlowAstern => ("Arrière lente", ASTERN),
        EngineOrder::HalfAstern => ("Arrière demie", ASTERN),
        EngineOrder::FullAstern => ("Arrière toute", ASTERN),
    }
}

fn steering(sim: &mut Simulator, ui: &mut Ui) {
    ui.heading("Barre");
    let on_autopilot = matches!(sim.world.own.steering, SteeringMode::Autopilot { .. });
    ui.horizontal(|ui| {
        let manual = ui.selectable_label(!on_autopilot, "Manuel").clicked();
        let auto = ui.selectable_label(on_autopilot, "Pilote auto").clicked();
        if (manual && on_autopilot) || (auto && !on_autopilot) {
            sim.toggle_autopilot();
        }
    });

    match &mut sim.world.own.steering {
        SteeringMode::Manual { rudder } => {
            let limit = MAX_RUDDER.to_degrees();
            let mut degrees = rudder.to_degrees();
            let text = format!("Ordre : {}", format::sided(degrees, "°"));
            let (changed, reset) = lever(ui, &text, "Zéro", &mut degrees, limit, 1.0);
            if changed {
                *rudder = degrees.to_radians();
            }
            if reset {
                *rudder = 0.0;
            }
        }
        SteeringMode::Autopilot { heading } => {
            let mut degrees = heading.to_degrees().round().rem_euclid(360.0);
            let before = degrees;
            let label = ui.label("Cap à tenir").id;
            ui.horizontal(|ui| {
                for step in [-10.0, -1.0] {
                    if ui.button(format!("{step}")).clicked() {
                        degrees += step;
                    }
                }
                ui.add(
                    DragValue::new(&mut degrees)
                        .speed(0.5)
                        .custom_formatter(|v, _| format!("{:03.0}°", v.rem_euclid(360.0)))
                        .custom_parser(|text| text.trim_end_matches('°').trim().parse().ok()),
                )
                .labelled_by(label);
                for step in [1.0, 10.0] {
                    if ui.button(format!("+{step}")).clicked() {
                        degrees += step;
                    }
                }
            });
            if degrees != before {
                *heading = wrap_tau(degrees.to_radians());
            }
        }
    }
}

fn thruster(sim: &mut Simulator, ui: &mut Ui) {
    ui.heading("Propulseur d'étrave");
    let own = &mut sim.world.own;
    let mut percent = own.thruster * 100.0;
    let text = format!("Poussée : {}", format::sided(percent, " %"));
    let (changed, reset) = lever(ui, &text, "Arrêt", &mut percent, 100.0, 10.0);
    if changed {
        own.thruster = percent / 100.0;
    }
    if reset {
        own.thruster = 0.0;
    }
}

/// Slider centred on zero, with its value and a reset button above.
///
/// Returns whether the slider moved and whether the reset was clicked.
fn lever(
    ui: &mut Ui,
    text: &str,
    reset: &str,
    value: &mut f64,
    limit: f64,
    step: f64,
) -> (bool, bool) {
    let (label, reset) = ui
        .horizontal(|ui| {
            let label = ui.label(text).id;
            let reset = ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.button(reset).clicked()
            });
            (label, reset.inner)
        })
        .inner;
    ui.spacing_mut().slider_width = ui.available_width() - 8.0;
    let slider = Slider::new(value, -limit..=limit)
        .step_by(step)
        .show_value(false);
    let changed = ui.add(slider).labelled_by(label).changed();
    (changed, reset)
}

fn session(sim: &mut Simulator, ui: &mut Ui) {
    ui.add_space(4.0);
    ui.horizontal(|ui| {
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
