//! Alarms of the bridge.

use eframe::egui::pos2;
use sim::World;

use super::Playing;
use super::board::{Board, Tone, area};
use super::log::Log;
use crate::sound::{Alarm, Buzzer};

/// Causes watched by the ship.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Cause {
    OffCourse,
    SteeringSlow,
    SteeringLost,
    EmergencyStop,
    EngineFailure,
    Distance,
}

const CAUSES: [(&str, &str, Cause); 6] = [
    (
        "Off course",
        "L'écart de cap dépasse la limite du pilote automatique",
        Cause::OffCourse,
    ),
    (
        "Steering: one pump",
        "Une seule pompe : le safran bouge deux fois moins vite",
        Cause::SteeringSlow,
    ),
    (
        "Steering failure",
        "Aucune pompe ne tourne : le safran ne bouge plus",
        Cause::SteeringLost,
    ),
    (
        "Emergency stop",
        "Le combustible de la machine est coupé",
        Cause::EmergencyStop,
    ),
    (
        "Engine failure",
        "La machine est en panne et ne peut pas repartir",
        Cause::EngineFailure,
    ),
    (
        "Distance run",
        "La distance demandée au loch est parcourue",
        Cause::Distance,
    ),
];

/// Alarms given from the bridge.
const CALLS: [(&str, &str, Alarm); 4] = [
    ("General Alarm", "Alarme générale", Alarm::Abandon),
    (
        "Life Boat Alarm",
        "Embarcations de sauvetage",
        Alarm::Abandon,
    ),
    ("Fire Alarm", "Incendie", Alarm::Fire),
    ("MOB Alarm", "Homme à la mer", Alarm::ManOverboard),
];

#[derive(Debug, Default)]
pub struct Alarms {
    /// For each cause, whether it is there and whether it was acknowledged.
    causes: [(bool, bool); CAUSES.len()],
    calls: [bool; CALLS.len()],
    buzzer_off: bool,
    testing: bool,
    ship: Buzzer,
    crew: Buzzer,
}

impl Alarms {
    pub fn watch(&mut self, world: &World, log: &Log, playing: Playing) {
        let own = &world.own;
        let pumps = own.working_pumps().iter().filter(|&&runs| runs).count();
        let mut is_new = false;
        for ((_, _, cause), (active, acknowledged)) in CAUSES.iter().zip(&mut self.causes) {
            let now = match cause {
                Cause::OffCourse => own.autopilot.is_off_course(),
                Cause::SteeringSlow => pumps == 1,
                Cause::SteeringLost => pumps == 0,
                Cause::EmergencyStop => own.emergency_stop,
                Cause::EngineFailure => own.faults.engine,
                Cause::Distance => log.is_arrived(world),
            };
            is_new |= now && !*active;
            *active = now;
            *acknowledged &= now;
        }
        if playing.paused {
            return;
        }
        let calls = CALLS.iter().zip(self.calls);
        let mut given = calls.filter(|(_, given)| *given).map(|(call, _)| call.2);
        let call = given.next().filter(|_| !self.buzzer_off);
        self.crew.update(call, false);
        let own = self.is_calling() && !self.buzzer_off;
        self.ship.update(own.then_some(Alarm::Ship), is_new);
    }

    /// Forgets the alarms, but not the choice about the buzzer.
    pub fn restart(&mut self) {
        self.crew.stop_call();
        *self = Self {
            buzzer_off: self.buzzer_off,
            ..Self::default()
        };
    }

    pub fn is_active(&self) -> bool {
        self.causes.iter().any(|c| c.0) || self.calls.contains(&true)
    }

    /// Whether something waits to be acknowledged.
    pub fn is_calling(&self) -> bool {
        self.causes.iter().any(|&(active, seen)| active && !seen)
    }

    pub fn show(&mut self, b: &mut Board) {
        let blink = self.is_calling() && b.blink();
        b.caption(pos2(190.0, 300.0), "Ship");
        for (i, (name, help, _)) in CAUSES.into_iter().enumerate() {
            let (active, acknowledged) = self.causes[i];
            let lit = self.testing || active && (acknowledged || blink);
            let top = 316.0 + 48.0 * i as f32;
            let r = area(30.0, top, 350.0, top + 38.0);
            if b.button(name, help, r, (name, Tone::Red, lit)) {
                self.causes[i].1 |= active;
            }
        }
        b.caption(pos2(550.0, 300.0), "Given from the bridge");
        for (i, (name, help, _)) in CALLS.into_iter().enumerate() {
            let top = 316.0 + 48.0 * i as f32;
            let r = area(410.0, top, 690.0, top + 38.0);
            let lit = self.testing || self.calls[i];
            if b.button(name, help, r, (name, Tone::Red, lit)) {
                self.calls[i] = !self.calls[i];
                // The next one starts at once.
                self.crew.stop_call();
            }
        }

        b.plate(area(30.0, 600.0, 690.0, 690.0));
        b.caption(pos2(360.0, 614.0), "Panel Control");
        let r = area(60.0, 628.0, 210.0, 676.0);
        let help = "Acquitter : l'alarme ne clignote plus";
        if b.button("Alarm Ackn.", help, r, ("Alarm Ackn.", Tone::Grey, false)) {
            for (active, acknowledged) in &mut self.causes {
                *acknowledged = *active;
            }
        }
        let r = area(280.0, 628.0, 430.0, 676.0);
        let face = ("Buzzer Off", Tone::Grey, self.buzzer_off);
        if b.button("Buzzer Off", "Couper le son des alarmes", r, face) {
            self.buzzer_off = !self.buzzer_off;
            self.crew.stop_call();
        }
        let r = area(500.0, 628.0, 650.0, 676.0);
        let help = "Essai des lampes, tant qu'on appuie";
        self.testing = b.held("Lamp Test", help, r, ("Lamp Test", Tone::Grey, false));
    }
}
