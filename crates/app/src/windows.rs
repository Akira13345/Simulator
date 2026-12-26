//! Second window, to spread the instruments over two monitors.

use std::time::Duration;

use eframe::egui::{
    Align, CentralPanel, Context, Frame, Layout, Panel, Rect, Ui, Vec2, ViewportBuilder,
    ViewportClass, ViewportCommand, ViewportId, pos2, vec2,
};

use crate::format;
use crate::simulator::{Screen, Simulator};

/// Room left on the monitor for the menu bar and the title of the window.
const TITLE: f32 = 60.0;
/// Time between two pictures when the main window is covered.
const PACE: Duration = Duration::from_millis(16);
/// Size of the window when it has no monitor of its own.
const SIZE: Vec2 = vec2(960.0, 720.0);

const SCREENS: [(Screen, &str, &str); 4] = [
    (Screen::Radar, "Radar", "R"),
    (Screen::Outside, "Vue", "V"),
    (Screen::Conning, "Conduite", "C"),
    (Screen::Instructor, "Instructeur", "I"),
];

/// The two windows of the application.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Window {
    Main,
    Second,
}

#[derive(Debug, Default)]
pub struct SecondWindow {
    /// What it shows; `None` when it is closed.
    pub screen: Option<Screen>,
    /// Where it was opened. It must not change, or the window would go back
    /// there after the user has moved it.
    place: Option<Rect>,
}

fn id() -> ViewportId {
    ViewportId::from_hash_of("second window")
}

/// Monitor without the main window, in points.
pub fn free_monitor(frame: &eframe::Frame) -> Option<Rect> {
    let window = frame.winit_window()?;
    let taken = window.current_monitor()?;
    let monitor = window.available_monitors().find(|m| *m != taken)?;
    let scale = monitor.scale_factor();
    let place = monitor.position().to_logical::<f32>(scale);
    let size = monitor.size().to_logical::<f32>(scale);
    Some(Rect::from_min_size(
        pos2(place.x, place.y),
        vec2(size.width, size.height),
    ))
}

impl SecondWindow {
    fn builder(&self) -> ViewportBuilder {
        let builder = ViewportBuilder::default()
            .with_title("Simulator : deuxième écran")
            .with_min_inner_size([640.0, 480.0]);
        match self.place {
            Some(monitor) => builder
                .with_position(monitor.min)
                .with_inner_size(monitor.size() - vec2(0.0, TITLE)),
            None => builder.with_inner_size(SIZE),
        }
    }
}

impl Simulator {
    /// Opens the second window with the radar, or closes it.
    pub fn toggle_second_window(&mut self) {
        self.second.screen = match self.second.screen {
            Some(_) => None,
            None => {
                // The rest stays together on the main monitor.
                if self.screen == Screen::Radar {
                    self.screen = Screen::Bridge;
                }
                Some(Screen::Radar)
            }
        };
    }

    /// Shows a screen in a window. It is never in both.
    pub fn choose(&mut self, window: Window, screen: Screen, ctx: &Context) {
        match window {
            Window::Main if self.second.screen == Some(screen) => {
                ctx.send_viewport_cmd_to(id(), ViewportCommand::Focus);
            }
            Window::Main => self.screen = screen,
            // All the instruments together only fit in the main window.
            Window::Second if screen == Screen::Bridge => {}
            Window::Second => {
                if self.screen == screen {
                    self.screen = Screen::Bridge;
                }
                self.second.screen = Some(screen);
            }
        }
    }

    /// Draws the second window when it is open. `monitor` gives the monitor
    /// it can have for itself; it is only asked for when the window opens.
    pub fn second_window(&mut self, ctx: &Context, monitor: impl FnOnce() -> Option<Rect>) {
        let known = ctx.input(|i| i.raw.viewports.contains_key(&id()));
        if self.second.screen.is_none() {
            return;
        }
        if !known {
            self.second.place = monitor();
        }
        let builder = self.second.builder();
        ctx.show_viewport_immediate(id(), builder, |ui, class| {
            // Inside the main window, the keys were already read.
            if class != ViewportClass::EmbeddedWindow {
                self.shortcuts(Window::Second, ui);
            }
            self.second_ui(ui);
            // The main window usually sets the pace of both, but it gets no
            // picture while something covers it.
            let is_covered = ui.input(|i| {
                let main = i.raw.viewports.get(&ViewportId::ROOT);
                main.and_then(|window| window.visible()) == Some(false)
            });
            if is_covered && !self.paused {
                ui.ctx().request_repaint_after(PACE);
            }
            if ui.input(|i| i.viewport().close_requested()) && class == ViewportClass::Immediate {
                self.second.screen = None;
            }
        });
    }

