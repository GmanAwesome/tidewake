//! v9 soundtrack. Songs are the numpy arrangements from `music.py`, rendered
//! ahead of time on a background thread and crossfaded the way `Audio.update` does.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, RwLock};
use std::time::Duration;

use rodio::{OutputStream, OutputStreamHandle, Sink, Source};

use crate::audio::{self, ALL_SONGS, DAY_SONGS};

const CACHE_VERSION: &str = "v9";

#[derive(Clone, Copy)]
pub struct PlayCtx {
    /// False on the title and menus (`mode != 'game'`): Windward.
    pub playing: bool,
    pub dusk: f32,
    pub tutorial: bool,
    pub water: bool,
    pub rain: bool,
    /// 1 when the player is enclosed underground, so the cave layer comes up.
    pub under: f32,
}

struct LoopPcm {
    pcm: Arc<Vec<i16>>,
    pos: usize,
}

impl Iterator for LoopPcm {
    type Item = f32;
    fn next(&mut self) -> Option<f32> {
        if self.pcm.is_empty() {
            return Some(0.0);
        }
        let s = self.pcm[self.pos] as f32 / 32768.0;
        self.pos += 1;
        if self.pos >= self.pcm.len() {
            self.pos = 0;
        }
        Some(s)
    }
}

impl Source for LoopPcm {
    fn current_frame_len(&self) -> Option<usize> { None }
    fn channels(&self) -> u16 { 2 }
    fn sample_rate(&self) -> u32 { audio::MUSIC_SR }
    fn total_duration(&self) -> Option<Duration> { None }
}

struct Chan {
    name: String,
    sink: Sink,
    vol: f32,
}

pub struct Music {
    _stream: OutputStream,
    handle: OutputStreamHandle,
    songs: Arc<RwLock<HashMap<String, Arc<Vec<i16>>>>>,
    chans: Vec<Chan>,
    day_i: usize,
    day_t: f32,
    current: Option<String>,
}

impl Music {
    pub fn open() -> Option<Self> {
        let (stream, handle) = OutputStream::try_default().ok()?;
        let songs = Arc::new(RwLock::new(HashMap::new()));
        let cache = songs.clone();
        std::thread::Builder::new()
            .name("tidewake-music".into())
            .spawn(move || prepare(cache))
            .ok()?;
        Some(Self { _stream: stream, handle, songs, chans: Vec::new(), day_i: 0, day_t: 0.0, current: None })
    }

    /// Crossfade toward the song `Audio.pick` would choose. `volume` is the 0–1 music setting.
    pub fn tick(&mut self, ctx: PlayCtx, volume: f32, dt: f32) {
        let ready = self.ready_names();
        let want = self.pick(&ctx, &ready, dt);
        self.current = want.clone();
        let mv = volume.clamp(0.0, 1.0) * audio::MUSIC_GAIN;
        let under = if ctx.playing && ready.iter().any(|n| n == "cave") { ctx.under.clamp(0.0, 1.0) } else { 0.0 };
        let mut targets: HashMap<String, f32> = HashMap::new();
        if let Some(name) = &want {
            targets.insert(name.clone(), mv * (1.0 - 0.75 * under));
        }
        if under > 0.0 {
            let cave = mv * under;
            let slot = targets.entry("cave".into()).or_insert(0.0);
            if cave > *slot {
                *slot = cave;
            }
        }
        let names: Vec<String> = self.chans.iter().map(|c| c.name.clone()).chain(targets.keys().cloned()).collect();
        let mut uniq = Vec::new();
        for name in names {
            if !uniq.contains(&name) {
                uniq.push(name);
            }
        }
        let mut drop_at = Vec::new();
        for name in uniq {
            let tgt = targets.get(&name).copied().unwrap_or(0.0);
            let idx = self.chans.iter().position(|c| c.name == name);
            let idx = if let Some(idx) = idx {
                idx
            } else if tgt <= 0.001 {
                continue;
            } else if self.chans.len() >= 4 {
                continue;
            } else if let Some(chan) = self.start(&name) {
                self.chans.push(chan);
                self.chans.len() - 1
            } else {
                continue;
            };
            let step = audio::FADE_RATE * dt;
            let cur = self.chans[idx].vol;
            let next = cur + (tgt - cur).clamp(-step, step);
            self.chans[idx].vol = next;
            self.chans[idx].sink.set_volume(next);
            if tgt <= 0.0 && next <= 0.0005 {
                drop_at.push(idx);
            }
        }
        drop_at.sort_unstable();
        drop_at.dedup();
        for idx in drop_at.into_iter().rev() {
            self.chans.remove(idx);
        }
    }

