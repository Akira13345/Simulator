//! Ship, target and environment simulation.
//!
//! This crate knows nothing about windows or drawing. Everything is in SI
//! units and radians; the display code converts to knots and degrees.
//!
//! Conventions: `x` points east, `y` points north, headings turn clockwise
//! from true north.

pub mod ais;
pub mod area;
pub mod autopilot;
pub mod collision;
pub mod compass;
pub mod conduct;
pub mod cpa;
pub mod environment;
pub mod faults;
pub mod geo;
pub mod manoeuvres;
pub mod marks;
pub mod particulars;
pub mod route;
pub mod ship;
pub mod signals;
pub mod sun;
pub mod target;
pub mod whistle;
pub mod world;

pub use area::{Area, AreaKind};
pub use collision::Collision;
pub use conduct::Conduct;
pub use cpa::Approach;
pub use environment::{Environment, Shower};
pub use faults::Faults;
pub use geo::Vec2;
pub use marks::{Mark, MarkKind};
pub use particulars::{Azimuth, Particulars, ShipModel};
pub use route::{Route, Waypoint};
pub use ship::{EngineOrder, OwnShip, SteeringMode};
pub use signals::{Condition, Lamp, OwnSignals};
pub use sun::Sun;
pub use target::{Plan, Target, VesselKind};
pub use whistle::SoundSignal;
pub use world::World;
