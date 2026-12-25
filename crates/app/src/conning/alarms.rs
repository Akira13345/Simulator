//! Alarms of the bridge.

use eframe::egui::pos2;
use sim::World;

use super::board::{Board, Tone, area};
use super::log::Log;
use crate::sound;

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
const CALLS: [(&str, &str); 4] = [
    ("General Alarm", "Alarme générale"),
    ("Life Boat Alarm", "Embarcations de sauvetage"),
    ("Fire Alarm", "Incendie"),
    ("MOB Alarm", "Homme à la mer"),
];

#[derive(Debug, Default)]
pub struct Alarms {
    /// For each cause, whether it is there and whether it was acknowledged.
    causes: [(bool, bool); CAUSES.len()],
    calls: [bool; CALLS.len()],
    buzzer_off: bool,
    testing: bool,
}

impl Alarms {
    pub fn watch(&mut self, world: &World, log: &Log) {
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
        if is_new && !self.buzzer_off {
            sound::buzz();
        }
    }

    /// Forgets the alarms, but not the choice about the buzzer.
    pub fn restart(&mut self) {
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
        for (i, (name, help)) in CALLS.into_iter().enumerate() {
            let top = 316.0 + 48.0 * i as f32;
            let r = area(410.0, top, 690.0, top + 38.0);
            let lit = self.testing || self.calls[i];
            if b.button(name, help, r, (name, Tone::Red, lit)) {
                self.calls[i] = !self.calls[i];
                if self.calls[i] && !self.buzzer_off {
                    sound::buzz();
                }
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
        }
        let r = area(500.0, 628.0, 650.0, 676.0);
        let help = "Essai des lampes, tant qu'on appuie";
        self.testing = b.held("Lamp Test", help, r, ("Lamp Test", Tone::Grey, false));
    }
}
