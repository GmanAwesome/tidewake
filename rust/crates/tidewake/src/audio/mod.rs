//! Tidewake 1.4.6 soundtrack and sound effects, ported from `tidewake/music.py`
//! and `tidewake/audio.py`.

mod dsp;
mod instruments;
mod mat_sound;
mod numpy_rng;
mod render;
mod score_data;
mod sfx_synth;
mod ziggurat_tables;

pub use render::{render_song, song_samples};
pub use score_data::{ALL_SONGS, DAY_SONGS};
pub use sfx_synth::{material_sound, sfx_bank, sfx_bank_ready, SFX_RATE};

pub const MUSIC_SR: u32 = 44_100;
pub const MUSIC_GAIN: f32 = 0.32;
pub const FADE_RATE: f32 = 0.22;
pub const DAY_SECONDS: f32 = 170.0;
