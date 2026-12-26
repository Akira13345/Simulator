//! Sounds of the bridge, made by the program itself.

mod output;
mod ships;
mod synth;

use std::time::{Duration, Instant};

use sim::whistle::SoundSignal;
use sim::{EngineOrder, World};

use crate::conning::{Playing, relative_wind};
use crate::outside::{Camera, Place};
use output::send;
use ships::Ships;
use synth::{Ambience, Command, Source, Voice};

pub use output::{Output, start};
pub use synth::Note;

/// The sounds are not good enough yet: the application stays silent, and
/// hides the volume, until this is true.
pub const ENABLED: bool = false;
/// Long and short blasts, in seconds (rule 32).
const LONG: Note = Note::Whistle(5.0);
const SHORT: Note = Note::Whistle(1.0);
/// Time between two calls of an alarm nobody has acknowledged.
const REMINDER: Duration = Duration::from_secs(8);
/// Same for the alarms given to the crew, which last longer.
const CALL_PERIOD: Duration = Duration::from_secs(25);

/// Notes of a signal.
pub fn notes(signal: SoundSignal) -> Vec<Note> {
    let rapid = |note: Note| vec![note; (5.0 / note.seconds()) as usize];
    let anchored = |gong: bool| {
        let mut notes = rapid(Note::Bell);
        if gong {
            notes.extend(rapid(Note::Gong));
        }
        notes
    };
    match signal {
        SoundSignal::Blasts { long, short } => {
            // About two seconds after a long blast, one after a short one.
            let mut notes = [LONG, Note::Silence(2.0)].repeat(long);
            // Many short blasts mean a doubt, and follow each other quickly.
            let pause = if short >= 5 { 0.4 } else { 1.0 };
            notes.extend([SHORT, Note::Silence(pause)].repeat(short));
            notes
        }
        SoundSignal::Bell { gong } => anchored(gong),
        // Three strokes before and after the bell.
        SoundSignal::Aground { gong } => {
            let strokes = [Note::Bell, Note::Silence(0.7)].repeat(3);
            let mut notes = strokes.clone();
            notes.extend(rapid(Note::Bell));
            notes.extend(&strokes);
            if gong {
                notes.extend(rapid(Note::Gong));
            }
            notes
        }
    }
}

/// Whistle, bell and gong of own ship. Only one signal at a time.
#[derive(Debug, Default)]
pub struct Horn {
    end: Option<Instant>,
}

impl Horn {
    pub fn is_busy(&self) -> bool {
        self.end.is_some_and(|end| Instant::now() < end)
    }

    /// Plays notes, instead of what was heard. `pitch` is in hertz.
    pub fn play(&mut self, notes: &[Note], pitch: f64) {
        let voice = Voice::near(notes.to_vec(), pitch, 0.5);
        self.end = Some(Instant::now() + Duration::from_secs_f64(voice.seconds()));
        send(Command::Play(Source::Own, voice));
    }

    pub fn stop(&mut self) {
        self.end = None;
        send(Command::Stop(Source::Own));
    }
}

/// Buzzer of an instrument, which insists until someone answers.
#[derive(Debug, Default, Clone)]
pub struct Buzzer {
    last: Option<Instant>,
}

/// What an alarm sounds like.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Alarm {
    Ship,
    Radar,
    /// Seven short rings or more, then a long one.
    Abandon,
    Fire,
    ManOverboard,
}

impl Alarm {
    fn sound(self) -> (Source, Duration, Voice) {
        let beeps =
            |tone, seconds, count| [Note::Beep(tone, seconds), Note::Silence(0.09)].repeat(count);
        let rings = |seconds, count| [Note::Ring(seconds), Note::Silence(0.6)].repeat(count);
        let (source, period, notes, gain) = match self {
            Self::Ship => (Source::ShipAlarm, REMINDER, beeps(880.0, 0.16, 3), 0.22),
            Self::Radar => (Source::RadarAlarm, REMINDER, beeps(2100.0, 0.07, 2), 0.16),
            Self::Abandon => {
                let mut notes = rings(1.0, 7);
                notes.push(Note::Ring(5.0));
                (Source::Call, CALL_PERIOD, notes, 0.4)
            }
            Self::Fire => (Source::Call, CALL_PERIOD, rings(10.0, 1), 0.4),
            Self::ManOverboard => (Source::Call, CALL_PERIOD, rings(3.0, 3), 0.4),
        };
        (source, period, Voice::near(notes, 0.0, gain))
    }
}

