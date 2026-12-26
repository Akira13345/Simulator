//! Built-in exercises. Each puts own ship in a situation that needs a
//! decision within a few minutes, whatever the ship chosen.

use std::collections::VecDeque;

use sim::ais::Identity;
use sim::geo::{KNOT, LatLon, LocalFrame, NM, wrap_tau};
use sim::{
    AreaKind, Condition, Conduct, EngineOrder, Environment, OwnShip, Plan, ShipModel, Shower,
    Target, Vec2, VesselKind, World,
};

use super::{Exercise, Ready, light_up, strait};

/// The last ones have no planned danger.
pub const READY: [Ready; 18] = [
    head_on,
    from_starboard,
    from_port,
    silent_from_port,
    overtaking,
    overtaken,
    fishing_and_sailing,
    lights,
    fog,
    dense_traffic,
    dense_traffic_at_night,
    strait::north_east_lane,
    strait::south_west_lane_at_night,
    strait::crossing_the_lanes,
    strait::fog_in_the_strait,
    strait::passage,
    strait::free,
    open_sea,
];

/// A situation being put together.
pub(super) struct Scene {
    pub world: World,
}

/// A ship that comes close to own ship if nobody does anything.
pub(super) struct Meeting {
    pub kind: VesselKind,
    /// Course compared with own ship's, in degrees.
    pub course: f64,
    pub knots: f64,
    /// Time to the closest approach.
    pub minutes: f64,
    /// Distance at the closest approach in nautical miles, counted to the
    /// right of the track the target follows on a relative motion radar.
    pub miss: f64,
}

impl Scene {
    pub fn new(model: ShipModel, heading: f64, engine: EngineOrder, hour: f64) -> Self {
        let frame = LocalFrame::new(LatLon {
            lat: 48.6,
            lon: -6.4,
        });
        let own = OwnShip::new(model, Vec2::ZERO, heading.to_radians(), engine);
        let mut world = World::new(frame, own);
        world.start_time = hour * 3600.0;
        world.environment = Environment {
            wind_from: 250f64.to_radians(),
            wind_speed: 10.0 * KNOT,
            visibility: 15.0 * NM,
            variation: -2f64.to_radians(),
            ..Environment::default()
        };
        Self { world }
    }

    pub fn meet(&mut self, name: &str, meeting: Meeting) -> &mut Target {
        let own = &self.world.own;
        let heading = wrap_tau(own.heading() + meeting.course.to_radians());
        let speed = meeting.knots * KNOT;
        let velocity = Vec2::from_bearing(heading, speed);
        let relative = velocity - own.velocity();
        let right = Vec2::from_bearing(relative.bearing() + std::f64::consts::FRAC_PI_2, NM);
        let position = own.position() + right * meeting.miss + relative * (-60.0 * meeting.minutes);
        let number = self.world.targets.len() as u32 + 1;
        let target = Target::new(name, meeting.kind, position, Plan::Heading(heading), speed)
            .with_ais(Identity::imaginary(number))
            .with_conduct(Conduct::Rules);
        self.world.targets.push(target);
        self.world.targets.last_mut().expect("it was just added")
    }

    pub fn exercise(mut self, title: &str, briefing: &str, answer: &str) -> Exercise {
        light_up(&mut self.world);
        Exercise {
            title: title.to_owned(),
            briefing: briefing.to_owned(),
            answer: answer.to_owned(),
            world: self.world,
        }
    }
}

fn head_on(model: ShipModel) -> Exercise {
    let mut scene = Scene::new(model, 30.0, EngineOrder::HalfAhead, 10.0);
    scene.meet(
        "Opposé",
        Meeting {
            kind: VesselKind::Tanker,
            course: 180.0,
            knots: 13.0,
            minutes: 11.0,
            miss: 0.05,
        },
    );
    scene.exercise(
        "Règle 14 : routes opposées",
        "Beau temps, route au 030. Un pétrolier arrive droit devant.",
        "Les deux navires viennent sur tribord pour se croiser bâbord contre bâbord. Venir tôt et \
         franchement, d'au moins 30°, puis revenir en route une fois le pétrolier paré. \
         Signal : un son bref.",
    )
}

