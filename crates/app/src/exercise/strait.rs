//! Exercises in the Dover Strait, among the traffic that follows the lanes.

use std::collections::VecDeque;

use sim::ais::Identity;
use sim::geo::{KNOT, LatLon, NM};
use sim::{
    Area, AreaKind, Conduct, EngineOrder, OwnShip, Plan, Route, ShipModel, Target, Vec2,
    VesselKind, Waypoint, World,
};

use super::Exercise;
use super::library::{Meeting, Scene};

/// Way of the ships bound for the North Sea: the lanes along France, in order,
/// given by a place close to where each starts.
const NORTH_EAST: [(f64, f64); 3] = [(50.321, 0.035), (51.132, 1.800), (51.288, 2.263)];
/// Way of those bound for the Atlantic, along England.
const SOUTH_WEST: [(f64, f64); 1] = [(51.539, 2.084)];

/// From the ferry terminal of Calais to that of Dover.
const FERRY: [(f64, f64); 7] = [
    (50.9730, 1.8560),
    (50.9756, 1.8430),
    (50.9850, 1.8100),
    (51.0200, 1.6400),
    (51.1050, 1.3800),
    (51.1200, 1.3490),
    (51.1240, 1.3370),
];

/// Usual ships of the lanes, with their speeds in knots.
const FLEET: [(VesselKind, f64); 8] = [
    (VesselKind::Container, 18.0),
    (VesselKind::Bulk, 12.5),
    (VesselKind::Tanker, 13.0),
    (VesselKind::Coaster, 11.0),
    (VesselKind::CarCarrier, 16.0),
    (VesselKind::Vlcc, 11.5),
    (VesselKind::Cruise, 17.0),
    (VesselKind::Gas, 13.5),
];

/// From Calais to Dover: along the coast, then straight across both lanes, as
/// rule 10 (c) asks.
const PASSAGE: [(&str, f64, f64); 4] = [
    ("A Calais", 50.985, 1.740),
    ("Blanc-Nez", 50.972, 1.640),
    ("South Foreland", 51.104, 1.430),
    ("B Douvres", 51.113, 1.372),
];

/// Small ships that stay out of the lanes: along France, then along England.
const INSHORE: [&[(f64, f64)]; 2] = [
    &[
        (51.045, 2.000),
        (50.995, 1.760),
        (50.955, 1.630),
        (50.890, 1.530),
        (50.780, 1.530),
    ],
    &[
        (51.230, 1.470),
        (51.150, 1.440),
        (51.100, 1.395),
        (51.050, 1.250),
        (50.990, 1.120),
    ],
];
const COASTERS: [(VesselKind, f64); 4] = [
    (VesselKind::Coaster, 11.0),
    (VesselKind::Supply, 12.0),
    (VesselKind::Tug, 8.0),
    (VesselKind::Tanker, 12.5),
];

