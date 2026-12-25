//! Filters, circular reverb, and the mix bus from `music.py`.

use rustfft::num_complex::Complex;
use rustfft::FftPlanner;

use super::numpy_rng::NumpyRng;

pub const SR: f64 = 44_100.0;

pub struct Dsp {
    planner: FftPlanner<f64>,
}

impl Dsp {
    pub fn new() -> Self {
        Self { planner: FftPlanner::new() }
    }

    pub fn lowpass(&mut self, x: &[f64], fc: f64) -> Vec<f64> {
        let n = x.len();
        if n == 0 {
            return Vec::new();
        }
        let mut spec = self.rfft(x);
        for (k, bin) in spec.iter_mut().enumerate() {
            let fr = k as f64 * SR / n as f64;
            *bin /= 1.0 + (fr / fc).powi(4);
        }
        self.irfft(&spec, n)
    }

    pub fn bandpass(&mut self, x: &[f64], lo: f64, hi: f64) -> Vec<f64> {
        let n = x.len();
        if n == 0 {
            return Vec::new();
        }
        let mut spec = self.rfft(x);
        for (k, bin) in spec.iter_mut().enumerate() {
            let fr = k as f64 * SR / n as f64 + 1.0;
            *bin /= (1.0 + (fr / hi).powi(4)) * (1.0 + (lo / fr).powi(4));
        }
        self.irfft(&spec, n)
    }

    fn rfft(&mut self, input: &[f64]) -> Vec<Complex<f64>> {
        let n = input.len();
        let mut buf: Vec<Complex<f64>> = input.iter().copied().map(|x| Complex::new(x, 0.0)).collect();
        let fft = self.planner.plan_fft_forward(n);
        fft.process(&mut buf);
        buf.truncate(n / 2 + 1);
        buf
    }

    fn rfft_pad(&mut self, input: &[f64], n: usize) -> Vec<Complex<f64>> {
        let mut padded = vec![0.0; n];
        let m = input.len().min(n);
        padded[..m].copy_from_slice(&input[..m]);
        self.rfft(&padded)
    }

    fn irfft(&mut self, spec: &[Complex<f64>], n: usize) -> Vec<f64> {
        let mut buf = vec![Complex::new(0.0, 0.0); n];
        let half = n / 2 + 1;
        buf[..half.min(spec.len())].copy_from_slice(&spec[..half.min(spec.len())]);
        buf[0].im = 0.0;
        if n.is_multiple_of(2) {
            buf[n / 2].im = 0.0;
        }
        for k in 1..n / 2 {
            buf[n - k] = buf[k].conj();
        }
        let fft = self.planner.plan_fft_inverse(n);
        fft.process(&mut buf);
        let scale = 1.0 / n as f64;
        buf.into_iter().map(|c| c.re * scale).collect()
    }

    /// Circular convolution with a precomputed reverb spectrum. `h` is one channel.
    pub fn conv_loop(&mut self, x: &[f64], h: &[Complex<f64>]) -> Vec<f64> {
        let n = x.len();
        if n == 0 || h.is_empty() {
            return vec![0.0; n];
        }
        let nfft = (h.len() - 1) * 2;
        let spec = self.rfft_pad(x, nfft);
        let prod: Vec<Complex<f64>> = spec.iter().zip(h.iter()).map(|(a, b)| a * b).collect();
        let y = self.irfft(&prod, nfft);
        let mut out = y[..n.min(y.len())].to_vec();
        out.resize(n, 0.0);
        let mut s = n;
        while s < y.len() {
            let seg = (y.len() - s).min(n);
            for i in 0..seg {
                out[i] += y[s + i];
            }
            s += n;
        }
        out
    }

