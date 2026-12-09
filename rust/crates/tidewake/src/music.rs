//! Public-domain sine lines. Greensleeves on the title, Korobeiniki in a sky.
//!
//! The melody source never ends, so the soundtrack does not stop after a few loops.
//! If the machine has no audio device the game keeps going in silence.

use std::time::Duration;

use rodio::{OutputStream, OutputStreamHandle, Sink, Source};

const RATE: u32 = 48_000;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Theme {
    Title,
    Light,
    Dusk,
}

// Korobeiniki, public domain. Hertz, then beats.
const THEME: &[(f32, u64)] = &[
    (659.25, 1), (493.88, 1), (523.25, 1), (587.33, 1),
    (523.25, 1), (493.88, 1), (440.00, 1), (440.00, 1),
    (523.25, 1), (659.25, 1), (587.33, 1), (523.25, 1),
    (493.88, 2), (523.25, 1), (587.33, 1),
    (659.25, 1), (523.25, 1), (440.00, 1), (440.00, 2),
    (0.0, 1),
    (587.33, 1), (698.46, 1), (880.00, 1), (783.99, 1), (698.46, 1),
    (659.25, 2), (523.25, 1), (659.25, 1), (587.33, 1), (523.25, 1),
    (493.88, 1), (493.88, 1), (523.25, 1), (587.33, 1),
    (659.25, 1), (523.25, 1), (440.00, 1), (440.00, 2),
];

// Greensleeves, public domain.
const GREENSLEEVES: &[(f32, u64)] = &[
    (659.25, 1), (880.00, 2), (830.61, 1), (739.99, 2), (659.25, 1), (698.46, 2),
    (587.33, 1), (493.88, 2), (554.37, 1), (587.33, 2), (659.25, 1), (493.88, 2),
    (554.37, 1), (587.33, 1), (659.25, 1), (698.46, 1), (659.25, 2), (587.33, 1),
    (554.37, 2), (493.88, 1), (440.00, 2), (0.0, 1),
];

struct Melody {
    notes: &'static [(f32, u64)],
    beat_ms: u64,
    amp: f32,
    pitch: f32,
    note: usize,
    pos: usize,
    len: usize,
    hz: f32,
}

impl Melody {
    fn new(notes: &'static [(f32, u64)], beat_ms: u64, amp: f32, pitch: f32) -> Self {
        let (hz, beats) = notes[0];
        let len = ((RATE as u64 * beat_ms * beats) / 1000).max(1) as usize;
        Self { notes, beat_ms, amp, pitch, note: 0, pos: 0, len, hz: hz * pitch }
    }
}

impl Iterator for Melody {
    type Item = f32;

    fn next(&mut self) -> Option<f32> {
        if self.pos >= self.len {
            self.note = (self.note + 1) % self.notes.len();
            let (hz, beats) = self.notes[self.note];
            self.hz = hz * self.pitch;
            self.len = ((RATE as u64 * self.beat_ms * beats) / 1000).max(1) as usize;
            self.pos = 0;
        }
        let t = self.pos as f32 / RATE as f32;
        let p = self.pos as f32 / self.len as f32;
        self.pos += 1;
        let env = (p / 0.03).min(1.0) * ((1.0 - p) / 0.12).min(1.0);
        let sample = if self.hz < 1.0 {
            0.0
        } else {
            (t * self.hz * std::f32::consts::TAU).sin() * self.amp * env
        };
        Some(sample)
    }
}

impl Source for Melody {
    fn current_frame_len(&self) -> Option<usize> {
        None
    }
    fn channels(&self) -> u16 {
        1
    }
    fn sample_rate(&self) -> u32 {
        RATE
    }
    fn total_duration(&self) -> Option<Duration> {
        None
    }
}

pub struct Music {
    _stream: OutputStream,
    handle: OutputStreamHandle,
    sink: Sink,
    theme: Theme,
    gain: f32,
    want: Theme,
}

impl Music {
    pub fn open() -> Option<Self> {
        let (stream, handle) = OutputStream::try_default().ok()?;
        let sink = Sink::try_new(&handle).ok()?;
        sink.set_volume(0.0);
        sink.append(Melody::new(GREENSLEEVES, 320, 0.16, 1.0));
        Some(Self { _stream: stream, handle, sink, theme: Theme::Title, gain: 0.0, want: Theme::Title })
    }

    /// Fade toward `volume` (0 mutes) and crossfade when the theme changes.
    pub fn tick(&mut self, theme: Theme, volume: f32, dt: f32) {
        self.want = theme;
        let volume = volume.clamp(0.0, 1.0);
        if self.theme != theme {
            if self.gain < 0.03 {
                self.switch(theme);
            }
        }
        let target = if self.theme == self.want { volume } else { 0.0 };
        let step = dt * 0.8;
        if self.gain < target {
            self.gain = (self.gain + step).min(target);
        } else {
            self.gain = (self.gain - step).max(target);
        }
        self.sink.set_volume(self.gain);
    }

    fn switch(&mut self, theme: Theme) {
        let Ok(sink) = Sink::try_new(&self.handle) else { return };
        let (notes, beat, amp, pitch) = match theme {
            Theme::Title => (GREENSLEEVES, 320, 0.16, 1.0),
            Theme::Light => (THEME, 280, 0.18, 1.0),
            Theme::Dusk => (THEME, 360, 0.14, 0.84),
        };
        sink.append(Melody::new(notes, beat, amp, pitch));
        sink.set_volume(0.0);
        self.sink = sink;
        self.theme = theme;
        self.gain = 0.0;
    }
}
