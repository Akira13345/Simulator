//! How target ships avoid the others, from part B of the collision
//! regulations.

use crate::cpa::Approach;
use crate::environment::Environment;
use crate::geo::{NM, Vec2, wrap_pi};
use crate::signals::Condition;

/// What a target does when another ship comes close.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Conduct {
    /// Keeps to her plan whatever happens.
    #[default]
    Passive,
    /// Gives way, or stands on, as the rules ask.
    Rules,
    /// Never gets out of the way of own ship, but avoids the others.
    Careless,
}

/// Passing closer than this is a risk of collision.
const RISK: f64 = 0.5 * NM;
/// Passing distance a manoeuvre aims for.
const CLEAR: f64 = 1.0 * NM;
/// Passing distance accepted among many ships, rather than turning back.
const TIGHT: f64 = 0.65 * NM;
/// Widest turn, in tens of degrees, made without giving up some distance.
const MODERATE: i32 = 6;
/// A give-way vessel acts once the other is this close, in time and distance.
const ACT_TIME: f64 = 9.0 * 60.0;
const ACT_RANGE: f64 = 4.5 * NM;
/// So does a stand-on vessel when the other does nothing: rule 17 (a) (ii).
const LATE_TIME: f64 = 4.0 * 60.0;
const LATE_RANGE: f64 = 1.8 * NM;
/// Ships further away are ignored.
const LOOKOUT: f64 = 8.0 * NM;
/// Closest approaches later than this are ignored.
const FORESIGHT: f64 = 20.0 * 60.0;
/// Bearing from the bow beyond which a ship sees only the sternlight.
const ABAFT: f64 = 112.5;
/// Largest angle between reciprocal courses, and from the bow, in rule 14.
const HEAD_ON: f64 = 12.0;
/// Changes of heading tried, in degrees; the first is large enough to be seen.
const TURNS: std::ops::RangeInclusive<i32> = 3..=12;

