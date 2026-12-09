//! Sound effects from `audio.py`: 22050 Hz, seeded with `default_rng(11)`, then declicked.

use std::collections::HashMap;
use std::sync::{Arc, OnceLock};

use super::mat_sound::MAT_SOUND;
use super::numpy_rng::NumpyRng;

pub const SFX_RATE: u32 = 22_050;
const RATE: f64 = 22_050.0;
const TAU: f64 = std::f64::consts::TAU;

const NAMES: &[&str] = &[
    "shape", "click", "hover", "mote", "chord", "bounce", "whoosh", "awaken", "tide",
    "gather_stone", "gather_soft", "gather_leaf", "gather_sand", "gather_wood", "gather_glass", "gather_water", "gather_puff",
    "step_stone", "step_soft", "step_leaf", "step_sand", "step_wood", "step_glass", "step_water", "step_puff",
];

pub struct SfxBank {
    pub sounds: HashMap<&'static str, Vec<Arc<Vec<f32>>>>,
}

static BANK: OnceLock<SfxBank> = OnceLock::new();

pub fn sfx_bank() -> &'static SfxBank {
    BANK.get_or_init(build_bank)
}

/// The bank if the background build has finished. Playing does not start the build.
pub fn sfx_bank_ready() -> Option<&'static SfxBank> {
    BANK.get()
}

pub fn material_sound(mat: u8) -> &'static str {
    MAT_SOUND.get(mat as usize).copied().unwrap_or("")
}

fn build_bank() -> SfxBank {
    let mut rng = NumpyRng::seed(11);
    let mut sounds = HashMap::new();
    for name in NAMES {
        let n = if *name == "awaken" { 1 } else { 2 };
        let mut takes = Vec::with_capacity(n);
        for _ in 0..n {
            let raw = declick(&synth(name, &mut rng));
            takes.push(Arc::new(raw.iter().map(|s| s.clamp(-1.0, 1.0) as f32).collect()));
        }
        sounds.insert(*name, takes);
    }
    SfxBank { sounds }
}

fn declick(samples: &[f64]) -> Vec<f64> {
    let mut s = samples.to_vec();
        let n = s.len();
    let k = (n / 4).min((RATE * 6.0 / 1000.0) as usize);
    if k > 1 {
        for i in 0..k {
            let g = i as f64 / (k as f64 - 1.0);
            s[i] *= g;
            s[n - 1 - i] *= g;
        }
    }
    s
}

fn env(n: usize, attack: f64, decay: f64) -> Vec<f64> {
    (0..n)
        .map(|i| {
            let t = i as f64 / RATE;
            (t / attack).min(1.0) * (-t * decay).exp()
        })
        .collect()
}

/// Moving average used by `audio.py` `_smooth`: cumsum of k leading zeros, then a width-k difference.
fn smooth(x: &[f64], k: usize) -> Vec<f64> {
    if k <= 1 {
        return x.to_vec();
    }
    let mut c = vec![0.0; k + x.len()];
    let mut acc = 0.0;
    for i in 0..x.len() {
        acc += x[i];
        c[k + i] = acc;
    }
    (0..x.len()).map(|i| (c[k + i] - c[i]) / k as f64).collect()
}

fn bell(freq: f64, dur: f64, bright: f64) -> Vec<f64> {
    let n = (RATE * dur) as usize;
    let e = env(n, 0.02, 2.4);
    let mut s = vec![0.0; n];
    for i in 0..n {
        let t = i as f64 / RATE;
        let tone = (TAU * freq * t).sin()
            + 0.18 * bright * (TAU * freq * 2.0 * t).sin() * (-t * 3.0).exp()
            + 0.05 * bright * (TAU * freq * 3.0 * t).sin() * (-t * 6.0).exp();
        s[i] = tone * e[i] * 0.3;
    }
    s
}

fn note(semi: i32, base: f64) -> f64 {
    base * 2f64.powf(semi as f64 / 12.0)
}

