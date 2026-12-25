//! State of the application, shared by its screens.

use eframe::egui::{self, Key};
use sim::ship::MAX_RUDDER;
use sim::{ShipModel, SteeringMode, World};

use radar::Scanner;

use crate::outside::OutsideView;
use crate::radar_screen::RadarScreen;
use crate::{conning, exercise, plan_view, session_bar};

/// Speeds at which an exercise can be played.
pub const RATES: [u32; 4] = [1, 2, 5, 10];
/// Longest frame taken into account, for instance after the window was hidden.
const LONGEST_FRAME: f64 = 0.25;
const RUDDER_STEP: f64 = 5.0 * std::f64::consts::PI / 180.0;

/// Screens the user can switch between.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Screen {
    Outside,
    Conning,
    Radar,
}

pub struct Simulator {
    pub screen: Screen,
    pub radar: Scanner,
    pub radar_screen: RadarScreen,
    pub outside: OutsideView,
    pub world: World,
    pub paused: bool,
    pub rate: u32,
    /// Radius of the plan view, as an index in its list of ranges.
    pub plan_range: usize,
}

impl Default for Simulator {
    fn default() -> Self {
        Self {
            screen: Screen::Conning,
            radar: Scanner::default(),
            radar_screen: RadarScreen::default(),
            outside: OutsideView::default(),
            world: exercise::open_sea(ShipModel::Container),
            paused: false,
            rate: 1,
            plan_range: plan_view::DEFAULT_RANGE,
        }
    }
}

impl Simulator {
    /// Advances the exercise by `elapsed` seconds of real time.
    pub fn advance(&mut self, elapsed: f64) {
        if !self.paused {
            self.world
                .advance(elapsed.min(LONGEST_FRAME) * f64::from(self.rate));
        }
        self.radar.update(&self.world);
    }

    /// Starts the exercise again with the given ship, in the same weather and
    /// at the same time of day.
    pub fn restart(&mut self, model: ShipModel) {
        let previous = std::mem::replace(&mut self.world, exercise::open_sea(model));
        self.world.environment = previous.environment;
        self.world.start_time = previous.start_time;
    }

    pub fn ui(&mut self, ui: &mut egui::Ui) {
        self.shortcuts(ui);
        session_bar::show(self, ui);
        match self.screen {
            Screen::Outside => self.outside.show(&mut self.world, self.rate, ui),
            Screen::Conning => conning::show(self, ui),
            Screen::Radar => {
                if self.radar_screen.show(&self.world, &mut self.radar, ui) {
                    self.screen = Screen::Conning;
                }
            }
        }
    }

    fn shortcuts(&mut self, ui: &egui::Ui) {
        // Keys belong to the text field while one is being edited.
        if ui.ctx().egui_wants_keyboard_input() {
            return;
        }
        let pressed = |key| ui.input(|i| i.key_pressed(key));
        if pressed(Key::V) {
            self.screen = Screen::Outside;
        }
        if pressed(Key::C) {
            self.screen = Screen::Conning;
        }
        if pressed(Key::R) {
            self.screen = Screen::Radar;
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
        own.steering = SteeringMode::Manual {
            rudder: (current + change).clamp(-MAX_RUDDER, MAX_RUDDER),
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
    use sim::EngineOrder;

    #[test]
    fn telegraph_buttons_and_keys_give_engine_orders() {
        let mut h = harness(Simulator::default());
        h.get_by_label("Arrière lente").click();
        h.run();
        assert_eq!(h.state().world.own.engine, EngineOrder::SlowAstern);
        h.key_press(Key::ArrowUp);
        h.run();
        assert_eq!(h.state().world.own.engine, EngineOrder::DeadSlowAstern);
    }

    #[test]
    fn wheel_keys_take_over_from_the_autopilot() {
        let mut h = harness(Simulator::default());
        h.get_by_label("Pilote auto").click();
        h.run();
        h.get_by_label("+10").click();
        h.run();
        let SteeringMode::Autopilot { heading } = h.state().world.own.steering else {
            panic!("the autopilot is engaged");
        };
        assert!((heading.to_degrees() - 10.0).abs() < 1e-9);
        screenshot(&mut h, "autopilot");

        for _ in 0..9 {
            h.key_press(Key::ArrowRight);
            h.run();
        }
        let expected = SteeringMode::Manual { rudder: MAX_RUDDER };
        assert_eq!(h.state().world.own.steering, expected);
    }

    #[test]
    fn autopilot_heading_goes_through_north() {
        let mut h = harness(Simulator::default());
        h.key_press(Key::A);
        h.run();
        h.get_by_label("-10").click();
        h.run();
        let SteeringMode::Autopilot { heading } = h.state().world.own.steering else {
            panic!("the autopilot is engaged");
        };
        assert!((heading.to_degrees() - 350.0).abs() < 1e-9);
    }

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
    fn only_the_ferry_shows_a_bow_thruster() {
        let mut h = harness(Simulator::default());
        assert!(h.query_by_label("Propulseur d'étrave").is_none());
        h.state_mut().restart(ShipModel::Ferry);
        h.run();
        h.get_by_label("Propulseur d'étrave");
        screenshot(&mut h, "ferry");
    }

    #[test]
    fn a_turn_can_be_watched() {
        let mut h = harness(Simulator::default());
        h.state_mut().rate = 10;
        h.state_mut().world.own.engine = EngineOrder::FullAhead;
        h.state_mut().world.own.steering = SteeringMode::Manual { rudder: 0.35 };
        for _ in 0..60 {
            h.state_mut().advance(0.25);
        }
        h.run();
        assert!(h.state().world.own.heading() > 0.5);
        screenshot(&mut h, "turn");
    }
}