fn from_starboard(model: ShipModel) -> Exercise {
    let mut scene = Scene::new(model, 0.0, EngineOrder::HalfAhead, 14.0);
    scene.meet(
        "Traversier",
        Meeting {
            kind: VesselKind::Bulk,
            course: 275.0,
            knots: 12.0,
            minutes: 12.0,
            miss: 0.0,
        },
    );
    scene.exercise(
        "Règle 15 : croisement par tribord",
        "Beau temps, route au nord. Un vraquier vient de tribord et son relèvement ne change pas.",
        "C'est à vous de manœuvrer. Venir largement sur tribord pour passer sur son arrière, et \
         éviter de lui couper la route sur l'avant. Règle 16 : de bonne heure et franchement.",
    )
}

fn from_port(model: ShipModel) -> Exercise {
    let mut scene = Scene::new(model, 200.0, EngineOrder::HalfAhead, 9.0);
    scene.meet(
        "Ferry",
        Meeting {
            kind: VesselKind::Ferry,
            course: 80.0,
            knots: 17.0,
            minutes: 13.0,
            miss: 0.0,
        },
    );
    scene.exercise(
        "Règle 17 : croisement par bâbord",
        "Beau temps, route au 200. Un ferry vient de bâbord, en route de collision.",
        "Vous êtes privilégié : garder le cap et la vitesse. Surveiller le ferry à l'ARPA, il \
         doit venir sur tribord et passer sur votre arrière. Rester prêt s'il ne fait rien.",
    )
}

fn silent_from_port(model: ShipModel) -> Exercise {
    let mut scene = Scene::new(model, 200.0, EngineOrder::HalfAhead, 16.0);
    let target = scene.meet(
        "Muet",
        Meeting {
            kind: VesselKind::Container,
            course: 95.0,
            knots: 15.0,
            minutes: 13.0,
            miss: 0.0,
        },
    );
    target.conduct = Conduct::Passive;
    scene.exercise(
        "Règle 17 : il ne manœuvre pas",
        "Beau temps, route au 200. Un porte-conteneurs vient de bâbord et ne répond pas à la VHF.",
        "Vous êtes privilégié, mais il ne s'écarte pas. Le signaler par au moins cinq sons brefs \
         et rapides, puis manœuvrer (règle 17 a ii). Ne pas venir sur bâbord : venir très largement \
         sur tribord, jusqu'à lui montrer votre arrière, ou casser l'erre.",
    )
}

fn overtaking(model: ShipModel) -> Exercise {
    let mut scene = Scene::new(model, 70.0, EngineOrder::FullAhead, 11.0);
    scene.meet(
        "Lent",
        Meeting {
            kind: VesselKind::Tug,
            course: 8.0,
            knots: 6.0,
            minutes: 15.0,
            miss: 0.0,
        },
    );
    scene.meet(
        "Opposé",
        Meeting {
            kind: VesselKind::Bulk,
            course: 180.0,
            knots: 13.0,
            minutes: 17.0,
            miss: 1.4,
        },
    );
    scene.exercise(
        "Règle 13 : rattraper un navire",
        "Beau temps, en avant toute au 070. Un remorqueur lent est devant vous, et un vraquier \
         arrive en sens inverse sur votre bâbord.",
        "Le navire qui rattrape s'écarte, quel que soit le côté. Ici le vraquier gêne à bâbord : \
         passer sur tribord du remorqueur, à un mille si possible, et ne revenir en route qu'une \
         fois paré et clair.",
    )
}

fn overtaken(model: ShipModel) -> Exercise {
    let mut scene = Scene::new(model, 320.0, EngineOrder::SlowAhead, 15.0);
    scene.meet(
        "Rapide",
        Meeting {
            kind: VesselKind::Ferry,
            course: -12.0,
            knots: 21.0,
            minutes: 14.0,
            miss: 0.0,
        },
    );
    scene.meet(
        "Traversier",
        Meeting {
            kind: VesselKind::Tanker,
            course: 265.0,
            knots: 11.0,
            minutes: 17.0,
            miss: 0.0,
        },
    );
    scene.exercise(
        "Règle 13 : être rattrapé",
        "Beau temps, avant lente au 320. Un ferry rapide remonte par l'arrière tribord, et un \
         pétrolier vient de tribord.",
        "Le ferry vous rattrape : c'est à lui de s'écarter. Le pétrolier, lui, est privilégié \
         (règle 15). Attendre que le ferry soit passé, ou réduire, plutôt que de venir devant lui.",
    )
}

