//! Failures of own ship's equipment, decided by the instructor.

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Faults {
    /// The main engine stops and cannot be started again.
    pub engine: bool,
    /// No steering gear pump runs any more: the rudder stays where it is.
    pub steering: bool,
    /// The radar transceiver is dead.
    pub radar_signal: bool,
    /// The radar no longer follows targets.
    pub arpa: bool,
    /// Pulses from another radar draw spirals on the picture.
    pub interference: bool,
    /// The radar receiver is much noisier than it should be.
    pub noise: bool,
    /// Nothing is received from the transponders of the others.
    pub ais: bool,
}
