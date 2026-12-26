//! Exercises: a situation at sea, and what is said about it.

pub mod file;
pub mod library;
mod strait;

use sim::{Lamp, OwnShip, ShipModel, World};

/// Makes a built-in exercise for the ship under command.
pub type Ready = fn(ShipModel) -> Exercise;

#[derive(Debug, Clone)]
pub struct Exercise {
    pub title: String,
    /// What the officer of the watch is told.
    pub briefing: String,
    /// Rules that apply and what can be done, shown on request.
    pub answer: String,
    /// The situation at the start.
    pub world: World,
}

impl Exercise {
    /// Same situation with another ship under command.
    pub fn with_ship(mut self, model: ShipModel) -> Self {
        let own = &self.world.own;
        let mut ship = OwnShip::new(model, own.position(), own.heading(), own.engine);
        ship.signals = own.signals.clone();
        ship.faults = own.faults;
        self.world.own = ship;
        self
    }
}

/// Own ship starts with her navigation lights on when they are required.
fn light_up(world: &mut World) {
    if world.lights_are_on() {
        world.own.signals.lamps = Lamp::NAVIGATION.to_vec();
    }
}
