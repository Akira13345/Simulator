//! Receiver of the automatic identification system.
//!
//! Ships send their own position and movement by radio. These do not suffer
//! from clutter or shadows, but come only every few seconds and only from the
//! ships that carry a working transponder.

use sim::ais::{Identity, NavStatus};
use sim::geo::{KNOT, NM};
use sim::{Target, Vec2, VesselKind, World};

use crate::contact::Contact;

/// Distance to the radio horizon in nautical miles, for an aerial one metre
/// high.
const RADIO_HORIZON: f64 = 2.5;
/// Reports missed before a target is lost.
const REPORTS_TO_LOSE: f64 = 5.0;
/// A lost target is forgotten after this long, in seconds.
const FORGET_AFTER: f64 = 300.0;
/// Rate of turn from which a ship is said to be turning: 5° per minute.
const TURNING: f64 = 5.0 * std::f64::consts::PI / 180.0 / 60.0;

/// A ship heard on the radio.
#[derive(Debug, Clone)]
pub struct AisTarget {
    number: usize,
    identity: Identity,
    kind: VesselKind,
    /// Latest report: when, where and how the ship was moving.
    time: f64,
    position: Vec2,
    velocity: Vec2,
    heading: f64,
    turn_rate: f64,
    /// Seconds until the next report is due.
    interval: f64,
    is_lost: bool,
    /// Shown with its vector, instead of asleep.
    pub active: bool,
    /// Guard zones the target was in, once known.
    pub(crate) zones: Option<[bool; 2]>,
}

impl AisTarget {
    /// Number shown on the screen, from 1.
    pub fn number(&self) -> usize {
        self.number
    }

    pub fn identity(&self) -> &Identity {
        &self.identity
    }

    pub fn kind(&self) -> VesselKind {
        self.kind
    }

    pub fn heading(&self) -> f64 {
        self.heading
    }

    /// Side the ship is turning to: 1 for starboard, -1 for port.
    pub fn turning(&self) -> Option<f64> {
        (self.turn_rate.abs() > TURNING).then(|| self.turn_rate.signum())
    }

    /// Whether its reports no longer arrive.
    pub fn is_lost(&self) -> bool {
        self.is_lost
    }

    /// Position worked out from the latest report, and movement over the
    /// ground compared with own ship's.
    pub fn contact(&self, world: &World) -> Contact {
        let place = self.position + self.velocity * (world.time() - self.time);
        Contact {
            position: place - world.own.position(),
            velocity: self.velocity,
            relative: self.velocity - world.own.velocity(),
        }
    }

    fn read(&mut self, target: &Target, time: f64) {
        self.time = time;
        self.position = target.position();
        // As coarse as the messages are.
        let velocity = target.velocity();
        let tenth_of_degree = 0.1f64.to_radians();
        self.velocity = Vec2::from_bearing(
            rounded(velocity.bearing(), tenth_of_degree),
            rounded(velocity.length(), 0.1 * KNOT),
        );
        self.heading = rounded(target.heading(), 1f64.to_radians());
        self.turn_rate = target.turn_rate();
        self.interval = report_interval(target);
        self.is_lost = false;
    }
}

fn rounded(value: f64, step: f64) -> f64 {
    (value / step).round() * step
}

/// Seconds between two reports of a ship, which are more frequent when it is
/// fast or turning.
fn report_interval(target: &Target) -> f64 {
    let knots = target.velocity().length() / KNOT;
    let is_stopped = target
        .ais
        .as_ref()
        .is_some_and(|ais| matches!(ais.status, NavStatus::AtAnchor | NavStatus::Moored));
    if is_stopped && knots < 3.0 {
        return 180.0;
    }
    let is_turning = target.turn_rate().abs() > TURNING;
    match knots {
        k if k > 23.0 => 2.0,
        k if k > 14.0 && is_turning => 2.0,
        k if k > 14.0 => 6.0,
        _ if is_turning => 10.0 / 3.0,
        _ => 10.0,
    }
}

/// The receiver and the ships it hears.
#[derive(Debug, Clone)]
pub struct AisReceiver {
    /// Whether the radar uses what is received.
    pub on: bool,
    targets: Vec<AisTarget>,
}

impl Default for AisReceiver {
    fn default() -> Self {
        Self {
            on: true,
            targets: Vec::new(),
        }
    }
}

impl AisReceiver {
    /// Ships being heard; none when the receiver is not used.
    pub fn targets(&self) -> &[AisTarget] {
        if self.on { &self.targets } else { &[] }
    }

    pub fn get(&self, number: usize) -> Option<&AisTarget> {
        self.targets().iter().find(|t| t.number == number)
    }

    /// Shows a target with its vector, or puts it back to sleep.
    pub fn activate(&mut self, number: usize, active: bool) {
        if let Some(target) = self.targets.iter_mut().find(|t| t.number == number) {
            target.active = active;
        }
    }

    pub(crate) fn targets_mut(&mut self) -> &mut [AisTarget] {
        if self.on { &mut self.targets } else { &mut [] }
    }

    pub(crate) fn sleep_all(&mut self) {
        for target in &mut self.targets {
            target.active = false;
        }
    }

    pub(crate) fn clear(&mut self) {
        self.targets.clear();
    }

    /// Receives the messages sent since the last call.
    pub(crate) fn update(&mut self, world: &World) {
        let time = world.time();
        let own = &world.own;
        let heard = if own.faults.ais {
            &[][..]
        } else {
            &world.targets
        };
        let own_height = own.particulars().antenna_height;
        for target in heard {
            let Some(identity) = &target.ais else {
                continue;
            };
            let known = self
                .targets
                .iter()
                .position(|t| t.identity.mmsi == identity.mmsi);
            let due = match known.map(|index| &self.targets[index]) {
                Some(t) => t.time + t.interval.min(report_interval(target)),
                // Ships do not all speak at the same time.
                None => f64::from(identity.mmsi % 10),
            };
            let height = target.kind.height();
            let reach = RADIO_HORIZON * (own_height.sqrt() + height.sqrt()) * NM;
            if time < due || (target.position() - own.position()).length() > reach {
                continue;
            }
            let index = known.unwrap_or_else(|| {
                self.targets.push(AisTarget {
                    number: self.free_number(),
                    identity: identity.clone(),
                    kind: target.kind,
                    time,
                    position: target.position(),
                    velocity: Vec2::ZERO,
                    heading: 0.0,
                    turn_rate: 0.0,
                    interval: 0.0,
                    is_lost: false,
                    active: false,
                    zones: None,
                });
                self.targets.len() - 1
            });
            self.targets[index].identity.clone_from(identity);
            self.targets[index].read(target, time);
        }
        self.targets.retain_mut(|target| {
            let silence = time - target.time - target.interval * REPORTS_TO_LOSE;
            target.is_lost = silence > 0.0;
            silence < FORGET_AFTER && (target.active || !target.is_lost)
        });
    }

    fn free_number(&self) -> usize {
        (1..)
            .find(|&number| self.targets.iter().all(|t| t.number != number))
            .unwrap_or(1)
    }
}
