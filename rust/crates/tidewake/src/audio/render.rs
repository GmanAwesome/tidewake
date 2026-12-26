//! `music.render` and `music.mix`: the v9 arrangement, stems, reverb, and limiter.

use super::dsp::{interp_period, percentile_linear, py_iround, Dsp, Track, SR};
use super::instruments::{bass, bird, drip, drum, glock, kalimba, marimba, music_box, pad, piano, pizz, swell, thump, voice, NoiseBank};
use super::numpy_rng::NumpyRng;
use super::score_data::{song, Scale, Song, FORM_NAME};

const MAJOR: [i32; 7] = [0, 2, 4, 5, 7, 9, 11];
const MINOR: [i32; 7] = [0, 2, 3, 5, 7, 8, 10];

pub struct Rendered {
    pub pcm: Vec<i16>,
    pub rate: u32,
    pub peak: f64,
    pub rms: f64,
    pub nans: u32,
}

pub fn song_samples(name: &str) -> usize {
    let Some(song) = song(name) else { return 0 };
    let beat = 60.0 / song.bpm;
    let bars: usize = song.form.iter().map(|i| song.ch(FORM_NAME[*i as usize]).len()).sum();
    (bars as f64 * 4.0 * beat * SR).round() as usize
}

pub fn render_song(name: &str) -> Rendered {
    render_limited(name, None)
}

/// First `seconds` of the real arrangement. Tests and the compare tool use this;
/// the game renders the full loop on a background thread.
#[allow(dead_code)]
pub fn preview(name: &str, seconds: f64) -> Rendered {
    let full = song_samples(name);
    let n = ((seconds * SR).round() as usize).min(full).max(1);
    render_limited(name, Some(n))
}

