//! Real waters: the land around them and what is laid out at sea.
//!
//! The data come from OpenStreetMap (see `scripts/extract_area.py`) and are
//! kept in the program. An area is read once, the first time it is needed.

use std::sync::OnceLock;

use crate::collision::Hull;
use crate::geo::{LatLon, LocalFrame, NM, Vec2};
use crate::marks::Mark;

/// Side of the cells of the fine grid, in metres.
const CELL: f64 = 32.0;
/// Height given to breakwaters and piers, in metres.
const WALL_HEIGHT: u8 = 6;

/// Areas that can be sailed, besides the open sea.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AreaKind {
    DoverStrait,
}

impl AreaKind {
    pub const ALL: [Self; 1] = [Self::DoverStrait];

    pub fn area(self) -> &'static Area {
        static DOVER: OnceLock<Area> = OnceLock::new();
        match self {
            Self::DoverStrait => DOVER.get_or_init(|| {
                Area::read(
                    self,
                    include_str!("../data/dover.txt"),
                    include_bytes!("../data/dover.heights"),
                )
            }),
        }
    }
}

/// Line on the local plane.
pub type Line = Vec<Vec2>;

#[derive(Debug)]
pub struct Area {
    pub kind: AreaKind,
    pub frame: LocalFrame,
    /// Outlines of the land, closed, with the land on the left.
    pub land: Vec<Line>,
    /// Breakwaters and piers.
    pub walls: Vec<Line>,
    /// Middle of the traffic lanes, in the direction of the traffic.
    pub lanes: Vec<Line>,
    /// Closed separation zones.
    pub zones: Vec<Line>,
    /// Outer limits of the lanes and separation lines.
    pub boundaries: Vec<Line>,
    pub marks: Vec<Mark>,
    /// South-west and north-east corners.
    pub limits: [Vec2; 2],
    relief: Grid,
    /// Height by small cell; zero at sea.
    cover: Grid,
}

/// Values on a regular grid, by rows from the south-west corner.
#[derive(Debug)]
struct Grid {
    corner: Vec2,
    step: f64,
    columns: usize,
    rows: usize,
    values: Vec<u8>,
}

impl Grid {
    fn at(&self, column: usize, row: usize) -> f64 {
        let (column, row) = (column.min(self.columns - 1), row.min(self.rows - 1));
        f64::from(self.values[row * self.columns + column])
    }

    /// Value between the four corners around a place.
    fn between(&self, place: Vec2) -> f64 {
        let from = (place - self.corner) * (1.0 / self.step);
        let (x, y) = (from.x.max(0.0), from.y.max(0.0));
        let (column, row) = (x as usize, y as usize);
        let (dx, dy) = ((x - x.floor()), (y - y.floor()));
        let low = self.at(column, row) * (1.0 - dx) + self.at(column + 1, row) * dx;
        let high = self.at(column, row + 1) * (1.0 - dx) + self.at(column + 1, row + 1) * dx;
        low * (1.0 - dy) + high * dy
    }
}

impl Area {
    /// Reads the text and the heights written by `extract_area.py`.
    fn read(kind: AreaKind, text: &str, heights: &[u8]) -> Self {
        let line_of = |name: &str| {
            let mut lines = text.lines().filter_map(|l| l.split_once(' '));
            lines.find(|(word, _)| *word == name).expect(name).1
        };
        let origin = position(line_of("origin")).expect("origin");
        let frame = LocalFrame::new(origin);
        let lines = |name: &str| -> Vec<Line> {
            text.lines()
                .filter_map(|line| line.split_once(' '))
                .filter(|(word, _)| *word == name)
                .map(|(_, points)| {
                    let points = points.split(' ').filter_map(position);
                    points.map(|p| frame.to_local(p)).collect()
                })
                .collect()
        };
        let limits = lines("limits")[0].clone();
        let limits = [limits[0], limits[1]];
        let mut size = line_of("relief")
            .split(' ')
            .filter_map(|n| n.parse::<usize>().ok());
        let mut next = || size.next().expect("size of the relief");
        let relief = Grid {
            corner: limits[0],
            step: next() as f64,
            columns: next(),
            rows: next(),
            values: heights.to_vec(),
        };
        assert_eq!(relief.values.len(), relief.columns * relief.rows);

        let land = lines("land");
        let walls = lines("wall");
        let cover = cover(&land, &walls, limits, &relief);
        let marks = text
            .lines()
            .filter_map(|line| line.strip_prefix("mark ")?.split_once(' '))
            .filter_map(|(place, rest)| Mark::read(frame.to_local(position(place)?), rest))
            .collect();
        let boundaries = [lines("boundary"), lines("line")].concat();
        Self {
            kind,
            frame,
            land,
            walls,
            lanes: lines("lane"),
            zones: lines("zone"),
            boundaries,
            marks,
            limits,
            relief,
            cover,
        }
    }

