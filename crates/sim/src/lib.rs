//! Ship, target and environment simulation.
//!
//! This crate knows nothing about windows or drawing. Everything is in SI
//! units and radians; the display code converts to knots and degrees.
//!
//! Conventions: `x` points east, `y` points north, headings turn clockwise
//! from true north.

pub mod ais;
pub mod autopilot;
pub mod compass;
pub mod cpa;
pub mod environment;
pub mod geo;
pub mod manoeuvres;
pub mod ship;
pub mod signals;
pub mod sun;
pub mod target;
pub mod world;

pub use cpa::Approach;
pub use environment::{Environment, Shower};
pub use geo::Vec2;
pub use ship::{EngineOrder, OwnShip, ShipModel, SteeringMode};
pub use signals::{Condition, Lamp, OwnSignals};
pub use sun::Sun;
pub use target::{Plan, Target, VesselKind};
pub use world::World;
