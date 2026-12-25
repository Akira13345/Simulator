//! Watch kept over the targets: guard zones, alarms and targets to drop.

use std::f64::consts::TAU;

use sim::geo::{NM, wrap_pi};
use sim::{Vec2, World};

use crate::alarms::{AlarmKind, TargetId};
use crate::scanner::Scanner;
use crate::tracker;
use crate::zones::GuardZone;

/// An echo has to be seen twice in a guard zone, within this distance in
/// metres and this time in seconds, before it is taken for a ship.
const SAME_ECHO: f64 = 250.0;
const SEEN_AGAIN: f64 = 6.0;
/// A tracked target and a radio target closer than this are the same ship.
const SAME_SHIP: f64 = 400.0;
/// Targets dropped automatically: past for this long in seconds, and further
/// than this in metres.
const DROP_AFTER: f64 = 180.0;
const DROP_BEYOND: f64 = 10.0 * NM;

/// Ship at the same place in a list of targets given from own ship.
fn same_ship(targets: &[(TargetId, Vec2)], place: Vec2) -> Option<TargetId> {
    targets
        .iter()
        .find(|(_, other)| (*other - place).length() < SAME_SHIP)
        .map(|&(id, _)| id)
}

/// Whether a target has just come into one of the zones.
fn has_entered(before: [bool; 2], now: [bool; 2]) -> bool {
    now.iter().zip(before).any(|(&now, before)| now && !before)
}

impl Scanner {
    /// Acquires an echo that appears in a guard zone.
    pub(crate) fn guard(&mut self, place: Vec2, world: &World) {
        let heading = world.own.heading();
        let is_inside = |zone: &GuardZone| zone.on && zone.contains(place, heading);
        if !self.zones.iter().any(is_inside) || place.length() < tracker::CLOSEST {
            return;
        }
        let (time, fixed) = (self.time, place + self.travelled);
        let is_near = |other: Vec2| (other - fixed).length() < SAME_ECHO;
        if self.tracker.tracks().iter().any(|t| is_near(t.place(time))) {
            return;
        }
        self.suspects.retain(|&(_, seen)| time - seen < SEEN_AGAIN);
        let seen_before = self.suspects.iter().position(|&(other, _)| is_near(other));
        let Some(index) = seen_before else {
            self.suspects.push((fixed, time));
            return;
        };
        self.suspects.remove(index);
        if let Ok(number) = self.acquire(place, SAME_ECHO)
            && same_ship(&self.active_ais(world), place).is_none()
        {
            let target = Some(TargetId::Track(number));
            self.alarms.raise(AlarmKind::ZoneEntry, target);
        }
    }

    /// Radio targets in use and their place from own ship.
    fn active_ais(&self, world: &World) -> Vec<(TargetId, Vec2)> {
        self.ais
            .targets()
            .iter()
            .filter(|target| target.active)
            .map(|t| (TargetId::Ais(t.number()), t.contact(world).position))
            .collect()
    }

    /// Raises and removes the alarms of the targets.
    pub(crate) fn watch(&mut self, world: &World) {
        self.watch_tracks(world);
        self.watch_ais(world);
        let (tracker, ais) = (&self.tracker, &self.ais);
        self.alarms.keep_targets(|target| match target {
            TargetId::Track(number) => tracker.get(number).is_some(),
            TargetId::Ais(number) => ais.get(number).is_some(),
        });
        if tracker.tracks().len() < tracker::MOST_TRACKS {
            self.alarms.set(AlarmKind::TracksFull, None, false);
        }
    }

    fn watch_tracks(&mut self, world: &World) {
        let heading = world.own.heading();
        let own_velocity = self.speed.velocity(world);
        let others = self.active_ais(world);
        let mut dropped = Vec::new();
        for track in self.tracker.tracks_mut() {
            track.remember(self.time, self.travelled);
            let contact = track.contact(self.time, self.travelled, own_velocity);
            let target = Some(TargetId::Track(track.number()));
            let alarms = &mut self.alarms;

            let known = track.is_settled();
            let already = alarms.has(AlarmKind::Approach, target);
            let danger = known && self.limits.approach(&contact, already);
            // One alarm is enough for a ship known in both ways.
            let twin = same_ship(&others, contact.position);
            let told = twin.is_some() && alarms.has(AlarmKind::Approach, twin);
            alarms.set(AlarmKind::Approach, target, danger && (already || !told));
            let already = alarms.has(AlarmKind::BowCrossing, target);
            let crossing = known && self.limits.bow_crossing(&contact, heading, already);
            alarms.set(AlarmKind::BowCrossing, target, crossing);
            alarms.set(AlarmKind::LostTarget, target, track.is_lost());

            let inside = self
                .zones
                .map(|zone| zone.on && zone.contains(contact.position, heading));
            let before = track.zones.replace(inside).unwrap_or(inside);
            if has_entered(before, inside) {
                alarms.raise(AlarmKind::ZoneEntry, target);
            }

            let astern = wrap_pi(contact.position.bearing() - heading).abs() > TAU / 4.0;
            if self.autodrop
                && known
                && !danger
                && !crossing
                && !inside.contains(&true)
                && contact.approach().tcpa < -DROP_AFTER
                && astern
                && contact.position.length() > DROP_BEYOND
            {
                dropped.push(track.number());
            }
        }
        for number in dropped {
            self.tracker.cancel(number);
        }
    }

    /// Wakes up the radio targets that are dangerous or in a guard zone.
    fn watch_ais(&mut self, world: &World) {
        let heading = world.own.heading();
        let others: Vec<(TargetId, Vec2)> = self
            .tracker
            .tracks()
            .iter()
            .map(|t| (TargetId::Track(t.number()), self.contact(t, world).position))
            .collect();
        for target in self.ais.targets_mut() {
            let contact = target.contact(world);
            let id = Some(TargetId::Ais(target.number()));
            let alarms = &mut self.alarms;
            let twin = same_ship(&others, contact.position);

            let already = alarms.has(AlarmKind::Approach, id);
            let danger = !target.is_lost() && self.limits.approach(&contact, already);
            let told = twin.is_some() && alarms.has(AlarmKind::Approach, twin);
            alarms.set(AlarmKind::Approach, id, danger && (already || !told));

            let inside = self
                .zones
                .map(|zone| zone.on && zone.contains(contact.position, heading));
            let before = target.zones.replace(inside).unwrap_or_default();
            if has_entered(before, inside) && twin.is_none() {
                alarms.raise(AlarmKind::ZoneEntry, id);
            }
            if danger || (inside.contains(&true) && !target.is_lost()) {
                target.active = true;
            }
            alarms.set(AlarmKind::LostTarget, id, target.active && target.is_lost());
        }
    }
}
