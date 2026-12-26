//! State of the application, shared by its screens.

use eframe::egui::{self, Key, UiBuilder};
use sim::{ShipModel, SteeringMode, World};

use radar::Scanner;

use crate::conning::{Conning, Playing};
use crate::debrief::{After, Debrief};
use crate::ecdis::Ecdis;
use crate::exercise::{Exercise, Ready, file, library};
use crate::instructor::{Instructor, Request};
use crate::outside::OutsideView;
use crate::radar_screen::RadarScreen;
use crate::session_bar;
use crate::sound::Sounds;
use crate::split::Split;
use crate::windows::{SecondWindow, Window};

/// Speeds at which an exercise can be played.
pub const RATES: [u32; 4] = [1, 2, 5, 10];
/// Longest frame taken into account, for instance after the window was hidden.
const LONGEST_FRAME: f64 = 0.25;
const RUDDER_STEP: f64 = 5.0 * std::f64::consts::PI / 180.0;

/// Screens the user can switch between.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Screen {
    /// Outside view, radar and conning display together.
    Bridge,
    Outside,
    Conning,
    Radar,
    /// Electronic chart.
    Chart,
    Instructor,
}

pub struct Simulator {
    /// What the main window shows.
    pub screen: Screen,
    pub second: SecondWindow,
    pub radar: Scanner,
    pub radar_screen: RadarScreen,
    pub outside: OutsideView,
    pub conning: Conning,
    pub ecdis: Ecdis,
    pub sounds: Sounds,
    pub split: Split,
    pub world: World,
    /// Exercise being played, with the situation at its start.
    pub exercise: Exercise,
    /// What made this exercise, when it is a built-in one.
    pub source: Option<Ready>,
    pub instructor: Instructor,
    pub debrief: Debrief,
    pub paused: bool,
    pub rate: u32,
}

impl Default for Simulator {
    fn default() -> Self {
        let exercise = library::open_sea(ShipModel::Container);
        Self {
            screen: Screen::Bridge,
            second: SecondWindow::default(),
            radar: Scanner::default(),
            radar_screen: RadarScreen::default(),
            outside: OutsideView::default(),
            conning: Conning::default(),
            ecdis: Ecdis::default(),
            sounds: Sounds::default(),
            split: Split::default(),
            world: exercise.world.clone(),
            exercise,
            source: Some(library::open_sea),
            instructor: Instructor::default(),
            debrief: Debrief::default(),
            paused: false,
            rate: 1,
        }
    }
}

/// Number of accidents since the start, and of arrivals.
fn events(world: &World) -> u8 {
    let has_arrived = world.route.as_ref().is_some_and(|r| r.arrived().is_some());
    u8::from(world.collision().is_some())
        + u8::from(world.aground().is_some())
        + u8::from(has_arrived)
}

impl Simulator {
    /// Advances the exercise by `elapsed` seconds of real time.
    pub fn advance(&mut self, elapsed: f64) {
        if !self.paused {
            self.remember_start();
            let before = events(&self.world);
            self.world
                .advance(elapsed.min(LONGEST_FRAME) * f64::from(self.rate));
            // Time to understand what happened.
            self.paused = events(&self.world) > before;
        }
        self.radar.update(&self.world);
        let playing = self.playing();
        self.conning.update(&self.world, playing);
        if !playing.paused {
            self.radar_screen.listen(&self.radar);
        }
        let camera = &self.outside.camera;
        self.sounds.update(&self.world, camera, playing);
    }

    /// What is changed before the start belongs to the exercise.
    fn remember_start(&mut self) {
        if self.world.time() == 0.0 {
            self.exercise.world = self.world.clone();
        }
    }

    /// Goes back to the start of the exercise, with the given ship.
    pub fn restart(&mut self, model: ShipModel) {
        self.remember_start();
        let present = self.exercise.world.own.model();
        if model != present {
            // The ships of a built-in exercise are placed for each own ship,
            // unless the instructor has changed something.
            let made = self.source.map(|make| (make(present), make(model)));
            let untouched =
                made.filter(|(before, _)| file::write(before) == file::write(&self.exercise));
            self.exercise = match untouched {
                Some((_, exercise)) => exercise,
                None => self.exercise.clone().with_ship(model),
            };
        }
        self.begin();
    }

    /// Puts everything as it is at the start of the exercise.
    fn begin(&mut self) {
        self.world = self.exercise.world.clone();
        self.radar.restart();
        self.conning.restart();
        self.ecdis.restart();
        self.sounds.restart();
        self.debrief.restart();
    }

    fn load(&mut self, exercise: Exercise, source: Option<Ready>, play: bool) {
        self.exercise = exercise;
        self.source = source;
        self.begin();
        self.instructor.restart();
        self.rate = 1;
        self.paused = !play;
        if play {
            self.radar.settings.transmitting = true;
            self.screen = Screen::Bridge;
        }
    }

    fn playing(&self) -> Playing {
        Playing {
            paused: self.paused,
            rate: self.rate,
        }
    }

    pub fn ui(&mut self, ui: &mut egui::Ui) {
        self.shortcuts(Window::Main, ui);
        session_bar::show(self, ui);
        self.show(self.screen, ui);
        match self.debrief.show(&self.world, &self.exercise, ui.ctx()) {
            Some(After::Restart) => {
                self.restart(self.world.own.model());
                self.paused = false;
            }
            Some(After::Continue) => self.paused = false,
            None => {}
        }
    }

