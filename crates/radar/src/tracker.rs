//! Automatic plotting aid: follows the echoes of chosen targets.
//!
//! The tracker only knows what the antenna receives. Its errors come from
//! there: echoes wander along the hull, bearings are measured within a part
//! of the beam, clutter hides weak targets and close echoes merge.
//!
//! Tracks are kept in a frame that moves with the speed input. When that
//! speed is wrong so are the true vectors, but not the closest approach.

use std::collections::VecDeque;
use std::f64::consts::TAU;
use std::ops::Range;

use sim::Vec2;
use sim::geo::{NM, wrap_tau};

use crate::contact::Contact;
use crate::echo::EchoPoint;
use crate::receiver::Random;
use crate::scanner::SPOKES;

/// Most targets followed at once; also the highest number given to one.
pub const MOST_TRACKS: usize = 40;
/// Closer targets cannot be acquired, and tracks are only estimated.
pub const CLOSEST: f64 = 0.25 * NM;
/// Targets further than this are dropped.
pub const FARTHEST: f64 = 40.0 * NM;
/// Time between two past positions kept, in seconds.
const PAST_STEP: f64 = 15.0;
/// Past positions shown at most.
const PAST_SHOWN: usize = 4;
/// Longest time between two past positions shown, in seconds.
pub const PAST_LONGEST: f64 = 960.0;
/// Good plots needed before the vector is shown.
const PLOTS_TO_SETTLE: u32 = 16;
/// Turns of the antenna without an echo before a target is lost.
const SCANS_TO_LOSE: u32 = 6;
/// And before it is forgotten.
const SCANS_TO_DROP: u32 = 60;

/// Plots over which a settled track is smoothed.
const MEMORY: u32 = 40;
/// Same after a sudden change of course.
const MEMORY_AFTER_MANOEUVRE: u32 = 10;
/// Mean error that reveals a manoeuvre, compared with the usual one.
const MANOEUVRE: f64 = 1.8;
/// Part of the last error in the mean error.
const RESIDUAL_GAIN: f64 = 0.2;
/// Range error of one plot, in metres.
const RANGE_ERROR: f64 = 15.0;
/// Movement of the echo along the hull, in metres.
const HULL_ERROR: f64 = 25.0;
/// Bearing error of one plot, as a part of the beam.
const BEARING_ERROR: f64 = 0.125;
/// Search distance around the expected place, in metres.
const GATE: f64 = 150.0;
/// Echoes closer than this always merge, in metres.
const MERGE: f64 = 40.0;

/// Centre of an echo, measured from own ship.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Plot {
    pub position: Vec2,
    /// Signal to noise ratio.
    pub signal: f64,
}

/// Turns echo points into plots, merging what the beam cannot separate.
///
/// `strength` gives the fluctuation of each point.
pub(crate) fn plots(
    points: &[EchoPoint],
    beam: f64,
    mut strength: impl FnMut(usize) -> f64,
) -> Vec<Plot> {
    struct Blob {
        places: Vec<Vec2>,
        moment: Vec2,
        signal: f64,
    }
    impl Blob {
        fn centre(&self) -> Vec2 {
            self.moment * (1.0 / self.signal)
        }

        fn is_near(&self, other: &Self, gap: f64) -> bool {
            let reach = |b: &Self| {
                let from = |p: &Vec2| (*p - b.centre()).length();
                b.places.iter().map(from).fold(0.0, f64::max)
            };
            let between = (self.centre() - other.centre()).length();
            between < reach(self) + reach(other) + gap
                && self
                    .places
                    .iter()
                    .any(|a| other.places.iter().any(|b| (*a - *b).length() < gap))
        }
    }

    let mut blobs: Vec<Blob> = Vec::new();
    let mut last = None;
    for (index, point) in points.iter().enumerate() {
        let place = Vec2::from_bearing(point.bearing.into(), point.range.into());
        let signal = f64::from(point.power) * strength(index).max(1e-3);
        if signal <= 0.0 {
            continue;
        }
        if last != Some(point.source) {
            last = Some(point.source);
            blobs.push(Blob {
                places: Vec::new(),
                moment: Vec2::ZERO,
                signal: 0.0,
            });
        }
        if let Some(blob) = blobs.last_mut() {
            blob.places.push(place);
            blob.moment += place * signal;
            blob.signal += signal;
        }
    }

    let mut merged: Vec<Blob> = Vec::new();
    for mut blob in blobs {
        while let Some(index) = merged.iter().position(|other| {
            let gap = (beam * other.centre().length()).max(MERGE);
            other.is_near(&blob, gap)
        }) {
            let other = merged.swap_remove(index);
            blob.places.extend(other.places);
            blob.moment += other.moment;
            blob.signal += other.signal;
        }
        merged.push(blob);
    }
    let plot = |b: &Blob| Plot {
        position: b.centre(),
        signal: b.signal,
    };
    merged.iter().map(plot).collect()
}

