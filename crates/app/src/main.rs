//! Desktop application: windows, instruments and controls.

mod conning;
mod exercise;
mod format;
#[cfg(test)]
mod monkey;
mod outside;
mod plan_view;
mod radar_screen;
mod session_bar;
mod simulator;
#[cfg(test)]
mod testing;

use eframe::egui;
use simulator::Simulator;

struct App {
    simulator: Simulator,
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let elapsed = ui.input(|i| i.stable_dt);
        self.simulator.advance(f64::from(elapsed));
        self.simulator.ui(ui);
        if !self.simulator.paused {
            ui.ctx().request_repaint();
        }
    }
}

fn main() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Simulator")
            .with_inner_size([1280.0, 800.0])
            .with_min_inner_size([960.0, 640.0]),
        ..Default::default()
    };
    eframe::run_native(
        "Simulator",
        options,
        Box::new(|cc| {
            cc.egui_ctx.set_theme(egui::Theme::Dark);
            radar_screen::install_font(&cc.egui_ctx);
            if let Some(state) = &cc.wgpu_render_state {
                radar_screen::install(state);
                outside::install(state);
            }
            Ok(Box::new(App {
                simulator: Simulator::default(),
            }))
        }),
    )
}