fn render_limited(name: &str, limit: Option<usize>) -> Rendered {
    let Some(song) = song(name) else {
        return Rendered { pcm: Vec::new(), rate: SR as u32, peak: 0.0, rms: 0.0, nans: 0 };
    };
    let mut dsp = Dsp::new();
    let bank = noise_bank();
    let mut rng = NumpyRng::seed(7);
    let beat = 60.0 / song.bpm;
    let sw = song.swing;
    let full = song_samples(name);
    let n = limit.unwrap_or(full).min(full).max(1);
    let mut hand = Track::new(n);
    let mut lead = Track::new(n);
    let mut keys = Track::new(n);
    let mut piano_t = Track::new(n);
    let mut bass_t = Track::new(n);
    let mut perc = Track::new(n);
    let mut pad_t = Track::new(n);
    let mut cave = Track::new(n);
    let mut amb = Track::new(n);

    let at = |b: f64| -> usize {
        let whole = b.div_euclid(1.0);
        let fr0 = b.rem_euclid(1.0);
        let fr = if fr0 < 0.5 {
            fr0 * (0.5 + sw) / 0.5
        } else {
            0.5 + sw + (fr0 - 0.5) * (0.5 - sw) / 0.5
        };
        py_iround((whole + fr) * beat * SR)
    };

    let sections: Vec<(u8, &str)> = song.form.iter().map(|&i| (i, FORM_NAME[i as usize])).collect();
    for (si, &(form_i, name)) in sections.iter().enumerate() {
        let mel = song.mel(name);
        let chords = song.ch(name);
        let nb = chords.len();
        let last = si + 1 == sections.len();
        let big = name == "A" || name == "A2" || (name == "intro" && song.bigintro);
        let home = song.root + if last { song.lift } else { 0 };
        let hmode = song.mode;
        let (root, mode) = {
            let mut root = home;
            let mut mode = hmode;
            if name == "B" {
                if let Some(bm) = song.bkey_mode {
                    root = home + song.bkey_off;
                    mode = bm;
                }
                if song.breg != 0 {
                    root += song.breg;
                }
            }
            (root, mode)
        };
        let nxt = sections[(si + 1) % sections.len()].1;
        let mut nroot = song.root + if si + 1 == sections.len() - 1 { song.lift } else { 0 };
        let mut nmode = song.mode;
        if nxt == "B" {
            if let Some(bm) = song.bkey_mode {
                nroot += song.bkey_off;
                nmode = bm;
            }
        }
        let b0 = section_start(&sections, si, song);
        if at(b0) >= n {
            break;
        }
        let lead_spec = song.lead.get(form_i as usize).copied().unwrap_or("piano");
        let mut b = b0;
        let mut hist: Vec<i32> = Vec::new();
        let mut onsets: Vec<f64> = Vec::new();
        for &(deg, d) in mel {
            if at(b) >= n {
                break;
            }
            if let Some(deg) = deg {
                let deg = deg as i32;
                onsets.push(b);
                let bar_i = (((b - b0) / 4.0).floor() as usize).min(nb.saturating_sub(1));
                let cdb = chords[bar_i];
                let (kroot, kmode) = if cdb == 99 { (home, hmode) } else { (root, mode) };
                let dom = (cdb == 99 || cdb.rem_euclid(7) == 4) && kmode == Scale::Minor;
                let raised = dom && deg.rem_euclid(7) == 6;
                let m = pitch(deg, kroot + 12, kmode) + i32::from(raised);
                let parts: Vec<&str> = lead_spec.split('/').collect();
                let half = (((b - b0) / 16.0).floor() as usize) % parts.len().max(1);
                let ld = parts[half];
                let acc = if on_beat(b, 2.0) { 1.0 } else { 0.85 };
                let whim = song.whim && name != "intro";
                let play = if whim && d <= 0.5 { d * 0.7 } else { d };
                if whim && d >= 0.5 && on_beat(b, 1.0) && rng.random() < 0.2 {
                    let step = if rng.random() < 0.5 { 1 } else { -1 };
                    let gm = pitch(deg + step, kroot + 12, kmode);
                    let start = at(b).saturating_sub((0.055 * SR) as usize);
                    lead.add(music_box(hz(gm + 12), 0.12 * beat, 0.3, &mut rng), start, 0.25, 0.0);
                }
                if whim && d >= 2.0 {
                    for (j, e) in [deg + 4, deg + 2, deg + 7].into_iter().enumerate() {
                        let f = hz(pitch(e, kroot + 24, kmode));
                        keys.add(glock(f, 0.25 * beat, 0.5 - 0.08 * j as f64), at(b + d - 1.0 + j as f64 * 0.25), 0.5 - 0.3 * j as f64, 0.0);
                    }
                }
                let layered = ld.contains('+');
                let pans = [0.12, -0.22, 0.3];
                for (j, inst) in ld.split('+').enumerate() {
                    let mm = if (matches!(inst, "kal" | "piano") && layered) || (inst == "piano" && name == "intro") {
                        m - 12
                    } else {
                        m
                    };
                    let vv = 0.8 * acc * if j == 0 { 1.0 } else { 0.5 };
                    let dur = if layered || j == 0 { play } else { d };
                    let tone = voice(inst, &mut dsp, hz(mm), dur * beat, vv, &mut rng);
                    lead.add(tone, at(b), pans[j.min(2)], 0.0);
                }
                if name == "A2" || name == "B" || last {
                    if d >= 1.0 {
                        let th = pitch(deg - 2, kroot + 12, kmode);
                        let tone = if song.jungle {
                            music_box(hz(th), d * beat, 0.32, &mut rng)
                        } else {
                            voice("flute", &mut dsp, hz(th), d * beat, 0.32, &mut rng)
                        };
                        keys.add(tone, at(b), -0.35, 0.0);
                    }
                }
                if song.cave {
                    let mut drop = drip(hz(m + 12));
                    for s in &mut drop {
                        *s *= 0.5;
                    }
                    cave.add(drop, at(b + 0.75), rng.uniform(-0.7, 0.7), 0.0);
                }
                hist.push(deg);
                if d >= 2.0 && hist.len() >= 3 && name != "intro" {
                    let prev = hist.len() - 1;
                    let start = prev.saturating_sub(3);
                    for (j, &e) in hist[start..prev].iter().enumerate() {
                        let f = hz(pitch(e, kroot, kmode));
                        let tone = if song.jungle || song.bounce != 1.0 {
                            marimba(f, beat * 0.5, 0.42)
                        } else {
                            kalimba(f, beat * 0.5, 0.42, &mut rng)
                        };
                        keys.add(tone, at(b + 0.5 + j as f64 * 0.5), 0.45, 0.0);
                    }
                }
            }
            b += d;
        }

        for (k, &cdeg) in chords.iter().enumerate() {
            let bb = b0 + 4.0 * k as f64;
            if at(bb) >= n {
                break;
            }
            let fill = k + 1 == nb;
            let ps = cinfo(cdeg, if name == "B" { root - song.breg } else { root }, mode, home, hmode);
            let tri = voice_chord(&ps[..3], home + 2);
            let sev = voice_chord(&ps, home + 2);
            let r = (ps[0] - home).rem_euclid(12) + home - 24;
            let fifth = r + (ps[2] - ps[0]);
            let ncd = if k + 1 < nb { chords[k + 1] } else { song.ch(nxt)[0] };
            let nps = if k + 1 < nb {
                cinfo(ncd, root, mode, home, hmode)
            } else {
                cinfo(ncd, nroot, nmode, home, hmode)
            };
            let nr = (nps[0] - home).rem_euclid(12) + home - 24;
            let build = song.jungle && name == "B" && k >= 4;
            let calm = ((name == "intro" || name == "B") && !build && !big) || song.cave;
            let ramp = if build { (k as f64 - 3.0) / 4.0 } else { 1.0 };
            if calm || !song.jungle {
                let mut open = piano(hz(r + 12), 3.8 * beat, 0.5, &mut rng);
                add_same(&mut open, &piano(hz(fifth + 12), 3.8 * beat, 0.4, &mut rng));
                piano_t.add(open, at(bb), -0.2, 0.0);
                for (i, &p_) in sev.iter().enumerate() {
                    piano_t.add(
                        piano(hz(p_), (3.6 - 0.25 * i as f64) * beat, 0.3, &mut rng),
                        at(bb + 0.25 * i as f64),
                        -0.1 + 0.12 * i as f64,
                        0.0,
                    );
                }
                if !calm {
                    for (i, s) in [0, 1, 2, 3, 2, 1].into_iter().enumerate() {
                        piano_t.add(piano(hz(sev[s] + 12), beat * 0.6, 0.14, &mut rng), at(bb + 1.0 + i as f64 * 0.5), 0.25, 0.0);
                    }
                }
            } else {
                let mut chord = Vec::new();
                for &p_ in &sev {
                    add_same(&mut chord, &piano(hz(p_), 1.5 * beat, 0.2, &mut rng));
                }
                piano_t.add(chord, at(bb), -0.15, 0.0);
            }

            let third = r + (ps[1] - ps[0]);
            let fif = r + (ps[2] - ps[0]);
            let octv = r + 12;
            let hits: Vec<f64> = onsets.iter().copied().filter(|o| *o >= bb && *o < bb + 4.0).map(|o| o - bb).collect();
            let gap2 = !hits.iter().any(|h| *h >= 2.0 && *h < 4.0);
            let moving = (nr - r).rem_euclid(12) != 0;
            let appr = if nr > r { nr - 1 } else { nr + 1 };
            let walk = if moving {
                if (nr - third).abs() < (nr - fif).abs() { third } else { fif }
            } else {
                fif
            };
            let steps = bass_steps(calm, fill, moving, gap2, k, r, third, fif, octv, appr, walk);
            for (bt, nt, dd, vv) in steps {
                if build && fill && bt >= 3.25 {
                    continue;
                }
                let mut x = bass(hz(nt), dd * beat, vv * ramp.sqrt() * song.bounce);
                let pl = (0.03 * SR) as usize;
                let pl = pl.min(x.len());
                for i in 0..pl {
                    let t = i as f64 / SR;
                    x[i] += (std::f64::consts::TAU * hz(nt) * 3.0 * t).sin() * (-t / 0.008).exp() * 0.2 * vv;
                }
                bass_t.add(x, at(bb + bt), 0.0, 0.0);
            }
            if song.pad != 0.0 {
                let mut chord = Vec::new();
                for &p_ in &tri {
                    add_same(&mut chord, &pad(hz(p_), 4.0 * beat, 1.0, &mut rng));
                }
                pad_t.add(chord, at(bb), -0.25, 0.012);
            }
            if song.jungle && (big || build) {
                for (i, s) in [0usize, 1, 2, 0, 1, 2, 0, 2].into_iter().enumerate() {
                    let pan = if i % 2 == 0 { 0.3 } else { -0.35 };
                    if song.whim {
                        let hop = if i == 2 || i == 5 { 12 } else { 0 };
                        let vel = if i == 0 || i == 3 || i == 6 { 0.42 } else { 0.26 };
                        keys.add(pizz(hz(tri[s] - 12 + hop), beat * 0.25, vel), at(bb + i as f64 / 2.0), pan, 0.0);
                    } else {
                        let vel = if i == 0 || i == 3 || i == 6 { 0.4 } else { 0.24 };
                        keys.add(kalimba(hz(tri[s] - 12), beat * 0.5, vel, &mut rng), at(bb + i as f64 / 2.0), pan, 0.0);
                    }
                }
                if song.whim && k % 4 == 1 && k + 1 < nb {
                    let base = if cdeg == 99 { 4 } else { cdeg };
                    for j in 0..4 {
                        let f = hz(pitch(base + 7 - j, root + 12, mode));
                        keys.add(music_box(f, 0.25 * beat, 0.28, &mut rng), at(bb + 3.0 + j as f64 / 4.0), 0.45 - 0.2 * j as f64, 0.0);
                    }
                }
                if k % 2 == 1 {
                    for st in [2.5, 3.5] {
                        let mut stab = Vec::new();
                        for &p_ in &tri {
                            add_same(&mut stab, &marimba(hz(p_), beat * 0.4, 0.3));
                        }
                        keys.add(stab, at(bb + st), 0.4, 0.0);
                    }
                }
            }
            let pv = song.perc;
            if pv != 0.0 && (big || build || (song.jungle && name == "B")) {
                let soft = name == "B" && !build;
                let steps_n = if song.jungle { 16 } else { 8 };
                let div = if song.jungle { 4.0 } else { 2.0 };
                for e in 0..steps_n {
                    let q = e as f64 / div;
                    let mut v = if song.jungle {
                        if e % 4 == 2 { 0.9 } else if e % 2 == 0 { 0.3 } else { 0.45 }
                    } else if e % 2 == 0 {
                        0.55
                    } else {
                        1.0
                    };
                    if fill && q >= 2.0 {
                        v = if song.jungle { 0.7 + 0.05 * e as f64 } else { v };
                    }
                    if build && fill && q >= 3.25 {
                        continue;
                    }
                    let amp = v * pv * (if soft { 0.5 } else { 0.8 }) * ramp;
                    perc.add(bank.shaker(amp, &mut rng), at(bb + q), 0.4, 0.0);
                }
                let hi = (390.0, 0.06);
                let lo = (280.0, 0.08);
                let cg = (175.0, 0.14);
                let mut patt: Vec<(f64, f64, f64, f64)> = Vec::new();
                if soft {
                    patt.push((0.0, cg.0, cg.1, 0.6));
                    patt.push((2.0, cg.0, cg.1, 0.45));
                } else if build {
                    let step = if k < 6 { 0.5 } else { 0.25 };
                    let count = (4.0 / step) as i32;
                    for q in 0..count {
                        let bt = q as f64 * step;
                        if fill && bt >= 3.25 {
                            continue;
                        }
                        let drum = if q % 2 == 0 { lo } else { hi };
                        patt.push((bt, drum.0, drum.1, 0.3 + 0.6 * ramp * bt / 4.0));
                    }
                } else {
                    for (bt, drum, vv) in [(0.0, cg, 0.8), (1.0, lo, 0.65), (2.0, cg, 0.7), (3.0, lo, 0.65), (1.5, hi, 0.3), (3.5, hi, 0.35)] {
                        patt.push((bt, drum.0, drum.1, vv));
                    }
                }
                if fill && !soft && !build {
                    for j in 0..4 {
                        let drum = if j % 2 == 0 { hi } else { lo };
                        patt.push((3.0 + j as f64 / 4.0, drum.0, drum.1, 0.45 + 0.1 * j as f64));
                    }
                }
                for (bt, f0, dc, vv) in patt {
                    let pan = if f0 > 300.0 { 0.3 } else if f0 > 200.0 { -0.25 } else { -0.05 };
                    hand.add(drum(f0, dc, vv * pv, &mut rng), at(bb + bt), pan, 0.0);
                }
                if song.jungle && !soft {
                    let kicks: Vec<f64> = if build {
                        if k < 7 { vec![0.0, 2.0] } else { vec![0.0, 0.5, 1.0, 1.5, 2.0, 2.5, 3.0] }
                    } else if fill {
                        vec![0.0, 1.0, 2.0, 3.0]
                    } else {
                        vec![0.0, 2.0]
                    };
                    for kb in kicks {
                        perc.add(thump(0.95 * pv * ramp), at(bb + kb), 0.0, 0.0);
                    }
                    for cb in [1.0, 3.0] {
                        if !(build && fill && cb == 3.0) {
                            perc.add(bank.clap(0.7 * pv * ramp, &mut rng), at(bb + cb), 0.1, 0.0);
                        }
                    }
                    if fill && nxt != "intro" {
                        let beats = if build { 3.25 } else { 4.0 };
                        perc.add(swell(&mut dsp, beats, beat, pv * 1.4, &mut rng), at(bb), 0.0, 0.01);
                    }
                }
                if song.jungle && k == 0 && big {
                    perc.add(bank.splash(pv, &mut rng), at(bb), 0.0, 0.008);
                    let mut stab = Vec::new();
                    for &p_ in &tri {
                        add_same(&mut stab, &marimba(hz(p_), beat, 0.45));
                    }
                    keys.add(stab, at(bb), 0.2, 0.0);
                }
            }
            if fill {
                for j in 0..4 {
                    if song.jungle {
                        let f = hz(pitch(3 + j, nroot + 12, nmode));
                        keys.add(glock(f, beat * 0.25, 0.4 + 0.05 * j as f64), at(bb + 3.0 + j as f64 / 4.0), -0.3, 0.0);
                        keys.add(marimba(hz(pitch(-4 + j, nroot, nmode)), beat * 0.25, 0.3), at(bb + 3.0 + j as f64 / 4.0), 0.2, 0.0);
                    } else {
                        keys.add(
                            kalimba(hz(pitch(-3 + j, nroot, nmode)), beat * 0.25, 0.28 + 0.04 * j as f64, &mut rng),
                            at(bb + 3.0 + j as f64 / 4.0),
                            0.2,
                            0.0,
                        );
                    }
                }
            }
            if !song.cave && rng.random() < if song.jungle { 0.55 } else { 0.2 } {
                // bird() draws first, then the onset, then the pan. Same order as the Python call.
                let chirp = bird(&mut rng);
                let when = rng.integers(0, 8) as f64 / 2.0;
                let pan = rng.uniform(-0.9, 0.9);
                amb.add(chirp, at(bb + when), pan, 0.0);
            }
            if song.cave {
                cave.add(pad(hz(pitch(0, root - 24, mode)), 4.0 * beat, 3.0, &mut rng), at(bb), 0.0, 0.02);
                for _ in 0..2 {
                    let f = rng.uniform(900.0, 2200.0);
                    let when = rng.integers(0, 8) as f64 / 2.0;
                    let pan = rng.uniform(-0.9, 0.9);
                    cave.add(drip(f), at(bb + when), pan, 0.0);
                }
            }
        }
    }

    let (hl, hr) = dsp.reverb(n, song.rt, 7);
    let duck = duck_env(&lead);
    let perc_g = if song.jungle { 1.75 } else { 1.2 };
    let bass_g = (if song.jungle { 1.05 } else { 0.9 }) * 0.85;
    let hand_g = perc_g * 0.84;
    // Owned so each track's f32 buffers free as soon as that stem is mixed in.
    let spec = [
        (hand, hand_g, 0.4, true),
        (lead, 0.62, 1.25, false),
        (keys, 0.8, 1.0, false),
        (piano_t, 0.75, 1.2, false),
        (bass_t, bass_g, 0.25, true),
        (perc, perc_g, 0.4, false),
        (pad_t, song.pad, 1.4, false),
        (cave, 1.0, 2.0, false),
        (amb, 3.0, 1.5, false),
    ];
    // Fold each stem into one f32 mix and drop it before the next convolution.
    // Keeping every f64 stem until the limiter peaked near 1.8 GB on Undertide.
    let mut mix_l = vec![0f32; n];
    let mut mix_r = vec![0f32; n];
    let dry_k = 1.0 - song.verb * 0.5;
    for (tr, gain, send, ducked) in spec {
        if gain == 0.0 || tr.silent() {
            continue;
        }
        let wet_k = song.verb * send * 1.6;
        let dref = if ducked { Some(duck.as_slice()) } else { None };
        let (dl, dr) = scaled(&tr, gain, dref);
        let wl = dsp.conv_loop(&dl, &hl);
        for i in 0..n {
            let wet = wl.get(i).copied().unwrap_or(0.0);
            mix_l[i] += (dl[i] * dry_k + wet * wet_k) as f32;
        }
        drop(dl);
        drop(wl);
        let wr = dsp.conv_loop(&dr, &hr);
        for i in 0..n {
            let wet = wr.get(i).copied().unwrap_or(0.0);
            mix_r[i] += (dr[i] * dry_k + wet * wet_k) as f32;
        }
        drop(dr);
        drop(wr);
    }
    let (pcm, peak, rms, nans) = limit_mix(&mix_l, &mix_r);
    Rendered { pcm, rate: SR as u32, peak, rms, nans }
}

