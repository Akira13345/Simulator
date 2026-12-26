//! From ships to echoes: how much power comes back, from where.
//!
//! Each hull is replaced by points spread over the faces the antenna can see.
//! Their strength follows the radar equation, reduced by the curvature of the
//! Earth, by reflection on the sea and by anything standing in the way.

use sim::geo::{NM, wrap_pi};
use sim::{Mark, MarkKind, Vec2, VesselKind, World};

use crate::land;
use crate::settings::Band;

/// Radar horizon in nautical miles for a height of one metre.
const HORIZON: f64 = 2.23;
/// Spacing of the points along a hull, in metres.
const POINT_SPACING: f64 = 10.0;
/// Nothing closer than this can be told apart from the transmission.
const BLIND_RANGE: f64 = 30.0;

/// Marks further than this are too small to be worth looking for, in metres.
const MARKS_REACH: f64 = 14.0 * NM;

/// Block that sends echoes back.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Reflector {
    pub position: Vec2,
    pub heading: f64,
    pub length: f64,
    pub beam: f64,
    pub height: f64,
    /// Radar cross-section per square metre facing the antenna.
    pub reflectivity: f64,
    /// Height hidden by the land in front of it.
    pub hidden: f64,
}

/// Where the antenna stands and how it looks.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Antenna {
    pub position: Vec2,
    pub height: f64,
    pub band: Band,
}

/// One point sending power back.
#[derive(Debug, Clone, Copy)]
pub(crate) struct EchoPoint {
    /// True bearing from the antenna.
    pub bearing: f32,
    /// Metres.
    pub range: f32,
    /// Signal to noise ratio with the medium pulse, at the centre of the beam.
    pub power: f32,
    /// Number of the reflector it belongs to.
    pub source: u32,
}

/// Reflectors of the exercise, own ship excepted.
pub(crate) fn reflectors(world: &World) -> Vec<Reflector> {
    world
        .targets
        .iter()
        .map(|target| {
            let (length, beam) = target.kind.dimensions();
            Reflector {
                position: target.position(),
                heading: target.heading(),
                length,
                beam,
                height: target.kind.height(),
                reflectivity: reflectivity(target.kind),
                hidden: 0.0,
            }
        })
        .collect()
}

fn mark_reflector(mark: &Mark) -> Reflector {
    let [length, beam, height] = mark.dimensions();
    Reflector {
        position: mark.position,
        heading: 0.6,
        length,
        beam,
        height,
        // Buoys carry a reflector made to be seen.
        reflectivity: match mark.kind {
            MarkKind::LightVessel => 2.0,
            MarkKind::Lighthouse | MarkKind::Beacon => 0.5,
            _ => 4.0,
        },
        hidden: 0.0,
    }
}

fn reflectivity(kind: VesselKind) -> f64 {
    match kind {
        VesselKind::Container
        | VesselKind::Bulk
        | VesselKind::Tanker
        | VesselKind::Ferry
        | VesselKind::Tug
        | VesselKind::Coaster
        | VesselKind::Vlcc
        | VesselKind::Gas
        | VesselKind::Cruise
        | VesselKind::CarCarrier
        | VesselKind::Supply => 5.0,
        VesselKind::Fishing => 1.0,
        // Plastic hull and cloth sails; most of the echo is the mast.
        VesselKind::Sailing => 0.05,
    }
}

/// Bearings and heights hidden behind a reflector.
struct Shadow {
    bearing: f64,
    half_width: f64,
    range: f64,
    height: f64,
}

/// Echo points of everything around, the land excepted.
pub(crate) fn world_points(world: &World, antenna: &Antenna) -> Vec<EchoPoint> {
    let mut reflectors = reflectors(world);
    if let Some(area) = world.area {
        let is_near = |m: &&Mark| (m.position - antenna.position).length() < MARKS_REACH;
        reflectors.extend(area.marks.iter().filter(is_near).map(mark_reflector));
        reflectors.retain_mut(|r| {
            r.hidden = land::hidden_by_land(area, antenna, r.position);
            r.hidden < r.height
        });
    }
    echo_points(antenna, &reflectors)
}

/// Echo points of all reflectors as seen by the antenna.
pub(crate) fn echo_points(antenna: &Antenna, reflectors: &[Reflector]) -> Vec<EchoPoint> {
    let shadows: Vec<Shadow> = reflectors
        .iter()
        .map(|r| {
            let line = r.position - antenna.position;
            let aspect = r.heading - line.bearing();
            let width = r.length * aspect.sin().abs() + r.beam * aspect.cos().abs();
            let range = line.length().max(1.0);
            Shadow {
                bearing: line.bearing(),
                half_width: (width / 2.0 / range).atan(),
                range,
                height: r.height,
            }
        })
        .collect();

    let mut points = Vec::new();
    for (index, reflector) in reflectors.iter().enumerate() {
        faces(antenna, reflector, |position, area| {
            let line = position - antenna.position;
            let range = line.length();
            if range < BLIND_RANGE {
                return;
            }
            let bearing = line.bearing();
            let hidden = shadows
                .iter()
                .enumerate()
                .filter(|&(other, s)| {
                    other != index
                        && s.range < range
                        && wrap_pi(bearing - s.bearing).abs() < s.half_width
                })
                .map(|(_, s)| antenna.height + (s.height - antenna.height) * range / s.range)
                .fold(
                    hidden_by_horizon(antenna.height, range).max(reflector.hidden),
                    f64::max,
                );
            let visible = 1.0 - hidden / reflector.height;
            if visible <= 0.0 {
                return;
            }
            let cross_section = reflector.reflectivity * area * visible.min(1.0);
            points.push(EchoPoint {
                bearing: bearing as f32,
                range: range as f32,
                power: received(antenna, range, reflector.height, cross_section) as f32,
                source: index as u32,
            });
        });
    }
    points
}

