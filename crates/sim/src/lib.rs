//! Ship, target and environment simulation.
//!
//! This crate knows nothing about windows or drawing. Everything is in SI
//! units and radians; the display code converts to knots and degrees.
//!
//! Conventions: `x` points east, `y` points north, headings turn clockwise
//! from true north.

pub mod environment;
pub mod geo;
pub mod ship;

pub use environment::Environment;
pub use geo::Vec2;
pub use ship::{EngineOrder, OwnShip, ShipModel, SteeringMode};