fn fishing_and_sailing(model: ShipModel) -> Exercise {
    let mut scene = Scene::new(model, 110.0, EngineOrder::HalfAhead, 13.0);
    scene.meet(
        "Pêcheur",
        Meeting {
            kind: VesselKind::Fishing,
            course: 80.0,
            knots: 4.0,
            minutes: 12.0,
            miss: 0.0,
        },
    );
    scene.meet(
        "Voilier",
        Meeting {
            kind: VesselKind::Sailing,
            course: 60.0,
            knots: 6.0,
            minutes: 20.0,
            miss: 0.2,
        },
    );
    scene.exercise(
        "Règle 18 : pêcheur et voilier",
        "Beau temps, route au 110. Un chalutier en pêche et un voilier viennent de bâbord. Leurs \
         échos sont faibles : régler le radar.",
        "Venir de bâbord ne les rend pas moins prioritaires : un navire au moteur s'écarte d'un \
         navire en pêche et d'un voilier. Passer sur leur arrière, ou largement sur tribord.",
    )
}

fn lights(model: ShipModel) -> Exercise {
    let mut scene = Scene::new(model, 0.0, EngineOrder::HalfAhead, 23.0);
    let kinds = [
        (
            "Sans gouverne",
            Condition::NotUnderCommand,
            Meeting {
                kind: VesselKind::Bulk,
                course: 100.0,
                knots: 1.0,
                minutes: 13.0,
                miss: 0.0,
            },
        ),
        (
            "Câblier",
            Condition::RestrictedManoeuvrability,
            Meeting {
                kind: VesselKind::Tug,
                course: 250.0,
                knots: 3.0,
                minutes: 15.0,
                miss: -1.8,
            },
        ),
        (
            "Remorqueur",
            Condition::Towing { long: true },
            Meeting {
                kind: VesselKind::Tug,
                course: 95.0,
                knots: 7.0,
                minutes: 22.0,
                miss: 0.0,
            },
        ),
    ];
    for (name, condition, meeting) in kinds {
        scene.meet(name, meeting).set_condition(condition);
    }
    scene.exercise(
        "Règle 18 de nuit : reconnaître les feux",
        "Nuit claire, route au nord. Trois navires devant : dire ce que fait chacun d'après ses \
         feux, aux jumelles, puis manœuvrer.",
        "Droit devant, deux feux rouges superposés : navire non maître de sa manœuvre. Sur tribord, \
         rouge, blanc, rouge : capacité de manœuvre restreinte. Vous devez vous écarter des deux. \
         À bâbord, trois feux de tête de mât superposés : remorque de plus de 200 m, qui reste un \
         navire au moteur. Entre 30° et 60° sur tribord, vous iriez vers le câblier : venir de 30° sur bâbord, ou très largement sur tribord.",
    )
}

fn fog(model: ShipModel) -> Exercise {
    let mut scene = Scene::new(model, 0.0, EngineOrder::HalfAhead, 7.5);
    scene.world.environment.visibility = 0.4 * NM;
    scene.world.environment.clouds = 0.8;
    scene.world.environment.wind_speed = 4.0 * KNOT;
    for (name, kind, course, knots, minutes, miss) in [
        ("Écho 1", VesselKind::Container, 170.0, 12.0, 12.0, 0.1),
        ("Écho 2", VesselKind::Bulk, 85.0, 10.0, 14.0, 0.0),
        ("Écho 3", VesselKind::Container, 350.0, 19.0, 20.0, 0.6),
    ] {
        let meeting = Meeting {
            kind,
            course,
            knots,
            minutes,
            miss,
        };
        scene.meet(name, meeting);
    }
    scene.exercise(
        "Règle 19 : dans la brume",
        "Visibilité 0,4 mille, route au nord. Trois échos au radar, aucun navire en vue. \
         Commencer par les signaux de brume et la vitesse de sécurité.",
        "Sans se voir, personne n'est privilégié. Éviter de venir sur bâbord pour un navire sur \
         l'avant du travers : venir largement sur tribord, tôt, ou réduire. Si un signal de brume \
         est entendu devant, réduire au minimum pour gouverner. Un son prolongé toutes les deux \
         minutes au plus.",
    )
}

