//! Makes the sounds, sample after sample. Nothing here knows about the
//! loudspeakers or the exercise.

use std::f64::consts::TAU;

/// Time taken by a sound to fade when it is cut short, in seconds.
const RELEASE: f64 = 0.12;
/// The engine and the weather change this slowly, in seconds.
const INERTIA: f64 = 0.4;
/// Without news for this long, the exercise has stopped: the windows are
/// hidden and nothing moves any more.
const PATIENCE: f64 = 1.0;
/// Samples between two updates of what changes slowly.
const BLOCK: usize = 64;
/// Cylinders of the main engine.
const CYLINDERS: f64 = 8.0;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Note {
    /// Whistle of a ship, for some seconds.
    Whistle(f64),
    /// One stroke of the bell or of the gong.
    Bell,
    Gong,
    /// Pure tone of an instrument: hertz, then seconds.
    Beep(f64, f64),
    /// Electric bell, for some seconds.
    Ring(f64),
    /// Two hulls meeting, and a hull on the ground.
    Crash,
    Scrape,
    Silence(f64),
}

impl Note {
    pub fn seconds(self) -> f64 {
        match self {
            Self::Whistle(s) | Self::Beep(_, s) | Self::Ring(s) | Self::Silence(s) => s,
            Self::Bell => 0.5,
            Self::Gong => 1.0,
            Self::Crash => 3.0,
            Self::Scrape => 5.0,
        }
    }
}

/// Where a sound comes from. A new one replaces the last from the same place.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Source {
    /// Whistle, bell and gong of own ship.
    Own,
    Telegraph,
    ShipAlarm,
    RadarAlarm,
    /// Alarms given to the whole crew.
    Call,
    Accident,
    /// Other ship, by her place in the list.
    Ship(usize),
}

impl Source {
    /// Whether it belongs to the exercise, and waits when it is paused.
    fn waits(self) -> bool {
        matches!(self, Self::Ship(_))
    }
}

/// Notes to play, and how they reach the ears.
#[derive(Debug, Clone, PartialEq)]
pub struct Voice {
    pub notes: Vec<Note>,
    /// Frequency of the whistle, in hertz.
    pub pitch: f64,
    /// Loudness in each ear.
    pub gains: [f64; 2],
    /// Frequency above which the air has swallowed the sound, in hertz.
    pub cutoff: f64,
    /// Seconds before it starts.
    pub delay: f64,
}

impl Voice {
    /// Sound made on board.
    pub fn near(notes: Vec<Note>, pitch: f64, gain: f64) -> Self {
        Self {
            notes,
            pitch,
            gains: [gain; 2],
            cutoff: 12_000.0,
            delay: 0.0,
        }
    }

    pub fn seconds(&self) -> f64 {
        self.delay + self.notes.iter().map(|note| note.seconds()).sum::<f64>()
    }
}

/// What is heard all the time on the bridge.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Ambience {
    /// Revolutions of the engine per minute, and part of its full power.
    pub rpm: f64,
    pub power: f64,
    /// Part of the full power of the bow thruster.
    pub thruster: f64,
    /// Wind felt on board, in metres per second.
    pub wind: f64,
    /// Height of the waves, in metres.
    pub waves: f64,
    /// Speed through the water, in metres per second.
    pub speed: f64,
    /// Rain, in millimetres per hour.
    pub rain: f64,
    /// 0 behind the windows of the bridge, 1 on the wings.
    pub outside: f64,
    /// 0 when the exercise is paused.
    pub running: f64,
}

