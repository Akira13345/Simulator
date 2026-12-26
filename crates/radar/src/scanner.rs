//! The turning antenna and the picture it paints.

use std::f64::consts::TAU;
use std::ops::Range;

use sim::geo::wrap_pi;
use sim::{Faults, Vec2, World};

use crate::ais::AisReceiver;
use crate::alarms::{AlarmKind, Alarms, Limits};
use crate::clutter::Clutter;
use crate::contact::Contact;
use crate::echo::{self, Antenna, EchoPoint};
use crate::land::Land;
use crate::racon::{self, Racon};
use crate::receiver::{Fluctuation, Random, Receiver};
use crate::settings::Settings;
use crate::speed::SpeedInput;
use crate::tracker::{self, Plot, Refusal, Track, Tracker};
use crate::trails::Trails;
use crate::trial::Trial;
use crate::view::{Motion, View};
use crate::zones::GuardZone;

/// Directions stored in the picture, over the whole horizon.
pub const SPOKES: usize = 2048;
/// Picture elements along one spoke.
pub const RANGE_BINS: usize = 1280;
/// The picture reaches this many times the range scale, so that own ship can
/// be moved away from the centre by two thirds of the radius.
pub const VIEW_RATIO: f64 = 5.0 / 3.0;

/// Antenna revolutions per minute.
const ROTATION: f64 = 24.0;
/// Side lobes are ignored further than this from the beam.
const SIDE_LOBE_SECTOR: f64 = 15.0 * std::f64::consts::PI / 180.0;
/// Smallest spot the display can draw, as a part of the range scale. Echoes
/// look larger than the ships they come from on the longer scales.
const SPOT_SIZE: f64 = 1.0 / 90.0;
/// Picture elements covered by one grain of noise.
const GRAIN: usize = 2;
/// Leaves some cores of a small laptop to the rest of the application.
const MOST_THREADS: u64 = 4;
/// Neighbouring spokes that see the same waves.
const DWELL: u64 = 3;
/// Echoes grow by this many beam widths on each side with enhanced video.
const ENHANCED_WIDTH: f32 = 0.6;
/// Enhanced video leaves alone what is closer than this part of the scale.
const ENHANCED_FROM: f64 = 0.15;
/// Half-width of the main lobe, in beam widths.
const MAIN_LOBE: f32 = 1.5;
/// Strongest side lobe compared with the axis, both ways: -52 dB.
const SIDE_LOBE_GAIN: f32 = 6.3e-6;
/// Echoes weaker than this part of the noise are not worth adding.
const NEGLIGIBLE: f32 = 0.02;
/// An echo this many times stronger than the noise and clutter around it is
/// noticed by the tracker.
const DETECTION: f64 = 4.0;
/// How much noisier a receiver out of order is.
const BAD_NOISE: f32 = 2.6;
/// Pulses of another radar, in picture elements from one to the next, and how
/// much further they come on each spoke.
const FOREIGN_PULSES: u64 = 380;
const FOREIGN_SHIFT: u64 = 13;
/// Strength of these pulses against the noise.
const FOREIGN_POWER: f32 = 400.0;
/// Shortest range scale on which targets can be acquired, in nautical miles.
const ACQUIRE_FROM: f64 = 0.25;

/// A radar set: its settings, its antenna and its latest picture.
#[derive(Debug, Clone)]
pub struct Scanner {
    pub settings: Settings,
    pub speed: SpeedInput,
    pub view: View,
    pub trails: Trails,
    pub tracker: Tracker,
    pub ais: AisReceiver,
    pub alarms: Alarms,
    pub limits: Limits,
    pub trial: Trial,
    pub zones: [GuardZone; 2],
    /// Targets that are no longer a danger are dropped.
    pub autodrop: bool,
    /// Echoes seen once in a guard zone, in the frame of the speed input,
    /// and when.
    pub(crate) suspects: Vec<(Vec2, f64)>,
    /// Settings used for the picture in memory.
    applied: Settings,
    /// Brightness by spoke then range; spoke zero looks north.
    video: Vec<u8>,
    dirty: Vec<bool>,
    /// Spokes painted since the start; the fraction is the angle in progress.
    angle: f64,
    /// Own ship's position according to the speed input.
    pub(crate) travelled: Vec2,
    /// Equipment out of order.
    faults: Faults,
    /// Exercise time of the picture.
    pub(crate) time: f64,
    fluctuation: Fluctuation,
    /// Same for waves and rain.
    spikes: Fluctuation,
}

impl Default for Scanner {
    fn default() -> Self {
        let mut random = Random::new(0x5EA);
        let fluctuation = Fluctuation::smooth(&mut random);
        let spikes = Fluctuation::spiky(&mut random);
        Self {
            settings: Settings::default(),
            speed: SpeedInput::default(),
            view: View::default(),
            trails: Trails::default(),
            tracker: Tracker::default(),
            ais: AisReceiver::default(),
            alarms: Alarms::default(),
            limits: Limits::default(),
            trial: Trial::default(),
            zones: [GuardZone::ahead(4.0, 1.0), GuardZone::ahead(2.0, 1.0)],
            autodrop: false,
            suspects: Vec::new(),
            applied: Settings::default(),
            video: vec![0; SPOKES * RANGE_BINS],
            dirty: vec![true; SPOKES],
            angle: 0.0,
            travelled: Vec2::ZERO,
            faults: Faults::default(),
            // Forces a complete picture on the first update.
            time: f64::INFINITY,
            fluctuation,
            spikes,
        }
    }
}

impl Scanner {
    /// Forgets the picture and the targets, when another exercise is loaded.
    /// The settings stay.
    pub fn restart(&mut self) {
        self.time = f64::INFINITY;
    }

