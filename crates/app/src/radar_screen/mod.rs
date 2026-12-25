//! Radar screen, laid out like a BridgeMaster E.

mod gpu;

use eframe::egui::{self, CentralPanel, Color32, Frame, Stroke, Ui, vec2};
use radar::Scanner;
use sim::World;

pub use gpu::install;
use gpu::{Colours, Placement, Uploads};

const SEA: Color32 = Color32::from_rgb(0, 0, 112);
const RINGS: Color32 = Color32::from_rgb(200, 200, 250);
const COLOURS: Colours = Colours {
    sea: SEA,
    faint: Color32::from_rgb(122, 120, 50),
    bright: Color32::from_rgb(230, 230, 98),
};
const RING_COUNT: usize = 6;

/// What the screen remembers from one frame to the next.
#[derive(Default)]
pub struct RadarScreen {
    uploads: Uploads,
}

impl RadarScreen {
    pub fn show(&mut self, world: &World, radar: &mut Scanner, ui: &mut Ui) {
        self.uploads.collect(radar);
        CentralPanel::default()
            .frame(Frame::NONE.fill(Color32::BLACK))
            .show(ui, |ui| {
                let rect = ui.available_rect_before_wrap();
                let placement = Placement {
                    centre: rect.center(),
                    radius: rect.width().min(rect.height()) / 2.0 - 24.0,
                    // Head-up: the ship's heading is at the top.
                    top: world.own.heading() as f32,
                    own: [0.0, 0.0],
                };
                let painter = ui.painter();
                painter.add(gpu::picture(placement, COLOURS, &self.uploads));
                overlay(painter, &placement);
            });
    }
}

fn overlay(painter: &egui::Painter, p: &Placement) {
    let stroke = Stroke::new(1.0, RINGS);
    for ring in 1..=RING_COUNT {
        let radius = p.radius * ring as f32 / RING_COUNT as f32;
        painter.circle_stroke(p.centre, radius, stroke);
    }
    painter.line_segment([p.centre, p.centre - vec2(0.0, p.radius)], stroke);
}
