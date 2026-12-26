//! Signals of the other ships, as they reach the bridge.

use sim::geo::{NM, wrap_pi};
use sim::whistle::{RESTRICTED_VISIBILITY, SoundSignal, audible_range, pitch};
use sim::{Target, World};

use super::synth::Voice;
use super::{Listener, notes};

/// Speed of sound in the air, in metres per second.
const SPEED: f64 = 340.0;
/// Loudness at the distance where the signal is usually heard.
const FAINT: f64 = 0.2;
/// Loudness of a ship close by.
const LOUDEST: f64 = 0.6;
/// Seconds between two signals of doubt.
const DOUBT_PERIOD: f64 = 60.0;
/// Turning this fast, a ship is manoeuvring; in radians per second.
const TURNING: f64 = 0.0005;

/// What a ship did last.
#[derive(Debug, Clone, Copy)]
struct Habits {
    next_fog: f64,
    next_doubt: f64,
    /// Whether her manoeuvre was announced.
    announced: bool,
}

/// Follows the ships to know when they whistle.
#[derive(Debug, Default)]
pub struct Ships(Vec<Habits>);

impl Ships {
    /// Signals heard now, with the place of the ship in the list.
    pub fn listen(&mut self, world: &World, listener: Listener) -> Vec<(usize, Voice)> {
        let time = world.time();
        self.0.truncate(world.targets.len());
        for (i, target) in world.targets.iter().enumerate().skip(self.0.len()) {
            // They did not start at the same time.
            let first = (i * 47 % 113) as f64 + 5.0;
            self.0.push(Habits {
                next_fog: time + first,
                next_doubt: 0.0,
                announced: target.is_avoiding(),
            });
        }
        let ships = world.targets.iter().zip(&mut self.0).enumerate();
        ships
            .filter_map(|(i, (target, habits))| {
                let signal = habits.signal(world, target)?;
                Some((i, heard(world, target, signal, listener)?))
            })
            .collect()
    }
}

impl Habits {
    fn signal(&mut self, world: &World, target: &Target) -> Option<SoundSignal> {
        let time = world.time();
        let range = (target.position() - world.own.position()).length();
        let visibility = world.environment.visibility;
        let mut signal = None;
        if range < visibility {
            // Rule 34: only for ships in sight of one another.
            let turning = target.turn_rate();
            if !target.is_avoiding() {
                self.announced = false;
            } else if !self.announced && turning.abs() > TURNING {
                self.announced = true;
                let short = if turning > 0.0 { 1 } else { 2 };
                signal = Some(SoundSignal::Blasts { long: 0, short });
            }
            let approach = world.approach(target);
            if signal.is_none() && time >= self.next_doubt && target.is_in_doubt(approach) {
                self.next_doubt = time + DOUBT_PERIOD;
                signal = Some(SoundSignal::Blasts { long: 0, short: 5 });
            }
        }
        if visibility < RESTRICTED_VISIBILITY && time >= self.next_fog {
            let fog = target.fog_signal();
            self.next_fog = time + fog.period();
            signal = signal.or(Some(fog));
        }
        signal
    }
}