fn synth(kind: &str, rng: &mut NumpyRng) -> Vec<f64> {
    if let Some(rest) = kind.strip_prefix("gather_").or_else(|| kind.strip_prefix("step_")) {
        let step = kind.starts_with("step_");
        let mat = rest;
        let dur = if step { 0.09 } else { 0.30 };
        let n = (RATE * dur) as usize;
        let noise = (0..n).map(|_| rng.uniform(-1.0, 1.0)).collect::<Vec<_>>();
        let mut s = match mat {
            "soft" | "leaf" => {
                let e = env(n, 0.004, if step { 26.0 } else { 10.0 });
                let sm = smooth(&noise, 6);
                sm.iter().zip(e).map(|(a, b)| a * b).collect::<Vec<_>>()
            }
            "sand" => {
                let e = env(n, 0.01, if step { 20.0 } else { 9.0 });
                let sm = smooth(&noise, 10);
                sm.iter().zip(e).map(|(a, b)| a * b * 1.4).collect::<Vec<_>>()
            }
            "wood" => {
                let f = rng.uniform(180.0, 240.0);
                let e = env(n, 0.002, 22.0);
                let sm = smooth(&noise, 5);
                (0..n)
                    .map(|i| {
                        let t = i as f64 / RATE;
                        ((TAU * f * t).sin() * 0.6 + sm[i] * 0.4) * e[i]
                    })
                    .collect::<Vec<_>>()
            }
            "glass" => {
                let mut s = vec![0.0; n];
                for _ in 0..4 {
                    let f = rng.uniform(1400.0, 3600.0);
                    let a = rng.uniform(0.15, 0.35);
                    for i in 0..n {
                        let t = i as f64 / RATE;
                        s[i] += (TAU * f * t).sin() * a;
                    }
                }
                let e = env(n, 0.002, 9.0);
                s.iter().zip(e).map(|(a, b)| a * b).collect::<Vec<_>>()
            }
            "water" => {
                let e = env(n, 0.03, 7.0);
                let sm = smooth(&noise, 14);
                sm.iter().zip(e).map(|(a, b)| a * b * 1.6).collect::<Vec<_>>()
            }
            "puff" => {
                let e = env(n, 0.04, 8.0);
                let sm = smooth(&noise, 20);
                sm.iter().zip(e).map(|(a, b)| a * b * 1.8).collect::<Vec<_>>()
            }
            _ => {
                let f = rng.uniform(110.0, 160.0);
                let e = env(n, 0.003, 18.0);
                let sm = smooth(&noise, 3);
                (0..n)
                    .map(|i| {
                        let t = i as f64 / RATE;
                        (sm[i] * 0.7 + (TAU * f * t).sin() * 0.35) * e[i]
                    })
                    .collect::<Vec<_>>()
            }
        };
        if !step {
            let e = env(n, 0.05, 8.0);
            for i in 0..n {
                let t = i as f64 / RATE;
                s[i] = s[i] * 0.7 + (TAU * (400.0 + 300.0 * t / dur) * t).sin() * e[i] * 0.05;
            }
        }
        let g = if step { 0.3 } else { 0.6 };
        s.iter_mut().for_each(|v| *v *= g);
        return s;
    }
    match kind {
        "shape" => {
            let n = (RATE * 0.35) as usize;
            let choices = [392.0, 440.0, 523.25, 587.33];
            let f = choices[rng.integers(0, choices.len() as i64) as usize];
            let e = env(n, 0.01, 9.0);
            (0..n)
                .map(|i| {
                    let t = i as f64 / RATE;
                    ((TAU * f * t).sin() * 0.5 + (TAU * f * 1.5 * t).sin() * 0.2) * e[i] * 0.45
                })
                .collect()
        }
        "click" => {
            let n = (RATE * 0.07) as usize;
            let e = env(n, 0.003, 50.0);
            (0..n).map(|i| (TAU * 660.0 * i as f64 / RATE).sin() * e[i] * 0.25).collect()
        }
        "hover" => {
            let n = (RATE * 0.05) as usize;
            let e = env(n, 0.004, 70.0);
            (0..n).map(|i| (TAU * 880.0 * i as f64 / RATE).sin() * e[i] * 0.06).collect()
        }
        "mote" => {
            let choices = [0, 4, 7];
            let semi = choices[rng.integers(0, 3) as usize];
            let mut s = bell(note(semi, 523.25), 0.7, 0.3);
            s.iter_mut().for_each(|v| *v *= 0.35);
            s
        }
        "chord" => {
            let choices = [0, 4, 7];
            let semi = choices[rng.integers(0, 3) as usize];
            let mut s = bell(note(semi, 261.63), 0.6, 0.3);
            s.iter_mut().for_each(|v| *v *= 0.5);
            s
        }
        "bounce" => {
            let n = (RATE * 0.4) as usize;
            let e = env(n, 0.005, 7.0);
            (0..n)
                .map(|i| {
                    let t = i as f64 / RATE;
                    (TAU * (200.0 + 500.0 * t) * t).sin() * e[i] * 0.5
                })
                .collect()
        }
        "whoosh" => {
            let n = (RATE * 1.2) as usize;
            let noise = (0..n).map(|_| rng.uniform(-1.0, 1.0)).collect::<Vec<_>>();
            let sm = smooth(&noise, 30);
            (0..n)
                .map(|i| {
                    let w = (std::f64::consts::PI * i as f64 / (n as f64 - 1.0)).sin();
                    sm[i] * w * 1.5
                })
                .collect()
        }
        "awaken" => {
            let n = (RATE * 4.5) as usize;
            let mut out = vec![0.0; n];
            for (i, semi) in [0, 4, 7, 12, 16, 19, 24].into_iter().enumerate() {
                let b = bell(note(semi, 196.0), 3.0, 0.8);
                let o = (i as f64 * RATE * 0.18) as usize;
                for (j, s) in b.iter().enumerate() {
                    if o + j < n {
                        out[o + j] += s;
                    }
                }
            }
            out.iter_mut().for_each(|v| *v *= 0.45);
            out
        }
        "tide" => {
            let n = (RATE * 3.0) as usize;
            let mut out = vec![0.0; n];
            for (i, semi) in [12, 7, 4, 0].into_iter().enumerate() {
                let b = bell(note(semi, 220.0), 2.4, 0.5);
                let o = (i as f64 * RATE * 0.3) as usize;
                for (j, s) in b.iter().enumerate() {
                    if o + j < n {
                        out[o + j] += s;
                    }
                }
            }
            out.iter_mut().for_each(|v| *v *= 0.35);
            out
        }
        _ => vec![0.0; 100],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_sfx_is_finite_audible_and_inside_full_scale() {
        let bank = sfx_bank();
        assert_eq!(bank.sounds.len(), NAMES.len());
        for name in NAMES {
            let takes = &bank.sounds[name];
            assert!(!takes.is_empty(), "{name}");
            for (i, take) in takes.iter().enumerate() {
                assert!(take.len() > 8, "{name} #{i} empty");
                let mut rms = 0.0f64;
                let mut peak = 0.0f64;
                for s in take.iter() {
                    assert!(s.is_finite(), "{name} NaN");
                    let a = s.abs() as f64;
                    assert!(a <= 1.0 + 1e-6, "{name} clips at {a}");
                    peak = peak.max(a);
                    rms += a * a;
                }
                rms = (rms / take.len() as f64).sqrt();
                assert!(rms > 1e-4, "{name} silent rms {rms}");
                assert!(peak > 1e-3, "{name} peak {peak}");
            }
        }
    }

    #[test]
    fn dump_sfx_when_asked() {
        let Ok(dir) = std::env::var("TIDEWAKE_AUDIO_OUT") else { return };
        let dir = std::path::PathBuf::from(dir);
        let _ = std::fs::create_dir_all(&dir);
        let bank = sfx_bank();
        for (name, takes) in &bank.sounds {
            for (i, take) in takes.iter().enumerate() {
                let bytes: Vec<u8> = take.iter().flat_map(|s| s.to_le_bytes()).collect();
                std::fs::write(dir.join(format!("sfx-{name}-{i}.f32")), bytes).unwrap();
            }
        }
    }
}
