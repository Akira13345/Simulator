//! Loudspeakers. Without them everything else works in silence.

use std::sync::OnceLock;
use std::sync::mpsc::{self, Sender};

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};

use super::synth::{Command, Mixer};

/// Way to the loudspeakers, once they are open. Tests never open them.
static LINE: OnceLock<Sender<Command>> = OnceLock::new();

/// The sound stops when this is dropped.
pub struct Output {
    _stream: cpal::Stream,
}

/// Opens the loudspeakers chosen in the settings of the computer.
pub fn start() -> Option<Output> {
    let opened = open();
    if let Err(error) = &opened {
        eprintln!("No sound: {error}");
    }
    opened.ok()
}

fn open() -> Result<Output, Box<dyn std::error::Error>> {
    let device = cpal::default_host()
        .default_output_device()
        .ok_or("no loudspeaker")?;
    let config = device.default_output_config()?.config();
    let channels = usize::from(config.channels);
    let mut mixer = Mixer::new(f64::from(config.sample_rate));
    let (line, orders) = mpsc::channel();
    let fill = move |samples: &mut [f32], _: &cpal::OutputCallbackInfo| {
        for command in orders.try_iter() {
            mixer.obey(command);
        }
        for frame in samples.chunks_mut(channels) {
            let [left, right] = mixer.next().map(|level| level as f32);
            match frame {
                [only] => *only = (left + right) / 2.0,
                [first, second, others @ ..] => {
                    (*first, *second) = (left, right);
                    others.fill(0.0);
                }
                [] => {}
            }
        }
    };
    let report = |error: cpal::Error| {
        // A short gap when the computer is busy is not worth a word.
        if error.kind() != cpal::ErrorKind::Xrun {
            eprintln!("Sound: {error}");
        }
    };
    let stream = device.build_output_stream(config, fill, report, None)?;
    stream.play()?;
    LINE.set(line).map_err(|_| "already open")?;
    Ok(Output { _stream: stream })
}

pub fn send(command: Command) {
    if let Some(line) = LINE.get() {
        // Fails when the loudspeakers are gone, which changes nothing here.
        let _ = line.send(command);
    }
}