fn noise_bank() -> &'static NoiseBank {
    static BANK: std::sync::OnceLock<NoiseBank> = std::sync::OnceLock::new();
    BANK.get_or_init(|| {
        let mut dsp = Dsp::new();
        NoiseBank::build(&mut dsp)
    })
}

fn section_start(sections: &[(u8, &str)], si: usize, song: &Song) -> f64 {
    let mut b = 0.0;
    for &(i, _) in sections.iter().take(si) {
        b += 4.0 * song.ch(FORM_NAME[i as usize]).len() as f64;
    }
    b
}

fn on_beat(b: f64, m: f64) -> bool {
    let r = b.rem_euclid(m);
    r < 1e-8 || (m - r) < 1e-8
}

fn pitch(deg: i32, root: i32, mode: Scale) -> i32 {
    let scale = if mode == Scale::Major { &MAJOR } else { &MINOR };
    let o = deg.div_euclid(7);
    let d = deg.rem_euclid(7) as usize;
    root + 12 * o + scale[d]
}

fn hz(m: i32) -> f64 {
    440.0 * 2f64.powf((m as f64 - 69.0) / 12.0)
}

fn cinfo(cd: i32, rt: i32, md: Scale, home: i32, hmode: Scale) -> [i32; 4] {
    let (cd, rt, md) = if cd == 99 { (4, home, hmode) } else { (cd, rt, md) };
    let mut ps = [0, 2, 4, 6].map(|i| pitch(cd + i, rt, md));
    if cd.rem_euclid(7) == 4 && md == Scale::Minor {
        ps[1] += 1;
    }
    ps
}

