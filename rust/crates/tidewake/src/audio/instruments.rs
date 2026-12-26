//! The music.py instrument bank. Each voice returns a mono f64 buffer at 44.1 kHz.

use super::dsp::{Dsp, SR};
use super::numpy_rng::NumpyRng;

const TAU: f64 = std::f64::consts::TAU;

fn nsec(seconds: f64) -> usize {
    (seconds * SR).max(0.0) as usize
}

pub fn music_box(f: f64, dur: f64, v: f64, rng: &mut NumpyRng) -> Vec<f64> {
    let n = nsec(dur + 3.0);
    let mut out = vec![0.0; n];
    for (ratio, amp, dec) in [(1.0, 1.0, 1.3), (2.0, 0.16, 0.55), (3.01, 0.05, 0.22), (5.43, 0.035, 0.07)] {
        if f * ratio < 9000.0 {
            let ph = rng.random() * 6.0;
            for i in 0..n {
                let t = i as f64 / SR;
                out[i] += amp * (TAU * f * ratio * t + ph).sin() * (-t / dec).exp();
            }
        }
    }
    for i in 0..n {
        let t = i as f64 / SR;
        out[i] *= (t / 0.005).min(1.0) * v * 0.5;
    }
    out
}

pub fn kalimba(f: f64, dur: f64, v: f64, rng: &mut NumpyRng) -> Vec<f64> {
    let n = nsec(dur + 1.6);
    let mut out = vec![0.0; n];
    for i in 0..n {
        let t = i as f64 / SR;
        out[i] = (TAU * f * t).sin() * (-t / 0.9).exp();
        out[i] += 0.35 * (TAU * f * 2.0 * t).sin() * (-t / 0.25).exp();
        out[i] += 0.2 * (TAU * f * 5.9 * t).sin() * (-t / 0.04).exp();
    }
    let click = rng.standard_normals(n);
    for i in 0..n {
        let t = i as f64 / SR;
        out[i] = (out[i] + click[i] * (-t / 0.003).exp() * 0.15) * (t / 0.003).min(1.0) * v * 0.55;
    }
    out
}

pub fn flute(dsp: &mut Dsp, f: f64, dur: f64, v: f64, rng: &mut NumpyRng, breath: f64, harm: (f64, f64)) -> Vec<f64> {
    let n = nsec(dur + 0.5);
    let mut acc = 0.0;
    let mut tone = vec![0.0; n];
    for i in 0..n {
        let t = i as f64 / SR;
        let vib = 1.0 + 0.005 * (TAU * 5.0 * t).sin() * ((t - 0.25) / 0.4).clamp(0.0, 1.0);
        acc += f * vib;
        let ph = TAU * acc / SR;
        tone[i] = ph.sin() + harm.0 * (2.0 * ph).sin() + harm.1 * (3.0 * ph).sin();
    }
    let noise = dsp.bandpass(&rng.standard_normals(n), f * 0.8, f * 3.0);
    let mut out = vec![0.0; n];
    for i in 0..n {
        let t = i as f64 / SR;
        let a = (t / 0.07).clamp(0.0, 1.0).powf(1.5);
        let rel = ((dur + 0.25 - t) / 0.25).clamp(0.0, 1.0);
        let chiff = (-t / 0.03).exp() * 0.6;
        out[i] = (tone[i] * a + noise[i] * breath * 3.0 * (a * 0.6 + chiff)) * rel * v * 0.42;
    }
    out
}

pub fn ocarina(dsp: &mut Dsp, f: f64, dur: f64, v: f64, rng: &mut NumpyRng) -> Vec<f64> {
    flute(dsp, f, dur, v, rng, 0.05, (0.06, 0.02))
}

pub fn bass(f: f64, dur: f64, v: f64) -> Vec<f64> {
    let n = nsec(dur + 0.6);
    let mut out = vec![0.0; n];
    for i in 0..n {
        let t = i as f64 / SR;
        let s = (TAU * f * t).sin()
            + 0.3 * (4.0 * std::f64::consts::PI * f * t).sin() * (-t / 0.3).exp()
            + 0.08 * (6.0 * std::f64::consts::PI * f * t).sin() * (-t / 0.1).exp();
        let rel = ((dur + 0.1 - t) / 0.3).clamp(0.0, 1.0);
        out[i] = s * (t / 0.006).min(1.0) * (-t / 1.6).exp() * rel * v * 0.6;
    }
    out
}