/// A target being followed.
#[derive(Debug, Clone)]
pub struct Track {
    number: usize,
    /// Place and velocity in the frame of the speed input, at `time`.
    position: Vec2,
    velocity: Vec2,
    time: f64,
    /// How far to look for the first echo.
    reach: f64,
    plots: u32,
    /// Plots remembered by the filter.
    memory: u32,
    missed: u32,
    /// Mean difference between the plots and what was expected.
    residual: Vec2,
    /// Guard zones the target was in, once known.
    pub(crate) zones: Option<[bool; 2]>,
    /// Latest past positions, the oldest first.
    past: VecDeque<PastPosition>,
}

/// Where a target and own ship were, in the frame of the speed input.
#[derive(Debug, Clone, Copy)]
struct PastPosition {
    /// Number of steps since the start of the exercise.
    step: u64,
    target: Vec2,
    own: Vec2,
}

impl Track {
    /// Identification number, from 1.
    pub fn number(&self) -> usize {
        self.number
    }

    /// Whether the movement is known well enough to be shown.
    pub fn is_settled(&self) -> bool {
        self.plots >= PLOTS_TO_SETTLE
    }

    /// Whether the echo has not been seen for a while.
    pub fn is_lost(&self) -> bool {
        self.missed >= SCANS_TO_LOSE
    }

    /// Movement compared with own ship's, given by the speed input.
    pub(crate) fn contact(&self, time: f64, own: Vec2, own_velocity: Vec2) -> Contact {
        Contact {
            position: self.place(time) - own,
            velocity: self.velocity,
            relative: self.velocity - own_velocity,
        }
    }

    /// Expected place at some time.
    pub(crate) fn place(&self, time: f64) -> Vec2 {
        self.position + self.velocity * (time - self.time)
    }

    /// Keeps the present place, when it is time to.
    pub(crate) fn remember(&mut self, time: f64, own: Vec2) {
        let step = (time / PAST_STEP) as u64;
        let is_known = self.past.back().is_some_and(|last| last.step == step);
        if is_known || self.plots == 0 || self.is_lost() {
            return;
        }
        self.past.push_back(PastPosition {
            step,
            target: self.place(time),
            own,
        });
        let longest = (PAST_LONGEST / PAST_STEP) as u64 * PAST_SHOWN as u64;
        self.past.retain(|past| past.step + longest > step);
    }

    /// Latest past positions from own ship, separated by a number of seconds.
    /// They show the movement over the water or the ground when given own
    /// ship's present place, and the relative movement otherwise.
    pub(crate) fn past(&self, interval: f64, own: Option<Vec2>) -> impl Iterator<Item = Vec2> {
        let steps = ((interval / PAST_STEP) as u64).max(1);
        self.past
            .iter()
            .rev()
            .filter(move |past| past.step % steps == 0)
            .take(PAST_SHOWN)
            .map(move |past| past.target - own.unwrap_or(past.own))
    }