fn voice_chord(pitches: &[i32], lo: i32) -> Vec<i32> {
    let mut v: Vec<i32> = pitches.iter().map(|p| lo + (p - lo).rem_euclid(12)).collect();
    v.sort();
    v
}

fn add_same(acc: &mut Vec<f64>, x: &[f64]) {
    if acc.len() < x.len() {
        acc.resize(x.len(), 0.0);
    }
    for (a, b) in acc.iter_mut().zip(x.iter()) {
        *a += *b;
    }
}

#[allow(clippy::too_many_arguments)]
fn bass_steps(
    calm: bool,
    fill: bool,
    moving: bool,
    gap2: bool,
    k: usize,
    r: i32,
    third: i32,
    fif: i32,
    octv: i32,
    appr: i32,
    walk: i32,
) -> Vec<(f64, i32, f64, f64)> {
    if calm {
        let mut steps = vec![(0.0, r, 1.9, 0.7), (2.0, fif, 1.4, 0.5)];
        if fill || moving {
            steps.push((3.5, if moving { appr } else { octv }, 0.45, 0.45));
        }
        return steps;
    }
    let mut steps = match k % 4 {
        0 => vec![(0.0, r, 0.9, 1.0), (1.0, fif, 0.9, 0.7), (2.0, octv, 0.45, 0.8), (2.5, fif, 0.45, 0.6)],
        1 => vec![(0.0, r, 1.4, 1.0), (1.5, r, 0.45, 0.55), (2.0, third, 0.9, 0.75)],
        2 => vec![(0.0, r, 0.9, 1.0), (1.0, third, 0.45, 0.65), (1.5, fif, 0.45, 0.6), (2.0, octv, 0.9, 0.8)],
        _ => vec![(0.0, r, 0.9, 1.0), (1.0, fif, 0.9, 0.7), (2.0, octv, 0.45, 0.75), (2.5, fif, 0.45, 0.6)],
    };
    if gap2 && !fill {
        steps = vec![steps[0], (1.0, fif, 0.9, 0.7), (2.0, third, 0.45, 0.7), (2.5, fif, 0.45, 0.65)];
    }
    if fill {
        steps = vec![
            (0.0, r, 0.9, 1.0),
            (1.0, fif, 0.45, 0.7),
            (1.5, octv, 0.45, 0.7),
            (2.0, fif, 0.45, 0.7),
            (2.5, third, 0.45, 0.65),
        ];
    }
    steps.push((3.0, walk, 0.45, 0.7));
    steps.push((3.5, if moving { appr } else { r }, 0.45, 0.65));
    steps
}