    fn pick(&mut self, ctx: &PlayCtx, ready: &[String], dt: f32) -> Option<String> {
        if !ctx.playing {
            return ready.iter().find(|n| n.as_str() == "windward").cloned();
        }
        let want = if ctx.tutorial {
            "firstlight"
        } else if ctx.water {
            "undertide"
        } else if ctx.dusk > 0.6 {
            "dusktide"
        } else if ctx.rain {
            "rainwake"
        } else if ctx.dusk > 0.3 {
            "emberglow"
        } else {
            self.day_t += dt;
            if self.day_t > audio::DAY_SECONDS {
                self.day_t = 0.0;
                self.day_i += 1;
            }
            DAY_SONGS[self.day_i % DAY_SONGS.len()]
        };
        if ready.iter().any(|n| n == want) {
            return Some(want.to_string());
        }
        if let Some(cur) = &self.current {
            if cur != "windward" && ready.iter().any(|n| n == cur) {
                return Some(cur.clone());
            }
        }
        for name in ["firstlight", "undertide", "rainwake", "lighttide", "brightreef", "emberglow", "highmere", "dusktide"] {
            if ready.iter().any(|n| n == name) {
                return Some(name.to_string());
            }
        }
        None
    }

    fn ready_names(&self) -> Vec<String> {
        self.songs.read().ok().map(|g| g.keys().cloned().collect()).unwrap_or_default()
    }

    fn start(&self, name: &str) -> Option<Chan> {
        let pcm = self.songs.read().ok()?.get(name)?.clone();
        let sink = Sink::try_new(&self.handle).ok()?;
        sink.set_volume(0.0);
        sink.append(LoopPcm { pcm, pos: 0 });
        Some(Chan { name: name.to_string(), sink, vol: 0.0 })
    }
}

fn prepare(songs: Arc<RwLock<HashMap<String, Arc<Vec<i16>>>>>) {
    let dir = cache_dir();
    let _ = std::fs::create_dir_all(&dir);
    for name in ALL_SONGS {
        if songs.read().map(|g| g.contains_key(name)).unwrap_or(false) {
            continue;
        }
        let path = dir.join(format!("{name}-{CACHE_VERSION}.wav"));
        let pcm = if let Some(cached) = load_wav(&path, audio::song_samples(name)) {
            cached
        } else {
            let rendered = audio::render_song(name);
            if rendered.nans == 0 && !rendered.pcm.is_empty() {
                let _ = write_wav(&path, &rendered.pcm, rendered.rate);
            }
            log::info!("music: rendered {name} peak {:.3} rms {:.3}", rendered.peak, rendered.rms);
            rendered.pcm
        };
        if let Ok(mut guard) = songs.write() {
            guard.insert((*name).to_string(), Arc::new(pcm));
        }
    }
}

fn cache_dir() -> PathBuf {
    tidewake_core::save::skies_dir().join("music-cache")
}

fn write_wav(path: &std::path::Path, pcm: &[i16], rate: u32) -> std::io::Result<()> {
    use std::io::Write;
    let data_bytes = pcm.len() * 2;
    let mut file = std::fs::File::create(path)?;
    file.write_all(b"RIFF")?;
    file.write_all(&(36 + data_bytes as u32).to_le_bytes())?;
    file.write_all(b"WAVEfmt ")?;
    file.write_all(&16u32.to_le_bytes())?;
    file.write_all(&1u16.to_le_bytes())?;
    file.write_all(&2u16.to_le_bytes())?;
    file.write_all(&rate.to_le_bytes())?;
    file.write_all(&(rate * 4).to_le_bytes())?;
    file.write_all(&4u16.to_le_bytes())?;
    file.write_all(&16u16.to_le_bytes())?;
    file.write_all(b"data")?;
    file.write_all(&(data_bytes as u32).to_le_bytes())?;
    for s in pcm {
        file.write_all(&s.to_le_bytes())?;
    }
    Ok(())
}