impl Ambience {
    /// Goes part of the way towards another one.
    fn follow(&mut self, to: &Self, part: f64) {
        for (now, to) in [
            (&mut self.rpm, to.rpm),
            (&mut self.power, to.power),
            (&mut self.thruster, to.thruster),
            (&mut self.wind, to.wind),
            (&mut self.waves, to.waves),
            (&mut self.speed, to.speed),
            (&mut self.rain, to.rain),
            (&mut self.outside, to.outside),
            (&mut self.running, to.running),
        ] {
            *now += (to - *now) * part;
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Command {
    Play(Source, Voice),
    Stop(Source),
    /// Ends the sounds of the exercise, which starts again.
    Restart,
    Ambience(Ambience),
    /// From 0 to 1.
    Volume(f64),
}

/// White noise between -1 and 1.
#[derive(Debug)]
struct Noise(u32);

impl Noise {
    fn next(&mut self) -> f64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        f64::from(self.0 as i32) / f64::from(i32::MAX)
    }
}

/// Keeps what is under a frequency.
#[derive(Debug, Default, Clone, Copy)]
struct LowPass(f64);

impl LowPass {
    fn pass(&mut self, input: f64, part: f64) -> f64 {
        self.0 += (input - self.0) * part;
        self.0
    }
}

/// Keeps what is around a frequency.
#[derive(Debug, Default, Clone, Copy)]
struct Band {
    low: f64,
    band: f64,
}

impl Band {
    /// `tuning` comes from [`tuning`]; `width` goes from 0, narrow, to 1.
    fn pass(&mut self, input: f64, tuning: f64, width: f64) -> f64 {
        self.low += tuning * self.band;
        let high = input - self.low - width * self.band;
        self.band += tuning * high;
        self.band * width
    }
}

fn tuning(frequency: f64, rate: f64) -> f64 {
    2.0 * (TAU * frequency / rate / 2.0).sin()
}

/// Part of the way done at each sample by a low-pass filter.
fn smoothing(frequency: f64, rate: f64) -> f64 {
    1.0 - (-TAU * frequency / rate).exp()
}

/// Voice being played.
struct Playing {
    source: Source,
    voice: Voice,
    note: usize,
    /// Seconds since the start of the note.
    time: f64,
    /// Goes down to 0 once the sound is cut.
    release: Option<f64>,
    air: LowPass,
    noise: Noise,
    body: LowPass,
}

/// Partial tones that ring and fade, for metal struck once.
fn ring(tones: [(f64, f64); 4], t: f64) -> f64 {
    tones
        .iter()
        .map(|(tone, part)| part * (TAU * tone * t).sin() * (-3.0 * t * tone / 500.0).exp())
        .sum()
}

impl Playing {
    fn new(source: Source, voice: Voice) -> Self {
        Self {
            source,
            voice,
            note: 0,
            time: 0.0,
            release: None,
            air: LowPass::default(),
            noise: Noise(0x9E37_79B9),
            body: LowPass::default(),
        }
    }

    /// Next sample, or `None` at the end.
    fn next(&mut self, step: f64) -> Option<f64> {
        if let Some(left) = &mut self.release {
            *left -= step / RELEASE;
            if *left <= 0.0 {
                return None;
            }
        }
        if self.voice.delay > 0.0 {
            self.voice.delay -= step;
            return Some(0.0);
        }
        let note = loop {
            let note = *self.voice.notes.get(self.note)?;
            if self.time < note.seconds() {
                break note;
            }
            self.time -= note.seconds();
            self.note += 1;
        };
        let t = self.time;
        self.time += step;
        let level = self.level(note, t, step) * self.release.unwrap_or(1.0);
        Some(self.air.pass(level, smoothing_of(self.voice.cutoff, step)))
    }

    fn level(&mut self, note: Note, t: f64, step: f64) -> f64 {
        let left = note.seconds() - t;
        // Without this the loudspeakers click at both ends.
        let edges = (t / 0.004).min(left / 0.02).clamp(0.0, 1.0);
        match note {
            Note::Silence(_) => 0.0,
            Note::Whistle(_) => {
                let swell = (t / 0.15).min(left / 0.25).clamp(0.0, 1.0);
                // Air makes the tone waver a little.
                let phase = TAU * self.voice.pitch * t + 0.4 * (TAU * 5.0 * t).sin();
                let tones: f64 = (1..=9)
                    .map(f64::from)
                    .map(|n| (n * phase).sin() / n.powf(0.9))
                    .sum();
                0.32 * swell * tones
            }
            Note::Bell => {
                let tones = [(740.0, 0.4), (1110.0, 0.25), (1776.0, 0.2), (2600.0, 0.1)];
                edges * ring(tones, t)
            }
            Note::Gong => {
                let tones = [(174.0, 0.4), (261.0, 0.25), (413.0, 0.2), (690.0, 0.1)];
                edges * ring(tones, t)
            }
            Note::Beep(tone, _) => {
                let phase = TAU * tone * t;
                edges * 0.6 * (phase.sin() + 0.25 * (3.0 * phase).sin())
            }
            Note::Ring(_) => {
                // The clapper strikes many times per second.
                let stroke = (t * 14.0).fract() / 14.0;
                let tones = [(1050.0, 0.4), (1630.0, 0.3), (2380.0, 0.2), (3100.0, 0.1)];
                edges * ring(tones, stroke)
            }
            Note::Crash => {
                let rumble = self.body.pass(self.noise.next(), smoothing_of(500.0, step));
                let tones = [(92.0, 0.5), (147.0, 0.3), (231.0, 0.3), (388.0, 0.2)];
                edges * (3.5 * rumble * (-1.6 * t).exp() + ring(tones, t / 3.0))
            }
            Note::Scrape => {
                let grind = self.body.pass(self.noise.next(), smoothing_of(160.0, step));
                let shudder = 0.6 + 0.4 * (TAU * 3.3 * t).sin() * (TAU * 1.27 * t).sin();
                let swell = (t / 0.3).min(left / 2.0).clamp(0.0, 1.0);
                4.5 * grind * shudder * swell
            }
        }
    }
}

fn smoothing_of(frequency: f64, step: f64) -> f64 {
    smoothing(frequency, 1.0 / step)
}

/// Everything heard at once.
pub struct Mixer {
    rate: f64,
    ordered: Ambience,
    ambience: Ambience,
    volume: f64,
    ordered_volume: f64,
    playing: Vec<Playing>,
    /// Seconds since the start.
    time: f64,
    /// Turns of the engine, counted in strokes.
    strokes: f64,
    noise: Noise,
    thump: LowPass,
    engine_body: LowPass,
    wind: [Band; 2],
    sea: [Band; 2],
    rain: [LowPass; 2],
    walls: [LowPass; 2],
    left: usize,
    /// Seconds since the last news of the exercise.
    quiet: f64,
}

impl Mixer {
    /// `rate` is the number of samples per second.
    pub fn new(rate: f64) -> Self {
        Self {
            rate,
            ordered: Ambience::default(),
            ambience: Ambience::default(),
            volume: 0.0,
            ordered_volume: 0.7,
            playing: Vec::new(),
            time: 0.0,
            strokes: 0.0,
            noise: Noise(0x2545_F491),
            thump: LowPass::default(),
            engine_body: LowPass::default(),
            wind: Default::default(),
            sea: Default::default(),
            rain: Default::default(),
            walls: Default::default(),
            left: 0,
            quiet: 0.0,
        }
    }

    pub fn obey(&mut self, command: Command) {
        match command {
            Command::Play(source, voice) => {
                self.stop(source);
                self.playing.push(Playing::new(source, voice));
            }
            Command::Stop(source) => self.stop(source),
            Command::Restart => {
                for playing in &mut self.playing {
                    playing.release.get_or_insert(1.0);
                }
            }
            Command::Ambience(ambience) => {
                self.ordered = ambience;
                self.quiet = 0.0;
            }
            Command::Volume(volume) => self.ordered_volume = volume,
        }
    }

    fn stop(&mut self, source: Source) {
        for playing in self.playing.iter_mut().filter(|p| p.source == source) {
            playing.release.get_or_insert(1.0);
        }
    }

    /// Next sample for each ear.
    pub fn next(&mut self) -> [f64; 2] {
        let step = 1.0 / self.rate;
        if self.left == 0 {
            self.left = BLOCK;
            self.quiet += BLOCK as f64 * step;
            if self.quiet > PATIENCE {
                self.ordered.running = 0.0;
            }
            let part = 1.0 - (-(BLOCK as f64) * step / INERTIA).exp();
            self.ambience.follow(&self.ordered, part);
            self.volume += (self.ordered_volume - self.volume) * part.max(0.02);
        }
        self.left -= 1;

        let mut ears = self.surroundings(step);
        let is_paused = self.ordered.running == 0.0;
        self.playing.retain_mut(|playing| {
            if is_paused && playing.source.waits() && playing.release.is_none() {
                return true;
            }
            let Some(level) = playing.next(step) else {
                return false;
            };
            for (ear, gain) in ears.iter_mut().zip(playing.voice.gains) {
                *ear += level * gain;
            }
            true
        });
        // Loud sounds are rounded off instead of being cut.
        ears.map(|level| (level * self.volume).tanh())
    }

    fn surroundings(&mut self, step: f64) -> [f64; 2] {
        let a = self.ambience;
        self.time = (self.time + step) % 36_000.0;
        let t = self.time;
        let rate = self.rate;

        // Each cylinder strikes in turn; the hull hums along.
        self.strokes = (self.strokes + a.rpm.abs() / 60.0 * CYLINDERS * step) % 1000.0;
        let stroke = (-5.0 * self.strokes.fract()).exp();
        let noise = self.noise.next();
        let thump = self.thump.pass(noise * stroke, smoothing(240.0, rate));
        let hum: f64 = [
            (4.0, 0.5),
            (7.0, 0.35),
            (11.0, 0.3),
            (16.0, 0.22),
            (23.0, 0.12),
        ]
        .iter()
        .map(|(multiple, part)| part * (TAU * multiple * self.strokes).sin())
        .sum();
        let engine = a.power * (1.6 * thump + 0.05 * hum * (0.6 + 0.4 * stroke));
        // Fans and generators never stop.
        let fans = self.engine_body.pass(noise, smoothing(300.0, rate));
        let generators =
            0.10 * fans + 0.006 * (TAU * 100.0 * t).sin() + 0.004 * (TAU * 150.0 * t).sin();
        let thruster = 0.5 * a.thruster * fans * (1.0 + 0.5 * (TAU * 23.0 * t).sin());
        let inside = engine + generators + thruster;

        let gust = 1.0
            + 0.3 * (0.37 * t).sin()
            + 0.2 * (0.91 * t + 1.0).sin()
            + 0.12 * (1.73 * t + 2.0).sin();
        let felt = (a.wind * gust).max(0.0);
        let wind_tuning = tuning((180.0 + 26.0 * felt).min(1200.0), rate);
        let wind_level = 0.55 * (felt / 20.0).powf(1.5).min(1.5);
        let swell = 0.65 + 0.35 * (TAU * t / 7.3).sin() * (TAU * t / 23.0).cos();
        let sea_level = 0.12 * a.waves.min(6.0).sqrt() * swell + 0.012 * a.speed.abs();
        let sea_tuning = tuning(420.0, rate);
        let rain_level = 0.55 * (a.rain / 40.0).clamp(0.0, 1.0).powf(0.6);
        let walls = smoothing(900.0 * (1.0 - a.outside) + 9000.0 * a.outside, rate);
        let muffled = 0.45 + 0.55 * a.outside;

        std::array::from_fn(|ear| {
            let noise = self.noise.next();
            let wind = wind_level * 3.0 * self.wind[ear].pass(noise, wind_tuning, 0.35);
            let sea = sea_level * 2.0 * self.sea[ear].pass(noise, sea_tuning, 0.9);
            let low = self.rain[ear].pass(noise, smoothing(500.0, rate));
            let rain = rain_level * (noise - low);
            // The rain also drums on the roof, right above.
            let weather = muffled * self.walls[ear].pass(wind + sea + 2.0 * rain, walls);
            a.running * (weather + inside * (1.0 - 0.5 * a.outside))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: f64 = 24_000.0;

    /// Loudness, as the root of the mean square, after things settle down.
    fn loudness(ambience: Ambience) -> f64 {
        let mut mixer = Mixer::new(RATE);
        play(&mut mixer, ambience, 3.0);
        let count = (4.0 * RATE) as usize;
        let square = |i: usize| {
            if i.is_multiple_of(1000) {
                mixer.obey(Command::Ambience(ambience));
            }
            mixer.next()[0].powi(2)
        };
        let sum: f64 = (0..count).map(square).sum();
        (sum / count as f64).sqrt()
    }

    /// Plays for some seconds, with regular news of the exercise.
    fn play(mixer: &mut Mixer, ambience: Ambience, seconds: f64) {
        for i in 0..(seconds * RATE) as usize {
            if i % 1000 == 0 {
                mixer.obey(Command::Ambience(ambience));
            }
            mixer.next();
        }
    }

    fn calm() -> Ambience {
        Ambience {
            running: 1.0,
            ..Ambience::default()
        }
    }

    #[test]
    fn the_bridge_gets_louder_with_the_engine_and_the_weather() {
        let quiet = loudness(calm());
        assert!(quiet > 0.001, "the fans are heard: {quiet}");
        let louder = [
            Ambience {
                rpm: 80.0,
                power: 0.8,
                ..calm()
            },
            Ambience {
                wind: 18.0,
                ..calm()
            },
            Ambience {
                waves: 4.0,
                ..calm()
            },
            Ambience {
                rain: 40.0,
                ..calm()
            },
            Ambience {
                thruster: 1.0,
                ..calm()
            },
        ];
        for ambience in louder {
            let level = loudness(ambience);
            assert!(level > 1.5 * quiet, "{level} for {ambience:?}");
            assert!(level < 0.3, "{level} would cover the signals");
        }
        let inside = Ambience {
            wind: 18.0,
            ..calm()
        };
        let outside = Ambience {
            outside: 1.0,
            ..inside
        };
        assert!(loudness(outside) > 1.5 * loudness(inside));
        assert!(loudness(Ambience::default()) < 1e-6, "pause is silent");
    }

    #[test]
    fn a_voice_lasts_as_long_as_its_notes() {
        let notes = vec![Note::Whistle(1.0), Note::Silence(0.5), Note::Bell];
        let voice = Voice {
            delay: 0.25,
            ..Voice::near(notes, 130.0, 0.6)
        };
        let seconds = voice.seconds();
        assert!((seconds - 2.25).abs() < 1e-9);
        let mut mixer = Mixer::new(RATE);
        mixer.obey(Command::Play(Source::Own, voice));
        let mut loudest = [0.0f64; 10];
        for i in 0..(2.5 * RATE) as usize {
            let level = mixer.next()[0].abs();
            let part = (i as f64 / RATE * 4.0) as usize;
            loudest[part] = loudest[part].max(level);
        }
        assert!(loudest[0] < 1e-3, "still on its way");
        assert!(loudest[2] > 0.2);
        assert!(loudest[6] < 1e-3, "between the notes");
        assert!(loudest[7] > 0.05);
        assert!(mixer.playing.is_empty());
    }

    #[test]
    fn sounds_never_jump() {
        // A jump between two samples is heard as a click.
        let mut mixer = Mixer::new(48_000.0);
        let beep = || Voice::near(vec![Note::Beep(440.0, 2.0)], 0.0, 0.5);
        mixer.obey(Command::Play(Source::Call, beep()));
        let mut last = 0.0;
        for i in 0..48_000 {
            if i == 20_000 {
                mixer.obey(Command::Play(Source::Call, beep()));
            }
            if i == 40_000 {
                mixer.obey(Command::Stop(Source::Call));
            }
            let level = mixer.next()[0];
            assert!((level - last).abs() < 0.08, "sample {i}");
            last = level;
        }
        assert!(mixer.playing.is_empty());
    }

    #[test]
    fn other_ships_wait_during_a_pause() {
        let mut mixer = Mixer::new(RATE);
        let voice = Voice::near(vec![Note::Whistle(1.0)], 200.0, 0.5);
        mixer.obey(Command::Play(Source::Ship(2), voice));
        for _ in 0..(2.0 * RATE) as usize {
            mixer.next();
        }
        assert_eq!(mixer.playing.len(), 1);
        play(&mut mixer, calm(), 2.0);
        assert!(mixer.playing.is_empty());
    }

    #[test]
    fn nothing_is_heard_once_the_windows_are_hidden() {
        let mut mixer = Mixer::new(RATE);
        play(
            &mut mixer,
            Ambience {
                wind: 20.0,
                ..calm()
            },
            2.0,
        );
        for _ in 0..(6.0 * RATE) as usize {
            mixer.next();
        }
        assert!(mixer.next()[0].abs() < 1e-4);
    }
}