fn duck_env(lead: &Track) -> Vec<f64> {
    let n = lead.l.len();
    let blk = 512usize;
    let nbk = n.div_ceil(blk).max(1);
    let mut e = vec![0.0; nbk];
    for i in 0..n {
        let v = lead.l[i].abs().max(lead.r[i].abs()) as f64;
        let b = i / blk;
        if v > e[b] {
            e[b] = v;
        }
    }
    for _ in 0..4 {
        let prev = e.clone();
        for i in 0..nbk {
            let a = prev[(i + nbk - 1) % nbk];
            let c = prev[(i + 1) % nbk];
            e[i] = (a + 2.0 * prev[i] + c) / 4.0;
        }
    }
    let p = percentile_linear(e.clone(), 95.0);
    for v in &mut e {
        *v = (*v / (p + 1e-9)).clamp(0.0, 1.0);
    }
    let xp: Vec<f64> = (0..nbk).map(|i| i as f64 + 0.5).collect();
    let fp: Vec<f64> = e.iter().map(|v| 1.0 - 0.3 * v).collect();
    let xs: Vec<f64> = (0..n).map(|i| i as f64 / blk as f64).collect();
    interp_period(&xs, &xp, &fp, nbk as f64)
}

fn scaled(tr: &Track, gain: f64, duck: Option<&[f64]>) -> (Vec<f64>, Vec<f64>) {
    let n = tr.l.len();
    let mut l = vec![0.0; n];
    let mut r = vec![0.0; n];
    for i in 0..n {
        let d = duck.map(|v| v[i]).unwrap_or(1.0);
        l[i] = tr.l[i] as f64 * gain * d;
        r[i] = tr.r[i] as f64 * gain * d;
    }
    (l, r)
}