/// A ship as the others see her.
#[derive(Debug, Clone, Copy)]
pub struct Seen {
    pub position: Vec2,
    pub velocity: Vec2,
    pub heading: f64,
    pub condition: Condition,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Duty {
    /// Turns to starboard, or to either side when it does not matter.
    GiveWay {
        either_side: bool,
    },
    StandOn,
    Nothing,
}

/// Heading to steer instead of `planned` to keep clear of `others`, if any.
///
/// `speed` is through the water, and `present` the heading of the manoeuvre
/// in progress. It goes on until the way is clear on the planned heading.
pub(crate) fn avoid(
    me: &Seen,
    planned: f64,
    speed: f64,
    present: Option<f64>,
    others: &[Seen],
    env: &Environment,
) -> Option<f64> {
    if duty_free(me.condition) {
        return None;
    }
    let near: Vec<&Seen> = others
        .iter()
        .filter(|o| (o.position - me.position).length() < LOOKOUT)
        .collect();
    let miss = |heading: f64| {
        let velocity = Vec2::from_bearing(heading, speed) + env.current();
        near.iter()
            .map(|o| miss_distance(me.position, velocity, o))
            .fold(f64::INFINITY, f64::min)
    };

    let either_side = if let Some(heading) = present {
        if miss(planned) > 0.8 * CLEAR {
            return None;
        }
        if miss(heading) > RISK {
            return present;
        }
        false
    } else {
        let sailing = Seen {
            velocity: Vec2::from_bearing(planned, speed) + env.current(),
            ..*me
        };
        let mut duties = near
            .iter()
            .filter(|o| is_pressing(&sailing, o, env))
            .map(|o| duty(&sailing, o, env));
        let first = duties.next()?;
        let either = Duty::GiveWay { either_side: true };
        first == either && duties.all(|duty| duty == either)
    };

    let mut best = (0.0, planned);
    let mut tight = None;
    for tens in TURNS {
        if tens > MODERATE && tight.is_some() {
            return tight;
        }
        let turn = f64::from(tens * 10).to_radians();
        // Going back past the stern of a slower ship is no better than this.
        let port = (either_side && tens <= 6).then_some(planned - turn);
        for heading in [Some(planned + turn), port].into_iter().flatten() {
            let miss = miss(heading);
            if miss >= CLEAR {
                return Some(heading);
            }
            if miss >= TIGHT && tight.is_none() {
                tight = Some(heading);
            }
            if miss > best.0 {
                best = (miss, heading);
            }
        }
    }
    Some(best.1)
}

/// Vessels that cannot get out of the way.
fn duty_free(condition: Condition) -> bool {
    condition.is_fixed()
        || matches!(
            condition,
            Condition::NotUnderCommand
                | Condition::RestrictedManoeuvrability
                | Condition::Towed { .. }
        )
}

/// Distance to another ship at the closest approach, if it is still to come.
fn miss_distance(position: Vec2, velocity: Vec2, other: &Seen) -> f64 {
    let offset = other.position - position;
    let approach = Approach::new(offset, other.velocity - velocity);
    if approach.tcpa <= 0.0 {
        return f64::INFINITY;
    }
    if approach.tcpa > FORESIGHT {
        return offset.length();
    }
    approach.cpa
}

/// Whether there is a risk of collision, and it is time to act.
fn is_pressing(me: &Seen, other: &Seen, env: &Environment) -> bool {
    let offset = other.position - me.position;
    let approach = Approach::new(offset, other.velocity - me.velocity);
    let (time, range) = match duty(me, other, env) {
        Duty::GiveWay { .. } => (ACT_TIME, ACT_RANGE),
        Duty::StandOn => (LATE_TIME, LATE_RANGE),
        Duty::Nothing => return false,
    };
    approach.cpa < RISK && (0.0..time).contains(&approach.tcpa) && offset.length() < range
}

fn duty(me: &Seen, other: &Seen, env: &Environment) -> Duty {
    let give_way = Duty::GiveWay { either_side: false };
    let either = Duty::GiveWay { either_side: true };
    let offset = other.position - me.position;
    let seen_at = wrap_pi(offset.bearing() - me.heading).to_degrees();
    let seen_from = wrap_pi((-offset).bearing() - other.heading).to_degrees();

    // Rule 19: nobody stands on when the ships do not see each other.
    if offset.length() > env.visibility {
        return if seen_at.abs() < 90.0 {
            give_way
        } else {
            Duty::Nothing
        };
    }
    if other.condition.is_fixed() {
        return either;
    }
    // Rule 13 comes before all the others.
    if seen_from.abs() > ABAFT && seen_at.abs() < 90.0 {
        return either;
    }
    if seen_at.abs() > ABAFT && seen_from.abs() < 90.0 {
        return Duty::StandOn;
    }
    // Rule 18.
    match privilege(me.condition).cmp(&privilege(other.condition)) {
        std::cmp::Ordering::Less => return either,
        std::cmp::Ordering::Greater => return Duty::StandOn,
        std::cmp::Ordering::Equal => {}
    }
    if me.condition == Condition::Sailing {
        return sailing_duty(me, other, offset, env.wind_from);
    }
    // Rules 14 and 15.
    let reciprocal = wrap_pi(me.heading - other.heading).to_degrees().abs();
    let is_ahead = seen_at.abs() < HEAD_ON;
    if reciprocal > 180.0 - HEAD_ON && is_ahead || seen_at > 0.0 {
        give_way
    } else {
        Duty::StandOn
    }
}

/// Rule 18: a vessel keeps out of the way of those with a higher number.
fn privilege(condition: Condition) -> u8 {
    match condition {
        Condition::UnderWay | Condition::Towing { .. } | Condition::Towed { .. } => 0,
        Condition::Sailing => 1,
        Condition::Trawling | Condition::Fishing => 2,
        Condition::ConstrainedByDraught => 3,
        Condition::NotUnderCommand
        | Condition::RestrictedManoeuvrability
        | Condition::AtAnchor
        | Condition::Aground => 4,
    }
}

/// Rule 12, between two sailing vessels.
fn sailing_duty(me: &Seen, other: &Seen, offset: Vec2, wind_from: f64) -> Duty {
    let wind_to_port = |heading: f64| wrap_pi(wind_from - heading) < 0.0;
    let mine = wind_to_port(me.heading);
    let other_is_leeward = offset.dot(Vec2::from_bearing(wind_from, 1.0)) < 0.0;
    let gives_way = if mine == wind_to_port(other.heading) {
        other_is_leeward
    } else {
        mine
    };
    if gives_way {
        Duty::GiveWay { either_side: true }
    } else {
        Duty::StandOn
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geo::KNOT;

    fn ship(east: f64, north: f64, heading: f64, knots: f64, condition: Condition) -> Seen {
        let heading = heading.to_radians();
        Seen {
            position: Vec2::new(east * NM, north * NM),
            velocity: Vec2::from_bearing(heading, knots * KNOT),
            heading,
            condition,
        }
    }

    fn duties(a: Seen, b: Seen) -> (Duty, Duty) {
        let env = Environment::default();
        (duty(&a, &b, &env), duty(&b, &a, &env))
    }

    const GIVE_WAY: Duty = Duty::GiveWay { either_side: false };
    const EITHER: Duty = Duty::GiveWay { either_side: true };

    #[test]
    fn power_driven_vessels_follow_rules_13_to_15() {
        let power = Condition::UnderWay;
        let me = ship(0.0, 0.0, 0.0, 12.0, power);
        let opposite = ship(0.1, 5.0, 178.0, 12.0, power);
        assert_eq!(duties(me, opposite), (GIVE_WAY, GIVE_WAY));
        let from_starboard = ship(3.0, 3.0, 270.0, 12.0, power);
        assert_eq!(duties(me, from_starboard), (GIVE_WAY, Duty::StandOn));
        let slower = ship(0.0, 3.0, 20.0, 5.0, power);
        assert_eq!(duties(me, slower), (EITHER, Duty::StandOn));
    }

    #[test]
    fn rule_18_ranks_the_vessels() {
        // Each comes from port, and would have to give way under power.
        let me = ship(0.0, 0.0, 0.0, 12.0, Condition::UnderWay);
        for condition in [
            Condition::Sailing,
            Condition::Trawling,
            Condition::NotUnderCommand,
            Condition::RestrictedManoeuvrability,
        ] {
            let other = ship(-3.0, 3.0, 90.0, 5.0, condition);
            assert_eq!(duties(me, other), (EITHER, Duty::StandOn));
        }
    }

    #[test]
    fn sailing_vessels_look_at_the_wind() {
        // Wind from the north: one on each tack, meeting.
        let port_tack = ship(0.0, 0.0, 60.0, 5.0, Condition::Sailing);
        let starboard_tack = ship(2.0, 0.0, 300.0, 5.0, Condition::Sailing);
        assert_eq!(duties(port_tack, starboard_tack), (EITHER, Duty::StandOn));
    }

    #[test]
    fn nobody_stands_on_in_fog() {
        let fog = Environment {
            visibility: 0.5 * NM,
            ..Environment::default()
        };
        let me = ship(0.0, 0.0, 0.0, 12.0, Condition::UnderWay);
        let from_port = ship(-3.0, 3.0, 90.0, 12.0, Condition::UnderWay);
        assert_eq!(duty(&me, &from_port, &fog), GIVE_WAY);
        assert_eq!(duty(&from_port, &me, &fog), GIVE_WAY);
    }
}