/// How busy the strait is.
struct Density {
    /// Distance between two ships of a lane, in metres, before some are moved.
    spacing: f64,
    /// Part of the lanes with traffic, on each side of own ship.
    reach: f64,
    /// Least distance between two ships at the start.
    gap: f64,
    /// Same around own ship.
    room: f64,
    /// Whether the ships that would come close to own ship are left out.
    is_kind: bool,
    /// Distances already run by the ferries of each port, in nautical miles.
    ferries: [&'static [f64]; 2],
    /// Same for the coasters, in both directions along each coast.
    coasters: &'static [f64],
}

const USUAL: Density = Density {
    spacing: 3.2 * NM,
    reach: 14.0 * NM,
    gap: 1.1 * NM,
    room: 2.2 * NM,
    is_kind: true,
    ferries: [&[3.0, 13.0], &[4.0, 15.0]],
    coasters: &[],
};

/// Enough ships for a crossing of an hour and a half.
const HEAVY: Density = Density {
    spacing: 1.15 * NM,
    reach: 26.0 * NM,
    gap: 0.6 * NM,
    room: 3.0 * NM,
    is_kind: false,
    ferries: [&[2.5, 7.5, 12.5, 17.5], &[2.0, 6.0, 11.0, 16.0]],
    coasters: &[1.0, 6.0, 9.0, 14.0],
};

/// Position along a line at a distance from its start, and the points left.
fn along(line: &[Vec2], mut distance: f64) -> Option<(Vec2, f64, VecDeque<Vec2>)> {
    for (i, leg) in line.windows(2).enumerate() {
        let way = leg[1] - leg[0];
        if distance <= way.length() {
            let place = leg[0] + way * (distance / way.length());
            return Some((
                place,
                way.bearing(),
                line[i + 1..].iter().copied().collect(),
            ));
        }
        distance -= way.length();
    }
    None
}

fn length(line: &[Vec2]) -> f64 {
    line.windows(2).map(|leg| (leg[1] - leg[0]).length()).sum()
}

/// Lanes put end to end.
fn way(area: &Area, starts: &[(f64, f64)]) -> Vec<Vec2> {
    let nearest = |&(lat, lon): &(f64, f64)| {
        let start = area.frame.to_local(LatLon { lat, lon });
        let away = |lane: &&Vec<Vec2>| (lane[0] - start).length();
        let lanes = area.lanes.iter();
        lanes.min_by(|a, b| away(a).total_cmp(&away(b)))
    };
    starts
        .iter()
        .filter_map(nearest)
        .flatten()
        .copied()
        .collect()
}

/// Whether a ship starts away from the others and leaves own ship in peace.
fn has_room(world: &World, target: &Target, density: &Density) -> bool {
    let far = |place: Vec2, away: f64| (target.position() - place).length() > away;
    let approach = world.approach(target);
    let is_close = approach.cpa < 0.7 * NM && (0.0..2400.0).contains(&approach.tcpa);
    far(world.own.position(), density.room)
        && world.targets.iter().all(|t| far(t.position(), density.gap))
        && !(density.is_kind && is_close)
}

fn add(world: &mut World, target: Target, density: &Density) {
    let number = world.targets.len() as u32 + 1;
    let target = target
        .with_ais(Identity::imaginary(number))
        .with_conduct(Conduct::Rules);
    if has_room(world, &target, density) {
        world.targets.push(target);
    }
}

/// Ships that go about their business around own ship.
fn traffic(world: &mut World, area: &Area, density: &Density) {
    let own = world.own.position();
    let mut number = 0usize;
    for (name, starts) in [
        ("Montant", &NORTH_EAST[..]),
        ("Descendant", &SOUTH_WEST[..]),
    ] {
        let line = way(area, starts);
        let count = (length(&line) / density.spacing) as usize;
        for i in 0..count {
            number += 1;
            // Neither in a single file nor at regular intervals.
            let shuffled = (number * 37 % 11) as f64 / 10.0 - 0.5;
            let aside = (number * 53 % 13) as f64 / 12.0 - 0.5;
            let at = (i as f64 + 0.5 + 0.5 * shuffled) * density.spacing;
            let Some((place, course, mut route)) = along(&line, at) else {
                continue;
            };
            let right = Vec2::from_bearing(course + std::f64::consts::FRAC_PI_2, 1.8 * NM * aside);
            if (place - own).length() > density.reach {
                continue;
            }
            for point in &mut route {
                *point += right;
            }
            let (kind, knots) = FLEET[number % FLEET.len()];
            let name = format!("{name} {}", i + 1);
            let plan = Plan::Route(route);
            let target = Target::new(name, kind, place + right, plan, knots * KNOT);
            add(world, target, density);
        }
    }
    let ferry: Vec<Vec2> = FERRY
        .iter()
        .map(|&(lat, lon)| area.frame.to_local(LatLon { lat, lon }))
        .collect();
    let back: Vec<Vec2> = ferry.iter().rev().copied().collect();
    let [from_calais, from_dover] = density.ferries;
    for (port, line, distances) in [
        ("Ferry Calais", &ferry, from_calais),
        ("Ferry Douvres", &back, from_dover),
    ] {
        for (i, miles) in distances.iter().enumerate() {
            let Some((place, course, route)) = along(line, miles * NM) else {
                continue;
            };
            // Those going the other way keep to the right.
            let place = place + Vec2::from_bearing(course + std::f64::consts::FRAC_PI_2, 500.0);
            let name = format!("{port} {}", i + 1);
            let plan = Plan::Route(route);
            let target = Target::new(name, VesselKind::Ferry, place, plan, 18.0 * KNOT);
            add(world, target, density);
        }
    }
    let coasts = INSHORE.iter().flat_map(|line| {
        let there = line
            .iter()
            .map(|&(lat, lon)| area.frame.to_local(LatLon { lat, lon }));
        let back: Vec<Vec2> = there.clone().rev().collect();
        [there.collect(), back]
    });
    let starts = coasts.flat_map(|line| {
        density
            .coasters
            .iter()
            .map(move |&miles| (line.clone(), miles))
    });
    for (i, (line, miles)) in starts.enumerate() {
        if let Some((place, course, route)) = along(&line, miles * NM) {
            let place = place + Vec2::from_bearing(course + std::f64::consts::FRAC_PI_2, 600.0);
            let (kind, knots) = COASTERS[i % COASTERS.len()];
            let name = format!("Côtier {}", i + 1);
            let target = Target::new(name, kind, place, Plan::Route(route), knots * KNOT);
            add(world, target, density);
        }
    }
    for (name, kind, lat, lon, course, knots) in [
        ("Pêcheur 1", VesselKind::Fishing, 50.905, 1.560, 20.0, 3.0),
        ("Pêcheur 2", VesselKind::Fishing, 51.060, 1.900, 250.0, 3.5),
        ("Pêcheur 3", VesselKind::Fishing, 51.030, 1.230, 60.0, 3.0),
        ("Voilier 1", VesselKind::Sailing, 51.095, 1.390, 210.0, 5.5),
        ("Voilier 2", VesselKind::Sailing, 50.990, 1.735, 60.0, 5.0),
    ] {
        let place = area.frame.to_local(LatLon { lat, lon });
        let plan = Plan::Heading(f64::to_radians(course));
        let target = Target::new(name, kind, place, plan, knots * KNOT);
        add(world, target, density);
    }
}

/// Own ship in the strait, without any other yet.
fn scene(model: ShipModel, (lat, lon): (f64, f64), heading: f64, hour: f64) -> Scene {
    let area = AreaKind::DoverStrait.area();
    let place = area.frame.to_local(LatLon { lat, lon });
    let own = OwnShip::new(model, place, heading.to_radians(), EngineOrder::HalfAhead);
    let mut scene = Scene::new(model, heading, EngineOrder::HalfAhead, hour);
    let mut world = World::within(area, own);
    world.environment = scene.world.environment;
    world.environment.variation = 1f64.to_radians();
    world.start_time = scene.world.start_time;
    scene.world = world;
    scene
}

/// Adds the traffic once the ships that matter are there.
fn with_traffic(mut scene: Scene) -> Scene {
    let area = AreaKind::DoverStrait.area();
    traffic(&mut scene.world, area, &USUAL);
    scene
}

pub fn north_east_lane(model: ShipModel) -> Exercise {
    let mut scene = scene(model, (50.932, 1.473), 44.0, 10.0);
    scene.meet(
        "Ferry de Calais",
        Meeting {
            kind: VesselKind::Ferry,
            course: 255.0,
            knots: 18.0,
            minutes: 13.0,
            miss: 0.0,
        },
    );
    // Ahead, a little to port.
    let own = &scene.world.own;
    let place = own.position() + Vec2::from_bearing(own.heading() - 0.12, 3.6 * NM);
    let plan = Plan::Heading(own.heading());
    let slow = Target::new("Lent", VesselKind::Bulk, place, plan, 8.0 * KNOT)
        .with_ais(Identity::imaginary(2))
        .with_conduct(Conduct::Rules);
    scene.world.targets.push(slow);
    with_traffic(scene).exercise(
        "Pas-de-Calais : voie nord-est",
        "Au large du cap Gris-Nez, route au 044 dans la voie qui monte vers la mer du Nord. Un \
         ferry sort de Calais, et un vraquier lent est devant vous.",
        "Suivre la voie ne donne aucune priorité (règle 10 a). Le ferry vient de tribord, en route \
         de collision : c'est à vous de manœuvrer (règle 15). Venir sur tribord pour passer sur \
         son arrière en restant dans la voie, ou réduire. Le vraquier est rattrapé (règle 13).",
    )
}

pub fn south_west_lane_at_night(model: ShipModel) -> Exercise {
    let mut scene = scene(model, (51.088, 1.528), 227.0, 23.0);
    scene.world.environment.visibility = 8.0 * NM;
    scene.meet(
        "Ferry de Douvres",
        Meeting {
            kind: VesselKind::Ferry,
            course: 262.0,
            knots: 18.0,
            minutes: 13.0,
            miss: 0.1,
        },
    );
    with_traffic(scene).exercise(
        "Pas-de-Calais : voie sud-ouest de nuit",
        "Devant Douvres, de nuit, route au 227 dans la voie qui descend vers l'Atlantique. Repérer \
         le bateau-feu Varne à son éclat rouge et à son signal sur le radar.",
        "Un ferry sort de Douvres et vient de tribord : vous le voyez par son feu rouge, il est \
         privilégié (règle 15). Venir sur tribord et passer sur son arrière, sans s'approcher de \
         la côte, ou réduire. Le banc du Varne reste à bâbord : le laisser largement.",
    )
}

pub fn crossing_the_lanes(model: ShipModel) -> Exercise {
    let mut scene = scene(model, (51.030, 1.500), 317.0, 15.0);
    for (name, kind, knots, minutes, miss) in [
        ("Rapide", VesselKind::Container, 18.0, 12.0, 0.0),
        ("Pétrolier", VesselKind::Tanker, 12.0, 21.0, 0.6),
    ] {
        let meeting = Meeting {
            kind,
            course: 270.0,
            knots,
            minutes,
            miss,
        };
        scene.meet(name, meeting);
    }
    with_traffic(scene).exercise(
        "Pas-de-Calais : couper le dispositif",
        "Vous allez de Calais à Douvres. La voie nord-est est franchie : reste la voie sud-ouest, \
         à couper au 317.",
        "Couper une voie se fait cap perpendiculaire au trafic, sans corriger la dérive \
         (règle 10 c), et ne rend pas prioritaire. Les navires de la voie viennent de tribord : \
         vous écarter (règle 15). Venir sur tribord pour passer sur leur arrière, ou réduire \
         avant d'entrer dans la voie.",
    )
}

pub fn fog_in_the_strait(model: ShipModel) -> Exercise {
    let mut scene = scene(model, (51.000, 1.575), 44.0, 6.5);
    scene.world.environment.visibility = 0.4 * NM;
    scene.world.environment.clouds = 0.8;
    scene.world.environment.wind_speed = 4.0 * KNOT;
    scene.meet(
        "Écho 1",
        Meeting {
            kind: VesselKind::Ferry,
            course: 80.0,
            knots: 17.0,
            minutes: 13.0,
            miss: 0.0,
        },
    );
    with_traffic(scene).exercise(
        "Pas-de-Calais : brume",
        "Visibilité 0,4 mille dans la voie nord-est, route au 044. Le radar mélange bouées, \
         bateaux-feux et navires : trier les échos avant de décider.",
        "Un ferry vient de bâbord. Dans la brume personne n'est privilégié (règle 19) : ne pas \
         compter sur lui. Réduire à la vitesse de sécurité ou venir sur tribord, tôt. Un écho \
         immobile par rapport au fond est une bouée : ses traînées vraies le montrent.",
    )
}

/// From one port to the other through very heavy traffic, on a planned route.
pub fn passage(model: ShipModel) -> Exercise {
    let area = AreaKind::DoverStrait.area();
    let (_, lat, lon) = PASSAGE[0];
    let points = PASSAGE.map(|(name, lat, lon)| Waypoint {
        name: name.to_owned(),
        place: area.frame.to_local(LatLon { lat, lon }),
    });
    let route = Route::new(points.into()).expect("there are four points");
    let mut scene = scene(model, (lat, lon), route.course().to_degrees(), 10.0);
    scene.world.route = Some(route);
    traffic(&mut scene.world, area, &HEAVY);
    // Small boats without a transponder: the chart does not show them.
    for target in &mut scene.world.targets {
        if matches!(target.kind, VesselKind::Fishing | VesselKind::Sailing) {
            target.ais = None;
        }
    }
    scene.exercise(
        "Traversée : de Calais à Douvres",
        "Partir de A, au large de Calais, et rejoindre B, devant Douvres : 17 milles, soit un peu \
         plus d'une heure. Suivre la route tracée sur l'ECDIS (touche E) au milieu d'un trafic très \
         dense. Pêcheurs et voiliers n'ont pas d'AIS : l'ECDIS ne les montre pas, le radar si.",
        "Longer la côte jusqu'au premier point, puis couper les deux voies au 315, \
         perpendiculairement au trafic (règle 10 c). Dans la première voie, les navires viennent \
         de bâbord et doivent s'écarter ; dans la seconde ils viennent de tribord, et c'est à vous \
         de le faire (règle 15). Choisir un trou dans le trafic et ajuster la vitesse avant \
         d'entrer dans la voie vaut mieux que manœuvrer au milieu. S'écarter de la route est \
         normal : y revenir une fois paré. Si les autres ne respectent pas le RIPAM, personne ne \
         s'écartera de vous : même privilégié, manœuvrer tôt (règle 17).",
    )
}

/// The strait on an ordinary day, without any planned danger.
/// The chart alone, in calm weather, to make another exercise.
pub fn blank(model: ShipModel) -> World {
    scene(model, (50.890, 1.440), 25.0, 11.0).world
}

pub fn free(model: ShipModel) -> Exercise {
    let scene = scene(model, (50.890, 1.440), 25.0, 11.0);
    with_traffic(scene).exercise(
        "Navigation libre dans le Pas-de-Calais",
        "Vous entrez dans le détroit par le sud, dans la voie nord-est, au milieu du trafic \
         habituel. Sur la carte de l'instructeur, les flèches donnent le sens des voies.",
        "Rester dans la voie, à distance de la zone de séparation, et la suivre jusqu'à la mer du \
         Nord : 018, puis 044 au large de Gris-Nez. Les ferries coupent les voies à angle droit.",
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use sim::geo::wrap_pi;

    #[test]
    fn ships_follow_the_lanes_and_stay_off_the_land() {
        let mut world = free(ShipModel::Bulk).world;
        let area = world.area.expect("the strait");
        let count = world.targets.len();
        assert!((14..32).contains(&count), "{count} ships");
        for (start, way, name) in [
            (0, &NORTH_EAST[..], "Montant"),
            (0, &SOUTH_WEST[..], "Desc"),
        ] {
            let line = self::way(area, way);
            assert!(length(&line) > 40.0 * NM, "{start}");
            let ships = world.targets.iter().filter(|t| t.name.starts_with(name));
            let mut found = 0;
            for ship in ships {
                found += 1;
                let legs = line.windows(2).map(|leg| {
                    let middle = (leg[0] + leg[1]) * 0.5;
                    (
                        (ship.position() - middle).length(),
                        (leg[1] - leg[0]).bearing(),
                    )
                });
                let near = legs.min_by(|a, b| a.0.total_cmp(&b.0)).expect("legs");
                let off = wrap_pi(ship.heading() - near.1).to_degrees().abs();
                assert!(off < 50.0, "{}: {off} degrees off the lane", ship.name);
            }
            assert!(found >= 4, "{name}: {found}");
        }
        for _ in 0..360 {
            world.advance(20.0);
        }
        for ship in &world.targets {
            assert_eq!(area.height(ship.position()), 0.0, "{} is ashore", ship.name);
        }
        let ferry = world.targets.iter().find(|t| t.name == "Ferry Calais 2");
        assert!(ferry.is_none_or(|f| f.speed() == 0.0), "she is in port");
    }

    /// Closest approach in nautical miles when own ship steers a heading at a
    /// speed, up to one, and less when the land is ahead.
    fn clearance(world: &World, heading: f64, speed: f64) -> f64 {
        let area = world.area.expect("the strait");
        let own = &world.own;
        // Land counts like a ship, the closer the worse.
        let mut free = 1.0;
        for i in 1..=12 {
            let ahead = own.position() + Vec2::from_bearing(heading, 0.2 * NM * f64::from(i));
            if area.is_near_land(ahead, 400.0) {
                free = f64::from(i - 1) / 12.0;
                break;
            }
        }
        // Her present velocity holds for a while, until she has turned.
        let delay = 2.0 * own.particulars().length / own.velocity().length().max(2.0);
        let start = own.position() + own.velocity() * delay;
        let velocity = Vec2::from_bearing(heading, speed);
        let misses = world.targets.iter().map(|t| {
            let offset = t.position() + t.velocity() * delay - start;
            let approach = sim::Approach::new(offset, t.velocity() - velocity);
            match approach.tcpa {
                0.0..900.0 => approach.cpa,
                _ => f64::INFINITY,
            }
        });
        misses.fold(free * NM, f64::min) / NM
    }

    /// Follows the route with the autopilot, and leaves it to keep clear when
    /// she is careful. Gives the time of arrival and the closest approach.
    fn sail(model: ShipModel, is_lawful: bool, is_careful: bool) -> (Option<f64>, f64) {
        const TURNS: [i32; 16] = [
            0, 10, 20, 30, 45, 60, 80, 100, -10, -20, -30, -45, -60, -90, 130, 180,
        ];
        let engines = [
            EngineOrder::HalfAhead,
            EngineOrder::SlowAhead,
            EngineOrder::FullAhead,
            EngineOrder::DeadSlowAhead,
            EngineOrder::Stop,
        ]
        .map(|order| (order, sim::manoeuvres::speed(model, order)));
        let mut exercise = passage(model);
        exercise.set_lawful(is_lawful);
        let mut world = exercise.world;
        while world.time() < 5.0 * 3600.0 {
            let route = world.route.as_ref().expect("a route");
            if route.arrived().is_some() || world.collision().is_some() {
                break;
            }
            assert_eq!(world.aground(), None, "{model:?}, {is_lawful}");
            let position = world.own.position();
            let is_last = route.next() + 1 == route.points().len();
            let planned = if is_last {
                (route.next_point().place - position).bearing()
            } else {
                route.course() - (route.cross_track(position) / NM).clamp(-0.6, 0.6)
            };
            // Room is worth a turn, but not running away from the route.
            let mut best = (f64::NEG_INFINITY, planned, EngineOrder::HalfAhead);
            for turn in TURNS.into_iter().take(if is_careful { 16 } else { 0 }) {
                for (order, speed) in engines {
                    let heading = planned + f64::from(turn).to_radians();
                    // Her speed only changes slowly.
                    let speed = 0.5 * (speed + world.own.speed_through_water());
                    let detour = 0.15 * f64::from(turn.abs()) / 90.0;
                    let worth = clearance(&world, heading, speed) - detour;
                    if worth > best.0 + 0.02 {
                        best = (worth, heading, order);
                    }
                }
            }
            let heading = sim::geo::wrap_tau(best.1);
            world.own.steering = sim::SteeringMode::Autopilot { heading };
            world.own.engine = best.2;
            world.advance(10.0);
        }
        let closest = world.targets.iter().filter_map(|t| t.closest());
        let closest = closest.map(|c| c.0 / NM).fold(f64::INFINITY, f64::min);
        (world.route.and_then(|r| r.arrived()), closest)
    }

    #[test]
    fn the_passage_crosses_heavy_traffic() {
        let exercise = passage(ShipModel::Ferry);
        let world = &exercise.world;
        let count = world.targets.len();
        assert!((90..130).contains(&count), "{count}");
        assert!(exercise.is_lawful());
        let route = world.route.as_ref().expect("a route");
        assert!((15.0..20.0).contains(&(route.length() / NM)));
        let area = world.area.expect("the strait");
        for leg in route.points().windows(2) {
            for i in 0..=50 {
                let at = leg[0].place + (leg[1].place - leg[0].place) * (f64::from(i) / 50.0);
                assert!(!area.is_near_land(at, 0.5 * NM), "{} is close", leg[1].name);
                let mut marks = area.marks.iter().map(|m| (m.position - at).length());
                assert!(marks.all(|away| away > 250.0), "on a buoy");
            }
        }
    }

    #[test]
    fn a_careful_officer_always_arrives() {
        std::thread::scope(|scope| {
            for model in ShipModel::ALL {
                for is_lawful in [true, false] {
                    scope.spawn(move || {
                        let (arrived, closest) = sail(model, is_lawful, true);
                        assert!(arrived.is_some(), "{model:?}, {is_lawful}: {closest}");
                    });
                }
            }
        });
    }

    #[test]
    fn nobody_can_sail_blindly_among_careless_ships() {
        for model in [ShipModel::Container, ShipModel::Ferry, ShipModel::Tug] {
            let (arrived, closest) = sail(model, true, false);
            assert!(arrived.is_some() && closest > 0.3, "{model:?}: {closest}");
            let (_, closest) = sail(model, false, false);
            assert!(closest < 0.4, "{model:?}: {closest}");
        }
    }

    #[test]
    fn ships_of_the_heavy_traffic_do_not_run_into_each_other() {
        for is_lawful in [true, false] {
            let mut exercise = passage(ShipModel::Ferry);
            exercise.set_lawful(is_lawful);
            let mut world = exercise.world;
            let mut touches = Vec::new();
            while world.time() < 7200.0 {
                world.advance(20.0);
                for (i, a) in world.targets.iter().enumerate() {
                    for b in &world.targets[i + 1..] {
                        if (a.position() - b.position()).length() < 400.0
                            && a.hull().touches(&b.hull())
                        {
                            touches.push(format!("{} {} {:.0}", a.name, b.name, world.time()));
                        }
                    }
                }
            }
            assert!(touches.len() < 3, "{touches:?}");
        }
    }
}