    /// Turns the antenna up to the present time of the exercise.
    ///
    /// A new range scale, band or pulse repaints everything at once. So does
    /// any other change while the exercise is paused; otherwise it shows as
    /// the antenna comes round.
    pub fn update(&mut self, world: &World) {
        let elapsed = world.time() - self.time;
        self.time = world.time();
        self.faults = world.own.faults;
        self.follow_own_ship(world, elapsed);
        let previous = std::mem::replace(&mut self.applied, self.settings.clone());
        let retuned = previous.transmitting != self.settings.transmitting
            || previous.band != self.settings.band
            || previous.range_index() != self.settings.range_index()
            || previous.pulse() != self.settings.pulse();
        let changed = previous != self.settings;
        if changed {
            // Trails of clutter that is now suppressed would hide the sea.
            self.trails.reset();
        }

        if elapsed < 0.0 || !self.settings.transmitting {
            self.tracker.cancel_all();
            self.alarms.clear();
            self.suspects.clear();
            self.trial.run(false);
            self.ais.sleep_all();
        }
        if self.faults.arpa {
            self.tracker.cancel_all();
        }
        if elapsed < 0.0 {
            self.ais.clear();
        }
        self.ais.update(world);
        self.trial.advance(elapsed);

        if retuned || (changed && elapsed == 0.0) || elapsed < 0.0 {
            self.repaint(world);
        } else if self.settings.transmitting && elapsed > 0.0 {
            let first = self.angle as u64;
            self.angle += elapsed * ROTATION / 60.0 * SPOKES as f64;
            let last = self.angle as u64;
            let spokes = first.max(last.saturating_sub(SPOKES as u64))..last;
            let antenna = self.antenna(world);
            let points = echo::world_points(world, &antenna);
            self.paint(world, spokes.clone(), &points);
            self.track(world, spokes, &points);
        }
        if self.settings.transmitting {
            self.watch(world);
        }
    }

    /// Moves the view and the trails with own ship.
    fn follow_own_ship(&mut self, world: &World, elapsed: f64) {
        let moved = if elapsed.is_finite() && elapsed > 0.0 {
            self.speed.velocity(world) * elapsed
        } else {
            Vec2::ZERO
        };
        self.travelled += moved;
        let range = self.settings.range_metres();
        self.view.advance(moved, range, world.own.heading());
        let fixed = self.view.motion() != Motion::RelativeTrails;
        self.trails.advance(self.time, moved, range, fixed);
    }

    fn repaint(&mut self, world: &World) {
        if self.settings.transmitting {
            let last = self.angle as u64;
            let antenna = self.antenna(world);
            let points = echo::world_points(world, &antenna);
            self.paint(world, last..last + SPOKES as u64, &points);
        } else {
            self.video.fill(0);
            self.dirty.fill(true);
            self.trails.reset();
        }
    }

    fn antenna(&self, world: &World) -> Antenna {
        Antenna {
            position: world.own.position(),
            height: world.own.particulars().antenna_height,
            band: self.settings.band,
        }
    }

    /// Starts following the echo closest to a place given from own ship, if
    /// there is one within `reach`. Returns the number of the target.
    pub fn acquire(&mut self, place: Vec2, reach: f64) -> Result<usize, Refusal> {
        if !self.settings.transmitting || self.settings.range_scale() < ACQUIRE_FROM {
            return Err(Refusal::WrongScale);
        }
        if self.faults.arpa || self.faults.radar_signal {
            return Err(Refusal::Failure);
        }
        let result = self
            .tracker
            .acquire(place, reach, self.time, self.travelled);
        if result == Err(Refusal::TracksFull) {
            self.alarms.raise(AlarmKind::TracksFull, None);
        }
        result
    }

    /// What is known of a target being followed.
    pub fn contact(&self, track: &Track, world: &World) -> Contact {
        track.contact(self.time, self.travelled, self.speed.velocity(world))
    }

    /// Up to four past positions of a target from own ship, `interval` seconds
    /// apart. They show the same kind of movement as the trails.
    pub fn past_positions(&self, track: &Track, interval: f64) -> impl Iterator<Item = Vec2> {
        let own = self.trails.are_true().then_some(self.travelled);
        track.past(interval, own)
    }

    /// Follows the targets in the sector just painted.
    fn track(&mut self, world: &World, spokes: Range<u64>, points: &[EchoPoint]) {
        let watching = self.zones.iter().any(|zone| zone.on);
        if spokes.is_empty() || (self.tracker.tracks().is_empty() && !watching) {
            return;
        }
        let plots = self.detect(world, spokes.end / SPOKES as u64, points);
        let sweep = tracker::Sweep {
            spokes,
            plots: &plots,
            time: self.time,
            own: self.travelled,
            beam: self.settings.band.beam_width(),
        };
        self.tracker.update(&sweep);
        for plot in &plots {
            if watching && sweep.covers(plot.position) {
                self.guard(plot.position, world);
            }
        }
    }

    /// Echoes that stand out from the noise and the clutter, whatever the
    /// settings of the display.
    fn detect(&self, world: &World, scan: u64, points: &[EchoPoint]) -> Vec<Plot> {
        if self.faults.radar_signal {
            return Vec::new();
        }
        let beam = self.settings.band.beam_width();
        let pulse = self.settings.pulse();
        let bin = tracker::FARTHEST / RANGE_BINS as f64;
        let clutter = Clutter::new(world, &self.antenna(world), pulse, bin);
        let sparkle = |index: usize| self.fluctuation.get(sparkle_index(scan, index)).into();
        let gain = 10f64.powf((pulse.gain() - self.settings.tuning_loss(self.time)) / 10.0);
        let loss = 10f64.powf(-self.settings.tuning_loss(self.time) / 10.0);
        let noise = f64::from(self.noise());
        let mut plots = tracker::plots(points, beam, sparkle);
        plots.retain(|plot| {
            let (around, passed) = clutter.at(plot.position, &self.spikes, scramble(scan));
            plot.signal * gain * passed > DETECTION * (noise + around * loss)
        });
        plots
    }

    /// Movement of own ship since the start, from the speed selected by the
    /// operator. What is fixed to the sea or the ground stays behind it.
    pub fn travelled(&self) -> Vec2 {
        self.travelled
    }