    /// Distance between the heights known, in metres. The ground is flat
    /// along the sides of these squares, which start at the first limit.
    pub fn relief_step(&self) -> f64 {
        self.relief.step
    }

    /// Height of the ground, whether or not there is land.
    pub fn ground(&self, place: Vec2) -> f64 {
        self.relief.between(place)
    }

    /// Height of the land or of a wall, zero at sea.
    pub fn height(&self, place: Vec2) -> f64 {
        let from = place - self.cover.corner;
        if from.x < 0.0 || from.y < 0.0 {
            return 0.0;
        }
        let (column, row) = ((from.x / CELL) as usize, (from.y / CELL) as usize);
        if column >= self.cover.columns || row >= self.cover.rows {
            return 0.0;
        }
        self.cover.at(column, row)
    }

    /// Whether a side of the outline of the land is only the limit of the
    /// area, not a shore.
    pub fn is_limit(&self, a: Vec2, b: Vec2) -> bool {
        let [low, high] = self.limits;
        let on = |a: f64, b: f64, limit: f64| (a - limit).abs() < 2.0 && (b - limit).abs() < 2.0;
        on(a.x, b.x, low.x) || on(a.x, b.x, high.x) || on(a.y, b.y, low.y) || on(a.y, b.y, high.y)
    }

    /// Whether some land lies within a distance of a place.
    pub fn is_near_land(&self, place: Vec2, reach: f64) -> bool {
        let rings = (reach / (4.0 * CELL)).ceil() as usize;
        (0..=rings).any(|ring| {
            let radius = reach * ring as f64 / rings.max(1) as f64;
            (0..16).any(|i| {
                let bearing = f64::from(i) * std::f64::consts::TAU / 16.0;
                self.height(place + Vec2::from_bearing(bearing, radius)) > 0.0
            })
        })
    }

    /// Whether some land lies within a distance of a straight line.
    pub fn is_leg_near_land(&self, from: Vec2, to: Vec2, reach: f64) -> bool {
        // No land is narrower than these steps, once widened by the distance.
        let count = ((to - from).length() / reach.max(CELL)).ceil().max(1.0);
        (0..=count as usize)
            .any(|i| self.is_near_land(from + (to - from) * (i as f64 / count), reach))
    }

    /// Whether a hull is on the shore.
    pub fn touches(&self, hull: &Hull) -> bool {
        let ahead = Vec2::from_bearing(hull.heading, hull.length / 2.0);
        let right = Vec2::from_bearing(hull.heading + std::f64::consts::FRAC_PI_2, hull.beam / 2.0);
        let count = (hull.length / CELL).ceil() as i32;
        (0..=count).any(|i| {
            let along = ahead * (2.0 * f64::from(i) / f64::from(count) - 1.0);
            [-1.0, 1.0]
                .iter()
                .any(|&side| self.height(hull.position + along + right * side) > 0.0)
        })
    }

    /// Distance across the area, in nautical miles.
    pub fn width(&self) -> f64 {
        (self.limits[1] - self.limits[0]).length() / NM
    }
}

fn position(text: &str) -> Option<LatLon> {
    let (lat, lon) = text.split_once(',')?;
    Some(LatLon {
        lat: lat.parse().ok()?,
        lon: lon.parse().ok()?,
    })
}