    /// Takes a new plot into account, measured in the same frame.
    fn correct(&mut self, plot: Vec2, time: f64, usual_error: f64) {
        let elapsed = time - self.time;
        let expected = self.place(time);
        self.time = time;
        self.missed = 0;
        self.plots += 1;
        if self.plots == 1 || elapsed <= 0.0 {
            self.position = plot;
            return;
        }
        let error = plot - expected;
        self.residual = self.residual * (1.0 - RESIDUAL_GAIN) + error * RESIDUAL_GAIN;
        self.memory = (self.memory + 1).min(MEMORY);
        if self.memory > MEMORY_AFTER_MANOEUVRE && self.residual.length() > MANOEUVRE * usual_error
        {
            self.memory = MEMORY_AFTER_MANOEUVRE;
        }
        // Gains of a straight line fitted through the plots remembered.
        let n = f64::from(self.memory);
        let place = 2.0 * (2.0 * n - 1.0) / (n * (n + 1.0));
        let speed = 6.0 / (n * (n + 1.0));
        self.position = expected + error * place;
        self.velocity += error * (speed / elapsed);
    }
}

/// Why a target cannot be acquired.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    /// In standby or on the shortest range scale.
    WrongScale,
    TooClose,
    TooFar,
    TracksFull,
    /// The equipment has failed.
    Failure,
}

/// The turn of the antenna being plotted.
pub(crate) struct Sweep<'a> {
    pub spokes: Range<u64>,
    /// Plots strong enough to be detected.
    pub plots: &'a [Plot],
    pub time: f64,
    /// Own ship in the frame of the speed input.
    pub own: Vec2,
    pub beam: f64,
}

impl Sweep<'_> {
    /// Whether the antenna has just looked at a place given from own ship.
    pub fn covers(&self, place: Vec2) -> bool {
        let count = SPOKES as u64;
        let spoke = (place.bearing() / TAU * SPOKES as f64) as u64 % count;
        let since = (spoke + count - self.spokes.start % count) % count;
        since < self.spokes.end - self.spokes.start
    }

    /// Closest plot to a place given from own ship.
    fn closest(&self, place: Vec2, reach: f64) -> Option<Plot> {
        let distance = |plot: &Plot| (plot.position - place).length();
        self.plots
            .iter()
            .copied()
            .filter(|plot| distance(plot) < reach)
            .min_by(|a, b| distance(a).total_cmp(&distance(b)))
    }
}

/// All the targets being followed.
#[derive(Debug, Clone)]
pub struct Tracker {
    tracks: Vec<Track>,
    /// Number given to the last target acquired.
    last_number: usize,
    random: Random,
}

impl Default for Tracker {
    fn default() -> Self {
        Self {
            tracks: Vec::new(),
            last_number: 0,
            random: Random::new(0xA5FA),
        }
    }
}

impl Tracker {
    pub fn tracks(&self) -> &[Track] {
        &self.tracks
    }

    pub fn get(&self, number: usize) -> Option<&Track> {
        self.tracks.iter().find(|t| t.number == number)
    }

    pub(crate) fn tracks_mut(&mut self) -> &mut [Track] {
        &mut self.tracks
    }

    pub fn cancel(&mut self, number: usize) {
        self.tracks.retain(|t| t.number != number);
    }

    pub fn cancel_all(&mut self) {
        self.tracks.clear();
        self.last_number = 0;
    }

    /// Next free number after the last one given.
    fn next_number(&self) -> Option<usize> {
        (0..MOST_TRACKS)
            .map(|step| (self.last_number + step) % MOST_TRACKS + 1)
            .find(|&number| self.get(number).is_none())
    }

    /// Starts following whatever echo is within `reach` of a place, given
    /// from own ship. Returns the number of the new target.
    pub(crate) fn acquire(
        &mut self,
        place: Vec2,
        reach: f64,
        time: f64,
        own: Vec2,
    ) -> Result<usize, Refusal> {
        match place.length() {
            r if r < CLOSEST => return Err(Refusal::TooClose),
            r if r > FARTHEST => return Err(Refusal::TooFar),
            _ => {}
        }
        let number = self.next_number().ok_or(Refusal::TracksFull)?;
        self.last_number = number;
        self.tracks.push(Track {
            number,
            position: own + place,
            velocity: Vec2::ZERO,
            time,
            reach,
            plots: 0,
            memory: 1,
            missed: 0,
            residual: Vec2::ZERO,
            zones: None,
            past: VecDeque::new(),
        });
        Ok(number)
    }