fn limit_mix(mix_l: &[f32], mix_r: &[f32]) -> (Vec<i16>, f64, f64, u32) {
    let n = mix_l.len();
    if n == 0 {
        return (Vec::new(), 0.0, 0.0, 0);
    }
    let mut l: Vec<f64> = mix_l.iter().map(|s| *s as f64).collect();
    let mut r: Vec<f64> = mix_r.iter().map(|s| *s as f64).collect();
    let mut nans = 0u32;
    let mut peak = 0.0f64;
    for s in l.iter().chain(r.iter()) {
        if s.is_finite() {
            peak = peak.max(s.abs());
        } else {
            nans += 1;
        }
    }
    if nans > 0 || peak < 1e-12 {
        return (vec![0; n * 2], 0.0, 0.0, nans.max(1));
    }
    let drive = peak / 1.25 + 1e-9;
    for s in l.iter_mut().chain(r.iter_mut()) {
        *s /= drive;
    }
    let blk = 256usize;
    let nb = n / blk + 1;
    let mut pk = vec![0.0; nb];
    for i in 0..n {
        let v = l[i].abs().max(r[i].abs());
        let b = i / blk;
        if v > pk[b] {
            pk[b] = v;
        }
    }
    let src = pk.clone();
    for i in 0..nb {
        pk[i] = src[i].max(src[(i + nb - 1) % nb]);
    }
    let src = pk.clone();
    for i in 0..nb {
        let mut m = 0.0f64;
        for s in -2..=2 {
            let j = (i as isize + s).rem_euclid(nb as isize) as usize;
            m = m.max(src[j]);
        }
        pk[i] = m;
    }
    let mut g: Vec<f64> = pk.iter().map(|p| (0.8 / p.max(1e-9)).min(1.0)).collect();
    for _ in 0..3 {
        let src = g.clone();
        for i in 0..nb {
            let avg = (src[(i + nb - 1) % nb] + src[i] + src[(i + 1) % nb]) / 3.0;
            g[i] = src[i].min(avg);
        }
    }
    let xp: Vec<f64> = (0..nb).map(|i| i as f64 + 0.5).collect();
    let xs: Vec<f64> = (0..n).map(|i| i as f64 / blk as f64).collect();
    let gs = interp_period(&xs, &xp, &g, nb as f64);
    for i in 0..n {
        l[i] = (l[i] * gs[i] / 0.95).tanh() * 0.95;
        r[i] = (r[i] * gs[i] / 0.95).tanh() * 0.95;
    }
    peak = 0.0;
    for s in l.iter().chain(r.iter()) {
        if s.is_finite() {
            peak = peak.max(s.abs());
        } else {
            nans += 1;
        }
    }
    let scale = if peak > 0.0 { 0.89 / peak } else { 0.0 };
    let mut pcm = Vec::with_capacity(n * 2);
    let mut rms = 0.0;
    let mut out_peak = 0.0f64;
    for i in 0..n {
        for mut s in [l[i], r[i]] {
            s *= scale;
            if !s.is_finite() {
                nans += 1;
                pcm.push(0);
                continue;
            }
            out_peak = out_peak.max(s.abs());
            rms += s * s;
            pcm.push((s * 32767.0).trunc().clamp(-32767.0, 32767.0) as i16);
        }
    }
    rms = (rms / (n as f64 * 2.0).max(1.0)).sqrt();
    (pcm, out_peak, rms, nans)
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::super::score_data::ALL_SONGS;

    #[test]
    fn arrangement_lengths_match_numpy() {
        let expect = [
            ("windward", 2_744_000usize),
            ("lighttide", 3_256_615),
            ("dusktide", 3_528_000),
            ("brightreef", 2_976_750),
            ("emberglow", 3_292_800),
            ("cave", 2_940_000),
            ("firstlight", 3_221_217),
            ("undertide", 4_490_182),
            ("rainwake", 3_799_385),
            ("highmere", 3_342_316),
        ];
        for (name, n) in expect {
            assert_eq!(song_samples(name), n, "{name}");
        }
        assert_eq!(ALL_SONGS.len(), 10);
    }

    #[test]
    fn dump_full_when_asked() {
        let Ok(spec) = std::env::var("TIDEWAKE_AUDIO_FULL") else { return };
        let Ok(dir) = std::env::var("TIDEWAKE_AUDIO_OUT") else { return };
        let dir = std::path::PathBuf::from(dir);
        let _ = std::fs::create_dir_all(&dir);
        let names: Vec<&str> = if spec == "all" { ALL_SONGS.to_vec() } else { spec.split(',').map(str::trim).filter(|s| !s.is_empty()).collect() };
        for name in names {
            let started = std::time::Instant::now();
            let rendered = render_song(name);
            println!("render {name} {:.3}s", started.elapsed().as_secs_f64());
            let bytes: Vec<u8> = rendered.pcm.iter().flat_map(|s| s.to_le_bytes()).collect();
            std::fs::write(dir.join(format!("{name}-full.pcm")), bytes).unwrap();
            std::fs::write(
                dir.join(format!("{name}-full.txt")),
                format!("peak {}\nrms {}\nnans {}\nframes {}\n", rendered.peak, rendered.rms, rendered.nans, rendered.pcm.len() / 2),
            )
            .unwrap();
        }
    }

    #[test]
    fn dump_previews_when_asked() {
        let Ok(dir) = std::env::var("TIDEWAKE_AUDIO_OUT") else { return };
        let dir = std::path::PathBuf::from(dir);
        let _ = std::fs::create_dir_all(&dir);
        for name in ALL_SONGS {
            let rendered = preview(name, 3.0);
            let path = dir.join(format!("{name}.pcm"));
            let bytes: Vec<u8> = rendered.pcm.iter().flat_map(|s| s.to_le_bytes()).collect();
            std::fs::write(path, bytes).unwrap();
            std::fs::write(dir.join(format!("{name}.txt")), format!("peak {}\nrms {}\nnans {}\n", rendered.peak, rendered.rms, rendered.nans)).unwrap();
        }
    }

    #[test]
    fn each_song_preview_is_audible_and_clean() {
        for name in ALL_SONGS {
            let rendered = preview(name, 3.0);
            assert_eq!(rendered.nans, 0, "{name} produced NaNs");
            assert!(rendered.pcm.len() > 8, "{name} was empty");
            assert!(rendered.rms > 0.01, "{name} rms {} is silent", rendered.rms);
            assert!(rendered.peak > 0.2, "{name} peak {} is too quiet", rendered.peak);
            assert!(rendered.peak <= 0.891, "{name} peak {} clips", rendered.peak);
            assert!(rendered.pcm.iter().all(|s| s.wrapping_abs() < 30000), "{name} hard-clipped");
        }
    }
}