/// Ships crossing in all directions; only some of them are dangerous.
const TRAFFIC: [(&str, VesselKind, f64, f64, f64, f64); 10] = [
    ("Alpha", VesselKind::Container, 268.0, 17.0, 11.0, 0.0),
    ("Bravo", VesselKind::Tanker, 176.0, 12.0, 16.0, 0.9),
    ("Charlie", VesselKind::Bulk, 85.0, 12.0, 17.0, 0.1),
    ("Delta", VesselKind::Ferry, 280.0, 20.0, 24.0, 0.3),
    ("Echo", VesselKind::Fishing, 120.0, 3.0, 20.0, 1.5),
    ("Foxtrot", VesselKind::Bulk, 355.0, 9.0, 40.0, -1.6),
    ("Golf", VesselKind::Tanker, 190.0, 13.0, 21.0, -2.6),
    ("Hotel", VesselKind::Tug, 60.0, 7.0, 30.0, -1.2),
    ("India", VesselKind::Sailing, 300.0, 6.0, 28.0, 2.2),
    ("Juliett", VesselKind::Container, 92.0, 16.0, 27.0, 2.4),
];

fn traffic(model: ShipModel, hour: f64) -> Scene {
    let mut scene = Scene::new(model, 45.0, EngineOrder::HalfAhead, hour);
    for (name, kind, course, knots, minutes, miss) in TRAFFIC {
        let meeting = Meeting {
            kind,
            course,
            knots,
            minutes,
            miss,
        };
        scene.meet(name, meeting);
    }
    scene
}

const TRAFFIC_ANSWER: &str = "Alpha, de tribord, est le premier danger : règle 15. Venir sur \
    tribord ou réduire, en vérifiant d'abord la manœuvre avec TRIAL pour ne pas créer une autre \
    situation rapprochée (règle 8 c). Charlie, de bâbord, doit s'écarter de vous.";

fn dense_traffic(model: ShipModel) -> Exercise {
    traffic(model, 15.0).exercise(
        "Trafic dense",
        "Dix navires autour de vous, route au 045. Trouver les plus dangereux à l'ARPA avant de \
         manœuvrer.",
        TRAFFIC_ANSWER,
    )
}

fn dense_traffic_at_night(model: ShipModel) -> Exercise {
    let mut scene = traffic(model, 2.0);
    scene.world.environment.visibility = 5.0 * NM;
    scene.world.environment.clouds = 0.6;
    scene.world.showers.push(Shower {
        position: Vec2::new(1.5 * NM, 4.5 * NM),
        radius: 1.2 * NM,
        rate: 15.0,
    });
    scene.exercise(
        "Trafic dense de nuit, averse",
        "Le même trafic à deux heures du matin, avec une visibilité de 5 milles et une averse \
         devant qui cache des échos.",
        TRAFFIC_ANSWER,
    )
}

/// An exercise nobody knows in advance: three to five ships, most of them on
/// a collision course.
pub fn surprise(model: ShipModel, seed: u64) -> Exercise {
    let mut state = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1;
    // Uniform number between two limits.
    let mut pick = |from: f64, to: f64| {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        from + (to - from) * (state >> 11) as f64 / (1u64 << 53) as f64
    };
    let heading = (pick(0.0, 36.0) as u32 * 10) as f64;
    let hour = pick(0.0, 24.0);
    let mut scene = Scene::new(model, heading, EngineOrder::HalfAhead, hour);
    let in_fog = pick(0.0, 1.0) < 0.25;
    scene.world.environment.visibility = if in_fog { 0.5 } else { pick(6.0, 18.0) } * NM;
    scene.world.environment.wind_from = pick(0.0, std::f64::consts::TAU);
    scene.world.environment.wind_speed = pick(2.0, 22.0) * KNOT;

    let count = pick(3.0, 6.0) as usize;
    let mut tries = 0;
    while scene.world.targets.len() < count && tries < 100 {
        tries += 1;
        let number = scene.world.targets.len();
        let kind = VesselKind::ALL[pick(0.0, VesselKind::ALL.len() as f64) as usize];
        let knots = match kind {
            VesselKind::Container
            | VesselKind::Ferry
            | VesselKind::Gas
            | VesselKind::Cruise
            | VesselKind::CarCarrier => pick(13.0, 20.0),
            VesselKind::Bulk | VesselKind::Tanker | VesselKind::Vlcc => pick(9.0, 14.0),
            VesselKind::Coaster | VesselKind::Supply => pick(8.0, 12.0),
            VesselKind::Tug => pick(5.0, 9.0),
            VesselKind::Fishing => pick(3.0, 5.0),
            VesselKind::Sailing => pick(4.0, 7.0),
        };
        let meeting = Meeting {
            kind,
            course: pick(20.0, 340.0),
            knots,
            // One after the other rather than all together.
            minutes: 10.0 + 4.0 * number as f64 + pick(0.0, 4.0),
            miss: if number < 2 {
                pick(-0.2, 0.2)
            } else {
                pick(-1.5, 1.5)
            },
        };
        let name = format!("Navire {}", number + 1);
        let target = scene.meet(&name, meeting);
        if pick(0.0, 1.0) < 0.2 {
            target.conduct = Conduct::Passive;
        }
        if pick(0.0, 1.0) < 0.15 {
            target.ais = None;
        }
        if !has_room(&scene.world) {
            scene.world.targets.pop();
        }
    }
    scene.world.environment.clouds = pick(0.05, 1.0);
    let briefing = format!(
        "Situation tirée au hasard, route au {heading:03.0}, visibilité {}. Attention : certains \
         navires ne respectent pas les règles.",
        if in_fog { "très réduite" } else { "bonne" },
    );
    scene.exercise(
        "Exercice surprise",
        &briefing,
        "Pas de corrigé pour une situation inconnue : regarder le bilan. Un passage à moins d'un \
         mille mérite d'être rejoué.",
    )
}

