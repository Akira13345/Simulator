//! Sounds, played by the tools of macOS.

use std::f64::consts::TAU;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};

const PLAYER: &str = "afplay";
const BUZZER: &str = "/System/Library/Sounds/Ping.aiff";
/// Samples per second.
const RATE: u32 = 22_050;

/// Tests run the same code without making noise.
const SILENT: bool = cfg!(test);

/// Beeps once, without waiting for the end.
pub fn buzz() {
    if SILENT {
        return;
    }
    std::thread::spawn(|| {
        // Without sound the alarm still blinks, so a failure does not matter.
        let _ = Command::new(PLAYER).arg(BUZZER).status();
    });
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Note {
    /// Whistle of a ship, for some seconds.
    Whistle(f64),
    /// One stroke of the bell or of the gong.
    Bell,
    Gong,
    Silence(f64),
}

/// Whistle, bell and gong of own ship. Only one signal at a time.
#[derive(Debug, Default)]
pub struct Horn {
    playing: Option<Child>,
}

impl Horn {
    pub fn is_busy(&mut self) -> bool {
        self.playing
            .as_mut()
            .is_some_and(|child| matches!(child.try_wait(), Ok(None)))
    }

    /// Plays notes, instead of what was heard. `pitch` is in hertz.
    pub fn play(&mut self, notes: &[Note], pitch: f64) {
        self.stop();
        if SILENT {
            return;
        }
        // Without sound the signal is only seen on the panel.
        self.playing = write(notes, pitch).and_then(|path| {
            let mut player = Command::new(PLAYER);
            player.arg(path).stdout(Stdio::null()).stderr(Stdio::null());
            player.spawn().ok()
        });
    }

    pub fn stop(&mut self) {
        if let Some(mut child) = self.playing.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

impl Drop for Horn {
    fn drop(&mut self) {
        self.stop();
    }
}

/// Saves notes as a sound file and gives its place.
fn write(notes: &[Note], pitch: f64) -> Option<PathBuf> {
    let name = format!("simulator-signal-{}.wav", std::process::id());
    let path = std::env::temp_dir().join(name);
    std::fs::write(&path, wave(&samples(notes, pitch))).ok()?;
    Some(path)
}

fn samples(notes: &[Note], pitch: f64) -> Vec<f64> {
    let mut sound = Vec::new();
    let mut add = |seconds: f64, level: &dyn Fn(f64) -> f64| {
        let count = (seconds * f64::from(RATE)) as u32;
        sound.extend((0..count).map(|i| level(f64::from(i) / f64::from(RATE))));
    };
    // Partial tones that ring and fade, for metal struck once.
    let ring = |tones: &'static [(f64, f64)], fade: f64| {
        move |t: f64| -> f64 {
            tones
                .iter()
                .map(|(tone, part)| {
                    part * (TAU * tone * t).sin() * (-fade * t * tone / 500.0).exp()
                })
                .sum()
        }
    };
    for &note in notes {
        match note {
            Note::Whistle(seconds) => add(seconds, &|t| {
                let swell = (t / 0.15).min((seconds - t) / 0.25).clamp(0.0, 1.0);
                // Air makes the tone waver a little.
                let phase = TAU * pitch * t + 0.4 * (TAU * 5.0 * t).sin();
                let tones: f64 = (1..=9)
                    .map(f64::from)
                    .map(|n| (n * phase).sin() / n.powf(0.9))
                    .sum();
                0.32 * swell * tones
            }),
            Note::Bell => {
                const TONES: [(f64, f64); 4] =
                    [(740.0, 0.4), (1110.0, 0.25), (1776.0, 0.2), (2600.0, 0.1)];
                add(0.5, &ring(&TONES, 3.0));
            }
            Note::Gong => {
                const TONES: [(f64, f64); 4] =
                    [(174.0, 0.4), (261.0, 0.25), (413.0, 0.2), (690.0, 0.1)];
                add(1.0, &ring(&TONES, 3.0));
            }
            Note::Silence(seconds) => add(seconds, &|_| 0.0),
        }
    }
    sound
}

/// Uncompressed sound file with one channel of 16 bits.
fn wave(samples: &[f64]) -> Vec<u8> {
    let size = 2 * samples.len() as u32;
    let mut file = Vec::with_capacity(44 + size as usize);
    file.extend(b"RIFF");
    file.extend((36 + size).to_le_bytes());
    file.extend(b"WAVEfmt ");
    file.extend(16u32.to_le_bytes());
    file.extend([1u16, 1].into_iter().flat_map(u16::to_le_bytes));
    file.extend([RATE, 2 * RATE].into_iter().flat_map(u32::to_le_bytes));
    file.extend([2u16, 16].into_iter().flat_map(u16::to_le_bytes));
    file.extend(b"data");
    file.extend(size.to_le_bytes());
    for sample in samples {
        let level = (sample.clamp(-1.0, 1.0) * f64::from(i16::MAX)) as i16;
        file.extend(level.to_le_bytes());
    }
    file
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn signals_last_as_long_as_their_notes() {
        let notes = [Note::Whistle(5.0), Note::Silence(2.0), Note::Bell];
        let sound = samples(&notes, 130.0);
        let seconds = sound.len() as f64 / f64::from(RATE);
        assert!((seconds - 7.5).abs() < 0.01);
        let loudest = |part: &[f64]| part.iter().fold(0.0, |m: f64, v| m.max(v.abs()));
        let second = RATE as usize;
        assert!((0.4..=1.0).contains(&loudest(&sound[second..2 * second])));
        assert_eq!(loudest(&sound[second * 11 / 2..second * 6]), 0.0);
        assert!(loudest(&sound[7 * second..]) > 0.3);
        assert_eq!(wave(&sound).len(), 44 + 2 * sound.len());
    }
}