/// Small cells covered by the land and the walls.
fn cover(land: &[Line], walls: &[Line], limits: [Vec2; 2], relief: &Grid) -> Grid {
    let size = limits[1] - limits[0];
    let mut grid = Grid {
        corner: limits[0],
        step: CELL,
        columns: (size.x / CELL) as usize + 1,
        rows: (size.y / CELL) as usize + 1,
        values: Vec::new(),
    };
    grid.values = vec![0; grid.columns * grid.rows];

    // Along each row, the land lies between pairs of crossings.
    let mut crossings: Vec<Vec<f64>> = vec![Vec::new(); grid.rows];
    let row_y = |row: usize| limits[0].y + (row as f64 + 0.5) * CELL;
    for outline in land {
        for (&a, &b) in outline.iter().zip(outline.iter().cycle().skip(1)) {
            let (low, high) = if a.y < b.y { (a, b) } else { (b, a) };
            let first = ((low.y - limits[0].y) / CELL - 0.5).ceil().max(0.0) as usize;
            for (row, crossings) in crossings.iter_mut().enumerate().skip(first) {
                let y = row_y(row);
                if y >= high.y {
                    break;
                }
                crossings.push(low.x + (high.x - low.x) * (y - low.y) / (high.y - low.y));
            }
        }
    }
    for (row, mut crossings) in crossings.into_iter().enumerate() {
        crossings.sort_by(f64::total_cmp);
        for pair in crossings.as_chunks::<2>().0 {
            let column = |x: f64| ((x - limits[0].x) / CELL + 0.5).max(0.0) as usize;
            for i in column(pair[0])..column(pair[1]).min(grid.columns) {
                let x = limits[0].x + (i as f64 + 0.5) * CELL;
                let height = relief.between(Vec2::new(x, row_y(row)));
                grid.values[row * grid.columns + i] = (height as u8).max(1);
            }
        }
    }
    for wall in walls {
        for (&a, &b) in wall.iter().zip(&wall[1..]) {
            let count = ((b - a).length() / CELL * 2.0).ceil().max(1.0);
            for i in 0..=count as usize {
                let from = a + (b - a) * (i as f64 / count) - limits[0];
                let (column, row) = ((from.x / CELL) as usize, (from.y / CELL) as usize);
                if column < grid.columns && row < grid.rows {
                    let value = &mut grid.values[row * grid.columns + column];
                    *value = (*value).max(WALL_HEIGHT);
                }
            }
        }
    }
    grid
}

#[cfg(test)]
mod tests {
    use super::*;

    fn height(lat: f64, lon: f64) -> f64 {
        let area = AreaKind::DoverStrait.area();
        area.height(area.frame.to_local(LatLon { lat, lon }))
    }

    #[test]
    fn land_and_sea_are_where_they_should_be() {
        for (name, lat, lon) in [
            ("middle of the strait", 51.0, 1.5),
            ("off Dungeness", 50.88, 0.99),
            ("Calais roads", 51.0, 1.80),
            ("Dover harbour", 51.1185, 1.329),
            ("outside the area", 49.0, 1.5),
        ] {
            assert_eq!(height(lat, lon), 0.0, "{name}");
        }
        for (name, lat, lon, lowest, highest) in [
            ("Cap Blanc-Nez", 50.9235, 1.7110, 80.0, 140.0),
            ("Cap Gris-Nez", 50.8680, 1.5860, 25.0, 70.0),
            ("Calais", 50.9500, 1.8500, 1.0, 15.0),
            ("South Foreland", 51.1410, 1.3650, 60.0, 120.0),
            ("Dungeness", 50.9200, 0.9600, 1.0, 10.0),
        ] {
            let height = height(lat, lon);
            assert!((lowest..highest).contains(&height), "{name}: {height}");
        }
    }

    #[test]
    fn breakwaters_close_the_harbours() {
        let area = AreaKind::DoverStrait.area();
        let wall = area
            .walls
            .iter()
            .flatten()
            .filter(|&&p| area.height(p) > 0.0);
        assert!(wall.count() > 100);
    }

    #[test]
    fn a_hull_on_the_shore_is_found() {
        let area = AreaKind::DoverStrait.area();
        let hull = |lat, lon| Hull {
            position: area.frame.to_local(LatLon { lat, lon }),
            heading: 1.0,
            length: 200.0,
            beam: 30.0,
        };
        assert!(!area.touches(&hull(50.95, 1.5)));
        assert!(area.touches(&hull(50.8694, 1.5815)), "Cap Gris-Nez");
        let off = area.frame.to_local(LatLon {
            lat: 50.90,
            lon: 1.60,
        });
        assert!(!area.is_near_land(off, 1000.0));
        assert!(area.is_near_land(off, 5000.0));
    }

    #[test]
    fn traffic_keeps_to_the_right() {
        let area = AreaKind::DoverStrait.area();
        // The lane on the French side goes north-east, the other south-west.
        let direction = |lat, lon| {
            let place = area.frame.to_local(LatLon { lat, lon });
            let legs = area.lanes.iter().flat_map(|l| l.windows(2));
            let nearest = legs.min_by(|a, b| {
                let middle = |l: &[Vec2]| ((l[0] + l[1]) * 0.5 - place).length();
                middle(a).total_cmp(&middle(b))
            });
            let leg = nearest.expect("there are lanes");
            (leg[1] - leg[0]).bearing().to_degrees()
        };
        assert!((0.0..90.0).contains(&direction(50.85, 1.42)));
        assert!((180.0..270.0).contains(&direction(51.0, 1.38)));
    }
}