    /// Draws a screen in the space left.
    pub fn show(&mut self, screen: Screen, ui: &mut egui::Ui) {
        match screen {
            Screen::Bridge => {
                for (screen, place) in {
                    let has_route = self.world.route.is_some();
                    self.split.places(ui, self.second.screen, has_route)
                } {
                    let space = UiBuilder::new().max_rect(place).id_salt(screen);
                    let mut part = ui.new_child(space);
                    part.set_clip_rect(place.intersect(ui.clip_rect()));
                    self.show(screen, &mut part);
                }
            }
            Screen::Chart => self.ecdis.show(&mut self.world, ui),
            Screen::Outside => self.outside.show(&mut self.world, self.rate, ui),
            Screen::Conning => {
                let playing = self.playing();
                let camera = &mut self.outside.camera;
                self.conning.show(&mut self.world, camera, playing, ui);
            }
            Screen::Instructor => {
                let request = {
                    let exercise = &mut self.exercise;
                    self.instructor.show(&mut self.world, exercise, ui)
                };
                if let Some(Request::Load {
                    exercise,
                    source,
                    play,
                }) = request
                {
                    self.load(*exercise, source, play);
                }
            }
            Screen::Radar => {
                if self.radar_screen.show(&self.world, &mut self.radar, ui) {
                    if self.second.screen == Some(Screen::Radar) {
                        self.second.screen = None;
                    } else {
                        self.screen = Screen::Bridge;
                    }
                }
            }
        }
    }

    pub fn shortcuts(&mut self, window: Window, ui: &egui::Ui) {
        // Keys belong to the text field while one is being edited.
        if ui.ctx().egui_wants_keyboard_input() {
            return;
        }
        let pressed = |key| ui.input(|i| i.key_pressed(key));
        for (key, screen) in [
            (Key::B, Screen::Bridge),
            (Key::V, Screen::Outside),
            (Key::C, Screen::Conning),
            (Key::R, Screen::Radar),
            (Key::E, Screen::Chart),
            (Key::I, Screen::Instructor),
        ] {
            if pressed(key) {
                self.choose(window, screen, ui.ctx());
            }
        }
        if crate::sound::ENABLED && pressed(Key::S) {
            self.sounds.muted = !self.sounds.muted;
        }
        if pressed(Key::D) {
            self.toggle_second_window();
        }
        let own = &mut self.world.own;
        if pressed(Key::ArrowUp) {
            own.engine = own.engine.shifted(1);
        }
        if pressed(Key::ArrowDown) {
            own.engine = own.engine.shifted(-1);
        }
        if pressed(Key::ArrowLeft) {
            self.turn_wheel(-RUDDER_STEP);
        }
        if pressed(Key::ArrowRight) {
            self.turn_wheel(RUDDER_STEP);
        }
        if pressed(Key::X) {
            self.world.own.steering = SteeringMode::Manual { rudder: 0.0 };
        }
        if pressed(Key::A) {
            self.toggle_autopilot();
        }
        if pressed(Key::Space) {
            self.paused = !self.paused;
        }
    }

    /// Changes the ordered rudder angle, taking over from the autopilot.
    fn turn_wheel(&mut self, change: f64) {
        let own = &mut self.world.own;
        let current = match own.steering {
            SteeringMode::Manual { rudder } => rudder,
            SteeringMode::NonFollowUp { .. } => own.rudder(),
            SteeringMode::Autopilot { .. } => 0.0,
        };
        let end = own.largest_angle();
        own.steering = SteeringMode::Manual {
            rudder: (current + change).clamp(-end, end),
        };
    }

    /// Engages the autopilot on the present heading, or hands the wheel back.
    pub fn toggle_autopilot(&mut self) {
        let own = &mut self.world.own;
        own.steering = match own.steering {
            SteeringMode::Autopilot { .. } => SteeringMode::Manual { rudder: 0.0 },
            _ => SteeringMode::Autopilot {
                heading: own.heading(),
            },
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{harness, screenshot};
    use egui_kittest::kittest::Queryable;

    #[test]
    fn pause_stops_time() {
        let mut h = harness(Simulator::default());
        h.get_by_label("Pause").click();
        h.run();
        h.state_mut().advance(0.2);
        assert_eq!(h.state().world.time(), 0.0);
        h.key_press(Key::Space);
        h.run();
        h.state_mut().advance(0.2);
        assert!(h.state().world.time() > 0.0);
    }

    #[test]
    fn the_bridge_shows_three_screens_at_once() {
        let mut h = harness(Simulator::default());
        h.set_size(egui::vec2(1470.0, 890.0));
        h.run();
        // One control of each screen.
        h.get_by_label("TRANSMIT").click();
        h.run();
        h.get_by_label("HALF AHEAD");
        h.get_by_label("Tribord").click();
        h.run();
        assert!(h.state().radar.settings.transmitting);
        assert!(h.state().outside.camera.yaw() > 1.5);
        h.state_mut().outside.camera.face(0.0);
        for _ in 0..600 {
            h.state_mut().advance(0.1);
        }
        h.run();
        screenshot(&mut h, "bridge");

        let border = h.get_by_label("Radar border").rect().center();
        h.drag_at(border);
        h.run();
        let target = border + egui::vec2(150.0, 0.0);
        h.hover_at(target);
        h.run();
        h.drop_at(target);
        h.run();
        let moved = h.get_by_label("Radar border").rect().center();
        assert!((moved.x - border.x - 150.0).abs() < 3.0, "{moved:?}");
        h.key_press(Key::V);
        h.run();
        assert!(h.query_by_label("HALF AHEAD").is_none());
        h.key_press(Key::B);
        h.run();
        h.get_by_label("HALF AHEAD");
    }
}
