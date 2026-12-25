//! Trails left by the echoes.
//!
//! A square grid remembers when each place was last lit by an echo. It is
//! centred on own ship for relative trails, and fixed to the sea or the
//! ground for true trails. In that case it wraps around, so that own ship
//! can move for ever.

use sim::Vec2;

use crate::scanner::{RANGE_BINS, VIEW_RATIO};

/// Cells along each side of the grid.
pub const GRID: usize = 1024;
/// Cells along the radius of the display.
pub const CELLS_PER_RADIUS: f64 = 300.0;
/// Time stamps per second.
const STAMPS_PER_SECOND: f64 = 2.0;
/// Faintest echo that leaves a trail; noise does not.
const THRESHOLD: u8 = 70;
/// Permanent trails are only timed up to this many minutes.
const LONGEST_TIME: u32 = 99;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrailLength {
    Off,
    Short,
    Long,
    Permanent,
}

#[derive(Debug, Clone)]
pub struct Trails {
    pub length: TrailLength,
    /// Temporarily removed from the display.
    pub hidden: bool,
    /// Stamp of the last echo in each cell, zero if there was none.
    stamps: Vec<u16>,
    /// Own ship on the grid, in cells.
    own: Vec2,
    fixed: bool,
    range: f64,
    time: f64,
    /// Time of the last reset.
    since: f64,
    dirty: bool,
}

impl Default for Trails {
    fn default() -> Self {
        Self {
            length: TrailLength::Short,
            hidden: false,
            stamps: vec![0; GRID * GRID],
            own: Vec2::ZERO,
            fixed: false,
            range: 1.0,
            time: 0.0,
            since: 0.0,
            dirty: true,
        }
    }
}

impl Trails {
    /// Forgets all trails.
    pub fn reset(&mut self) {
        self.stamps.fill(0);
        self.own = Vec2::ZERO;
        self.since = self.time;
        self.dirty = true;
    }

    /// Whether trails show true movements.
    pub fn are_true(&self) -> bool {
        self.fixed
    }

    /// Time shown by the trails on a range scale in nautical miles, in
    /// seconds. `None` when they never fade.
    pub fn duration(&self, range_scale: f64) -> Option<f64> {
        let (short, long) = match range_scale {
            r if r < 0.5 => (10.0, 30.0),
            r if r < 1.5 => (15.0, 45.0),
            r if r < 6.0 => (30.0, 90.0),
            _ => (60.0, 180.0),
        };
        match self.length {
            TrailLength::Off => Some(0.0),
            TrailLength::Short => Some(short),
            TrailLength::Long => Some(long),
            TrailLength::Permanent => None,
        }
    }

    /// Minutes since the last reset, or `None` beyond the longest time shown.
    pub fn age(&self) -> Option<u32> {
        let minutes = ((self.time - self.since) / 60.0) as u32;
        (minutes <= LONGEST_TIME).then_some(minutes)
    }

    pub fn stamps(&self) -> &[u16] {
        &self.stamps
    }

    /// Whether the grid changed since the last call.
    pub fn take_dirty(&mut self) -> bool {
        std::mem::take(&mut self.dirty)
    }

    /// Own ship on the grid, in cells from its first corner.
    pub fn own_cell(&self) -> [f64; 2] {
        [self.own.x, self.own.y].map(|v| v.rem_euclid(GRID as f64))
    }

    /// Stamp for the present time.
    pub fn now(&self) -> u16 {
        // Zero is kept for cells that were never lit.
        (((self.time * STAMPS_PER_SECOND) as u64) % u64::from(u16::MAX)) as u16 + 1
    }

    /// Longest age shown, counted in stamps.
    pub fn stamps_shown(range_duration: f64) -> f64 {
        range_duration * STAMPS_PER_SECOND
    }

    /// Follows the clock, the display and own ship's movement in metres.
    pub(crate) fn advance(&mut self, time: f64, moved: Vec2, range: f64, fixed: bool) {
        let restarted = time < self.time;
        self.time = time;
        if restarted || range != self.range || fixed != self.fixed {
            self.range = range;
            self.fixed = fixed;
            self.reset();
        } else if fixed {
            let before = self.own;
            self.own = before + moved * (CELLS_PER_RADIUS / range);
            self.clear_entered(before.x, self.own.x, |cell, line| line * GRID + cell);
            self.clear_entered(before.y, self.own.y, |cell, line| cell * GRID + line);
        }
    }