    /// Stereo decaying-noise impulse, lowpassed, as a pair of rfft spectra.
    pub fn reverb(&mut self, n: usize, rt: f64, seed: u64) -> (Vec<Complex<f64>>, Vec<Complex<f64>>) {
        let mut rng = NumpyRng::seed(seed);
        let len_ir = (rt * 1.3 * SR) as usize;
        let mut ir_l = vec![0.0; len_ir];
        let mut ir_r = vec![0.0; len_ir];
        for i in 0..len_ir {
            let env = (-6.9 * (i as f64 / SR) / rt).exp();
            ir_l[i] = rng.standard_normal() * env;
            ir_r[i] = rng.standard_normal() * env;
        }
        let pre = (0.012 * SR) as usize;
        for i in 0..pre.min(len_ir) {
            ir_l[i] = 0.0;
            ir_r[i] = 0.0;
        }
        ir_l = self.lowpass(&ir_l, 6000.0);
        ir_r = self.lowpass(&ir_r, 6000.0);
        let norm = |x: &[f64]| x.iter().map(|v| v * v).sum::<f64>().sqrt().max(1e-12);
        let nl = norm(&ir_l);
        let nr = norm(&ir_r);
        for s in &mut ir_l {
            *s /= nl;
        }
        for s in &mut ir_r {
            *s /= nr;
        }
        let nfft = (n + len_ir).next_power_of_two();
        let mut hl = vec![0.0; nfft];
        let mut hr = vec![0.0; nfft];
        hl[..len_ir].copy_from_slice(&ir_l);
        hr[..len_ir].copy_from_slice(&ir_r);
        (self.rfft(&hl), self.rfft(&hr))
    }
}

pub struct Track {
    pub l: Vec<f32>,
    pub r: Vec<f32>,
}

impl Track {
    pub fn new(n: usize) -> Self {
        Self { l: vec![0.0; n], r: vec![0.0; n] }
    }

    pub fn silent(&self) -> bool {
        self.l.iter().chain(self.r.iter()).all(|s| *s == 0.0)
    }

    /// Add mono `x` at sample `t0`, wrapping the loop. Equal-power pan, optional Haas delay.
    pub fn add(&mut self, mut x: Vec<f64>, t0: usize, pan: f64, haas: f64) {
        let n = self.l.len();
        if n == 0 || x.is_empty() {
            return;
        }
        let f = x.len().min((0.03 * SR) as usize);
        if f > 1 {
            let last = x.len() - f;
            for i in 0..f {
                let g = 1.0 - i as f64 / (f as f64 - 1.0);
                x[last + i] *= g;
            }
        }
        let gl = ((pan + 1.0) * std::f64::consts::FRAC_PI_4).cos();
        let gr = ((pan + 1.0) * std::f64::consts::FRAC_PI_4).sin();
        let delay = (haas * SR) as usize;
        place(&mut self.l, &x, t0 % n, gl);
        place(&mut self.r, &x, (t0 + delay) % n, gr);
    }
}

fn place(buf: &mut [f32], x: &[f64], mut s: usize, gain: f64) {
    let n = buf.len();
    if n == 0 {
        return;
    }
    let mut i = 0;
    while i < x.len() {
        let k = (x.len() - i).min(n - s);
        for j in 0..k {
            buf[s + j] += (x[i + j] * gain) as f32;
        }
        i += k;
        s = 0;
    }
}

pub fn percentile_linear(mut xs: Vec<f64>, q: f64) -> f64 {
    xs.retain(|v| v.is_finite());
    if xs.is_empty() {
        return 0.0;
    }
    xs.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    if xs.len() == 1 {
        return xs[0];
    }
    let idx = (q / 100.0) * (xs.len() - 1) as f64;
    let lo = idx.floor() as usize;
    let hi = (lo + 1).min(xs.len() - 1);
    let t = idx - lo as f64;
    xs[lo] * (1.0 - t) + xs[hi] * t
}

