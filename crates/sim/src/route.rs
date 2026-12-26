//! Route own ship has to follow, as planned on her electronic chart.

use crate::geo::{NM, Vec2};

/// A waypoint is reached this close to it.
const REACHED: f64 = 0.25 * NM;
/// The voyage is over this close to the last one.
const ARRIVED: f64 = 0.4 * NM;

#[derive(Debug, Clone, PartialEq)]
pub struct Waypoint {
    pub name: String,
    pub place: Vec2,
}

/// Waypoints from the departure to the destination, and how far she is.
#[derive(Debug, Clone, PartialEq)]
pub struct Route {
    points: Vec<Waypoint>,
    /// Waypoint she is heading for, never the first one.
    next: usize,
    arrived: Option<f64>,
}

impl Route {
    /// None without at least a departure and a destination.
    pub fn new(points: Vec<Waypoint>) -> Option<Self> {
        (points.len() >= 2).then_some(Self {
            points,
            next: 1,
            arrived: None,
        })
    }

    pub fn points(&self) -> &[Waypoint] {
        &self.points
    }

    /// Rank of the waypoint she is heading for.
    pub fn next(&self) -> usize {
        self.next
    }

    pub fn next_point(&self) -> &Waypoint {
        &self.points[self.next]
    }

    /// Time of arrival, in seconds since the start.
    pub fn arrived(&self) -> Option<f64> {
        self.arrived
    }

    fn leg(&self) -> Vec2 {
        self.points[self.next].place - self.points[self.next - 1].place
    }

    /// Course of the present leg.
    pub fn course(&self) -> f64 {
        self.leg().bearing()
    }

    /// Distance from the present leg, positive to starboard of it.
    pub fn cross_track(&self, position: Vec2) -> f64 {
        let along = Vec2::from_bearing(self.course(), 1.0);
        (position - self.next_point().place).dot(Vec2::new(along.y, -along.x))
    }

    /// Distance left to the destination, along the route.
    pub fn left(&self, position: Vec2) -> f64 {
        let to_next = (self.next_point().place - position).length();
        let legs = self.points[self.next..].windows(2);
        to_next
            + legs
                .map(|l| (l[1].place - l[0].place).length())
                .sum::<f64>()
    }

    pub fn length(&self) -> f64 {
        let legs = self.points.windows(2);
        legs.map(|l| (l[1].place - l[0].place).length()).sum()
    }

    /// Adds a waypoint before the one of this rank, or at the end.
    pub fn insert(&mut self, rank: usize, place: Vec2) {
        // Nothing comes before the departure.
        let rank = rank.clamp(1, self.points.len());
        let used = |n: &usize| self.points.iter().any(|p| p.name == format!("WP {n}"));
        let number = (self.points.len() + 1..).find(|n| !used(n)).unwrap_or(0);
        if self.arrived.take().is_some() && rank == self.points.len() {
            self.next = rank;
        } else if rank < self.next {
            self.next += 1;
        }
        let name = format!("WP {number}");
        self.points.insert(rank, Waypoint { name, place });
    }

    /// Moves a waypoint.
    pub fn shift(&mut self, rank: usize, shift: Vec2) {
        if let Some(point) = self.points.get_mut(rank) {
            point.place += shift;
            if rank + 1 == self.points.len() {
                self.arrived = None;
            }
        }
    }

    /// Takes a waypoint away. Returns false when no leg would be left.
    pub fn remove(&mut self, rank: usize) -> bool {
        if self.points.len() <= 2 {
            return false;
        }
        if rank < self.points.len() {
            self.points.remove(rank);
            if rank < self.next {
                self.next -= 1;
            }
            self.next = self.next.clamp(1, self.points.len() - 1);
        }
        true
    }

    /// Goes on to the next leg once a waypoint is reached or passed abeam.
    pub(crate) fn follow(&mut self, position: Vec2, time: f64) {
        if self.arrived.is_some() {
            return;
        }
        let offset = self.next_point().place - position;
        if self.next + 1 == self.points.len() {
            if offset.length() < ARRIVED {
                self.arrived = Some(time);
            }
        } else if offset.length() < REACHED || offset.dot(self.leg()) < 0.0 {
            self.next += 1;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn route() -> Route {
        let points = [(0.0, 0.0), (0.0, 5.0), (4.0, 5.0)];
        let points = points.map(|(east, north)| Waypoint {
            name: format!("{east} {north}"),
            place: Vec2::new(east * NM, north * NM),
        });
        Route::new(points.into()).expect("three points")
    }

    #[test]
    fn distances_are_counted_along_and_across_the_route() {
        let route = route();
        let at = Vec2::new(-0.5 * NM, 0.0);
        assert!((route.cross_track(at) / NM + 0.5).abs() < 1e-9, "to port");
        assert_eq!(route.course(), 0.0);
        assert!((route.length() / NM - 9.0).abs() < 1e-9);
        assert!((route.left(Vec2::ZERO) / NM - 9.0).abs() < 1e-9);
    }

    #[test]
    fn waypoints_are_passed_even_from_far_but_not_the_destination() {
        let mut route = route();
        route.follow(Vec2::new(1.0 * NM, 4.9 * NM), 1.0);
        assert_eq!(route.next(), 1);
        route.follow(Vec2::new(1.0 * NM, 5.1 * NM), 2.0);
        assert_eq!(route.next(), 2, "passed abeam");
        route.follow(Vec2::new(5.0 * NM, 6.0 * NM), 3.0);
        assert_eq!(route.arrived(), None, "too far from the destination");
        route.follow(Vec2::new(4.2 * NM, 5.1 * NM), 4.0);
        assert_eq!(route.arrived(), Some(4.0));
        assert!(Route::new(Vec::new()).is_none());
    }

    #[test]
    fn the_route_can_be_changed_under_way() {
        let mut route = route();
        route.follow(Vec2::new(0.0, 5.0 * NM), 1.0);
        assert_eq!(route.next_point().name, "4 5");
        // Before and after the ship.
        route.insert(1, Vec2::new(1.0 * NM, 2.0 * NM));
        assert_eq!(route.next_point().name, "4 5");
        assert_eq!(route.points()[1].name, "WP 4");
        route.insert(3, Vec2::new(2.0 * NM, 5.0 * NM));
        assert_eq!(route.next_point().name, "WP 5", "on the present leg");
        assert!(route.remove(1));
        assert_eq!(route.next_point().name, "WP 5");
        route.insert(99, Vec2::new(4.0 * NM, 9.0 * NM));
        let names: Vec<_> = route.points().iter().map(|p| p.name.as_str()).collect();
        assert_eq!(names, ["0 0", "0 5", "WP 5", "4 5", "WP 6"]);
        for _ in 0..3 {
            assert!(route.remove(route.points().len() - 1));
        }
        assert_eq!(route.next(), 1);
        assert!(!route.remove(0), "a leg has two ends");
    }

    #[test]
    fn a_waypoint_added_after_the_arrival_starts_another_leg() {
        let mut route = route();
        for (time, point) in route.points().to_vec().iter().skip(1).enumerate() {
            route.follow(point.place, time as f64);
        }
        assert!(route.arrived().is_some());
        route.insert(3, Vec2::new(8.0 * NM, 5.0 * NM));
        assert_eq!((route.arrived(), route.next()), (None, 3));
    }
}
