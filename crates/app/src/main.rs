//! Desktop application: windows, instruments and controls.

mod conning;
mod debrief;
#[cfg(test)]
mod dover_tests;
mod exercise;
mod format;
mod instructor;
mod land;
#[cfg(test)]
mod monkey;
mod outside;
mod radar_screen;
mod session_bar;
mod simulator;
mod sound;
mod split;
#[cfg(test)]
mod testing;
mod windows;

use std::time::Duration;

use eframe::egui;
use simulator::Simulator;

/// Time between two pictures when the window is hidden.
const HIDDEN_PACE: Duration = Duration::from_millis(33);

struct App {
    simulator: Simulator,
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        let elapsed = ui.input(|i| i.stable_dt);
        self.simulator.advance(f64::from(elapsed));
        self.simulator.ui(ui);
        let monitor = || windows::free_monitor(frame);
        self.simulator.second_window(ui.ctx(), monitor);
        if !self.simulator.paused {
            // The screen sets the pace, except when the window is hidden: then
            // nothing waits, and pictures nobody sees would follow in a rush.
            let hurried = ui.input(|i| i.unstable_dt) < 0.004;
            let pause = if hurried { HIDDEN_PACE } else { Duration::ZERO };
            ui.ctx().request_repaint_after(pause);
        }
    }
}

fn main() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Simulator")
            .with_inner_size([1440.0, 860.0])
            .with_maximized(true)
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