/// How a signal sounds from the bridge, or `None` too far away.
fn heard(world: &World, target: &Target, signal: SoundSignal, to: Listener) -> Option<Voice> {
    let length = target.kind.dimensions().0;
    let away = target.position() - world.own.position();
    let range = away.length().max(50.0);
    let usual = audible_range(length);
    if range > 1.5 * usual {
        return None;
    }
    let doors = if to.outside { 1.0 } else { 0.7 };
    let gain = doors * (FAINT * usual / range).min(LOUDEST);
    let side = wrap_pi(away.bearing() - to.facing).sin();
    // As loud in the middle as on the sides.
    let share = |part: f64| 1.4 * gain * (0.5 + 0.42 * part).sqrt();
    Some(Voice {
        notes: notes(signal),
        pitch: pitch(length),
        gains: [share(-side), share(side)],
        cutoff: 5000.0 / (1.0 + 2.0 * range / NM),
        delay: range / SPEED,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sound::Note;
    use sim::geo::{KNOT, LatLon, LocalFrame};
    use sim::{Conduct, EngineOrder, OwnShip, Plan, ShipModel, Vec2, VesselKind};

    const LISTENER: Listener = Listener {
        facing: 0.0,
        outside: false,
    };

    fn world(target: Target, visibility: f64) -> World {
        let frame = LocalFrame::new(LatLon {
            lat: 48.0,
            lon: -6.0,
        });
        let own = OwnShip::new(ShipModel::Ferry, Vec2::ZERO, 0.0, EngineOrder::HalfAhead);
        let mut world = World::new(frame, own);
        world.targets.push(target);
        world.environment.visibility = visibility * NM;
        world
    }

    fn ship(x: f64, y: f64, heading: f64, conduct: Conduct) -> Target {
        let plan = Plan::Heading(f64::to_radians(heading));
        let place = Vec2::new(x * NM, y * NM);
        Target::new("Ship", VesselKind::Bulk, place, plan, 12.0 * KNOT).with_conduct(conduct)
    }

    /// Everything heard, with its time.
    fn listen(mut world: World, seconds: f64) -> Vec<(f64, Voice)> {
        let mut ships = Ships::default();
        let mut all = Vec::new();
        while world.time() < seconds {
            world.advance(0.5);
            let now = ships.listen(&world, LISTENER);
            all.extend(now.into_iter().map(|(_, voice)| (world.time(), voice)));
        }
        all
    }

    fn whistles(voice: &Voice) -> usize {
        let is_whistle = |note: &&Note| matches!(note, Note::Whistle(_));
        voice.notes.iter().filter(is_whistle).count()
    }

    #[test]
    fn ships_whistle_in_fog_every_two_minutes() {
        let near = ship(1.0, 0.5, 0.0, Conduct::Passive);
        let signals = listen(world(near.clone(), 0.5), 500.0);
        assert!((4..=5).contains(&signals.len()), "{}", signals.len());
        assert!((signals[1].0 - signals[0].0 - 120.0).abs() < 1.0);
        let voice = &signals[0].1;
        assert!(voice.gains[1] > 1.5 * voice.gains[0], "she is to starboard");
        assert!((4.0..8.0).contains(&voice.delay), "sound takes time");
        assert!(listen(world(near, 10.0), 500.0).is_empty(), "clear weather");
        let far = ship(6.0, 6.0, 0.0, Conduct::Passive);
        assert!(listen(world(far, 0.5), 500.0).is_empty());
    }

    #[test]
    fn a_ship_that_gives_way_says_so() {
        // Head-on: she turns to starboard and gives one short blast.
        let ahead = ship(0.0, 5.0, 180.0, Conduct::Rules);
        let mut sea = world(ahead, 10.0);
        let mut ships = Ships::default();
        let mut turned = None;
        while sea.time() < 1200.0 && turned.is_none() {
            sea.advance(0.5);
            let mut habits = ships.0.first().copied();
            ships.listen(&sea, LISTENER);
            if let Some(habits) = &mut habits
                && !habits.announced
            {
                turned = habits.signal(&sea, &sea.targets[0]);
            }
        }
        assert_eq!(turned, Some(SoundSignal::Blasts { long: 0, short: 1 }));
    }

    #[test]
    fn a_ship_that_stands_on_shows_her_doubt() {
        // Own ship has her to starboard, and does not give way.
        let crossing = ship(1.9, 1.9, 270.0, Conduct::Rules);
        let sea = world(crossing, 10.0);
        let first = sea.approach(&sea.targets[0]);
        assert!(first.cpa < 0.5 * NM, "{:.2} NM", first.cpa / NM);
        let signals = listen(sea, 600.0);
        let doubt = signals.iter().find(|(_, voice)| whistles(voice) == 5);
        assert!(doubt.is_some(), "{signals:?}");
    }
}
