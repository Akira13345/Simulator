//! Random use of the screens, to find crashes nobody thought of.

use std::panic::{AssertUnwindSafe, catch_unwind};

use eframe::egui::{
    Event, Key, Modifiers, MouseWheelSource, MouseWheelUnit, PointerButton, Pos2, TouchPhase, pos2,
    vec2,
};

use sim::ShipModel;

use crate::exercise::library::READY;
use crate::simulator::{Screen, Simulator};
use crate::testing::harness;

/// Small generator, so that a failure can be played again from its seed.
struct Dice(u64);

impl Dice {
    fn below(&mut self, limit: u64) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0 % limit
    }

    fn place(&mut self) -> Pos2 {
        let x = match self.below(4) {
            0 => 145 + self.below(200),
            1 | 2 => 800 + self.below(360),
            _ => self.below(1280),
        };
        pos2(x as f32, self.below(800) as f32)
    }
}

const KEYS: [Key; 12] = [
    Key::Enter,
    Key::Escape,
    Key::Backspace,
    Key::ArrowLeft,
    Key::ArrowRight,
    Key::ArrowUp,
    Key::ArrowDown,
    Key::Space,
    Key::A,
    Key::X,
    Key::D,
    Key::S,
];

fn play(seed: u64, steps: usize, log: &mut Vec<String>) {
    let mut dice = Dice(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
    // The keys mostly stay on one screen.
    let (screen, own_keys) = match seed % 6 {
        0 => (Screen::Outside, [Key::V, Key::J]),
        1 => (Screen::Radar, [Key::R, Key::R]),
        2 => (Screen::Conning, [Key::C, Key::C]),
        3 => (Screen::Instructor, [Key::I, Key::I]),
        4 => (Screen::Chart, [Key::E, Key::E]),
        _ => (Screen::Bridge, [Key::B, Key::J]),
    };
    let keys = [&KEYS[..], &own_keys].concat();
    let exercise =
        READY[seed as usize % READY.len()](ShipModel::ALL[seed as usize % ShipModel::ALL.len()]);
    let mut h = harness(Simulator {
        screen,
        world: exercise.world.clone(),
        exercise,
        ..Simulator::default()
    });
    h.state_mut().radar.settings.transmitting = seed % 7 != 0;
    if seed.is_multiple_of(2) {
        h.state_mut().ecdis.edit_route();
    }
    h.step();
    let button = |at, button, pressed| Event::PointerButton {
        pos: at,
        button,
        pressed,
        modifiers: Modifiers::NONE,
    };
    for step in 0..steps {
        let at = dice.place();
        let action = dice.below(12);
        log.push(format!("{step}: action {action} at {at:?}"));
        match action {
            0..=6 => {
                let which = if action < 4 {
                    PointerButton::Primary
                } else {
                    PointerButton::Secondary
                };
                h.event(Event::PointerMoved(at));
                h.step();
                h.event(button(at, which, true));
                h.step();
                h.event(button(at, which, false));
            }
            7 => {
                h.event(Event::PointerMoved(at));
                h.step();
                h.event(button(at, PointerButton::Primary, true));
                for _ in 0..3 {
                    h.step();
                    h.event(Event::PointerMoved(dice.place()));
                }
                h.step();
                h.event(button(at, PointerButton::Primary, false));
            }
            8 => {
                let text = ["1", "9", "0", ".", ","][dice.below(5) as usize];
                h.event(Event::Text(text.to_owned()));
            }
            9 => h.key_press(keys[dice.below(keys.len() as u64) as usize]),
            10 => h.event(Event::MouseWheel {
                unit: MouseWheelUnit::Point,
                delta: vec2(0.0, dice.below(400) as f32 - 200.0),
                phase: TouchPhase::Move,
                source: MouseWheelSource::Unknown,
                modifiers: Modifiers::NONE,
            }),
            _ => {
                let size = vec2(
                    960.0 + dice.below(900) as f32,
                    640.0 + dice.below(500) as f32,
                );
                h.set_size(size);
            }
        }
        h.step();
        let elapsed = dice.below(250) as f64 / 1000.0;
        h.state_mut().advance(elapsed);
        h.step();
        if step % 40 == 0 {
            h.render().expect("the screen can be drawn");
        }
    }
}

/// `MONKEY_FIRST`, `MONKEY_SEEDS` and `MONKEY_STEPS` play other or longer games.
#[test]
fn random_use_never_crashes() {
    let number = |name: &str, usual| {
        std::env::var(name)
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(usual)
    };
    let seeds = number("MONKEY_SEEDS", 3u64);
    let steps = number("MONKEY_STEPS", 300u64) as usize;
    let first = number("MONKEY_FIRST", 1u64);
    let mut failed = Vec::new();
    for seed in first..first + seeds {
        let mut log = Vec::new();
        if catch_unwind(AssertUnwindSafe(|| play(seed, steps, &mut log))).is_err() {
            let last = log.len().saturating_sub(4);
            eprintln!("seed {seed}: {:#?}", &log[last..]);
            failed.push(seed);
        }
    }
    assert!(failed.is_empty(), "crashes with seeds {failed:?}");
}
