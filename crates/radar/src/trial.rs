//! Trial manoeuvre: what a change of course or speed would give.

use sim::Vec2;

use crate::contact::Contact;

/// Shortest and longest delays before the manoeuvre, in seconds.
const DELAYS: (f64, f64) = (30.0, 1800.0);

/// Manoeuvre tried on the radar, which does not move the ship.
#[derive(Debug, Clone, PartialEq)]
pub struct Trial {
    running: bool,
    /// Course to try, in radians.
    pub course: f64,
    /// Speed to try, in metres per second.
    pub speed: f64,
    delay: f64,
    /// Time left before the manoeuvre, in seconds.
    left: f64,
}

impl Default for Trial {
    fn default() -> Self {
        Self {
            running: false,
            course: 0.0,
            speed: 0.0,
            delay: 180.0,
            left: 180.0,
        }
    }
}

impl Trial {
    pub fn is_running(&self) -> bool {
        self.running
    }

    /// Starts or stops the trial. The delay starts again from the beginning.
    pub fn run(&mut self, running: bool) {
        self.running = running;
        self.left = self.delay;
    }

    /// Seconds before the manoeuvre, going down while the trial is running.
    pub fn time_left(&self) -> f64 {
        self.left
    }

    pub fn set_delay(&mut self, seconds: f64) {
        self.delay = seconds.clamp(DELAYS.0, DELAYS.1);
        self.left = self.delay;
    }

    /// Own ship's velocity after the manoeuvre.
    pub fn velocity(&self) -> Vec2 {
        Vec2::from_bearing(self.course, self.speed)
    }

    /// Counts the delay down. The trial ends when it is time to manoeuvre.
    pub(crate) fn advance(&mut self, elapsed: f64) {
        if !self.running {
            return;
        }
        self.left -= elapsed;
        if self.left <= 0.0 {
            self.run(false);
        }
    }

    /// Where the manoeuvre starts and where a movement ends, when it goes at
    /// the first velocity before the manoeuvre and at the second one after.
    fn legs(&self, before: Vec2, after: Vec2, seconds: f64) -> [Vec2; 2] {
        let turn = before * seconds.min(self.left);
        [turn, turn + after * (seconds - self.left).max(0.0)]
    }

    /// Movement of own ship, from its present place.
    pub fn own_path(&self, own_velocity: Vec2, seconds: f64) -> [Vec2; 2] {
        self.legs(own_velocity, self.velocity(), seconds)
    }

    /// Movement of a target as it would be seen from own ship, given from own
    /// ship's present place.
    pub fn relative_path(&self, contact: &Contact, own_velocity: Vec2, seconds: f64) -> [Vec2; 2] {
        let after = contact.relative + own_velocity - self.velocity();
        self.legs(contact.relative, after, seconds)
            .map(|moved| contact.position + moved)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn relative_path_agrees_with_both_true_paths() {
        let own = Vec2::new(0.0, 8.0);
        let contact = Contact {
            position: Vec2::new(300.0, 6000.0),
            velocity: Vec2::new(0.0, -7.0),
            relative: Vec2::new(0.0, -15.0),
        };
        let mut trial = Trial {
            course: 60f64.to_radians(),
            speed: 8.0,
            ..Trial::default()
        };
        trial.set_delay(120.0);
        for seconds in [60.0, 400.0] {
            let target = contact.position + contact.velocity * seconds;
            let seen = target - trial.own_path(own, seconds)[1];
            let path = trial.relative_path(&contact, own, seconds);
            assert!((path[1] - seen).length() < 1e-6, "after {seconds} s");
        }
    }

    #[test]
    fn trial_stops_when_the_delay_is_over() {
        let mut trial = Trial::default();
        trial.advance(100.0);
        assert_eq!(trial.time_left(), 180.0, "only counts while running");
        trial.run(true);
        trial.advance(100.0);
        assert_eq!(trial.time_left(), 80.0);
        trial.advance(81.0);
        assert!(!trial.is_running());
        assert_eq!(trial.time_left(), 180.0, "ready to be tried again");
    }
}
