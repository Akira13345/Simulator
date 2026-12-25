//! The turning antenna and the picture it paints.

use std::f64::consts::TAU;
use std::ops::Range;

use sim::geo::wrap_pi;
use sim::{Vec2, World};

use crate::echo::{self, Antenna, EchoPoint};
use crate::receiver::{Detector, Fluctuation, Random};
use crate::settings::Settings;
use crate::speed::SpeedInput;
use crate::trails::Trails;
use crate::view::{Motion, View};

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
/// Echoes weaker than this part of the noise are not worth adding.
const NEGLIGIBLE: f32 = 0.02;

/// A radar set: its settings, its antenna and its latest picture.
#[derive(Debug, Clone)]
pub struct Scanner {
    pub settings: Settings,
    pub speed: SpeedInput,
    pub view: View,
    pub trails: Trails,
    /// Settings used for the picture in memory.
    applied: Settings,
    /// Brightness by spoke then range; spoke zero looks north.
    video: Vec<u8>,
    dirty: Vec<bool>,
    /// Spokes painted since the start; the fraction is the angle in progress.
    angle: f64,
    /// Exercise time of the picture.
    time: f64,
    random: Random,
    fluctuation: Fluctuation,
}

impl Default for Scanner {
    fn default() -> Self {
        let mut random = Random::new(0x5EA);
        let fluctuation = Fluctuation::new(&mut random);
        Self {
            settings: Settings::default(),
            speed: SpeedInput::default(),
            view: View::default(),
            trails: Trails::default(),
            applied: Settings::default(),
            video: vec![0; SPOKES * RANGE_BINS],
            dirty: vec![true; SPOKES],
            angle: 0.0,
            // Forces a complete picture on the first update.
            time: f64::INFINITY,
            random,
            fluctuation,
        }
    }
}

impl Scanner {
    /// Turns the antenna up to the present time of the exercise.
    ///
    /// A new range scale, band or pulse repaints everything at once. So does
    /// any other change while the exercise is paused; otherwise it shows as
    /// the antenna comes round.
    pub fn update(&mut self, world: &World) {
        let elapsed = world.time() - self.time;
        self.time = world.time();
        self.follow_own_ship(world, elapsed);
        let previous = std::mem::replace(&mut self.applied, self.settings.clone());
        let retuned = previous.transmitting != self.settings.transmitting
            || previous.band != self.settings.band
            || previous.range_index() != self.settings.range_index()
            || previous.pulse() != self.settings.pulse();
        let changed_while_paused = elapsed == 0.0 && previous != self.settings;

        if retuned || changed_while_paused || elapsed < 0.0 {
            self.repaint(world);
        } else if self.settings.transmitting && elapsed > 0.0 {
            let turned = elapsed * ROTATION / 60.0 * SPOKES as f64;
            if turned >= SPOKES as f64 {
                self.angle += turned;
                self.repaint(world);
            } else {
                let first = self.angle as u64;
                self.angle += turned;
                self.paint(world, first..self.angle as u64);
            }
        }
    }

    /// Moves the view and the trails with own ship.
    fn follow_own_ship(&mut self, world: &World, elapsed: f64) {
        let moved = if elapsed.is_finite() && elapsed > 0.0 {
            self.speed.velocity(world) * elapsed
        } else {
            Vec2::ZERO
        };
        let range = self.settings.range_metres();
        self.view.advance(moved, range, world.own.heading());
        let fixed = self.view.motion() != Motion::RelativeTrails;
        self.trails.advance(self.time, moved, range, fixed);
    }

    fn repaint(&mut self, world: &World) {
        if self.settings.transmitting {
            let last = self.angle as u64;
            self.paint(world, last..last + SPOKES as u64);
        } else {
            self.video.fill(0);
            self.dirty.fill(true);
            self.trails.reset();
        }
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
    fn paint(&mut self, world: &World, spokes: Range<u64>) {
        if spokes.is_empty() {
            return;
        }
        let antenna = Antenna {
            position: world.own.position(),
            height: world.own.particulars().antenna_height,
            band: self.settings.band,
        };
        let spoke_angle = TAU / SPOKES as f64;
        let points = echo::echo_points(&antenna, &echo::reflectors(world));

        // Keep only the echoes this sector can receive, side lobes included.
        let half_sector = (spokes.end - spokes.start) as f64 * spoke_angle / 2.0;
        let middle = (spokes.start as f64) * spoke_angle + half_sector;
        let sector: Vec<(usize, EchoPoint)> = points
            .into_iter()
            .enumerate()
            .filter(|(_, p)| {
                let off = wrap_pi(f64::from(p.bearing) - middle).abs();
                off < half_sector + SIDE_LOBE_SECTOR
            })
            .collect();

        let detector = Detector::new(self.settings.gain);
        let mut power = [0f32; RANGE_BINS];
        for number in spokes {
            let bearing = (number as f64 * spoke_angle).rem_euclid(TAU);
            let start = self.random.next();
            let noise = self.fluctuation.run(start, RANGE_BINS / GRAIN);
            for (grain, n) in power.chunks_mut(GRAIN).zip(noise) {
                grain.fill(n);
            }

            self.add_echoes(&sector, bearing, number / SPOKES as u64, &mut power);

            let spoke = (number % SPOKES as u64) as usize;
            let row = &mut self.video[spoke * RANGE_BINS..][..RANGE_BINS];
            for (pixel, &p) in row.iter_mut().zip(&power) {
                *pixel = detector.brightness(p);
            }
            self.trails.record(bearing, row);
            self.dirty[spoke] = true;
        }
    }

    fn add_echoes(
        &self,
        points: &[(usize, EchoPoint)],
        bearing: f64,
        scan: u64,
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

        for &(index, point) in points {
            let first = (point.range / bin) as usize;
            if first >= power.len() {
                continue;
            }
            let off = wrap_pi(f64::from(point.bearing) - bearing) as f32;
            let peak = point.power * gain * beam_pattern(off, beam);
            if peak < NEGLIGIBLE {
                continue;
            }
            // Echoes sparkle from one turn of the antenna to the next.
            let sparkle = self.fluctuation.get(
                scan.wrapping_mul(0x9E37_79B1)
                    .wrapping_add(index as u64 * 7919),
            );
            let last = (first + spread).min(power.len());
            for p in &mut power[first..last] {
                *p += peak * sparkle;
            }
        }
    }
}

/// Relative power received `off` radians away from the axis, both ways.
fn beam_pattern(off: f32, width: f32) -> f32 {
    let off = off.abs();
    let main_lobe = -24.0 * (off / width).powi(2);
    let side_lobes = -52.0 - 1.2 * off.to_degrees();
    10f32.powf(main_lobe.max(side_lobes) / 10.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::{Band, Pulse};
    use sim::geo::{LatLon, LocalFrame, NM};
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
        scanner.settings.gain = 0.6;
        scanner.update(&w);
        assert!(lit(&scanner) > 10 * before);
    }
}