    /// Length of a picture element in metres.
    pub fn bin_length(&self) -> f64 {
        self.settings.range_metres() * VIEW_RATIO / RANGE_BINS as f64
    }

    /// Brightness along one spoke, from own ship outwards.
    pub fn spoke(&self, spoke: usize) -> &[u8] {
        &self.video[spoke * RANGE_BINS..][..RANGE_BINS]
    }

    /// Groups of spokes repainted since the last call.
    pub fn take_dirty(&mut self) -> Vec<Range<usize>> {
        let mut runs: Vec<Range<usize>> = Vec::new();
        for (spoke, dirty) in self.dirty.iter_mut().enumerate() {
            if !std::mem::take(dirty) {
                continue;
            }
            match runs.last_mut() {
                Some(run) if run.end == spoke => run.end += 1,
                _ => runs.push(spoke..spoke + 1),
            }
        }
        runs
    }

    /// Paints consecutive spokes, numbered from the start of the exercise.
    fn paint(&mut self, world: &World, spokes: Range<u64>, points: &[EchoPoint]) {
        if spokes.is_empty() {
            return;
        }
        let antenna = self.antenna(world);
        let spoke_angle = TAU / SPOKES as f64;

        // Keep only the echoes this sector can receive, side lobes included.
        let half_sector = (spokes.end - spokes.start) as f64 * spoke_angle / 2.0;
        let middle = (spokes.start as f64) * spoke_angle + half_sector;
        let sector: Vec<(usize, EchoPoint)> = points
            .iter()
            .copied()
            .enumerate()
            .filter(|(_, p)| {
                let off = wrap_pi(f64::from(p.bearing) - middle).abs();
                off < half_sector + SIDE_LOBE_SECTOR
            })
            .collect();

        let bin = self.bin_length();
        let pulse = self.settings.pulse();
        let clutter = Clutter::new(world, &antenna, pulse, bin);
        let speckle_grain = GRAIN.max((pulse.echo_length() / bin) as usize);
        let tuning = 10f64.powf(-self.settings.tuning_loss(self.time) / 10.0) as f32;
        let looks_at = (bin, pulse, self.settings.range_metres() * SPOT_SIZE);
        let land = world
            .area
            .and_then(|area| Land::new(area, &antenna, spokes.clone(), looks_at));
        let racons = world
            .area
            .map(|area| racon::racons(area, &antenna, self.time))
            .unwrap_or_default();
        let sweep = Sweep {
            points: sector,
            land,
            racons,
            clutter,
            speckle_grain,
            tuning,
        };

        let mut video = vec![0; (spokes.end - spokes.start) as usize * RANGE_BINS];
        let threads = threads(&spokes);
        if threads == 1 {
            self.receive(&sweep, spokes.start, &mut video);
        } else {
            let share = (spokes.end - spokes.start).div_ceil(threads) as usize;
            let parts = video.chunks_mut(share * RANGE_BINS);
            let (this, sweep) = (&*self, &sweep);
            std::thread::scope(|scope| {
                for (first, rows) in spokes.clone().step_by(share).zip(parts) {
                    scope.spawn(move || this.receive(sweep, first, rows));
                }
            });
        }

        for (number, row) in spokes.zip(video.chunks(RANGE_BINS)) {
            let spoke = (number % SPOKES as u64) as usize;
            self.video[spoke * RANGE_BINS..][..RANGE_BINS].copy_from_slice(row);
            self.trails.record(spoke_bearing(number), row);
            self.dirty[spoke] = true;
        }
    }

    /// Computes consecutive spokes, the first of them numbered `first`.
    fn receive(&self, sweep: &Sweep, first: u64, video: &mut [u8]) {
        if self.faults.radar_signal {
            video.fill(0);
            return;
        }
        let bad_noise = self.noise();
        let mut receiver = Receiver::new(&self.settings, self.bin_length(), RANGE_BINS);
        let mut power = [0f32; RANGE_BINS];
        let mut passed = [1f32; RANGE_BINS];
        for (number, row) in (first..).zip(video.chunks_mut(RANGE_BINS)) {
            let bearing = spoke_bearing(number);
            power.fill(0.0);
            // The sea has changed when the antenna comes round again.
            let speckle = scramble(number / DWELL);
            sweep.clutter.add(
                bearing,
                &self.spikes,
                speckle,
                sweep.speckle_grain,
                &mut power,
                &mut passed,
            );
            let scan = number / SPOKES as u64;
            self.add_echoes(&sweep.points, bearing, scan, &passed, &mut power);
            if let Some(land) = &sweep.land {
                let grain = sweep.speckle_grain;
                let count = RANGE_BINS.div_ceil(grain);
                let sparkle = self.fluctuation.run(scramble(number / DWELL + 1), count);
                land.add(number, &passed, sparkle, grain, &mut power);
            }
            for racon in &sweep.racons {
                let beam = self.settings.band.beam_width();
                racon.add(bearing, beam, self.bin_length(), &mut power);
            }

            let noise = self.fluctuation.run(scramble(!number), RANGE_BINS / GRAIN);
            for (grain, n) in power.chunks_mut(GRAIN).zip(noise) {
                for p in grain {
                    *p = *p * sweep.tuning + n * bad_noise;
                }
            }
            if self.faults.interference {
                let first = number * FOREIGN_SHIFT % FOREIGN_PULSES;
                for p in power[first as usize..]
                    .iter_mut()
                    .step_by(FOREIGN_PULSES as usize)
                {
                    *p += FOREIGN_POWER;
                }
            }
            receiver.process(&power, row);
        }
    }

    /// Noise of the receiver, one when it works.
    fn noise(&self) -> f32 {
        if self.faults.noise { BAD_NOISE } else { 1.0 }
    }

