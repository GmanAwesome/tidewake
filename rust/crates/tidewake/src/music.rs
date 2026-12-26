//! v9 soundtrack. Songs are the numpy arrangements from `music.py`, rendered
//! ahead of time on a background thread and crossfaded the way `Audio.update` does.

use std::collections::HashMap;
use std::io::{BufWriter, Write};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, RwLock};
use std::time::{Duration, Instant};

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
    name: &'static str,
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
    current: Option<&'static str>,
    stop: Arc<AtomicBool>,
}

impl Music {
    pub fn open() -> Option<Self> {
        let (stream, handle) = OutputStream::try_default().ok()?;
        let songs = Arc::new(RwLock::new(HashMap::new()));
        let cache = songs.clone();
        let stop = Arc::new(AtomicBool::new(false));
        let stop_thread = stop.clone();
        std::thread::Builder::new()
            .name("tidewake-music".into())
            .spawn(move || {
                let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| prepare(cache, stop_thread)));
            })
            .ok()?;
        Some(Self { _stream: stream, handle, songs, chans: Vec::new(), day_i: 0, day_t: 0.0, current: None, stop })
    }

    /// The one output device. Sound effects play through this handle too.
    pub fn handle(&self) -> OutputStreamHandle {
        self.handle.clone()
    }

    /// Crossfade toward the song `Audio.pick` would choose. `volume` is the 0–1 music setting.
    pub fn tick(&mut self, ctx: PlayCtx, volume: f32, dt: f32) {
        let ready = self.ready_flags();
        let has = |name: &str| ALL_SONGS.iter().zip(ready).any(|(n, on)| *n == name && on);
        let want = self.pick(ctx, &has, dt);
        let cave_ready = has("cave");
        self.current = want;
        let mv = volume.clamp(0.0, 1.0) * audio::MUSIC_GAIN;
        let under = if ctx.playing && cave_ready { ctx.under.clamp(0.0, 1.0) } else { 0.0 };
        let mut targets: [Option<(&'static str, f32)>; 2] = [None, None];
        if let Some(name) = want {
            targets[0] = Some((name, mv * (1.0 - 0.75 * under)));
        }
        if under > 0.0 {
            let cave_v = mv * under;
            if targets[0].is_some_and(|(n, _)| n == "cave") {
                if let Some(slot) = targets[0].as_mut() {
                    if cave_v > slot.1 {
                        slot.1 = cave_v;
                    }
                }
            } else {
                targets[1] = Some(("cave", cave_v));
            }
        }
        let step = audio::FADE_RATE * dt;
        let mut i = 0;
        while i < self.chans.len() {
            let name = self.chans[i].name;
            let tgt = target_of(&targets, name);
            let next = self.chans[i].vol + (tgt - self.chans[i].vol).clamp(-step, step);
            self.chans[i].vol = next;
            self.chans[i].sink.set_volume(next);
            if tgt <= 0.0 && next <= 0.0005 {
                self.chans.remove(i);
            } else {
                i += 1;
            }
        }
        for (name, tgt) in targets.into_iter().flatten() {
            if tgt <= 0.001 || self.chans.iter().any(|c| c.name == name) || self.chans.len() >= 4 {
                continue;
            }
            if let Some(mut chan) = self.start(name) {
                let next = tgt.clamp(0.0, step);
                chan.vol = next;
                chan.sink.set_volume(next);
                self.chans.push(chan);
            }
        }
    }

    fn ready_flags(&self) -> [bool; 10] {
        let songs = self.songs.read().ok();
        ALL_SONGS.map(|name| songs.as_ref().is_some_and(|g| g.contains_key(name)))
    }

    fn pick(&mut self, ctx: PlayCtx, has: &dyn Fn(&str) -> bool, dt: f32) -> Option<&'static str> {
        if !ctx.playing {
            return if has("windward") { Some("windward") } else { None };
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
        if has(want) {
            return Some(want);
        }
        if let Some(cur) = self.current {
            if cur != "windward" && has(cur) {
                return Some(cur);
            }
        }
        for name in ["firstlight", "undertide", "rainwake", "lighttide", "brightreef", "emberglow", "highmere", "dusktide"] {
            if has(name) {
                return Some(name);
            }
        }
        None
    }

    fn start(&self, name: &'static str) -> Option<Chan> {
        let pcm = self.songs.read().ok()?.get(name)?.clone();
        let sink = Sink::try_new(&self.handle).ok()?;
        sink.set_volume(0.0);
        sink.append(LoopPcm { pcm, pos: 0 });
        Some(Chan { name, sink, vol: 0.0 })
    }
}

impl Drop for Music {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

fn target_of(targets: &[Option<(&'static str, f32)>; 2], name: &str) -> f32 {
    targets.iter().flatten().find(|(n, _)| *n == name).map(|(_, v)| *v).unwrap_or(0.0)
}

fn prepare(songs: Arc<RwLock<HashMap<String, Arc<Vec<i16>>>>>, stop: Arc<AtomicBool>) {
    lower_and_pin();
    let dir = cache_dir();
    let _ = std::fs::create_dir_all(&dir);
    for name in ALL_SONGS {
        if stop.load(Ordering::Relaxed) {
            break;
        }
        if songs.read().map(|g| g.contains_key(name)).unwrap_or(false) {
            continue;
        }
        let path = dir.join(format!("{name}-{CACHE_VERSION}.wav"));
        let pcm = if let Some(cached) = load_wav(&path, audio::song_samples(name)) {
            cached
        } else {
            let started = Instant::now();
            let rendered = match std::panic::catch_unwind(|| audio::render_song(name)) {
                Ok(rendered) => rendered,
                Err(_) => {
                    log::error!("music: {name} render panicked");
                    continue;
                }
            };
            if rendered.nans == 0 && !rendered.pcm.is_empty() {
                let _ = write_wav(&path, &rendered.pcm, rendered.rate);
            }
            log::info!(
                "music: rendered {name} in {:.2}s peak {:.3} rms {:.3}",
                started.elapsed().as_secs_f64(),
                rendered.peak,
                rendered.rms
            );
            rendered.pcm
        };
        if stop.load(Ordering::Relaxed) {
            break;
        }
        if let Ok(mut guard) = songs.write() {
            guard.insert(name.to_string(), Arc::new(pcm));
        }
    }
}

/// One core, below the chunk pool (which already leaves a core free). Best-effort.
fn lower_and_pin() {
    #[cfg(target_os = "linux")]
    unsafe {
        extern "C" {
            fn syscall(num: i64, ...) -> i64;
            fn setpriority(which: i32, who: u32, prio: i32) -> i32;
            fn sched_setaffinity(pid: i32, cpusetsize: usize, mask: *const u8) -> i32;
        }
        const SYS_GETTID: i64 = 186;
        let tid = syscall(SYS_GETTID);
        if tid > 0 {
            let _ = setpriority(0, tid as u32, 10);
        }
        let n = std::thread::available_parallelism().map(|p| p.get()).unwrap_or(1);
        let cpu = n.saturating_sub(1);
        let mut mask = vec![0u8; 128];
        if cpu < mask.len() * 8 {
            mask[cpu / 8] |= 1 << (cpu % 8);
            let _ = sched_setaffinity(0, mask.len(), mask.as_ptr());
        }
    }
    #[cfg(windows)]
    unsafe {
        extern "system" {
            fn GetCurrentThread() -> *mut core::ffi::c_void;
            fn SetThreadPriority(thread: *mut core::ffi::c_void, priority: i32) -> i32;
            fn SetThreadAffinityMask(thread: *mut core::ffi::c_void, mask: usize) -> usize;
        }
        let thread = GetCurrentThread();
        let _ = SetThreadPriority(thread, -1);
        let n = std::thread::available_parallelism().map(|p| p.get()).unwrap_or(1);
        let cpu = n.saturating_sub(1).min(usize::BITS as usize - 1);
        let _ = SetThreadAffinityMask(thread, 1usize << cpu);
    }
}

fn cache_dir() -> PathBuf {
    tidewake_core::save::skies_dir().join("music-cache")
}

fn write_wav(path: &std::path::Path, pcm: &[i16], rate: u32) -> std::io::Result<()> {
    let tmp = path.with_extension("part");
    let write_tmp = (|| {
        let file = std::fs::File::create(&tmp)?;
        let mut out = BufWriter::new(file);
        let data_bytes = pcm.len() * 2;
        out.write_all(b"RIFF")?;
        out.write_all(&(36 + data_bytes as u32).to_le_bytes())?;
        out.write_all(b"WAVEfmt ")?;
        out.write_all(&16u32.to_le_bytes())?;
        out.write_all(&1u16.to_le_bytes())?;
        out.write_all(&2u16.to_le_bytes())?;
        out.write_all(&rate.to_le_bytes())?;
        out.write_all(&(rate * 4).to_le_bytes())?;
        out.write_all(&4u16.to_le_bytes())?;
        out.write_all(&16u16.to_le_bytes())?;
        out.write_all(b"data")?;
        out.write_all(&(data_bytes as u32).to_le_bytes())?;
        let mut buf = [0u8; 8192];
        for chunk in pcm.chunks(4096) {
            for (i, sample) in chunk.iter().enumerate() {
                let b = sample.to_le_bytes();
                buf[i * 2] = b[0];
                buf[i * 2 + 1] = b[1];
            }
            out.write_all(&buf[..chunk.len() * 2])?;
        }
        out.flush()?;
        out.into_inner()?.sync_all()?;
        std::io::Result::Ok(())
    })();
    if let Err(err) = write_tmp {
        let _ = std::fs::remove_file(&tmp);
        return Err(err);
    }
    std::fs::rename(&tmp, path)?;
    Ok(())
}

fn load_wav(path: &std::path::Path, expect_frames: usize) -> Option<Vec<i16>> {
    let bytes = std::fs::read(path).ok()?;
    if bytes.len() < 44 || &bytes[0..4] != b"RIFF" || &bytes[8..12] != b"WAVE" {
        return None;
    }
    let riff_size = u32::from_le_bytes(bytes[4..8].try_into().ok()?) as usize;
    if bytes.len() < 8 + riff_size {
        return None;
    }
    let mut i = 12;
    let mut pcm = None;
    let mut fmt_ok = false;
    while i + 8 <= 8 + riff_size && i + 8 <= bytes.len() {
        let id = &bytes[i..i + 4];
        let size = u32::from_le_bytes(bytes[i + 4..i + 8].try_into().ok()?) as usize;
        let start = i + 8;
        let end = start.checked_add(size)?;
        if end > bytes.len() || end > 8 + riff_size {
            return None;
        }
        if id == b"fmt " {
            if size < 16 {
                return None;
            }
            let format = u16::from_le_bytes(bytes[start..start + 2].try_into().ok()?);
            let channels = u16::from_le_bytes(bytes[start + 2..start + 4].try_into().ok()?);
            let rate = u32::from_le_bytes(bytes[start + 4..start + 8].try_into().ok()?);
            let bits = u16::from_le_bytes(bytes[start + 14..start + 16].try_into().ok()?);
            fmt_ok = format == 1 && channels == 2 && bits == 16 && rate == audio::MUSIC_SR;
        } else if id == b"data" {
            if size % 4 != 0 {
                return None;
            }
            let mut samples = Vec::with_capacity(size / 2);
            for chunk in bytes[start..end].chunks_exact(2) {
                samples.push(i16::from_le_bytes([chunk[0], chunk[1]]));
            }
            pcm = Some(samples);
        }
        let padded = size + (size & 1);
        i = start.checked_add(padded)?;
    }
    if !fmt_ok {
        return None;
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

    #[test]
    fn wav_roundtrip_rejects_a_truncated_file() {
        let dir = std::env::temp_dir().join(format!("tw-wav-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let path = dir.join("tone.wav");
        let pcm: Vec<i16> = (0..200).map(|i| (i * 30) as i16).collect();
        write_wav(&path, &pcm, audio::MUSIC_SR).unwrap();
        let loaded = load_wav(&path, 100).unwrap();
        assert_eq!(loaded, pcm);
        let bytes = std::fs::read(&path).unwrap();
        std::fs::write(&path, &bytes[..bytes.len() / 2]).unwrap();
        assert!(load_wav(&path, 100).is_none(), "a truncated wav must not load");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
