//! Exercises: a situation at sea, and what is said about it.

pub mod file;
pub mod library;
mod strait;

use sim::{AreaKind, Conduct, Lamp, OwnShip, ShipModel, World};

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

/// Makes all the ships follow the rules, or forget own ship.
pub fn set_lawful(world: &mut World, is_lawful: bool) {
    for target in &mut world.targets {
        target.conduct = if is_lawful {
            Conduct::Rules
        } else {
            Conduct::Careless
        };
    }
}

/// Name of the chart, the open sea when there is no area.
pub fn chart_name(area: Option<AreaKind>) -> &'static str {
    match area {
        None => "Pleine mer",
        Some(AreaKind::DoverStrait) => "Pas-de-Calais",
    }
}

impl Exercise {
    /// Whether the other ships know how to give way to own ship.
    pub fn is_lawful(&self) -> bool {
        let targets = &self.world.targets;
        targets.iter().all(|t| t.conduct != Conduct::Careless)
    }

    pub fn set_lawful(&mut self, is_lawful: bool) {
        set_lawful(&mut self.world, is_lawful);
    }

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