    fn add_echoes(
        &self,
        points: &[(usize, EchoPoint)],
        bearing: f64,
        scan: u64,
        passed: &[f32],
        power: &mut [f32],
    ) {
        let bin = self.bin_length() as f32;
        let pulse = self.settings.pulse();
        let length = pulse
            .echo_length()
            .max(self.settings.range_metres() * SPOT_SIZE);
        let spread = (length as f32 / bin).ceil() as usize;
        let gain = 10f64.powf(pulse.gain() / 10.0) as f32;
        let beam = self.settings.band.beam_width() as f32;
        let enhanced_from = if self.settings.is_enhanced() {
            (self.settings.range_metres() * ENHANCED_FROM) as f32
        } else {
            f32::INFINITY
        };

        for &(index, point) in points {
            let first = (point.range / bin) as usize;
            if first >= power.len() {
                continue;
            }
            let mut off = wrap_pi(f64::from(point.bearing) - bearing).abs() as f32;
            let mut length = spread;
            if point.range > enhanced_from {
                off = (off - ENHANCED_WIDTH * beam).max(0.0);
                length *= 2;
            }
            // Most points are far from the beam: settle those cheaply.
            if off > MAIN_LOBE * beam && point.power * gain * SIDE_LOBE_GAIN < NEGLIGIBLE {
                continue;
            }
            let peak = point.power * gain * passed[first] * beam_pattern(off, beam);
            if peak < NEGLIGIBLE {
                continue;
            }
            // Echoes sparkle from one turn of the antenna to the next.
            let sparkle = self.fluctuation.get(sparkle_index(scan, index));
            let last = (first + length).min(power.len());
            for p in &mut power[first..last] {
                *p += peak * sparkle;
            }
        }
    }
}

/// What the antenna meets while it paints some spokes.
struct Sweep {
    points: Vec<(usize, EchoPoint)>,
    land: Option<Land>,
    racons: Vec<Racon>,
    clutter: Clutter,
    speckle_grain: usize,
    /// Part of the signal left by the tuning.
    tuning: f32,
}

/// Threads used to paint some spokes: only a complete picture needs several.
fn threads(spokes: &Range<u64>) -> u64 {
    if spokes.end - spokes.start < SPOKES as u64 / 4 {
        return 1;
    }
    std::thread::available_parallelism().map_or(1, |n| MOST_THREADS.min(n.get() as u64))
}

/// Where to find the fluctuation of an echo point during one turn.
fn sparkle_index(scan: u64, point: usize) -> u64 {
    scan.wrapping_mul(0x9E37_79B1)
        .wrapping_add(point as u64 * 7919)
}

/// True bearing of a spoke numbered from the start of the exercise.
pub(crate) fn spoke_bearing(number: u64) -> f64 {
    (number % SPOKES as u64) as f64 / SPOKES as f64 * TAU
}

/// Spreads consecutive numbers all over the range.
fn scramble(number: u64) -> u64 {
    number.wrapping_mul(0x9E37_79B9_7F4A_7C15) >> 32
}

