//! Public-domain sine lines. Greensleeves on the title, Korobeiniki in a sky.
//!
//! If the machine has no audio device the game keeps going in silence.

use std::time::Duration;

use rodio::source::{SineWave, Source};
use rodio::{OutputStream, Sink};

const Q: u64 = 280;

// The Tetris-famous opening of Korobeiniki. Frequencies in hertz, then beats.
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

// Greensleeves, public domain. A second line so the title is not silent.
const GREENSLEEVES: &[(f32, u64)] = &[
    (659.25, 1), (880.00, 2), (830.61, 1), (739.99, 2), (659.25, 1), (698.46, 2),
    (587.33, 1), (493.88, 2), (554.37, 1), (587.33, 2), (659.25, 1), (493.88, 2),
    (554.37, 1), (587.33, 1), (659.25, 1), (698.46, 1), (659.25, 2), (587.33, 1),
    (554.37, 2), (493.88, 1), (440.00, 2), (0.0, 1),
];

pub struct Music {
    _stream: OutputStream,
    _sink: Sink,
}

impl Music {
    pub fn menu() -> Option<Self> {
        Self::play(GREENSLEEVES)
    }

    pub fn start() -> Option<Self> {
        Self::play(THEME)
    }

    fn play(theme: &'static [(f32, u64)]) -> Option<Self> {
        let (stream, handle) = OutputStream::try_default().ok()?;
        let sink = Sink::try_new(&handle).ok()?;
        sink.set_volume(0.18);
        for _ in 0..4 {
            for (hz, beats) in theme {
                let dur = Duration::from_millis(Q * beats);
                if *hz < 1.0 {
                    let rest = SineWave::new(1.0).take_duration(dur).amplify(0.0);
                    sink.append(rest);
                } else {
                    let note = SineWave::new(*hz).take_duration(dur).amplify(0.2);
                    sink.append(note);
                }
            }
        }
        Some(Self { _stream: stream, _sink: sink })
    }
}