fn load_wav(path: &std::path::Path, expect_frames: usize) -> Option<Vec<i16>> {
    let bytes = std::fs::read(path).ok()?;
    if bytes.len() < 44 || &bytes[0..4] != b"RIFF" || &bytes[8..12] != b"WAVE" {
        return None;
    }
    let mut i = 12;
    let mut pcm = None;
    while i + 8 <= bytes.len() {
        let id = &bytes[i..i + 4];
        let size = u32::from_le_bytes(bytes[i + 4..i + 8].try_into().ok()?) as usize;
        let start = i + 8;
        let end = start + size;
        if end > bytes.len() {
            return None;
        }
        if id == b"data" {
            if size % 2 != 0 {
                return None;
            }
            let mut samples = Vec::with_capacity(size / 2);
            for chunk in bytes[start..end].chunks_exact(2) {
                samples.push(i16::from_le_bytes([chunk[0], chunk[1]]));
            }
            pcm = Some(samples);
        }
        i = end + (size & 1);
    }
    let pcm = pcm?;
    if expect_frames > 0 && pcm.len() != expect_frames * 2 {
        return None;
    }
    Some(pcm)
}

/// Which song should be playing, given the same inputs as `Audio.pick`.
#[allow(dead_code)]
pub fn choose(ctx: PlayCtx, ready: &[&str], day_i: usize, day_t: f32) -> (&'static str, usize, f32) {
    if !ctx.playing {
        return ("windward", day_i, day_t);
    }
    let (want, day_i, day_t) = if ctx.tutorial {
        ("firstlight", day_i, day_t)
    } else if ctx.water {
        ("undertide", day_i, day_t)
    } else if ctx.dusk > 0.6 {
        ("dusktide", day_i, day_t)
    } else if ctx.rain {
        ("rainwake", day_i, day_t)
    } else if ctx.dusk > 0.3 {
        ("emberglow", day_i, day_t)
    } else {
        let mut day_t = day_t;
        let mut day_i = day_i;
        // The caller passes the dt already folded into day_t for this helper.
        if day_t > audio::DAY_SECONDS {
            day_t = 0.0;
            day_i += 1;
        }
        (DAY_SONGS[day_i % DAY_SONGS.len()], day_i, day_t)
    };
    if ready.iter().any(|n| *n == want) || ready.is_empty() {
        return (want, day_i, day_t);
    }
    (want, day_i, day_t)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ctx(playing: bool, dusk: f32, tutorial: bool, water: bool, rain: bool) -> PlayCtx {
        PlayCtx { playing, dusk, tutorial, water, rain, under: 0.0 }
    }

    #[test]
    fn pick_follows_the_python_priority() {
        let all = ["windward", "firstlight", "undertide", "rainwake", "lighttide", "brightreef", "emberglow", "highmere", "dusktide", "cave"];
        assert_eq!(choose(ctx(false, 0.0, false, false, false), &all, 0, 0.0).0, "windward");
        assert_eq!(choose(ctx(true, 0.0, true, true, true), &all, 0, 0.0).0, "firstlight");
        assert_eq!(choose(ctx(true, 0.9, false, true, true), &all, 0, 0.0).0, "undertide");
        assert_eq!(choose(ctx(true, 0.7, false, false, true), &all, 0, 0.0).0, "dusktide");
        assert_eq!(choose(ctx(true, 0.4, false, false, true), &all, 0, 0.0).0, "rainwake");
        assert_eq!(choose(ctx(true, 0.4, false, false, false), &all, 0, 0.0).0, "emberglow");
        assert_eq!(choose(ctx(true, 0.0, false, false, false), &all, 0, 0.0).0, "lighttide");
        assert_eq!(choose(ctx(true, 0.0, false, false, false), &all, 1, 0.0).0, "brightreef");
        assert_eq!(choose(ctx(true, 0.0, false, false, false), &all, 2, 0.0).0, "emberglow");
        assert_eq!(choose(ctx(true, 0.0, false, false, false), &all, 3, 0.0).0, "highmere");
        let (_n, i, t) = choose(ctx(true, 0.0, false, false, false), &all, 0, 170.1);
        assert_eq!((_n, i, t), ("brightreef", 1, 0.0));
    }
}