/// Calls `emit` with points on the visible faces and the area each stands for.
fn faces(antenna: &Antenna, r: &Reflector, mut emit: impl FnMut(Vec2, f64)) {
    let line = r.position - antenna.position;
    let ahead = Vec2::from_bearing(r.heading, 1.0);
    let right = Vec2::new(ahead.y, -ahead.x);
    let distance = line.length().max(1.0);
    let (along, across) = (line.dot(ahead) / distance, line.dot(right) / distance);
    // The visible side and end are those facing back towards the antenna.
    let side = right * (-across.signum() * r.beam / 2.0);
    let end = ahead * (-along.signum() * r.length / 2.0);

    // Masts, hatches and cranes keep the whole length faintly visible even
    // when the ship is seen end-on.
    let side_area = r.length * r.height * (across.abs() + 0.05);
    let count = (r.length / POINT_SPACING).ceil().max(1.0);
    for i in 0..count as usize {
        let offset = ((i as f64 + 0.5) / count - 0.5) * r.length;
        emit(r.position + side + ahead * offset, side_area / count);
    }
    let end_area = r.beam * r.height * along.abs();
    let count = (r.beam / POINT_SPACING).ceil().max(1.0);
    for i in 0..count as usize {
        let offset = ((i as f64 + 0.5) / count - 0.5) * r.beam;
        emit(r.position + end + right * offset, end_area / count);
    }
}

/// Height hidden below the horizon at a range in metres.
pub(crate) fn hidden_by_horizon(antenna_height: f64, range: f64) -> f64 {
    let beyond = range / NM - HORIZON * antenna_height.sqrt();
    (beyond.max(0.0) / HORIZON).powi(2)
}

/// Radar equation, as a signal to noise ratio.
pub(crate) fn received(antenna: &Antenna, range: f64, height: f64, cross_section: f64) -> f64 {
    let miles = range / NM;
    // Far away, the direct wave and the one reflected by the sea cancel out
    // near the surface. Long waves suffer from this sooner.
    let transition = 4.0 * antenna.height * (0.4 * height) / antenna.band.wavelength();
    let cancellation = 1.0 + (range / transition).powi(4);
    10f64.powf(antenna.band.sensitivity() / 10.0) * cross_section / miles.powi(4) / cancellation
}

#[cfg(test)]
mod tests {
    use super::*;

    const ANTENNA: Antenna = Antenna {
        position: Vec2::ZERO,
        height: 40.0,
        band: Band::X,
    };

    fn ship(east: f64, north: f64, heading: f64) -> Reflector {
        Reflector {
            position: Vec2::new(east * NM, north * NM),
            heading: heading.to_radians(),
            length: 200.0,
            beam: 30.0,
            height: 30.0,
            reflectivity: 5.0,
            hidden: 0.0,
        }
    }

    fn total(reflectors: &[Reflector]) -> f64 {
        let points = echo_points(&ANTENNA, reflectors);
        points.iter().map(|p| f64::from(p.power)).sum()
    }

    #[test]
    fn echo_is_stronger_from_the_side() {
        let side = total(&[ship(0.0, 5.0, 90.0)]);
        let bow = total(&[ship(0.0, 5.0, 180.0)]);
        assert!(side > 3.0 * bow, "{side} {bow}");
    }

    #[test]
    fn echo_fades_with_range_and_vanishes_below_the_horizon() {
        let near = total(&[ship(0.0, 4.0, 90.0)]);
        let far = total(&[ship(0.0, 8.0, 90.0)]);
        let ratio = 10.0 * (near / far).log10();
        assert!((ratio - 12.0).abs() < 1.0, "{ratio} dB for twice the range");
        // Horizon: 2.23 * (sqrt(40) + sqrt(30)) = 26.3 miles.
        assert!(total(&[ship(0.0, 25.0, 90.0)]) > 0.0);
        assert_eq!(total(&[ship(0.0, 27.0, 90.0)]), 0.0);
    }

    #[test]
    fn a_large_ship_hides_a_small_boat_behind_it() {
        let boat = Reflector {
            length: 12.0,
            beam: 4.0,
            height: 3.0,
            ..ship(0.0, 3.0, 0.0)
        };
        let echoes = |r: &[Reflector]| {
            let points = echo_points(&ANTENNA, r);
            points.iter().filter(|p| p.range > 5000.0).count()
        };
        assert!(echoes(&[boat]) > 0);
        assert_eq!(echoes(&[boat, ship(0.0, 1.5, 90.0)]), 0);
        assert!(echoes(&[boat, ship(0.5, 1.5, 0.0)]) > 0, "clear line");
    }

    #[test]
    fn small_boats_suffer_more_on_s_band() {
        let boat = Reflector {
            length: 12.0,
            beam: 4.0,
            height: 3.0,
            ..ship(0.0, 6.0, 90.0)
        };
        let power = |band| {
            let antenna = Antenna { band, ..ANTENNA };
            let points = echo_points(&antenna, &[boat]);
            points.iter().map(|p| p.power).sum::<f32>()
        };
        assert!(power(Band::X) > 4.0 * power(Band::S));
    }

    #[test]
    fn points_cover_the_hull() {
        let points = echo_points(&ANTENNA, &[ship(0.0, 1.0, 90.0)]);
        let bearings = points.iter().map(|p| wrap_pi(f64::from(p.bearing)));
        let width = bearings.clone().fold(f64::MIN, f64::max) - bearings.fold(f64::MAX, f64::min);
        assert!((width * NM - 200.0).abs() < 15.0, "{}", width * NM);
    }
}