    /// Follows the targets the antenna has just looked at.
    pub(crate) fn update(&mut self, sweep: &Sweep) {
        let random = &mut self.random;
        self.tracks.retain_mut(|track| {
            let expected = track.place(sweep.time) - sweep.own;
            let range = expected.length();
            if range > FARTHEST {
                return false;
            }
            if range < CLOSEST || !sweep.covers(expected) {
                return true;
            }
            let across = range * sweep.beam * BEARING_ERROR;
            let usual = (across.powi(2) + RANGE_ERROR.powi(2) + HULL_ERROR.powi(2)).sqrt();
            let gate = if track.plots == 0 {
                track.reach
            } else {
                GATE + 4.0 * usual + 20.0 * f64::from(track.missed)
            };
            match sweep.closest(expected, gate) {
                Some(plot) => {
                    let bearing =
                        plot.position.bearing() + random.normal() * sweep.beam * BEARING_ERROR;
                    let range = plot.position.length() + random.normal() * RANGE_ERROR;
                    let measured = Vec2::from_bearing(wrap_tau(bearing), range);
                    track.correct(sweep.own + measured, sweep.time, usual);
                }
                None => track.missed += 1,
            }
            track.missed < SCANS_TO_DROP
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn point(east: f64, north: f64, source: u32) -> EchoPoint {
        let place = Vec2::new(east, north);
        EchoPoint {
            bearing: place.bearing() as f32,
            range: place.length() as f32,
            power: 10.0,
            source,
        }
    }

    #[test]
    fn echoes_merge_when_the_beam_covers_both() {
        let points = [
            point(0.0, 5000.0, 0),
            point(10.0, 5000.0, 0),
            point(120.0, 5000.0, 1),
        ];
        let count = |beam: f64| plots(&points, beam, |_| 1.0).len();
        assert_eq!(count(0.5f64.to_radians()), 2);
        assert_eq!(count(2.0f64.to_radians()), 1);
        let centre = plots(&points[..2], 0.01, |_| 1.0)[0].position;
        assert!((centre - Vec2::new(5.0, 5000.0)).length() < 0.1);
    }

    #[test]
    fn numbers_go_up_before_gaps_are_filled() {
        let mut tracker = Tracker::default();
        let acquire = |t: &mut Tracker| t.acquire(Vec2::new(0.0, 3000.0), 100.0, 0.0, Vec2::ZERO);
        for number in 1..=3 {
            assert_eq!(acquire(&mut tracker), Ok(number));
        }
        tracker.cancel(2);
        assert_eq!(acquire(&mut tracker), Ok(4));
        for number in 5..=MOST_TRACKS {
            assert_eq!(acquire(&mut tracker), Ok(number));
        }
        assert_eq!(acquire(&mut tracker), Ok(2), "the gap, at last");
        assert_eq!(acquire(&mut tracker), Err(Refusal::TracksFull));
    }

    #[test]
    fn targets_too_close_or_too_far_are_refused() {
        let mut tracker = Tracker::default();
        let mut at =
            |miles: f64| tracker.acquire(Vec2::new(0.0, miles * NM), 100.0, 0.0, Vec2::ZERO);
        assert_eq!(at(0.2), Err(Refusal::TooClose));
        assert_eq!(at(41.0), Err(Refusal::TooFar));
    }

    #[test]
    fn a_sweep_covers_the_sector_it_went_through() {
        let sweep = |first: u64, count: u64| Sweep {
            spokes: first..first + count,
            plots: &[],
            time: 0.0,
            own: Vec2::ZERO,
            beam: 0.02,
        };
        let count = SPOKES as u64;
        let (north, east) = (Vec2::new(1.0, 100.0), Vec2::new(100.0, 0.0));
        // Through north, on the third turn.
        assert!(sweep(3 * count - 20, 40).covers(north));
        assert!(!sweep(3 * count - 20, 40).covers(east));
        assert!(sweep(700, count).covers(east));
        assert!(!sweep(700, 0).covers(east));
    }
}