    /// Clears the rows or columns that come into reach as own ship moves.
    fn clear_entered(&mut self, from: f64, to: f64, index: impl Fn(usize, usize) -> usize) {
        let half = GRID as i64 / 2;
        let (from, to) = (from.floor() as i64, to.floor() as i64);
        let entered = if to > from {
            from + half..to + half
        } else {
            to - half..from - half
        };
        for cell in entered.take(GRID) {
            let cell = cell.rem_euclid(GRID as i64) as usize;
            for line in 0..GRID {
                self.stamps[index(cell, line)] = 0;
            }
        }
    }

    /// Records the echoes received in one direction.
    pub(crate) fn record(&mut self, bearing: f64, video: &[u8]) {
        let stamp = self.now();
        let step = VIEW_RATIO * CELLS_PER_RADIUS / RANGE_BINS as f64;
        let line = Vec2::from_bearing(bearing, step);
        for (bin, _) in video.iter().enumerate().filter(|&(_, &v)| v >= THRESHOLD) {
            let place = self.own + line * (bin as f64 + 0.5);
            let [x, y] = [place.x, place.y].map(|v| (v.floor() as i64).rem_euclid(GRID as i64));
            self.stamps[y as usize * GRID + x as usize] = stamp;
            self.dirty = true;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Lit cells, as metres from own ship with a range scale of 3000 m.
    fn lit(trails: &Trails) -> Vec<(f64, f64)> {
        let half = GRID as f64 / 2.0;
        let own = trails.own_cell();
        let from_own = |cell: usize, own: f64| {
            ((cell as f64 - own + half).rem_euclid(GRID as f64) - half) * 10.0
        };
        let stamps = trails.stamps().iter().enumerate();
        stamps
            .filter(|&(_, &s)| s > 0)
            .map(|(i, _)| (from_own(i % GRID, own[0]), from_own(i / GRID, own[1])))
            .collect()
    }

    /// One echo 1000 m north.
    fn echo() -> Vec<u8> {
        let mut video = vec![0; RANGE_BINS];
        video[(1000.0 / (3000.0 * VIEW_RATIO) * RANGE_BINS as f64) as usize] = 255;
        video
    }

    #[test]
    fn fixed_trails_stay_behind_a_moving_ship() {
        for (fixed, expected) in [(true, 600.0), (false, 1000.0)] {
            let mut trails = Trails::default();
            trails.advance(0.0, Vec2::ZERO, 3000.0, fixed);
            trails.record(0.0, &echo());
            trails.advance(60.0, Vec2::new(0.0, 400.0), 3000.0, fixed);
            let places = lit(&trails);
            assert_eq!(places.len(), 1);
            assert!((places[0].1 - expected).abs() < 21.0, "{places:?}");
        }
    }

    #[test]
    fn old_trails_do_not_come_back_from_the_other_side() {
        let mut trails = Trails::default();
        trails.advance(0.0, Vec2::ZERO, 3000.0, true);
        trails.record(0.0, &echo());
        for step in 1..=80 {
            trails.advance(f64::from(step), Vec2::new(0.0, 100.0), 3000.0, true);
        }
        assert!(lit(&trails).is_empty());
    }

    #[test]
    fn a_new_range_scale_starts_afresh() {
        let mut trails = Trails::default();
        trails.advance(0.0, Vec2::ZERO, 3000.0, false);
        trails.record(0.0, &echo());
        trails.advance(1.0, Vec2::ZERO, 6000.0, false);
        assert!(lit(&trails).is_empty());
    }

    #[test]
    fn durations_follow_the_range_scale() {
        let mut trails = Trails::default();
        assert_eq!(trails.duration(0.25), Some(10.0));
        assert_eq!(trails.duration(3.0), Some(30.0));
        trails.length = TrailLength::Long;
        assert_eq!(trails.duration(0.75), Some(45.0));
        assert_eq!(trails.duration(12.0), Some(180.0));
        trails.length = TrailLength::Permanent;
        assert_eq!(trails.duration(12.0), None);
    }
}
