//! Measures how long the radar takes to compute its picture.
//!
//! `cargo run --release -p radar --example sweep_cost`

use std::time::Instant;

use radar::Scanner;
use sim::ais::Identity;
use sim::geo::{KNOT, LatLon, LocalFrame, NM};
use sim::{EngineOrder, OwnShip, Plan, ShipModel, Shower, Target, Vec2, VesselKind, World};

fn main() {
    let frame = LocalFrame::new(LatLon {
        lat: 48.0,
        lon: -8.0,
    });
    let own = OwnShip::new(
        ShipModel::Container,
        Vec2::ZERO,
        0.0,
        EngineOrder::FullAhead,
    );
    let mut world = World::new(frame, own);
    world.environment.wind_speed = 25.0 * KNOT;
    world.targets = (0..40)
        .map(|i: u32| {
            let place = Vec2::from_bearing(f64::from(i) * 0.7, (1.0 + f64::from(i) * 0.25) * NM);
            let plan = Plan::Heading(f64::from(i));
            Target::new("T", VesselKind::Container, place, plan, 10.0 * KNOT)
                .with_ais(Identity::imaginary(i))
        })
        .collect();
    world.showers = vec![Shower {
        position: Vec2::new(3.0 * NM, 3.0 * NM),
        radius: 2.0 * NM,
        rate: 20.0,
    }];

    let mut scanner = Scanner::default();
    scanner.settings.transmitting = true;
    scanner.update(&world);
    // Moving a control while paused paints the whole picture again.
    let mut whole: Vec<f64> = (0..100)
        .map(|i| {
            scanner.settings.set_gain(0.5 + f64::from(i) * 0.0001);
            let start = Instant::now();
            scanner.update(&world);
            1000.0 * start.elapsed().as_secs_f64()
        })
        .collect();
    whole.sort_by(f64::total_cmp);
    println!(
        "whole picture: median {:.1} ms, 95 % under {:.1} ms",
        whole[50], whole[95]
    );

    let places: Vec<Vec2> = world.targets.iter().map(Target::position).collect();
    let acquired = places
        .iter()
        .filter(|&&place| scanner.acquire(place, 300.0).is_ok())
        .count();
    for zone in &mut scanner.zones {
        zone.on = true;
    }
    println!("targets followed: {acquired}");

    let (mut worst, start, seconds) = (0.0f64, Instant::now(), 60.0);
    while world.time() < seconds {
        world.advance(0.1);
        let step = Instant::now();
        scanner.update(&world);
        worst = worst.max(step.elapsed().as_secs_f64());
    }
    let share = start.elapsed().as_secs_f64() / seconds;
    println!("worst step: {:.2} ms", 1000.0 * worst);
    println!("share of one core at normal speed: {:.2} %", 100.0 * share);
}