/// Relative power received `off` radians away from the axis, both ways.
pub(crate) fn beam_pattern(off: f32, width: f32) -> f32 {
    let main_lobe = -24.0 * (off / width).powi(2);
    let side_lobes = 10.0 * SIDE_LOBE_GAIN.log10() - 1.2 * off.to_degrees();
    10f32.powf(main_lobe.max(side_lobes) / 10.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::alarms::TargetId;
    use crate::settings::{AntiClutter, Band, Pulse};
    use sim::geo::{KNOT, LatLon, LocalFrame, NM};
    use sim::{EngineOrder, OwnShip, Plan, ShipModel, Target, VesselKind};

    fn world(targets: Vec<Target>) -> World {
        let frame = LocalFrame::new(LatLon { lat: 0.0, lon: 0.0 });
        let own = OwnShip::new(ShipModel::Bulk, Vec2::ZERO, 0.0, EngineOrder::Stop);
        let mut world = World::new(frame, own);
        world.targets = targets;
        world
    }

    fn transmitting() -> Scanner {
        let mut scanner = Scanner::default();
        scanner.settings.transmitting = true;
        scanner
    }

    fn target(kind: VesselKind, east: f64, north: f64) -> Target {
        let position = Vec2::new(east * NM, north * NM);
        Target::new("T", kind, position, Plan::Heading(0.0), 0.0)
    }

    /// Brightest element within one degree and a few bins of a point.
    fn seen(scanner: &Scanner, east: f64, north: f64) -> u8 {
        let p = Vec2::new(east * NM, north * NM);
        let spoke = (p.bearing() / TAU * SPOKES as f64).round() as usize;
        let bin = (p.length() / scanner.bin_length()) as usize;
        (spoke + SPOKES - 5..=spoke + SPOKES + 5)
            .flat_map(|s| &scanner.spoke(s % SPOKES)[bin.saturating_sub(12)..bin + 12])
            .copied()
            .max()
            .unwrap()
    }

    /// Angle over which a target one is painted brightly, in degrees.
    fn painted_width(scanner: &Scanner, miles: f64) -> f64 {
        let bin = (miles * NM / scanner.bin_length()) as usize;
        let lit = (0..SPOKES)
            .filter(|&s| scanner.spoke(s)[bin - 3..bin + 6].iter().any(|&v| v > 60))
            .count();
        lit as f64 * 360.0 / SPOKES as f64
    }

    #[test]
    fn target_is_painted_at_its_bearing_and_range() {
        let w = world(vec![target(VesselKind::Tanker, 3.0, 2.0)]);
        let mut scanner = transmitting();
        scanner.update(&w);
        assert!(seen(&scanner, 3.0, 2.0) > 200);
        assert!(seen(&scanner, -3.0, 2.0) < 100, "nothing on the other side");
    }

    #[test]
    fn s_band_paints_wider_echoes() {
        let w = world(vec![target(VesselKind::Tanker, 0.0, 5.0)]);
        let width = |band| {
            let mut scanner = transmitting();
            scanner.settings.band = band;
            scanner.update(&w);
            painted_width(&scanner, 5.0)
        };
        let (x, s) = (width(Band::X), width(Band::S));
        assert!((1.0..4.0).contains(&x), "{x}");
        assert!(s > 1.5 * x, "{s} against {x}");
    }

    #[test]
    fn long_pulse_reaches_further() {
        let far = world(vec![target(VesselKind::Tug, 0.0, 12.0)]);
        let level = |pulse| {
            let mut scanner = transmitting();
            scanner.settings.set_range_index(7);
            scanner.settings.set_pulse(pulse);
            scanner.update(&far);
            u32::from(seen(&scanner, 0.0, 12.0))
        };
        assert!(level(Pulse::Long) > level(Pulse::Medium) + 20);
    }

    #[test]
    fn detection_ranges_are_plausible() {
        // MSC.192(79) asks for a 10 m boat at 3.4 miles in calm water. The
        // small yacht here has a poorer echo, so it must at least be lost
        // well before a tug.
        let visible = |kind, miles: f64| {
            let mut scanner = transmitting();
            scanner.settings.set_range_index(7);
            scanner.update(&world(vec![target(kind, 0.0, miles)]));
            seen(&scanner, 0.0, miles) > 60
        };
        assert!(visible(VesselKind::Fishing, 3.4));
        assert!(visible(VesselKind::Tug, 8.0));
        assert!(visible(VesselKind::Sailing, 2.0));
        assert!(!visible(VesselKind::Sailing, 8.0));
        assert!(visible(VesselKind::Container, 18.0));
    }

    #[test]
    fn antenna_paints_the_picture_as_it_turns() {
        let mut w = world(vec![]);
        let mut scanner = transmitting();
        scanner.update(&w);
        assert_eq!(scanner.take_dirty(), vec![0..SPOKES]);
        assert!(scanner.take_dirty().is_empty());
        // 24 turns per minute: a quarter turn takes 0.625 s.
        w.advance(0.6);
        scanner.update(&w);
        let painted: usize = scanner.take_dirty().iter().map(|r| r.len()).sum();
        assert!((480..=500).contains(&painted), "{painted}");
    }

    #[test]
    fn standby_clears_the_picture() {
        let w = world(vec![target(VesselKind::Tanker, 3.0, 2.0)]);
        let mut scanner = transmitting();
        scanner.update(&w);
        scanner.settings.transmitting = false;
        scanner.update(&w);
        assert!((0..SPOKES).all(|s| scanner.spoke(s).iter().all(|&v| v == 0)));
    }

    #[test]
    fn settings_apply_at_once_when_paused() {
        let w = world(vec![]);
        let lit = |s: &Scanner| s.video.iter().filter(|&&v| v > 0).count();
        let mut scanner = transmitting();
        scanner.update(&w);
        let before = lit(&scanner);
        scanner.settings.set_gain(0.6);
        scanner.update(&w);
        assert!(lit(&scanner) > 10 * before);
    }
    /// Strong breeze from the north.
    fn windy(targets: Vec<Target>) -> World {
        let mut w = world(targets);
        w.environment.wind_speed = 10.0;
        w
    }

    /// Lit part of the sector around a bearing, between two ranges in miles.
    fn lit(scanner: &Scanner, bearing: f64, from: f64, to: f64) -> f64 {
        let middle = (bearing / 360.0 * SPOKES as f64) as usize + SPOKES;
        let bin = |miles: f64| (miles * NM / scanner.bin_length()) as usize;
        let bins = bin(from)..bin(to);
        let count: usize = (middle - 80..middle + 80)
            .map(|s| &scanner.spoke(s % SPOKES)[bins.clone()])
            .map(|s| s.iter().filter(|&&v| v > 0).count())
            .sum();
        count as f64 / (160 * bins.len()) as f64
    }

    fn painted(w: &World, change: impl FnOnce(&mut Settings)) -> Scanner {
        let mut scanner = transmitting();
        scanner.settings.sea = 0.0;
        scanner.settings.set_range_index(6);
        change(&mut scanner.settings);
        scanner.update(w);
        scanner
    }

    #[test]
    fn sea_clutter_is_strongest_upwind_and_the_sea_control_removes_it() {
        let w = windy(vec![]);
        let raw = painted(&w, |_| {});
        assert!(lit(&raw, 0.0, 0.3, 1.0) > 0.9);
        assert!(lit(&raw, 0.0, 2.0, 3.0) > 2.0 * lit(&raw, 90.0, 2.0, 3.0));
        assert!(lit(&raw, 0.0, 5.0, 6.0) < 0.05, "only close to own ship");
        let set = painted(&w, |s| s.sea = 0.45);
        let left = lit(&set, 0.0, 0.3, 1.0);
        assert!((0.0005..0.35).contains(&left), "{left}");
        let s_band = painted(&w, |s| s.band = Band::S);
        let (s, x) = (lit(&s_band, 0.0, 1.5, 3.0), lit(&raw, 0.0, 1.5, 3.0));
        assert!(s < 0.6 * x, "{s} against {x}");
    }

    #[test]
    fn too_much_sea_control_or_too_little_gain_loses_small_boats() {
        let w = world(vec![target(VesselKind::Fishing, 0.0, 3.0)]);
        let visible = |change: fn(&mut Settings)| seen(&painted(&w, change), 0.0, 3.0) > 60;
        assert!(visible(|_| {}));
        assert!(!visible(|s| s.sea = 1.0));
        assert!(!visible(|s| s.set_gain(0.0)));
    }

    #[test]
    fn rain_hides_ships_until_the_rain_control_is_used() {
        let mut w = world(vec![target(VesselKind::Tanker, 0.0, 4.0)]);
        w.showers = vec![sim::Shower {
            position: Vec2::new(0.0, 4.0 * NM),
            radius: 1.5 * NM,
            rate: 25.0,
        }];
        let raw = painted(&w, |_| {});
        assert!(
            lit(&raw, 0.0, 3.0, 3.8) > 0.6,
            "{}",
            lit(&raw, 0.0, 3.0, 3.8)
        );
        let set = painted(&w, |s| s.rain = 0.8);
        assert!(
            lit(&set, 0.0, 3.0, 3.8) < 0.1,
            "{}",
            lit(&set, 0.0, 3.0, 3.8)
        );
        assert!(seen(&set, 0.0, 4.0) > 100, "the ship is still there");
        let s_band = painted(&w, |s| s.band = Band::S);
        assert!(lit(&s_band, 0.0, 3.0, 3.8) < 0.1, "S band sees through");
    }

    #[test]
    fn automatic_control_keeps_ships_and_removes_clutter() {
        let w = windy(vec![target(VesselKind::Tug, 0.0, 1.5)]);
        let auto = painted(&w, |s| s.anti_clutter = AntiClutter::Automatic);
        let left = lit(&auto, 0.0, 0.3, 1.2);
        assert!(left < 0.08, "{left}");
        assert!(seen(&auto, 0.0, 1.5) > 100);
    }

    #[test]
    fn bad_tuning_loses_echoes_but_not_noise() {
        let w = world(vec![target(VesselKind::Fishing, 0.0, 4.0)]);
        let tuned = painted(&w, |s| (s.afc, s.tuning) = (false, 0.63));
        assert!(seen(&tuned, 0.0, 4.0) > 60);
        let detuned = painted(&w, |s| (s.afc, s.tuning) = (false, 0.2));
        assert!(seen(&detuned, 0.0, 4.0) < 60);
        assert!(lit(&detuned, 180.0, 5.0, 9.0) > 0.0005);
    }

    #[test]
    fn enhanced_video_enlarges_echoes() {
        let w = world(vec![target(VesselKind::Tug, 0.0, 4.0)]);
        let plain = painted_width(&painted(&w, |_| {}), 4.0);
        let enhanced = painted_width(&painted(&w, Settings::toggle_enhanced), 4.0);
        assert!(enhanced > 1.3 * plain, "{enhanced} against {plain}");
    }

    /// Runs the exercise with the radar on.
    fn run(scanner: &mut Scanner, w: &mut World, seconds: f64) {
        for _ in 0..(seconds / 0.1) as usize {
            w.advance(0.1);
            scanner.update(w);
        }
    }

    fn moving(kind: VesselKind, at: (f64, f64), course: f64, knots: f64) -> Target {
        let position = Vec2::new(at.0 * NM, at.1 * NM);
        let plan = Plan::Heading(course.to_radians());
        Target::new("T", kind, position, plan, knots * KNOT)
    }

    fn under_way(targets: Vec<Target>) -> World {
        let mut w = world(targets);
        w.own = OwnShip::new(ShipModel::Bulk, Vec2::ZERO, 0.0, EngineOrder::HalfAhead);
        w
    }

    fn contact(scanner: &Scanner, w: &World, number: usize) -> Contact {
        let track = scanner.tracker.get(number).expect("still followed");
        scanner.contact(track, w)
    }

    #[test]
    fn tracking_settles_then_meets_the_accuracy_of_an_arpa() {
        let ship = moving(VesselKind::Bulk, (5.0, 5.5), 270.0, 12.0);
        let mut w = under_way(vec![ship]);
        let mut scanner = transmitting();
        scanner.update(&w);
        // The operator does not click exactly on the echo.
        let place = Vec2::new(5.05 * NM, 5.45 * NM);
        assert_eq!(scanner.acquire(place, 300.0), Ok(1));
        run(&mut scanner, &mut w, 30.0);
        assert!(!scanner.tracker.tracks()[0].is_settled());
        run(&mut scanner, &mut w, 15.0);
        assert!(scanner.tracker.tracks()[0].is_settled());

        // Orders of magnitude asked by MSC.192(79) after three minutes.
        run(&mut scanner, &mut w, 135.0);
        let seen = contact(&scanner, &w, 1);
        let truth = w.approach(&w.targets[0]);
        let error = seen.velocity - w.targets[0].velocity();
        assert!(error.length() < 1.0 * KNOT, "{} kn", error.length() / KNOT);
        let cpa = (seen.approach().cpa - truth.cpa) / NM;
        assert!(cpa.abs() < 0.3, "{cpa} NM");
        let tcpa = seen.approach().tcpa - truth.tcpa;
        assert!(tcpa.abs() < 45.0, "{tcpa} s");
    }

    #[test]
    fn a_change_of_course_is_noticed() {
        let mut w = world(vec![moving(VesselKind::Ferry, (3.0, 3.0), 270.0, 18.0)]);
        let mut scanner = transmitting();
        scanner.update(&w);
        let place = w.targets[0].position();
        scanner.acquire(place, 300.0).expect("it can be acquired");
        run(&mut scanner, &mut w, 180.0);
        w.targets[0].plan = Plan::Heading(0.0);
        run(&mut scanner, &mut w, 150.0);
        let course = contact(&scanner, &w, 1).velocity.bearing();
        assert!(wrap_pi(course).abs().to_degrees() < 12.0, "{course}");
    }

    #[test]
    fn a_target_without_echo_is_lost_then_forgotten() {
        let mut w = world(vec![target(VesselKind::Tanker, 0.0, 4.0)]);
        let mut scanner = transmitting();
        scanner.update(&w);
        scanner
            .acquire(Vec2::new(0.0, 4.0 * NM), 300.0)
            .expect("it can be acquired");
        run(&mut scanner, &mut w, 60.0);
        w.targets.clear();
        run(&mut scanner, &mut w, 10.0);
        assert!(!scanner.tracker.tracks()[0].is_lost());
        run(&mut scanner, &mut w, 10.0);
        assert!(scanner.tracker.tracks()[0].is_lost());
        run(&mut scanner, &mut w, 140.0);
        assert!(scanner.tracker.tracks().is_empty());
    }

    #[test]
    fn a_wrong_speed_changes_the_true_vector_but_not_the_approach() {
        let mut w = under_way(vec![moving(VesselKind::Tanker, (2.0, 7.0), 200.0, 13.0)]);
        let mut scanner = transmitting();
        scanner.speed.source = crate::SpeedSource::Manual;
        scanner.speed.manual = 0.0;
        scanner.update(&w);
        let place = w.targets[0].position();
        scanner.acquire(place, 300.0).expect("it can be acquired");
        run(&mut scanner, &mut w, 180.0);
        let seen = contact(&scanner, &w, 1);
        let truth = w.approach(&w.targets[0]);
        assert!((seen.approach().cpa - truth.cpa).abs() < 0.3 * NM);
        let error = seen.velocity - w.targets[0].velocity();
        assert!(error.length() > 0.8 * w.own.velocity().length());
    }

    #[test]
    fn standby_cancels_all_targets() {
        let w = world(vec![target(VesselKind::Tanker, 0.0, 4.0)]);
        let mut scanner = transmitting();
        scanner.update(&w);
        assert!(scanner.acquire(Vec2::new(0.0, 4.0 * NM), 300.0).is_ok());
        scanner.settings.transmitting = false;
        scanner.update(&w);
        assert!(scanner.tracker.tracks().is_empty());
        let refused = scanner.acquire(Vec2::new(0.0, 4.0 * NM), 300.0);
        assert_eq!(refused, Err(Refusal::WrongScale));
    }

    #[test]
    fn dangerous_targets_raise_alarms() {
        // Crosses from starboard, close ahead.
        let mut w = under_way(vec![moving(VesselKind::Bulk, (1.5, 2.2), 270.0, 12.0)]);
        let mut scanner = transmitting();
        scanner.update(&w);
        let place = w.targets[0].position();
        scanner.acquire(place, 300.0).expect("it can be acquired");
        run(&mut scanner, &mut w, 30.0);
        assert_eq!(scanner.alarms.pending(), None, "not settled yet");
        run(&mut scanner, &mut w, 60.0);
        let kind = |s: &Scanner| s.alarms.pending().map(|a| a.kind);
        assert_eq!(kind(&scanner), Some(AlarmKind::BowCrossing));
        scanner.alarms.acknowledge();
        assert_eq!(kind(&scanner), Some(AlarmKind::Approach));
        scanner.alarms.acknowledge();
        run(&mut scanner, &mut w, 5.0);
        assert_eq!(kind(&scanner), None, "acknowledged once and for all");
        scanner.limits.cpa = 0.0;
        scanner.limits.bow_range = 0.0;
        scanner.update(&w);
        assert_eq!(scanner.alarms.acknowledged().count(), 0);
    }

    #[test]
    fn guard_zones_acquire_what_enters() {
        let mut w = world(vec![moving(VesselKind::Tanker, (0.0, 3.4), 180.0, 15.0)]);
        let mut scanner = transmitting();
        scanner.zones[1].on = true;
        scanner.update(&w);
        run(&mut scanner, &mut w, 30.0);
        assert!(scanner.tracker.tracks().is_empty(), "still outside");
        run(&mut scanner, &mut w, 90.0);
        assert_eq!(scanner.tracker.tracks().len(), 1, "acquired only once");
        assert!(
            scanner
                .alarms
                .has(AlarmKind::ZoneEntry, Some(TargetId::Track(1)))
        );
        // A target already followed also raises the alarm in the other zone.
        while scanner.alarms.pending().is_some() {
            scanner.alarms.acknowledge();
        }
        scanner.zones[0] = GuardZone::ahead(1.0, 0.9);
        scanner.zones[0].on = true;
        run(&mut scanner, &mut w, 240.0);
        assert!(
            scanner
                .alarms
                .has(AlarmKind::ZoneEntry, Some(TargetId::Track(1)))
        );
    }

    #[test]
    fn a_lost_target_raises_an_alarm_until_it_is_forgotten() {
        let mut w = world(vec![target(VesselKind::Tanker, 0.0, 4.0)]);
        let mut scanner = transmitting();
        scanner.update(&w);
        let place = w.targets[0].position();
        scanner.acquire(place, 300.0).expect("it can be acquired");
        run(&mut scanner, &mut w, 20.0);
        w.targets.clear();
        run(&mut scanner, &mut w, 20.0);
        assert!(
            scanner
                .alarms
                .has(AlarmKind::LostTarget, Some(TargetId::Track(1)))
        );
        run(&mut scanner, &mut w, 140.0);
        assert_eq!(scanner.alarms.pending(), None);
    }

    #[test]
    fn past_and_distant_targets_can_be_dropped() {
        let mut w = world(vec![moving(VesselKind::Tanker, (0.0, -10.2), 180.0, 15.0)]);
        w.targets[0].ordered_speed = 15.0 * KNOT;
        let mut scanner = transmitting();
        scanner.settings.set_range_index(7);
        scanner.update(&w);
        let place = w.targets[0].position();
        scanner.acquire(place, 300.0).expect("it can be acquired");
        run(&mut scanner, &mut w, 60.0);
        assert_eq!(scanner.tracker.tracks().len(), 1);
        scanner.autodrop = true;
        scanner.update(&w);
        assert!(scanner.tracker.tracks().is_empty());
    }

    #[test]
    fn past_positions_follow_the_motion() {
        let mut w = under_way(vec![moving(VesselKind::Tanker, (1.0, 5.0), 90.0, 10.0)]);
        let mut scanner = transmitting();
        scanner
            .view
            .select_presentation(crate::Presentation::NorthUp, 0.0);
        scanner.update(&w);
        let place = w.targets[0].position();
        scanner.acquire(place, 300.0).expect("it can be acquired");
        let dots = |scanner: &Scanner, interval: f64| -> Vec<Vec2> {
            let track = &scanner.tracker.tracks()[0];
            scanner.past_positions(track, interval).collect()
        };
        run(&mut scanner, &mut w, 100.0);
        assert_eq!(dots(&scanner, 60.0).len(), 2, "they build up");
        run(&mut scanner, &mut w, 330.0);
        // From one minute to the next, a ship at 10 knots covers 309 m.
        let step = |scanner: &Scanner| {
            let dots = dots(scanner, 60.0);
            assert_eq!(dots.len(), 4);
            dots[0] - dots[1]
        };
        scanner.view.select_motion(Motion::TrueTrails);
        scanner.update(&w);
        assert!((step(&scanner) - Vec2::new(309.0, 0.0)).length() < 60.0);
        scanner.view.select_motion(Motion::RelativeTrails);
        scanner.update(&w);
        let own = w.own.velocity() * 60.0;
        assert!((step(&scanner) - (Vec2::new(309.0, 0.0) - own)).length() < 60.0);
    }

    /// Ship with a transponder.
    fn talking(kind: VesselKind, at: (f64, f64), course: f64, knots: f64) -> Target {
        moving(kind, at, course, knots).with_ais(sim::ais::Identity::imaginary(1))
    }

    #[test]
    fn ais_gives_the_movement_without_the_radar() {
        // Behind the horizon of the radar, but not of the radio.
        let mut w = under_way(vec![
            talking(VesselKind::Tanker, (15.0, 18.0), 200.0, 13.0),
            moving(VesselKind::Tanker, (5.0, 8.0), 200.0, 13.0),
        ]);
        let mut scanner = transmitting();
        scanner.update(&w);
        run(&mut scanner, &mut w, 60.0);
        let [target] = scanner.ais.targets() else {
            panic!("only one ship has a transponder");
        };
        assert!(!target.active, "asleep until it is needed");
        let truth = w.approach(&w.targets[0]);
        let approach = target.contact(&w).approach();
        assert!((approach.cpa - truth.cpa).abs() < 100.0);
        assert!((approach.tcpa - truth.tcpa).abs() < 10.0);
    }

    #[test]
    fn dangerous_ais_targets_wake_up_and_share_their_alarm() {
        let mut w = under_way(vec![talking(VesselKind::Bulk, (0.1, 2.8), 180.0, 12.0)]);
        let mut scanner = transmitting();
        scanner.limits.bow_range = 0.0;
        scanner.update(&w);
        run(&mut scanner, &mut w, 15.0);
        assert!(scanner.ais.targets()[0].active);
        assert!(
            scanner
                .alarms
                .has(AlarmKind::Approach, Some(TargetId::Ais(1)))
        );
        let place = w.targets[0].position() - w.own.position();
        scanner.acquire(place, 300.0).expect("it can be acquired");
        run(&mut scanner, &mut w, 60.0);
        assert!(scanner.tracker.tracks()[0].is_settled());
        assert_eq!(scanner.alarms.raised(), 1, "one ship, one alarm");
        // Without the radio, the radar takes over.
        scanner.ais.on = false;
        run(&mut scanner, &mut w, 1.0);
        assert!(
            scanner
                .alarms
                .has(AlarmKind::Approach, Some(TargetId::Track(1)))
        );
        assert!(
            !scanner
                .alarms
                .has(AlarmKind::Approach, Some(TargetId::Ais(1)))
        );
    }

    #[test]
    fn a_silent_transponder_is_lost_then_forgotten() {
        let mut w = world(vec![talking(VesselKind::Bulk, (3.0, 4.0), 0.0, 12.0)]);
        let mut scanner = transmitting();
        scanner.update(&w);
        run(&mut scanner, &mut w, 15.0);
        scanner.ais.activate(1, true);
        w.targets[0].ais = None;
        run(&mut scanner, &mut w, 40.0);
        assert!(!scanner.ais.targets()[0].is_lost());
        run(&mut scanner, &mut w, 25.0);
        assert!(scanner.ais.targets()[0].is_lost());
        assert!(
            scanner
                .alarms
                .has(AlarmKind::LostTarget, Some(TargetId::Ais(1)))
        );
        run(&mut scanner, &mut w, 300.0);
        assert!(scanner.ais.targets().is_empty());
        assert_eq!(scanner.alarms.pending(), None);
    }

    #[test]
    fn guard_zones_raise_one_alarm_for_a_ship_known_twice() {
        let mut w = world(vec![talking(VesselKind::Tanker, (0.0, 3.1), 180.0, 15.0)]);
        let mut scanner = transmitting();
        scanner.limits.cpa = 0.0;
        scanner.limits.bow_range = 0.0;
        scanner.zones[1].on = true;
        scanner.update(&w);
        run(&mut scanner, &mut w, 90.0);
        assert!(scanner.ais.targets()[0].active);
        assert_eq!(scanner.tracker.tracks().len(), 1);
        assert_eq!(scanner.alarms.raised(), 1);
    }

    /// Part of the picture that is lit.
    fn lit_part(scanner: &Scanner) -> f64 {
        let lit = scanner.video.iter().filter(|&&v| v > 0).count();
        lit as f64 / scanner.video.len() as f64
    }

    #[test]
    fn faults_spoil_the_picture() {
        let picture = |change: fn(&mut sim::Faults)| {
            let mut w = world(vec![target(VesselKind::Tanker, 3.0, 2.0)]);
            change(&mut w.own.faults);
            let mut scanner = transmitting();
            scanner.update(&w);
            scanner
        };
        let good = lit_part(&picture(|_| {}));
        let dead = picture(|f| f.radar_signal = true);
        assert_eq!(lit_part(&dead), 0.0);
        let noisy = lit_part(&picture(|f| f.noise = true));
        assert!(noisy > good + 0.1, "{noisy} against {good}");
        assert!(noisy < 0.6, "the echoes can still be guessed: {noisy}");
        let dotted = lit_part(&picture(|f| f.interference = true));
        assert!((0.001..0.02).contains(&(dotted - good)), "{dotted}");
    }

    #[test]
    fn a_failed_arpa_loses_its_targets() {
        let mut w = world(vec![target(VesselKind::Tanker, 3.0, 2.0)]);
        let mut scanner = transmitting();
        scanner.update(&w);
        let place = Vec2::new(3.0 * NM, 2.0 * NM);
        scanner.acquire(place, NM).expect("the tanker is there");
        w.own.faults.arpa = true;
        w.advance(0.1);
        scanner.update(&w);
        assert!(scanner.tracker.tracks().is_empty());
        assert_eq!(scanner.acquire(place, NM), Err(Refusal::Failure));
    }
}
