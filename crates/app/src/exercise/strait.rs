//! Exercises in the Dover Strait, among the traffic that follows the lanes.

use std::collections::VecDeque;

use sim::ais::Identity;
use sim::geo::{KNOT, LatLon, NM};
use sim::{
    Area, AreaKind, Conduct, EngineOrder, OwnShip, Plan, ShipModel, Target, Vec2, VesselKind, World,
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

/// Distance between two ships of a lane, in metres, before some are moved.
const SPACING: f64 = 3.2 * NM;
/// Part of the lanes with traffic, on each side of own ship.
const BUSY: f64 = 14.0 * NM;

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
fn has_room(world: &World, target: &Target) -> bool {
    let far = |place: Vec2, miles: f64| (target.position() - place).length() > miles * NM;
    let approach = world.approach(target);
    far(world.own.position(), 2.2)
        && world.targets.iter().all(|t| far(t.position(), 1.1))
        && !(approach.cpa < 0.7 * NM && (0.0..2400.0).contains(&approach.tcpa))
}

fn add(world: &mut World, target: Target) {
    let number = world.targets.len() as u32 + 1;
    let target = target
        .with_ais(Identity::imaginary(number))
        .with_conduct(Conduct::Rules);
    if has_room(world, &target) {
        world.targets.push(target);
    }
}

/// Ships that go about their business around own ship.
fn traffic(world: &mut World, area: &Area) {
    let own = world.own.position();
    let mut number = 0usize;
    for (name, starts) in [
        ("Montant", &NORTH_EAST[..]),
        ("Descendant", &SOUTH_WEST[..]),
    ] {
        let line = way(area, starts);
        let count = (length(&line) / SPACING) as usize;
        for i in 0..count {
            number += 1;
            // Neither in a single file nor at regular intervals.
            let shuffled = (number * 37 % 11) as f64 / 10.0 - 0.5;
            let aside = (number * 53 % 13) as f64 / 12.0 - 0.5;
            let at = (i as f64 + 0.5 + 0.5 * shuffled) * SPACING;
            let Some((place, course, mut route)) = along(&line, at) else {
                continue;
            };
            let right = Vec2::from_bearing(course + std::f64::consts::FRAC_PI_2, 1.8 * NM * aside);
            if (place - own).length() > BUSY {
                continue;
            }
            for point in &mut route {
                *point += right;
            }
            let (kind, knots) = FLEET[number % FLEET.len()];
            let name = format!("{name} {}", i + 1);
            let plan = Plan::Route(route);
            add(
                world,
                Target::new(name, kind, place + right, plan, knots * KNOT),
            );
        }
    }
    let ferry: Vec<Vec2> = FERRY
        .iter()
        .map(|&(lat, lon)| area.frame.to_local(LatLon { lat, lon }))
        .collect();
    let back: Vec<Vec2> = ferry.iter().rev().copied().collect();
    for (name, line, miles) in [
        ("Ferry Calais 1", &ferry, 3.0),
        ("Ferry Calais 2", &ferry, 13.0),
        ("Ferry Douvres 1", &back, 4.0),
        ("Ferry Douvres 2", &back, 15.0),
    ] {
        if let Some((place, course, route)) = along(line, miles * NM) {
            // Those going the other way keep to the right.
            let place = place + Vec2::from_bearing(course + std::f64::consts::FRAC_PI_2, 500.0);
            let plan = Plan::Route(route);
            add(
                world,
                Target::new(name, VesselKind::Ferry, place, plan, 18.0 * KNOT),
            );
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
        add(world, Target::new(name, kind, place, plan, knots * KNOT));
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
    traffic(&mut scene.world, area);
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

/// The strait on an ordinary day, without any planned danger.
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
}