pub fn interp_period(x: &[f64], xp: &[f64], fp: &[f64], period: f64) -> Vec<f64> {
    if xp.is_empty() || period <= 0.0 {
        return vec![0.0; x.len()];
    }
    let mut xp_s: Vec<f64> = xp.iter().map(|v| v.rem_euclid(period)).collect();
    let mut fp_s = fp.to_vec();
    let mut order: Vec<usize> = (0..xp_s.len()).collect();
    order.sort_by(|&a, &b| xp_s[a].partial_cmp(&xp_s[b]).unwrap_or(std::cmp::Ordering::Equal));
    xp_s = order.iter().map(|&i| xp_s[i]).collect();
    fp_s = order.iter().map(|&i| fp_s[i]).collect();
    let mut xxp = Vec::with_capacity(xp_s.len() + 2);
    let mut ffp = Vec::with_capacity(fp_s.len() + 2);
    xxp.push(xp_s[xp_s.len() - 1] - period);
    ffp.push(*fp_s.last().unwrap_or(&0.0));
    xxp.extend_from_slice(&xp_s);
    ffp.extend_from_slice(&fp_s);
    xxp.push(xp_s[0] + period);
    ffp.push(fp_s[0]);
    x.iter()
        .map(|&xi| {
            let xi = xi.rem_euclid(period);
            interp_linear(&xxp, &ffp, xi)
        })
        .collect()
}

fn interp_linear(xp: &[f64], fp: &[f64], x: f64) -> f64 {
    if x <= xp[0] {
        return fp[0];
    }
    if x >= *xp.last().unwrap_or(&0.0) {
        return *fp.last().unwrap_or(&0.0);
    }
    let i = xp.partition_point(|&v| v < x).saturating_sub(1).min(xp.len() - 2);
    let span = xp[i + 1] - xp[i];
    let t = if span == 0.0 { 0.0 } else { (x - xp[i]) / span };
    fp[i] * (1.0 - t) + fp[i + 1] * t
}

/// Python 3 `round` (half to even) then `int`, for non-negative values.
pub fn py_iround(x: f64) -> usize {
    if x <= 0.0 {
        return 0;
    }
    let floor = x.floor();
    let frac = x - floor;
    let rounded = if (frac - 0.5).abs() <= 1e-9 {
        if (floor as i64).rem_euclid(2) == 0 { floor } else { floor + 1.0 }
    } else if frac > 0.5 {
        floor + 1.0
    } else {
        floor
    };
    rounded as usize
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn periodic_interp_matches_numpy() {
        let x: Vec<f64> = (0..8).map(|i| i as f64 / 2.0).collect();
        let xp: Vec<f64> = (0..3).map(|i| i as f64 + 0.5).collect();
        let fp = [1.0, 0.2, 0.5];
        let y = interp_period(&x, &xp, &fp, 3.0);
        let expect = [0.75, 1.0, 0.6, 0.2, 0.35, 0.5, 0.75, 1.0];
        for (a, b) in y.iter().zip(expect) {
            assert!((a - b).abs() < 1e-9, "{a} vs {b}");
        }
    }

    #[test]
    fn lowpass_matches_numpy_rfft() {
        let n = 64;
        let mut x = vec![0.0; n];
        for (i, s) in x.iter_mut().enumerate() {
            *s = (2.0 * std::f64::consts::PI * 440.0 * i as f64 / SR).sin();
        }
        let y = Dsp::new().lowpass(&x, 1000.0);
        let expect = [-0.05450332, -0.01134803, 0.03608344, 0.08696687, 0.14051309, 0.19597464, 0.25264773, 0.30987505];
        for (a, b) in y.iter().zip(expect) {
            assert!((a - b).abs() < 1e-6, "{a} vs {b}");
        }
    }

    #[test]
    fn percentile_matches_numpy() {
        let v = percentile_linear(vec![0.0, 1.0, 3.0, 4.0, 10.0], 95.0);
        assert!((v - 8.8).abs() < 1e-9, "{v}");
    }
}
