//! The 1.4.6 sound bank. Each cue starts immediately on the shared output.
//! A busy mixer drops the new cue instead of queueing it behind the ones already playing.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::Duration;

use rodio::{OutputStreamHandle, Source};

use crate::audio::{material_sound, sfx_bank, sfx_bank_ready, SFX_RATE};

/// Concurrent one-shots. Past this, new cues are dropped so a click never waits on a whoosh.
const MAX_VOICES: usize = 16;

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
    /// Dropped-item pickup. Pitch rises on rapid multi-pickups.
    Pop { pitch: f32 },
}

struct Voice {
    samples: Arc<Vec<f32>>,
    pos: usize,
    amp: f32,
    live: Arc<AtomicUsize>,
}

impl Voice {
    fn start(samples: Arc<Vec<f32>>, amp: f32, live: &Arc<AtomicUsize>) -> Self {
        live.fetch_add(1, Ordering::Relaxed);
        Self { samples, pos: 0, amp, live: Arc::clone(live) }
    }
}

impl Drop for Voice {
    fn drop(&mut self) {
        self.live.fetch_sub(1, Ordering::Relaxed);
    }
}

impl Iterator for Voice {
    type Item = f32;
    fn next(&mut self) -> Option<f32> {
        let s = *self.samples.get(self.pos)?;
        self.pos += 1;
        Some(s * self.amp)
    }
}

impl Source for Voice {
    fn current_frame_len(&self) -> Option<usize> { None }
    fn channels(&self) -> u16 { 1 }
    fn sample_rate(&self) -> u32 { SFX_RATE }
    fn total_duration(&self) -> Option<Duration> {
        Some(Duration::from_secs_f64(self.samples.len() as f64 / SFX_RATE as f64))
    }
}

pub struct Sfx {
    handle: OutputStreamHandle,
    volume: f32,
    live: Arc<AtomicUsize>,
    cursor: AtomicUsize,
}

impl Sfx {
    /// `handle` is the game's one output stream. The sample bank is built on another thread.
    pub fn attach(handle: OutputStreamHandle) -> Self {
        let _ = std::thread::Builder::new().name("tidewake-sfx".into()).spawn(|| {
            let _ = std::panic::catch_unwind(|| {
                let _ = sfx_bank();
            });
        });
        Self { handle, volume: 0.8, live: Arc::new(AtomicUsize::new(0)), cursor: AtomicUsize::new(0) }
    }

    pub fn set_volume(&mut self, volume: f32) {
        self.volume = volume.clamp(0.0, 1.0);
    }

    pub fn play(&self, cue: Cue) {
        if self.volume <= 0.001 || self.live.load(Ordering::Relaxed) >= MAX_VOICES {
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
            Cue::Pop { pitch } => ("mote", (0.42 + pitch * 0.12).clamp(0.4, 0.7)),
        };
        let Some(bank) = sfx_bank_ready() else { return };
        let Some(takes) = bank.sounds.get(name) else { return };
        if takes.is_empty() {
            return;
        }
        let n = self.cursor.fetch_add(1, Ordering::Relaxed);
        let samples = Arc::clone(&takes[n % takes.len()]);
        let amp = (self.volume * gain).clamp(0.0, 1.0);
        let voice = Voice::start(samples, amp, &self.live);
        if self.handle.play_raw(voice).is_err() {
            // play_raw drops the voice on failure, which releases the slot.
        }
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