pub fn pad(f: f64, dur: f64, v: f64, rng: &mut NumpyRng) -> Vec<f64> {
    let n = nsec(dur + 1.5);
    let phases: Vec<f64> = (0..4).map(|_| rng.random() * 6.0).collect();
    let dets = [1.0, 1.003, 0.997, 2.001];
    let mut out = vec![0.0; n];
    for i in 0..n {
        let t = i as f64 / SR;
        let mut s = 0.0;
        for (d, ph) in dets.iter().zip(phases.iter()) {
            s += (TAU * f * d * t + ph).sin();
        }
        let a = (t / 0.9).clamp(0.0, 1.0) * ((dur + 1.2 - t) / 1.2).clamp(0.0, 1.0);
        out[i] = s * a * v * 0.08;
    }
    out
}

pub fn piano(f: f64, dur: f64, v: f64, rng: &mut NumpyRng) -> Vec<f64> {
    let n = nsec(dur + 2.5);
    let mut out = vec![0.0; n];
    for k in 1..7 {
        let kf = k as f64;
        let fk = f * kf * (1.0 + 0.0004 * kf * kf).sqrt();
        if fk > 8000.0 {
            break;
        }
        let amp = kf.powf(-1.3) / (1.0 + (fk / 2200.0).powi(2));
        let ph = rng.random() * 6.0;
        let dec = 2.6 / kf.powf(0.7);
        for i in 0..n {
            let t = i as f64 / SR;
            out[i] += amp * (TAU * fk * t + ph).sin() * (-t / dec).exp();
        }
    }
    for i in 0..n {
        let t = i as f64 / SR;
        let rel = if t < dur + 0.15 { 1.0 } else { (-(t - dur - 0.15) / 0.35).exp() };
        out[i] *= (t / 0.006).min(1.0) * rel * v * 0.5;
    }
    out
}

pub fn marimba(f: f64, dur: f64, v: f64) -> Vec<f64> {
    let n = nsec(dur + 1.0);
    let mut out = vec![0.0; n];
    for i in 0..n {
        let t = i as f64 / SR;
        let s = (TAU * f * t).sin() * (-t / 0.38).exp()
            + 0.25 * (TAU * 4.0 * f * t).sin() * (-t / 0.07).exp()
            + 0.08 * (TAU * 9.9 * f * t).sin() * (-t / 0.02).exp();
        out[i] = s * (t / 0.0015).min(1.0) * v * 0.5;
    }
    out
}

pub fn steel(f: f64, dur: f64, v: f64) -> Vec<f64> {
    let n = nsec(dur + 1.4);
    let mut out = vec![0.0; n];
    for i in 0..n {
        let t = i as f64 / SR;
        let idx = 1.1 * (-t / 0.12).exp();
        let s = (TAU * f * t + idx * (TAU * 2.0 * f * t).sin()).sin() * (-t / 0.7).exp();
        let s = s + 0.2 * (TAU * 3.0 * f * t).sin() * (-t / 0.15).exp();
        out[i] = s * (t / 0.003).min(1.0) * v * 0.42;
    }
    out
}

pub fn drum(f0: f64, dec: f64, v: f64, rng: &mut NumpyRng) -> Vec<f64> {
    drum_bend(f0, dec, v, rng, 0.45)
}

pub fn drum_bend(f0: f64, dec: f64, v: f64, rng: &mut NumpyRng, bend: f64) -> Vec<f64> {
    let n = nsec(dec * 6.0);
    let noise = rng.standard_normals(n);
    let mut acc = 0.0;
    let mut out = vec![0.0; n];
    for i in 0..n {
        let t = i as f64 / SR;
        let f = f0 * (1.0 + bend * (-t / 0.012).exp());
        acc += f;
        out[i] = (TAU * acc / SR).sin() * (-t / dec).exp();
        out[i] += noise[i] * (-t / 0.002).exp() * 0.12;
        out[i] *= (t / 0.001).min(1.0) * v * 0.3;
    }
    out
}

