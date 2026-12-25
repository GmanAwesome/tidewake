//! NumPy 1.26 `np.random.default_rng` (SeedSequence + PCG64) and the
//! distributions the soundtrack actually draws: `random`, `uniform`,
//! `integers`, and `standard_normal` (ziggurat).

use super::ziggurat_tables::{FI, KI, NOR_INV_R, NOR_R, WI};

const INIT_A: u32 = 0x43b0_d7e5;
const MULT_A: u32 = 0x931e_8875;
const INIT_B: u32 = 0x8b51_f9dd;
const MULT_B: u32 = 0x58f3_8ded;
const MIX_MULT_L: u32 = 0xca01_f9dd;
const MIX_MULT_R: u32 = 0x4973_f715;
const XSHIFT: u32 = 16;

const PCG_MULT_HI: u64 = 2549297995355413924;
const PCG_MULT_LO: u64 = 4865540595714422341;

fn hashmix(mut value: u32, hash_const: &mut u32) -> u32 {
    value ^= *hash_const;
    *hash_const = hash_const.wrapping_mul(MULT_A);
    value = value.wrapping_mul(*hash_const);
    value ^= value >> XSHIFT;
    value
}

fn mix(x: u32, y: u32) -> u32 {
    let mut result = MIX_MULT_L.wrapping_mul(x).wrapping_sub(MIX_MULT_R.wrapping_mul(y));
    result ^= result >> XSHIFT;
    result
}

fn seed_state(seed: u64) -> [u64; 4] {
    let entropy: Vec<u32> = if seed == 0 {
        vec![0]
    } else {
        let mut words = Vec::new();
        let mut n = seed;
        while n > 0 {
            words.push(n as u32);
            n >>= 32;
        }
        words
    };
    let mut pool = [0u32; 4];
    let mut hash_const = INIT_A;
    for i in 0..4 {
        let word = if i < entropy.len() { entropy[i] } else { 0 };
        pool[i] = hashmix(word, &mut hash_const);
    }
    for i_src in 0..4 {
        for i_dst in 0..4 {
            if i_src != i_dst {
                let mixed = hashmix(pool[i_src], &mut hash_const);
                pool[i_dst] = mix(pool[i_dst], mixed);
            }
        }
    }
    if entropy.len() > 4 {
        for &word in &entropy[4..] {
            let mixed = hashmix(word, &mut hash_const);
            for i_dst in 0..4 {
                pool[i_dst] = mix(pool[i_dst], mixed);
            }
        }
    }
    let mut hash_const = INIT_B;
    let mut words = [0u32; 8];
    for (i_dst, word) in words.iter_mut().enumerate() {
        let mut data = pool[i_dst % 4];
        data ^= hash_const;
        hash_const = hash_const.wrapping_mul(MULT_B);
        data = data.wrapping_mul(hash_const);
        data ^= data >> XSHIFT;
        *word = data;
    }
    let pack = |i: usize| words[i] as u64 | ((words[i + 1] as u64) << 32);
    [pack(0), pack(2), pack(4), pack(6)]
}

/// PCG64 XSL-RR, seeded the way `np.random.default_rng(seed)` seeds it.
pub struct NumpyRng {
    state: u128,
    inc: u128,
    has_u32: bool,
    cached: u32,
}

impl NumpyRng {
    pub fn seed(seed: u64) -> Self {
        let s = seed_state(seed);
        let mult = ((PCG_MULT_HI as u128) << 64) | PCG_MULT_LO as u128;
        let initstate = ((s[0] as u128) << 64) | s[1] as u128;
        let inc = (((s[2] as u128) << 64) | s[3] as u128) << 1 | 1;
        let mut state = 0u128;
        state = state.wrapping_mul(mult).wrapping_add(inc);
        state = state.wrapping_add(initstate);
        state = state.wrapping_mul(mult).wrapping_add(inc);
        Self { state, inc, has_u32: false, cached: 0 }
    }

    fn step(&mut self) -> u64 {
        let mult = ((PCG_MULT_HI as u128) << 64) | PCG_MULT_LO as u128;
        self.state = self.state.wrapping_mul(mult).wrapping_add(self.inc);
        let hi = (self.state >> 64) as u64;
        let lo = self.state as u64;
        (hi ^ lo).rotate_right((hi >> 58) as u32)
    }

    pub fn next_u64(&mut self) -> u64 {
        self.step()
    }

    pub fn next_u32(&mut self) -> u32 {
        if self.has_u32 {
            self.has_u32 = false;
            return self.cached;
        }
        let next = self.step();
        self.has_u32 = true;
        self.cached = (next >> 32) as u32;
        next as u32
    }

    /// `Generator.random`, uniform in `[0, 1)`.
    pub fn random(&mut self) -> f64 {
        ((self.next_u64() >> 11) as f64) * (1.0 / 9007199254740992.0)
    }

    pub fn uniform(&mut self, low: f64, high: f64) -> f64 {
        low + (high - low) * self.random()
    }

