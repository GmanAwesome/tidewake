//! The 1.4.6 sound bank: synthesized at 22050 Hz, then played through rodio.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::Duration;

use rodio::{OutputStream, Sink, Source};

use crate::audio::{material_sound, sfx_bank, SFX_RATE};

#[derive(Clone, Copy)]
pub enum Cue {
    #[allow(dead_code)]
    Hover,
    Click,
    /// Block break. Material id picks gather_stone / soft / leaf / …
    Break(u8),
    Place,
    /// Footstep on this material. 0 is air and stays silent.
    Step(u8),
    /// Mining tick, a shorter step of the block being dug.
    Mine(u8),
    Land,
    Eat,
    Craft,
    /// A spire waking up.
    Chime,
    Bite,
    Whoosh,
}

struct Take {
    samples: Arc<Vec<f32>>,
    pos: usize,
    amp: f32,
}

impl Iterator for Take {
    type Item = f32;
    fn next(&mut self) -> Option<f32> {
        if self.pos >= self.samples.len() {
            return None;
        }
        let s = self.samples[self.pos] * self.amp;
        self.pos += 1;
        Some(s)
    }
}

impl Source for Take {
    fn current_frame_len(&self) -> Option<usize> { None }
    fn channels(&self) -> u16 { 1 }
    fn sample_rate(&self) -> u32 { SFX_RATE }
    fn total_duration(&self) -> Option<Duration> {
        Some(Duration::from_secs_f64(self.samples.len() as f64 / SFX_RATE as f64))
    }
}

pub struct Sfx {
    _stream: OutputStream,
    sink: Sink,
    volume: f32,
    cursor: AtomicUsize,
}

impl Sfx {
    pub fn open() -> Option<Self> {
        let (stream, handle) = OutputStream::try_default().ok()?;
        let sink = Sink::try_new(&handle).ok()?;
        // Build the bank off the audio callback so the first click doesn't hitch.
        let _ = sfx_bank();
        Some(Self { _stream: stream, sink, volume: 0.8, cursor: AtomicUsize::new(0) })
    }

    pub fn set_volume(&mut self, volume: f32) {
        self.volume = volume.clamp(0.0, 1.0);
    }

    pub fn play(&self, cue: Cue) {
        if self.volume <= 0.001 || self.sink.len() > 24 {
            return;
        }
        let (name, gain) = match cue {
            Cue::Hover => ("hover", 0.5),
            Cue::Click => ("click", 0.4),
            Cue::Break(mat) => (gather_name(mat), 0.8),
            Cue::Place => ("shape", 0.7),
            Cue::Step(mat) => {
                let sound = material_sound(mat);
                if sound.is_empty() {
                    return;
                }
                (step_name(sound), 0.5)
            }
            Cue::Mine(mat) => (step_name(fallback(material_sound(mat), "stone")), 0.6),
            Cue::Land => ("step_soft", 0.7),
            Cue::Eat => ("chord", 0.6),
            Cue::Craft => ("chord", 0.6),
            Cue::Chime => ("awaken", 0.6),
            Cue::Bite => ("mote", 0.45),
            Cue::Whoosh => ("whoosh", 0.8),
        };
        let bank = sfx_bank();
        let Some(takes) = bank.sounds.get(name) else { return };
        if takes.is_empty() {
            return;
        }
        let n = self.cursor.fetch_add(1, Ordering::Relaxed);
        let samples = Arc::new(takes[n % takes.len()].clone());
        let amp = (self.volume * gain).clamp(0.0, 1.0);
        self.sink.append(Take { samples, pos: 0, amp });
    }
}

fn gather_name(mat: u8) -> &'static str {
    match fallback(material_sound(mat), "stone") {
        "soft" => "gather_soft",
        "leaf" => "gather_leaf",
        "sand" => "gather_sand",
        "wood" => "gather_wood",
        "glass" => "gather_glass",
        "water" => "gather_water",
        "puff" => "gather_puff",
        _ => "gather_stone",
    }
}

fn step_name(sound: &str) -> &'static str {
    match sound {
        "soft" => "step_soft",
        "leaf" => "step_leaf",
        "sand" => "step_sand",
        "wood" => "step_wood",
        "glass" => "step_glass",
        "water" => "step_water",
        "puff" => "step_puff",
        _ => "step_stone",
    }
}

fn fallback<'a>(sound: &'a str, default: &'a str) -> &'a str {
    if sound.is_empty() { default } else { sound }
}
