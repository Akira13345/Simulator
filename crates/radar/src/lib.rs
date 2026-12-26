//! Radar signal simulation.
//!
//! The antenna turns with exercise time. For each direction it looks in, the
//! power sent back by every reflector is worked out, receiver noise is added,
//! and the result is stored in a picture indexed by true bearing and range.

pub mod ais;
pub mod alarms;
mod clutter;
mod contact;
mod echo;
mod land;
mod racon;
mod receiver;
mod scanner;
pub mod settings;
mod speed;
pub mod tracker;
pub mod trails;
mod trial;
pub mod view;
mod watch;
mod zones;

pub use ais::{AisReceiver, AisTarget};
pub use alarms::{Alarm, AlarmKind, Alarms, Limits, TargetId};
pub use contact::{BowCrossing, Contact};
pub use scanner::{RANGE_BINS, SPOKES, Scanner, VIEW_RATIO};
pub use settings::{AntiClutter, Band, Pulse, Settings};
pub use speed::{SpeedInput, SpeedSource};
pub use tracker::{Refusal, Track, Tracker};
pub use trails::{TrailLength, Trails};
pub use trial::Trial;
pub use view::{Motion, Presentation, View};
pub use zones::GuardZone;
