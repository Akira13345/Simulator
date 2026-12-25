//! Alarms raised by the targets, and their acknowledgement.

use sim::geo::NM;

use crate::contact::Contact;

/// Room left around a limit before its alarm stops, so that a target close
/// to the limit does not raise it again and again.
const MARGIN: f64 = 1.1;

/// Kinds of alarm, the most important first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum AlarmKind {
    BowCrossing,
    Approach,
    ZoneEntry,
    LostTarget,
    TracksFull,
}

/// A target, by its number.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum TargetId {
    /// Followed by the radar.
    Track(usize),
    /// Heard on the radio.
    Ais(usize),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Alarm {
    pub kind: AlarmKind,
    /// Target concerned.
    pub target: Option<TargetId>,
    pub acknowledged: bool,
}

/// Distances in metres and times in seconds under which a target is a danger.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Limits {
    pub cpa: f64,
    pub tcpa: f64,
    pub bow_range: f64,
    pub bow_time: f64,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            cpa: 2.0 * NM,
            tcpa: 600.0,
            bow_range: 2.0 * NM,
            bow_time: 600.0,
        }
    }
}

impl Limits {
    fn widened(&self, already: bool) -> Self {
        let k = if already { MARGIN } else { 1.0 };
        Self {
            cpa: self.cpa * k,
            tcpa: self.tcpa * k,
            bow_range: self.bow_range * k,
            bow_time: self.bow_time * k,
        }
    }

    /// Whether a target comes too close too soon. `already` tells that its
    /// alarm is on.
    pub fn approach(&self, contact: &Contact, already: bool) -> bool {
        let limits = self.widened(already);
        let approach = contact.approach();
        approach.cpa < limits.cpa && (0.0..limits.tcpa).contains(&approach.tcpa)
    }

    /// Whether a target crosses the bow too close too soon.
    pub fn bow_crossing(&self, contact: &Contact, heading: f64, already: bool) -> bool {
        let limits = self.widened(already);
        contact.bow_crossing(heading).is_some_and(|crossing| {
            (0.0..limits.bow_range).contains(&crossing.range)
                && (0.0..limits.bow_time).contains(&crossing.time)
        })
    }
}

/// Alarms in progress.
#[derive(Debug, Clone, Default)]
pub struct Alarms {
    /// Always sorted, the most important first.
    list: Vec<Alarm>,
    /// Alarms raised since the start.
    raised: u64,
}

impl Alarms {
    /// Number of alarms raised since the start, to notice new ones.
    pub fn raised(&self) -> u64 {
        self.raised
    }

    /// Most important alarm the operator has not acknowledged.
    pub fn pending(&self) -> Option<Alarm> {
        self.list.iter().copied().find(|a| !a.acknowledged)
    }

    /// Acknowledged alarms whose cause is still there.
    pub fn acknowledged(&self) -> impl Iterator<Item = Alarm> + '_ {
        self.list.iter().copied().filter(|a| a.acknowledged)
    }

    /// Alarm to show on a target: a new one comes before the others.
    pub fn of(&self, target: TargetId) -> Option<Alarm> {
        self.list
            .iter()
            .copied()
            .filter(|a| a.target == Some(target))
            .min_by_key(|a| (a.acknowledged, a.kind))
    }

    pub fn has(&self, kind: AlarmKind, target: Option<TargetId>) -> bool {
        self.list
            .iter()
            .any(|a| (a.kind, a.target) == (kind, target))
    }

    /// Acknowledges the most important new alarm.
    pub fn acknowledge(&mut self) {
        let Some(index) = self.list.iter().position(|a| !a.acknowledged) else {
            return;
        };
        if self.list[index].kind == AlarmKind::ZoneEntry {
            // An entry is over as soon as it has been noticed.
            self.list.remove(index);
        } else {
            self.list[index].acknowledged = true;
        }
    }

    pub(crate) fn raise(&mut self, kind: AlarmKind, target: Option<TargetId>) {
        if self.has(kind, target) {
            return;
        }
        self.raised += 1;
        self.list.push(Alarm {
            kind,
            target,
            acknowledged: false,
        });
        self.list.sort_by_key(|a| (a.kind, a.target));
    }

    /// Raises an alarm or removes it, depending on its cause.
    pub(crate) fn set(&mut self, kind: AlarmKind, target: Option<TargetId>, active: bool) {
        if active {
            self.raise(kind, target);
        } else {
            self.list.retain(|a| (a.kind, a.target) != (kind, target));
        }
    }

    /// Forgets the alarms of targets that are no longer followed.
    pub(crate) fn keep_targets(&mut self, is_followed: impl Fn(TargetId) -> bool) {
        self.list.retain(|a| a.target.is_none_or(&is_followed));
    }

    pub(crate) fn clear(&mut self) {
        self.list.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::TargetId::Track;
    use super::*;
    use sim::Vec2;

    #[test]
    fn alarms_are_acknowledged_by_importance() {
        let mut alarms = Alarms::default();
        alarms.raise(AlarmKind::LostTarget, Some(Track(1)));
        alarms.raise(AlarmKind::Approach, Some(Track(3)));
        alarms.raise(AlarmKind::Approach, Some(Track(3)));
        alarms.raise(AlarmKind::ZoneEntry, Some(Track(2)));
        assert_eq!(alarms.raised(), 3, "the same alarm is raised once");
        let mut order = Vec::new();
        while let Some(alarm) = alarms.pending() {
            order.push(alarm.kind);
            alarms.acknowledge();
        }
        assert_eq!(
            order,
            [
                AlarmKind::Approach,
                AlarmKind::ZoneEntry,
                AlarmKind::LostTarget
            ]
        );
        assert_eq!(alarms.acknowledged().count(), 2, "the entry is over");
        alarms.set(AlarmKind::Approach, Some(Track(3)), false);
        alarms.keep_targets(|target| target != Track(1));
        assert_eq!(alarms.acknowledged().count(), 0);
    }

    #[test]
    fn a_new_alarm_hides_an_acknowledged_one_on_the_target() {
        let mut alarms = Alarms::default();
        alarms.raise(AlarmKind::Approach, Some(Track(1)));
        alarms.acknowledge();
        alarms.raise(AlarmKind::LostTarget, Some(Track(1)));
        let shown = alarms.of(Track(1)).map(|a| a.kind);
        assert_eq!(shown, Some(AlarmKind::LostTarget));
    }

    #[test]
    fn limits_apply_to_the_future_only() {
        let limits = Limits::default();
        let contact = |north: f64, speed: f64| Contact {
            position: Vec2::new(0.5 * NM, north * NM),
            velocity: Vec2::ZERO,
            relative: Vec2::new(-1.0, -speed),
        };
        assert!(limits.approach(&contact(3.0, 10.0), false));
        assert!(!limits.approach(&contact(5.0, 8.0), false), "too far ahead");
        assert!(!limits.approach(&contact(-1.0, 8.0), false), "already gone");
        let border = contact(3.0, 9.0);
        let tight = Limits {
            tcpa: border.approach().tcpa / 1.05,
            ..limits
        };
        assert!(!tight.approach(&border, false));
        assert!(tight.approach(&border, true), "the alarm holds on a little");
    }
}