pub fn bird(rng: &mut NumpyRng) -> Vec<f64> {
    let k = rng.integers(2, 5) as usize;
    let base = rng.uniform(2400.0, 4200.0);
    let n = nsec(0.09 * k as f64 + 0.1);
    let mut out = vec![0.0; n];
    for j in 0..k {
        let mut acc = 0.0;
        let mut started = false;
        for i in 0..n {
            let tt = i as f64 / SR - j as f64 * 0.09;
            if !(0.0..0.06).contains(&tt) {
                continue;
            }
            if !started {
                acc = 0.0;
                started = true;
            }
            let fr = base * (1.0 + 0.35 * (std::f64::consts::PI * tt / 0.06).sin()) * (1.0 + 0.1 * j as f64);
            acc += fr;
            let env = (std::f64::consts::PI * tt / 0.06).sin().powi(2);
            out[i] += (TAU * acc / SR).sin() * env;
        }
    }
    for s in &mut out {
        *s *= 0.05;
    }
    out
}

pub fn pizz(f: f64, dur: f64, v: f64) -> Vec<f64> {
    let n = nsec(dur + 0.5);
    let mut out = vec![0.0; n];
    for k in 1..7 {
        let kf = k as f64;
        if f * kf >= 9000.0 {
            continue;
        }
        for i in 0..n {
            let t = i as f64 / SR;
            out[i] += (TAU * f * kf * t).sin() * (-t / (0.22 / kf.powf(0.6))).exp() / kf;
        }
    }
    for i in 0..n {
        let t = i as f64 / SR;
        out[i] *= (t / 0.002).min(1.0) * v * 0.45;
    }
    out
}

pub fn glock(f: f64, _dur: f64, v: f64) -> Vec<f64> {
    let n = nsec(1.6);
    let mut out = vec![0.0; n];
    for i in 0..n {
        let t = i as f64 / SR;
        let s = (TAU * f * t).sin() * (-t / 0.6).exp()
            + 0.3 * (TAU * f * 2.76 * t).sin() * (-t / 0.12).exp()
            + 0.1 * (TAU * f * 5.4 * t).sin() * (-t / 0.04).exp();
        out[i] = s * (t / 0.001).min(1.0) * v * 0.3;
    }
    out
}

pub fn shaker_raw(dsp: &mut Dsp, rng: &mut NumpyRng) -> Vec<f64> {
    let n = nsec(0.09);
    let noise = dsp.bandpass(&rng.standard_normals(n), 5000.0, 11000.0);
    let mut out = vec![0.0; n];
    for i in 0..n {
        let t = i as f64 / SR;
        out[i] = noise[i] * (t / 0.008).min(1.0) * (-t / 0.025).exp() * 0.2;
    }
    out
}

pub fn clap_raw(dsp: &mut Dsp, rng: &mut NumpyRng) -> Vec<f64> {
    let n = nsec(0.16);
    let noise = dsp.bandpass(&rng.standard_normals(n), 900.0, 3500.0);
    let mut out = vec![0.0; n];
    for i in 0..n {
        let t = i as f64 / SR;
        let mut env = 0.0;
        for o in [0.0, 0.009, 0.018] {
            if t >= o {
                env += (-((t - o).max(0.0)) / 0.006).exp();
            }
        }
        env = env / 3.0 + (-t / 0.05).exp() * 0.5;
        out[i] = noise[i] * env * 0.22;
    }
    out
}

pub fn splash_raw(dsp: &mut Dsp, rng: &mut NumpyRng) -> Vec<f64> {
    let n = nsec(1.2);
    let noise = dsp.bandpass(&rng.standard_normals(n), 3000.0, 12000.0);
    let mut out = vec![0.0; n];
    for i in 0..n {
        let t = i as f64 / SR;
        out[i] = noise[i] * (-t / 0.35).exp() * (t / 0.003).min(1.0) * 0.16;
    }
    out
}

#[allow(dead_code)]
pub fn woodblock(v: f64) -> Vec<f64> {
    let n = nsec(0.12);
    let mut out = vec![0.0; n];
    for i in 0..n {
        let t = i as f64 / SR;
        out[i] = ((TAU * 880.0 * t).sin() * (-t / 0.03).exp() + 0.5 * (TAU * 1390.0 * t).sin() * (-t / 0.015).exp()) * v * 0.18;
    }
    out
}