/// Whether the latest ship starts far enough from own ship and the others.
fn has_room(world: &World) -> bool {
    let (last, others) = world.targets.split_last().expect("there is a ship");
    let far = |place: Vec2, miles: f64| (last.position() - place).length() > miles * NM;
    far(world.own.position(), 1.8) && others.iter().all(|o| far(o.position(), 1.0))
}

/// Open sea west of Brittany, with one target for each kind of encounter, a
/// fresh south-westerly breeze and a shower to port. The fisherman has switched
/// his transponder off.
/// Nothing but own ship on a chart, to make another exercise.
pub fn blank(area: Option<AreaKind>, model: ShipModel) -> Exercise {
    let mut world = match area {
        None => Scene::new(model, 0.0, EngineOrder::HalfAhead, 10.0).world,
        Some(AreaKind::DoverStrait) => strait::blank(model),
    };
    light_up(&mut world);
    Exercise {
        title: "Nouvel exercice".to_owned(),
        briefing: String::new(),
        answer: String::new(),
        world,
    }
}

pub fn open_sea(model: ShipModel) -> Exercise {
    let frame = LocalFrame::new(LatLon {
        lat: 48.0,
        lon: -8.0,
    });
    let own = OwnShip::new(model, Vec2::ZERO, 0.0, EngineOrder::HalfAhead);
    let mut world = World::new(frame, own);
    world.environment = Environment {
        wind_from: 240f64.to_radians(),
        wind_speed: 16.0 * KNOT,
        variation: -3f64.to_radians(),
        ..Environment::default()
    };
    world.showers = vec![Shower {
        position: Vec2::new(-4.5 * NM, 0.5 * NM),
        radius: 1.3 * NM,
        rate: 20.0,
    }];

    let heading = |degrees: f64| Plan::Heading(degrees.to_radians());
    let at = |east: f64, north: f64| Vec2::new(east * NM, north * NM);
    world.targets = vec![
        Target::new(
            "Opposé",
            VesselKind::Tanker,
            at(0.2, 9.0),
            heading(180.0),
            13.0 * KNOT,
        )
        .with_ais(Identity::imaginary(1)),
        Target::new(
            "Traversier",
            VesselKind::Bulk,
            at(5.0, 5.5),
            heading(270.0),
            12.0 * KNOT,
        )
        .with_ais(Identity::imaginary(2)),
        Target::new(
            "Rattrapé",
            VesselKind::Tug,
            at(-0.6, 3.0),
            heading(5.0),
            6.0 * KNOT,
        )
        .with_ais(Identity::imaginary(3)),
        Target::new(
            "Pêcheur",
            VesselKind::Fishing,
            at(-3.0, 4.0),
            Plan::Route(VecDeque::from([
                at(-1.5, 5.0),
                at(-3.0, 6.0),
                at(-4.0, 4.0),
            ])),
            4.0 * KNOT,
        ),
    ];
    Exercise {
        title: "Navigation libre au large".to_owned(),
        briefing:
            "Au large de la Bretagne, brise de sud-ouest et averse par bâbord. Quatre navires \
                   aux environs, sans consigne particulière : de quoi prendre le navire en main."
                .to_owned(),
        answer: "Le traversier vient de tribord : règle 15. Le remorqueur devant est rattrapé : \
                 règle 13. Le pêcheur, à bâbord, est prioritaire : règle 18."
            .to_owned(),
        world,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sim::SteeringMode;

    /// Closest any ship comes, in nautical miles, after a change of heading in
    /// degrees and of engine order two minutes after the start.
    fn play(mut world: World, turn: f64, engine: Option<EngineOrder>) -> f64 {
        let course = world.own.heading();
        world.advance(20.0);
        while world.time() < 2100.0 {
            if world.time() >= 120.0 {
                world.own.engine = engine.unwrap_or(world.own.engine);
                // Back on course once everything has passed.
                let back = world.time() > 1500.0;
                let turn = if back { 0.0 } else { turn.to_radians() };
                let heading = course + turn;
                world.own.steering = SteeringMode::Autopilot { heading };
            }
            world.advance(20.0);
        }
        if world.aground().is_some() {
            return 0.0;
        }
        let closest = |t: &Target| t.closest().expect("time has passed").0 / NM;
        world
            .targets
            .iter()
            .map(closest)
            .fold(f64::INFINITY, f64::min)
    }

    /// Best of the manoeuvres tried, and how close the ships come.
    fn best(world: &World) -> (f64, f64, Option<EngineOrder>) {
        let mut best = (0.0, 0.0, None);
        for turn in [0.0, 30.0, 45.0, 60.0, 80.0, 100.0, -30.0] {
            for engine in [None, Some(EngineOrder::DeadSlowAhead)] {
                let miss = play(world.clone(), turn, engine);
                if miss > best.0 {
                    best = (miss, turn, engine);
                }
            }
        }
        best
    }

    #[test]
    fn every_exercise_is_dangerous_at_once_but_can_be_solved() {
        let exercises = &READY[..READY.len() - 3];
        std::thread::scope(|scope| {
            let halves = exercises.chunks(exercises.len().div_ceil(2));
            let shares = halves.flat_map(|half| ShipModel::ALL.map(|model| (model, half)));
            for (model, exercises) in shares {
                scope.spawn(move || {
                    for ready in exercises {
                        let exercise = ready(model);
                        let title = &exercise.title;
                        let world = &exercise.world;
                        let danger = world
                            .targets
                            .iter()
                            .map(|t| (world.approach(t), t))
                            .filter(|(a, _)| a.cpa < 0.3 * NM && a.tcpa < 15.5 * 60.0)
                            .count();
                        assert!(danger > 0, "{model:?}, {title}");
                        for t in &world.targets {
                            let range = (t.position() - world.own.position()).length() / NM;
                            assert!(range > 1.2, "{model:?}, {title}: {} at {range}", t.name);
                        }
                        let (miss, turn, engine) = best(world);
                        assert!(miss > 0.5, "{model:?}, {title}: {miss}, {turn}, {engine:?}");
                    }
                });
            }
        });
    }

    #[test]
    fn standing_on_is_enough_when_the_other_gives_way() {
        for model in ShipModel::ALL {
            let miss = play(from_port(model).world, 0.0, None);
            assert!(miss > 0.6, "{model:?}: {miss}");
            let miss = play(silent_from_port(model).world, 0.0, None);
            assert!(miss < 0.3, "{model:?}: {miss}");
        }
    }

    #[test]
    fn surprises_differ_and_start_with_some_room() {
        let mut situations = Vec::new();
        for seed in 0..300 {
            let exercise = surprise(ShipModel::Container, seed);
            let targets = &exercise.world.targets;
            assert!((3..=5).contains(&targets.len()), "seed {seed}");
            let soon = targets
                .iter()
                .map(|t| exercise.world.approach(t))
                .any(|a| a.cpa < 0.3 * NM && a.tcpa < 15.0 * 60.0);
            assert!(soon, "seed {seed}");
            situations.push(super::super::file::write(&exercise));
        }
        situations.sort();
        situations.dedup();
        assert_eq!(situations.len(), 300);
    }
}
