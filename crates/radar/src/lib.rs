//! Radar signal simulation.
//!
//! The antenna turns with exercise time. For each direction it looks in, the
//! power sent back by every reflector is worked out, receiver noise is added,
//! and the result is stored in a picture indexed by true bearing and range.

mod echo;
mod receiver;
mod scanner;
pub mod settings;

pub use scanner::{RANGE_BINS, SPOKES, Scanner, VIEW_RATIO};
pub use settings::{Band, Pulse, Settings};