pub fn thump(v: f64) -> Vec<f64> {
    let n = nsec(0.3);
    let mut acc = 0.0;
    let mut out = vec![0.0; n];
    for i in 0..n {
        let t = i as f64 / SR;
        let f = 55.0 + 50.0 * (-t / 0.02).exp();
        acc += f;
        out[i] = (TAU * acc / SR).sin() * (-t / 0.12).exp() * (t / 0.004).min(1.0) * v * 0.45;
    }
    out
}

pub fn swell(dsp: &mut Dsp, beats: f64, beat: f64, v: f64, rng: &mut NumpyRng) -> Vec<f64> {
    let n = nsec(beats * beat);
    if n == 0 {
        return Vec::new();
    }
    let noise = dsp.bandpass(&rng.standard_normals(n), 2500.0, 9000.0);
    let mut out = vec![0.0; n];
    for i in 0..n {
        let t = i as f64 / (n as f64 - 1.0).max(1.0);
        out[i] = noise[i] * t.powf(2.5) * v * 0.12;
    }
    out
}

pub fn drip(f: f64) -> Vec<f64> {
    let n = nsec(0.25);
    let mut acc = 0.0;
    let mut out = vec![0.0; n];
    for i in 0..n {
        let t = i as f64 / SR;
        let fs = f * (1.0 + 1.5 * (-t / 0.02).exp());
        acc += fs;
        out[i] = (TAU * acc / SR).sin() * (-t / 0.05).exp() * 0.12;
    }
    out
}

/// Six cached hits per noise instrument, seeded `99 + slot` the way `_banked` does.
pub struct NoiseBank {
    pub shaker: [Vec<f64>; 6],
    pub clap: [Vec<f64>; 6],
    pub splash: [Vec<f64>; 6],
}

impl NoiseBank {
    pub fn build(dsp: &mut Dsp) -> Self {
        let mut shaker = std::array::from_fn(|_| Vec::new());
        let mut clap = std::array::from_fn(|_| Vec::new());
        let mut splash = std::array::from_fn(|_| Vec::new());
        for slot in 0..6 {
            let mut rng = NumpyRng::seed(slot as u64 + 99);
            shaker[slot] = shaker_raw(dsp, &mut rng);
            let mut rng = NumpyRng::seed(slot as u64 + 99);
            clap[slot] = clap_raw(dsp, &mut rng);
            let mut rng = NumpyRng::seed(slot as u64 + 99);
            splash[slot] = splash_raw(dsp, &mut rng);
        }
        Self { shaker, clap, splash }
    }

    pub fn shaker(&self, v: f64, rng: &mut NumpyRng) -> Vec<f64> {
        scale(&self.shaker[rng.integers(0, 6) as usize], v)
    }
    pub fn clap(&self, v: f64, rng: &mut NumpyRng) -> Vec<f64> {
        scale(&self.clap[rng.integers(0, 6) as usize], v)
    }
    pub fn splash(&self, v: f64, rng: &mut NumpyRng) -> Vec<f64> {
        scale(&self.splash[rng.integers(0, 6) as usize], v)
    }
}

fn scale(x: &[f64], v: f64) -> Vec<f64> {
    x.iter().map(|s| s * v).collect()
}

pub fn voice(name: &str, dsp: &mut Dsp, f: f64, dur: f64, v: f64, rng: &mut NumpyRng) -> Vec<f64> {
    match name {
        "pizz" => pizz(f, dur, v),
        "glock" => glock(f, dur, v),
        "piano" => piano(f, dur, v, rng),
        "marimba" => marimba(f, dur, v),
        "steel" => steel(f, dur, v),
        "box" => music_box(f, dur, v, rng),
        "kal" | "kalimba" => kalimba(f, dur, v, rng),
        "flute" => flute(dsp, f, dur, v, rng, 0.10, (0.22, 0.06)),
        "ocarina" => ocarina(dsp, f, dur, v, rng),
        _ => Vec::new(),
    }
}
