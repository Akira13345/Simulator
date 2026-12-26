//! Exercises kept in text files that can be read and changed by hand.
//!
//! Distances are in nautical miles east and north of the starting point,
//! speeds in knots, angles in degrees and times in hours.

use std::fmt::Debug;
use std::fs;
use std::io;
use std::ops::RangeInclusive;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use sim::ais::Identity;
use sim::geo::{KNOT, LatLon, LocalFrame, NM, wrap_pi};
use sim::{
    AreaKind, Condition, Conduct, EngineOrder, Environment, Faults, OwnShip, Plan, Route,
    ShipModel, Shower, Target, Vec2, VesselKind, Waypoint, World,
};

use super::{Exercise, light_up};

const EXTENSION: &str = "toml";
/// Farthest anything can be from the starting point.
const FARTHEST: RangeInclusive<f64> = -200.0..=200.0;

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Document {
    title: String,
    #[serde(default)]
    briefing: String,
    #[serde(default)]
    answer: String,
    /// Waters with their coast; the starting point must then be theirs.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    area: Option<String>,
    latitude: f64,
    longitude: f64,
    day: f64,
    hour: f64,
    own: Own,
    weather: Weather,
    #[serde(default)]
    faults: Failures,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    showers: Vec<Rain>,
    /// Points of the route own ship has to follow, departure included.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    route: Vec<Point>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    ships: Vec<Ship>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Own {
    ship: String,
    engine: String,
    east: f64,
    north: f64,
    heading: f64,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Weather {
    wind_from: f64,
    wind_speed: f64,
    current_set: f64,
    current_drift: f64,
    visibility: f64,
    /// Part of the sky covered, missing from the first files.
    #[serde(default = "some_clouds")]
    clouds: f64,
    variation: f64,
}

fn some_clouds() -> f64 {
    Environment::default().clouds
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct Failures {
    engine: bool,
    steering: bool,
    radar_signal: bool,
    arpa: bool,
    interference: bool,
    noise: bool,
    ais: bool,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Rain {
    east: f64,
    north: f64,
    radius: f64,
    rate: f64,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Point {
    name: String,
    east: f64,
    north: f64,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Ship {
    name: String,
    kind: String,
    condition: String,
    east: f64,
    north: f64,
    heading: f64,
    speed: f64,
    /// Whether she follows the collision regulations.
    rules: bool,
    /// Whether she avoids the others, but never own ship.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    careless: bool,
    /// Whether she carries a transponder.
    ais: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    route: Vec<[f64; 2]>,
}

/// Four decimals are enough for everything: 20 cm for a position.
fn rounded(value: f64) -> f64 {
    // Adding zero turns "-0.0" into "0.0".
    (value * 1e4).round() / 1e4 + 0.0
}

fn miles(place: Vec2) -> [f64; 2] {
    [rounded(place.x / NM), rounded(place.y / NM)]
}

fn degrees(angle: f64) -> f64 {
    rounded(wrap_pi(angle).to_degrees())
}

/// Text of the file for a situation, which becomes the start of the exercise.
pub fn write(exercise: &Exercise) -> String {
    let world = &exercise.world;
    let (own, env, faults) = (&world.own, &world.environment, &world.own.faults);
    let start = world.frame.to_geo(Vec2::ZERO);
    let [east, north] = miles(own.position());
    let ship = |target: &Target| {
        let [east, north] = miles(target.position());
        let route = match &target.plan {
            Plan::Heading(_) => Vec::new(),
            Plan::Route(points) => points.iter().copied().map(miles).collect(),
        };
        // The order counts, not a turn in progress. With a route, the heading
        // is only there to be read.
        let heading = match target.plan {
            Plan::Heading(heading) => degrees(heading),
            Plan::Route(_) => degrees(target.heading()).round() + 0.0,
        };
        Ship {
            name: target.name.clone(),
            kind: format!("{:?}", target.kind),
            condition: format!("{:?}", target.condition()),
            east,
            north,
            heading,
            speed: rounded(target.ordered_speed / KNOT),
            rules: target.conduct == Conduct::Rules,
            careless: target.conduct == Conduct::Careless,
            ais: target.ais.is_some(),
            route,
        }
    };
    let rain = |shower: &Shower| {
        let [east, north] = miles(shower.position);
        Rain {
            east,
            north,
            radius: rounded(shower.radius / NM),
            rate: rounded(shower.rate),
        }
    };
    let point = |point: &Waypoint| {
        let [east, north] = miles(point.place);
        Point {
            name: point.name.clone(),
            east,
            north,
        }
    };
    let document = Document {
        title: exercise.title.clone(),
        briefing: exercise.briefing.clone(),
        answer: exercise.answer.clone(),
        area: world.area.map(|area| format!("{:?}", area.kind)),
        latitude: rounded(start.lat),
        longitude: rounded(start.lon),
        day: world.day,
        hour: rounded(world.time_of_day() / 3600.0),
        own: Own {
            ship: format!("{:?}", own.model()),
            engine: format!("{:?}", own.engine),
            east,
            north,
            heading: degrees(own.heading()),
        },
        weather: Weather {
            wind_from: degrees(env.wind_from),
            wind_speed: rounded(env.wind_speed / KNOT),
            current_set: degrees(env.current_set),
            current_drift: rounded(env.current_drift / KNOT),
            visibility: rounded(env.visibility / NM),
            clouds: rounded(env.clouds),
            variation: degrees(env.variation),
        },
        faults: Failures {
            engine: faults.engine,
            steering: faults.steering,
            radar_signal: faults.radar_signal,
            arpa: faults.arpa,
            interference: faults.interference,
            noise: faults.noise,
            ais: faults.ais,
        },
        showers: world.showers.iter().map(rain).collect(),
        route: world
            .route
            .iter()
            .flat_map(|route| route.points().iter().map(point))
            .collect(),
        ships: world.targets.iter().map(ship).collect(),
    };
    toml::to_string(&document).expect("an exercise is made of plain values")
}

/// Value of a type, from its name in the file.
fn named<T: Copy + Debug>(all: &[T], name: &str) -> Result<T, String> {
    all.iter()
        .copied()
        .find(|value| format!("{value:?}") == name)
        .ok_or_else(|| format!("« {name} » n'existe pas"))
}

/// Refuses what would break the simulation, such as an infinite distance.
fn within(value: f64, limits: RangeInclusive<f64>) -> Result<f64, String> {
    if limits.contains(&value) {
        return Ok(value);
    }
    let (least, most) = (limits.start(), limits.end());
    Err(format!("{value} n'est pas entre {least} et {most}"))
}

fn place(east: f64, north: f64) -> Result<Vec2, String> {
    let (east, north) = (within(east, FARTHEST)?, within(north, FARTHEST)?);
    Ok(Vec2::new(east * NM, north * NM))
}

fn angle(degrees: f64) -> Result<f64, String> {
    Ok(within(degrees, -360.0..=360.0)?.to_radians())
}

fn read_ship(number: usize, ship: &Ship) -> Result<Target, String> {
    let route: Result<_, _> = ship.route.iter().map(|&[e, n]| place(e, n)).collect();
    let plan = if ship.route.is_empty() {
        Plan::Heading(angle(ship.heading)?)
    } else {
        Plan::Route(route?)
    };
    let mut target = Target::new(
        ship.name.clone(),
        named(&VesselKind::ALL, &ship.kind)?,
        place(ship.east, ship.north)?,
        plan,
        within(ship.speed, 0.0..=40.0)? * KNOT,
    );
    if ship.ais {
        target = target.with_ais(Identity::imaginary(number as u32 + 1));
    }
    target.conduct = match (ship.rules, ship.careless) {
        (true, _) => Conduct::Rules,
        (false, true) => Conduct::Careless,
        (false, false) => Conduct::Passive,
    };
    target.set_condition(named(&Condition::ALL, &ship.condition)?);
    Ok(target)
}

/// Exercise described by the text of a file, or what is wrong with it.
pub fn read(text: &str) -> Result<Exercise, String> {
    let d: Document = toml::from_str(text).map_err(|e| e.message().to_owned())?;
    let start = LatLon {
        lat: within(d.latitude, -75.0..=75.0)?,
        lon: within(d.longitude, -180.0..=180.0)?,
    };
    let area = match &d.area {
        Some(name) => Some(named(&AreaKind::ALL, name)?.area()),
        None => None,
    };
    if let Some(area) = area
        && area.frame.to_local(start).length() > 100.0
    {
        let origin = area.frame.to_geo(Vec2::ZERO);
        let (lat, lon) = (origin.lat, origin.lon);
        return Err(format!(
            "cette zone impose latitude = {lat} et longitude = {lon}"
        ));
    }
    let frame = LocalFrame::new(start);
    let mut own = OwnShip::new(
        named(&ShipModel::ALL, &d.own.ship)?,
        place(d.own.east, d.own.north)?,
        angle(d.own.heading)?,
        named(&EngineOrder::ALL, &d.own.engine)?,
    );
    own.faults = Faults {
        engine: d.faults.engine,
        steering: d.faults.steering,
        radar_signal: d.faults.radar_signal,
        arpa: d.faults.arpa,
        interference: d.faults.interference,
        noise: d.faults.noise,
        ais: d.faults.ais,
    };
    let mut world = match area {
        Some(area) => World::within(area, own),
        None => World::new(frame, own),
    };
    world.day = within(d.day, 0.0..=366.0)?;
    world.start_time = within(d.hour, 0.0..=24.0)? * 3600.0;
    world.environment = Environment {
        wind_from: angle(d.weather.wind_from)?,
        wind_speed: within(d.weather.wind_speed, 0.0..=80.0)? * KNOT,
        current_set: angle(d.weather.current_set)?,
        current_drift: within(d.weather.current_drift, 0.0..=10.0)? * KNOT,
        visibility: within(d.weather.visibility, 0.05..=60.0)? * NM,
        clouds: within(d.weather.clouds, 0.0..=1.0)?,
        variation: angle(d.weather.variation)?,
    };
    for rain in &d.showers {
        world.showers.push(Shower {
            position: place(rain.east, rain.north)?,
            radius: within(rain.radius, 0.1..=20.0)? * NM,
            rate: within(rain.rate, 0.0..=100.0)?,
        });
    }
    let points: Result<Vec<_>, String> = d
        .route
        .iter()
        .map(|p| {
            Ok(Waypoint {
                name: p.name.clone(),
                place: place(p.east, p.north)?,
            })
        })
        .collect();
    world.route = Route::new(points?);
    for (number, ship) in d.ships.iter().enumerate() {
        let target = read_ship(number, ship).map_err(|e| format!("{} : {e}", ship.name))?;
        world.targets.push(target);
    }
    light_up(&mut world);
    Ok(Exercise {
        title: d.title,
        briefing: d.briefing,
        answer: d.answer,
        world,
    })
}

/// Where the exercises of the user are kept.
pub fn folder() -> PathBuf {
    let home = std::env::var_os("HOME").map_or_else(std::env::temp_dir, PathBuf::from);
    home.join("Library/Application Support/Simulator/Exercises")
}

/// Files of a folder that hold an exercise, in alphabetical order.
pub fn list(folder: &Path) -> Vec<PathBuf> {
    let Ok(entries) = fs::read_dir(folder) else {
        return Vec::new();
    };
    let mut files: Vec<PathBuf> = entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|e| e == EXTENSION))
        .collect();
    files.sort();
    files
}

/// Name of an exercise in the list.
pub fn name(path: &Path) -> String {
    let stem = path.file_stem().unwrap_or_default();
    stem.to_string_lossy().into_owned()
}

/// File an exercise with this title is saved in.
pub fn path(folder: &Path, title: &str) -> PathBuf {
    let keep = |c: char| {
        if c.is_alphanumeric() || " -'".contains(c) {
            c
        } else {
            '-'
        }
    };
    let name: String = title.trim().chars().take(80).map(keep).collect();
    folder.join(name).with_added_extension(EXTENSION)
}

pub fn save(path: &Path, exercise: &Exercise) -> io::Result<()> {
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder)?;
    }
    fs::write(path, write(exercise))
}

pub fn load(path: &Path) -> Result<Exercise, String> {
    read(&fs::read_to_string(path).map_err(|e| e.to_string())?)
}

#[cfg(test)]
mod tests {
    use super::super::library;
    use super::*;

    #[test]
    fn every_exercise_survives_a_file() {
        for ready in library::READY {
            let exercise = ready(ShipModel::Ferry);
            let text = write(&exercise);
            let back = read(&text).unwrap_or_else(|e| panic!("{}: {e}", exercise.title));
            assert_eq!(write(&back), text);
            assert_eq!(back.world.targets.len(), exercise.world.targets.len());
            for (a, b) in exercise.world.targets.iter().zip(&back.world.targets) {
                assert!((a.position() - b.position()).length() < 0.5);
                assert_eq!(a.condition(), b.condition());
                assert_eq!(a.conduct, b.conduct);
            }
        }
    }

    #[test]
    fn a_situation_can_be_saved_while_it_unfolds() {
        let mut exercise = library::READY[0](ShipModel::Bulk);
        for _ in 0..60 {
            exercise.world.advance(10.0);
        }
        let back = read(&write(&exercise)).expect("it can be read");
        assert_eq!(back.world.time(), 0.0);
        let hours = (back.world.start_time - exercise.world.time_of_day()).abs();
        assert!(hours < 1.0, "the clock goes on");
        let moved = back.world.own.position() - exercise.world.own.position();
        assert!(moved.length() < 0.5);
    }

    #[test]
    fn the_coast_is_kept_in_a_file() {
        let mut exercise = library::READY[0](ShipModel::Bulk);
        assert!(!write(&exercise).contains("area"), "older versions read it");
        let own = exercise.world.own.clone();
        exercise.world = World::within(AreaKind::DoverStrait.area(), own);
        let text = write(&exercise);
        let back = read(&text).expect("it can be read");
        assert_eq!(back.world.area.map(|a| a.kind), Some(AreaKind::DoverStrait));
        let error = read(&text.replace("latitude = 51", "latitude = 50")).expect_err("moved");
        assert!(error.contains("latitude = 51"), "{error}");
        read(&text.replace("DoverStrait", "Atlantis")).expect_err("unknown");
    }

    #[test]
    fn mistakes_in_a_file_are_explained() {
        let good = write(&library::READY[0](ShipModel::Bulk));
        for (from, to, reason) in [
            ("visibility = ", "visibility = -", "n'est pas entre"),
            ("day = 1", "day = inf #", "n'est pas entre"),
            (
                "ship = \"Bulk\"",
                "ship = \"Raft\"",
                "« Raft » n'existe pas",
            ),
            ("title", "titel", "titel"),
        ] {
            assert!(good.contains(from), "{from}");
            let error = read(&good.replacen(from, to, 1)).expect_err(to);
            assert!(error.contains(reason), "{error}");
        }
    }

    #[test]
    fn titles_make_safe_file_names() {
        let folder = Path::new("/exercises");
        let path = path(folder, " ../Brume: 3.5 NM/nuit ");
        assert_eq!(path, folder.join("---Brume- 3-5 NM-nuit.toml"));
        assert_eq!(name(&path), "---Brume- 3-5 NM-nuit");
    }
}
