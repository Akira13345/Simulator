//! Menu of the trial manoeuvre.

use eframe::egui::{Align2, Rect, vec2};
use radar::Scanner;
use sim::World;
use sim::geo::KNOT;

use super::canvas::{Canvas, Keys};
use super::menu::Value;
use super::video;
use super::{Page, RadarScreen, one_decimal};
use crate::format;

impl RadarScreen {
    /// Opens the menu with own ship's present course and speed.
    pub(super) fn open_trial(&mut self, world: &World, radar: &mut Scanner) {
        self.page = Page::Trial;
        if !radar.trial.is_running() {
            let velocity = radar.speed.velocity(world);
            radar.trial.speed = velocity.length();
            radar.trial.course = if velocity.length() > 0.5 * KNOT {
                velocity.bearing()
            } else {
                world.own.heading()
            };
        }
    }

    pub(super) fn trial_menu(
        &mut self,
        c: &mut Canvas,
        line: impl Fn(usize) -> Rect,
        radar: &mut Scanner,
    ) {
        let running = radar.trial.is_running();
        let state = if running { "ON" } else { "OFF" };
        if c.line("RUNNING", line(0), state, Keys::Left).left {
            radar.trial.run(!running);
        }
        let (course, speed) = if radar.speed.is_ground() {
            ("COG", "SOG")
        } else {
            ("CSE", "STW")
        };
        let trial = &radar.trial;
        let text = format::bearing(trial.course);
        self.number_line(c, "TRIAL CSE", line(2), course, &text, Value::TrialCourse);
        let text = format!("{} KT", one_decimal(trial.speed / KNOT));
        self.number_line(c, "TRIAL STW", line(3), speed, &text, Value::TrialSpeed);
        let text = format!("{:.1} MIN", trial.time_left() / 60.0);
        self.number_line(c, "TRIAL DELAY", line(4), "DELAY", &text, Value::TrialDelay);

        let clicks = c.react("TRIAL VECTORS", line(6), Keys::Left);
        let colour = c.text_colour(clicks.hovered);
        c.pair(line(6), self.vectors_name(), "", colour);
        if clicks.left {
            self.arpa.true_vectors = !self.arpa.true_vectors;
        }
        let text = format!("{:.1} MIN", self.arpa.vector_time);
        let name = "TRIAL VECTOR TIME";
        self.number_line(c, name, line(7), "VECTOR TIME", &text, Value::VectorTime);
    }

    /// Reminder that the vectors do not show what is really happening.
    pub(super) fn draw_trial_warning(&self, c: &Canvas, radar: &Scanner) {
        if radar.trial.is_running() {
            let at = video::CENTRE + vec2(0.0, video::RADIUS - 45.0);
            let colour = c.palette.warning;
            c.text(at, Align2::CENTER_CENTER, "TRIAL", 34.0, colour);
        }
    }
}