impl Buzzer {
    /// Sounds while `alarm` is there, at once when it `is_new`.
    pub fn update(&mut self, alarm: Option<Alarm>, is_new: bool) {
        let Some(alarm) = alarm else {
            self.last = None;
            return;
        };
        let (source, period, voice) = alarm.sound();
        if is_new || self.last.is_none_or(|last| last.elapsed() >= period) {
            self.last = Some(Instant::now());
            send(Command::Play(source, voice));
        }
    }

    /// Cuts the alarm given to the crew.
    pub fn stop_call(&mut self) {
        self.last = None;
        send(Command::Stop(Source::Call));
    }
}

/// Ears of the person on the bridge.
#[derive(Debug, Clone, Copy)]
pub struct Listener {
    /// True direction of the eyes.
    pub facing: f64,
    /// Whether they stand on a wing of the bridge.
    pub outside: bool,
}

/// Surroundings of the bridge, and what the user wants to hear.
#[derive(Debug)]
pub struct Sounds {
    /// From 0 to 1.
    pub volume: f64,
    pub muted: bool,
    ships: Ships,
    /// Last order given to the engine, to hear the telegraph.
    order: Option<EngineOrder>,
    /// Accidents already heard: a collision, and a stranding.
    accidents: [bool; 2],
}

impl Default for Sounds {
    fn default() -> Self {
        Self {
            volume: 0.7,
            muted: false,
            ships: Ships::default(),
            order: None,
            accidents: [false; 2],
        }
    }
}

/// Rain falling on own ship, in millimetres per hour.
fn rain(world: &World) -> f64 {
    let here = world.own.position();
    let showers = world.showers.iter().map(|shower| {
        let part = (shower.position - here).length() / shower.radius;
        shower.rate * (1.0 - part * part).max(0.0)
    });
    showers.sum()
}

fn ambience(world: &World, listener: Listener, playing: Playing) -> Ambience {
    let own = &world.own;
    let turns = own.rpm().abs() / own.particulars().full_rpm;
    Ambience {
        rpm: own.rpm(),
        power: turns.min(1.2),
        thruster: if own.has_thruster() {
            own.thruster.abs().min(1.0)
        } else {
            0.0
        },
        wind: relative_wind(world).1,
        waves: world.environment.wave_height(),
        speed: own.speed_through_water(),
        rain: rain(world),
        outside: f64::from(u8::from(listener.outside)),
        running: f64::from(u8::from(!playing.paused)),
    }
}

impl Sounds {
    /// Forgets what belonged to the previous exercise.
    pub fn restart(&mut self) {
        *self = Self {
            volume: self.volume,
            muted: self.muted,
            ..Self::default()
        };
        send(Command::Restart);
    }

    pub fn update(&mut self, world: &World, camera: &Camera, playing: Playing) {
        // The ear is not as sensitive as the slider suggests.
        let volume = if self.muted { 0.0 } else { self.volume.powi(2) };
        send(Command::Volume(1.6 * volume));
        let listener = Listener {
            facing: world.own.heading() + camera.yaw(),
            outside: camera.place != Place::Centre,
        };
        send(Command::Ambience(ambience(world, listener, playing)));

        let order = world.own.engine;
        if self.order.replace(order).is_some_and(|last| last != order) {
            let bell = Voice::near(vec![Note::Bell; 2], 0.0, 0.2);
            send(Command::Play(Source::Telegraph, bell));
        }
        let accidents = [world.collision().is_some(), world.aground().is_some()];
        for (i, note) in [Note::Crash, Note::Scrape].into_iter().enumerate() {
            if accidents[i] && !self.accidents[i] {
                let voice = Voice::near(vec![note], 0.0, 0.7);
                send(Command::Play(Source::Accident, voice));
            }
        }
        self.accidents = accidents;
        if !playing.paused {
            for (ship, voice) in self.ships.listen(world, listener) {
                send(Command::Play(Source::Ship(ship), voice));
            }
        }
    }
}
