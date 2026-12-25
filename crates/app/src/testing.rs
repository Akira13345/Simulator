//! Helpers for tests that drive the application like a user.

use eframe::egui_wgpu::RendererOptions;
use egui_kittest::Harness;
use egui_kittest::wgpu::{WgpuTestRenderer, create_render_state, default_wgpu_setup};

use crate::simulator::Simulator;
use crate::{outside, radar_screen};

pub fn harness(simulator: Simulator) -> Harness<'static, Simulator> {
    let state = create_render_state(default_wgpu_setup(), RendererOptions::PREDICTABLE);
    radar_screen::install(&state);
    outside::install(&state);
    Harness::builder()
        .with_size([1280.0, 800.0])
        .with_pixels_per_point(2.0)
        .with_context_setup(radar_screen::install_font)
        .renderer(WgpuTestRenderer::from_render_state(state))
        .build_ui_state(
            |ui, simulator: &mut Simulator| {
                // Time stands still, but the radar follows its settings.
                simulator.advance(0.0);
                simulator.ui(ui);
            },
            simulator,
        )
}

/// Saves the screen when `SCREENSHOT_DIR` is set, to look at it by eye.
pub fn screenshot(harness: &mut Harness<'_, Simulator>, name: &str) {
    let image = harness.render().expect("the screen can be drawn");
    if let Ok(dir) = std::env::var("SCREENSHOT_DIR") {
        let path = std::path::Path::new(&dir).join(format!("{name}.png"));
        image.save(path).expect("the screenshot can be saved");
    }
}