    /// What the second window contains.
    pub fn second_ui(&mut self, ui: &mut Ui) {
        Panel::bottom("second bar").show(ui, |ui| self.second_bar(ui));
        if let Some(screen) = self.second.screen {
            CentralPanel::default()
                .frame(Frame::NONE)
                .show(ui, |ui| self.show(screen, ui));
        }
    }

    fn second_bar(&mut self, ui: &mut Ui) {
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            for (screen, name, key) in SCREENS {
                let is_shown = self.second.screen == Some(screen);
                let button = ui
                    .selectable_label(is_shown, name)
                    .on_hover_text(format!("Touche {key}"));
                if button.clicked() {
                    self.choose(Window::Second, screen, ui.ctx());
                }
            }
            ui.separator();
            let label = if self.paused { "Reprendre" } else { "Pause" };
            if ui.button(label).clicked() {
                self.paused = !self.paused;
            }
            ui.monospace(format::clock(self.world.time()));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui.button("Un seul écran").clicked() {
                    self.second.screen = None;
                }
            });
        });
        ui.add_space(4.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::exercise::library;
    use crate::testing::{harness, harness_with, screenshot};
    use eframe::egui::Key;
    use egui_kittest::kittest::Queryable;
    use sim::ShipModel;

    fn strait() -> Simulator {
        let exercise = library::READY[11](ShipModel::Container);
        let mut sim = Simulator {
            world: exercise.world.clone(),
            exercise,
            ..Simulator::default()
        };
        sim.radar.settings.transmitting = true;
        sim
    }

    #[test]
    fn radar_and_navigation_go_to_two_windows() {
        let mut h = harness(strait());
        h.key_press(Key::R);
        h.run();
        h.get_by_label("2 écrans").click();
        h.run();
        let sim = h.state();
        assert_eq!(sim.second.screen, Some(Screen::Radar));
        assert_eq!(sim.screen, Screen::Bridge, "the radar is not there twice");
        h.get_by_label("HALF AHEAD");
        assert!(h.query_by_label("Radar border").is_none());
        h.get_by_label("Un seul écran").click();
        h.run();
        assert_eq!(h.state().second.screen, None);
        h.get_by_label("Radar border");
        h.key_press(Key::D);
        h.run();
        assert_eq!(h.state().second.screen, Some(Screen::Radar));
    }

    #[test]
    fn the_bar_fits_in_the_smallest_window() {
        let mut h = harness(strait());
        h.set_size(vec2(960.0, 640.0));
        h.run();
        screenshot(&mut h, "small");
        let left = h.get_by_label("Exercice").rect();
        let right = h.get_by_label("Son").rect();
        assert!(left.right() < right.left(), "{left:?} {right:?}");
        h.get_by_label("Son").click();
        h.run();
        screenshot(&mut h, "volume");
        h.get_by_label("Couper le son").click();
        h.run();
        assert!(h.state().sounds.muted);
        h.key_press(Key::S);
        h.run();
        assert!(!h.state().sounds.muted);
    }

    #[test]
    fn no_screen_is_in_both_windows() {
        let ctx = Context::default();
        let all = [
            Screen::Bridge,
            Screen::Outside,
            Screen::Conning,
            Screen::Radar,
            Screen::Instructor,
        ];
        let mut sim = Simulator::default();
        sim.toggle_second_window();
        for first in all {
            for next in all {
                sim.choose(Window::Main, first, &ctx);
                sim.choose(Window::Second, next, &ctx);
                assert_ne!(Some(sim.screen), sim.second.screen);
                sim.choose(Window::Main, next, &ctx);
                assert_ne!(Some(sim.screen), sim.second.screen);
            }
        }
    }

    #[test]
    fn each_window_draws_its_part() {
        for elsewhere in [Screen::Radar, Screen::Outside, Screen::Conning] {
            let mut sim = strait();
            sim.second.screen = Some(elsewhere);
            for (part, draw) in [
                ("main", Simulator::ui as fn(&mut Simulator, &mut Ui)),
                ("second", Simulator::second_ui),
            ] {
                let mut h = harness_with(sim, draw);
                for _ in 0..200 {
                    h.state_mut().advance(0.1);
                }
                h.run();
                screenshot(&mut h, &format!("{part}_{elsewhere:?}"));
                sim = std::mem::take(h.state_mut());
            }
        }
    }
}
