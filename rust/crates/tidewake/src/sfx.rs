//! Short procedural cues. No samples; each sound is a few sine cycles or a noise burst.

use std::time::Duration;

use rodio::source::SineWave;
use rodio::{OutputStream, Sink, Source};

#[derive(Clone, Copy)]
pub enum Cue {
    #[allow(dead_code)]
    Hover,
    Click,
    Break,
    Place,
    Step,
    Eat,
    #[allow(dead_code)]
    Craft,
    Chime,
    Bite,
}

pub struct Sfx {
    _stream: OutputStream,
    sink: Sink,
    volume: f32,
}

impl Sfx {
    pub fn open() -> Option<Self> {
        let (stream, handle) = OutputStream::try_default().ok()?;
        let sink = Sink::try_new(&handle).ok()?;
        Some(Self { _stream: stream, sink, volume: 0.8 })
    }

    /// `volume` is 0–1. Zero mutes without dropping the device.
    pub fn set_volume(&mut self, volume: f32) {
        self.volume = volume.clamp(0.0, 1.0);
    }

    pub fn play(&self, cue: Cue) {
        if self.volume <= 0.001 || self.sink.len() > 8 {
            return;
        }
        let (hz, ms, amp) = match cue {
            Cue::Hover => (880.0, 40, 0.05),
            Cue::Click => (660.0, 70, 0.16),
            Cue::Break => (180.0, 90, 0.22),
            Cue::Place => (420.0, 70, 0.16),
            Cue::Step => (140.0, 50, 0.10),
            Cue::Eat => (520.0, 120, 0.14),
            Cue::Craft => (523.0, 160, 0.16),
            Cue::Chime => (784.0, 420, 0.18),
            Cue::Bite => (330.0, 140, 0.18),
        };
        let tone = SineWave::new(hz)
            .take_duration(Duration::from_millis(ms))
            .amplify(amp * self.volume);
        self.sink.append(tone);
        if matches!(cue, Cue::Chime) {
            let over = SineWave::new(hz * 1.5)
                .take_duration(Duration::from_millis(ms))
                .amplify(amp * 0.4 * self.volume);
            self.sink.append(over);
        }
    }
}