    /// `Generator.integers(low, high)` on the default int64 path (Lemire).
    pub fn integers(&mut self, low: i64, high: i64) -> i64 {
        let high = high - 1;
        if low > high {
            return low;
        }
        let span = (high as u64).wrapping_sub(low as u64);
        if span == 0 {
            return low;
        }
        let drawn = if span <= 0xFFFF_FFFF {
            if span == 0xFFFF_FFFF {
                self.next_u32() as u64
            } else {
                self.lemire_u32(span as u32) as u64
            }
        } else {
            self.lemire_u64(span)
        };
        low.wrapping_add(drawn as i64)
    }

    fn lemire_u32(&mut self, rng: u32) -> u32 {
        let rng_excl = rng + 1;
        let mut x = self.next_u32();
        let mut m = (x as u64).wrapping_mul(rng_excl as u64);
        let mut leftover = m as u32;
        if leftover < rng_excl {
            let threshold = u32::MAX.wrapping_sub(rng) % rng_excl;
            while leftover < threshold {
                x = self.next_u32();
                m = (x as u64).wrapping_mul(rng_excl as u64);
                leftover = m as u32;
            }
        }
        (m >> 32) as u32
    }

    fn lemire_u64(&mut self, rng: u64) -> u64 {
        let rng_excl = rng + 1;
        let mut x = self.next_u64();
        let mut m = (x as u128).wrapping_mul(rng_excl as u128);
        let mut leftover = m as u64;
        if leftover < rng_excl {
            let threshold = u64::MAX.wrapping_sub(rng) % rng_excl;
            while leftover < threshold {
                x = self.next_u64();
                m = (x as u128).wrapping_mul(rng_excl as u128);
                leftover = m as u64;
            }
        }
        (m >> 64) as u64
    }

    /// `Generator.standard_normal` via NumPy's ziggurat (double).
    pub fn standard_normal(&mut self) -> f64 {
        loop {
            let mut r = self.next_u64();
            let idx = (r & 0xff) as usize;
            r >>= 8;
            let sign = (r & 1) != 0;
            r >>= 1;
            let rabs = r & 0x000f_ffff_ffff_ffff;
            let mut x = rabs as f64 * WI[idx];
            if sign {
                x = -x;
            }
            if rabs < KI[idx] {
                return x;
            }
            if idx == 0 {
                loop {
                    let xx = -NOR_INV_R * (-self.random()).ln_1p();
                    let yy = -(-self.random()).ln_1p();
                    if yy + yy > xx * xx {
                        return if (rabs >> 8) & 1 != 0 { -(NOR_R + xx) } else { NOR_R + xx };
                    }
                }
            } else {
                let u = self.random();
                let edge = (FI[idx - 1] - FI[idx]) * u + FI[idx];
                if edge < (-0.5 * x * x).exp() {
                    return x;
                }
            }
        }
    }

    pub fn standard_normals(&mut self, n: usize) -> Vec<f64> {
        let mut out = Vec::with_capacity(n);
        for _ in 0..n {
            out.push(self.standard_normal());
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_rng_7_matches_numpy_1_26() {
        let mut rng = NumpyRng::seed(7);
        let got = [rng.random(), rng.random(), rng.random(), rng.random()];
        let expect = [0.62509547, 0.8972138, 0.77568569, 0.22520719];
        for (a, b) in got.iter().zip(expect) {
            assert!((a - b).abs() < 1e-8, "{a} vs {b}");
        }
        let n = [rng.standard_normal(), rng.standard_normal(), rng.standard_normal(), rng.standard_normal()];
        let expect_n = [-0.45467079, -0.99164655, 0.0601436, 1.34021525];
        for (a, b) in n.iter().zip(expect_n) {
            assert!((a - b).abs() < 1e-8, "{a} vs {b}");
        }
        let ints = [rng.integers(0, 6), rng.integers(0, 6), rng.integers(0, 6), rng.integers(0, 6)];
        assert_eq!(ints, [0, 4, 0, 2]);
        let u = rng.uniform(180.0, 240.0);
        assert!((u - 198.18194560915882).abs() < 1e-9, "{u}");
        let choices = [392.0, 440.0, 523.25, 587.33];
        let i = rng.integers(0, choices.len() as i64) as usize;
        assert_eq!(choices[i], 440.0);
    }

    #[test]
    fn seed_sequence_42_matches_numpy() {
        // generate_state(4, uint32) published in numpy's SeedSequence tests.
        // Reconstructed by seeding PCG64(42) and checking the first uniform,
        // which locks the whole SeedSequence -> PCG64 path.
        let mut rng = NumpyRng::seed(42);
        let mut py = [0.0; 4];
        // Captured from numpy 1.26.4: default_rng(42).random(4)
        py.copy_from_slice(&[0.7739560485559633, 0.4388784397520523, 0.8585979199113825, 0.6973680290593639]);
        for (i, expect) in py.iter().enumerate() {
            let got = rng.random();
            assert!((got - expect).abs() < 1e-12, "sample {i}: {got} vs {expect}");
        }
    }
}
