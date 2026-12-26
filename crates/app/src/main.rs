//! Desktop application: windows, instruments and controls.

mod conning;
mod debrief;
#[cfg(test)]
mod dover_tests;
mod ecdis;
mod exercise;
mod format;
mod instructor;
mod land;
#[cfg(test)]
mod monkey;
mod outside;
#[cfg(test)]
mod passage_tests;
mod radar_screen;
mod route_plan;
mod sea_chart;
mod session_bar;
mod simulator;
mod sound;
mod split;
#[cfg(test)]
mod testing;
mod windows;

use std::time::{Duration, Instant};

use eframe::egui;
use eframe::egui_wgpu::SurfaceConfig;
use simulator::Simulator;

/// Time between two pictures when the window is hidden.
const HIDDEN_PACE: Duration = Duration::from_millis(33);

struct App {
    simulator: Simulator,
    /// When the last picture was drawn.
    last: Instant,
    /// Keeps the loudspeakers open.
    _sound: Option<sound::Output>,
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        // Both windows can ask for a picture: only a clock tells how much time
        // has really passed.
        let now = Instant::now();
        let elapsed = now - std::mem::replace(&mut self.last, now);
        self.simulator.advance(elapsed.as_secs_f64());
        self.simulator.ui(ui);
        let monitor = || windows::free_monitor(frame);
        self.simulator.second_window(ui.ctx(), monitor);
        if !self.simulator.paused {
            // The screen sets the pace, except when the window is hidden: then
            // nothing waits, and pictures nobody sees would follow in a rush.
            let hurried = elapsed < Duration::from_millis(4);
            let pause = if hurried { HIDDEN_PACE } else { Duration::ZERO };
            ui.ctx().request_repaint_after(pause);
        }
    }
}

fn main() -> eframe::Result {
    let mut options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Simulator")
            .with_inner_size([1440.0, 860.0])
            .with_maximized(true)
            .with_min_inner_size([960.0, 640.0]),
        ..Default::default()
    };
    // With two monitors, each picture would otherwise wait for one and then for
    // the other: 38 pictures per second instead of 74.
    options.wgpu_options.surface = SurfaceConfig::HIGH_THROUGHPUT;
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
                last: Instant::now(),
                _sound: sound::ENABLED.then(sound::start).flatten(),
            }))
        }),
    )
}
