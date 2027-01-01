//! Mid-sky mist shelf and high-sky crown, stamped after the classic v6 world.
//!
//! Lowlands stay the classic generator. These passes add terraced archipelagos
//! between layers 280–460, stacked high-sky islands between 460–820, and rare
//! aether-spire / crystal-peak sanctuaries between 820–1000, each with tapered
//! hanging roots.

use std::cell::RefCell;
use std::collections::HashMap;

use crate::chunk::Chunk;
use crate::columns::Generator;
use crate::config::{
    CHUNK, CROWN_HI, CROWN_LO, HIGH_SKY_LO, LAYERS, MID_SKY_HI, MID_SKY_LO,
};
use crate::hex::center;
use crate::materials::id;
use crate::noise::{hash_ints, rand01};

/// First high-sky shelf, matching the old 460–700 crown before the world grew.
const HIGH_SHELF_HI: i32 = 700;
/// Upper high-sky shelf that fills 700–820 so the new ceiling is not empty.
const HIGH_UPPER_LO: i32 = 700;
const HIGH_UPPER_HI: i32 = CROWN_LO;

const MID_PERIOD: f64 = 210.0;
const HIGH_PERIOD: f64 = 168.0;

pub fn stamp(gen: &Generator, cq: i32, cr: i32, chunk: &mut Chunk) {
    stamp_band(gen, cq, cr, chunk, Band::Mid);
    stamp_band(gen, cq, cr, chunk, Band::High);
    stamp_band(gen, cq, cr, chunk, Band::Upper);
    stamp_band(gen, cq, cr, chunk, Band::Crown);
}

#[derive(Clone, Copy)]
#[repr(u8)]
enum Band {
    Mid = 0,
    High = 1,
    Upper = 2,
    Crown = 3,
}

struct Isle {
    px: f64,
    pz: f64,
    rad: f64,
    alt: f64,
    depth: f64,
}

fn stamp_band(gen: &Generator, cq: i32, cr: i32, chunk: &mut Chunk, band: Band) {
    let (period, accept, salt, alt_lo, alt_hi, rmin, rmax) = band_params(band);
    let q0 = cq as i64 * CHUNK as i64;
    let r0 = cr as i64 * CHUNK as i64;
    let mut xz = [(0.0, 0.0); (CHUNK * CHUNK) as usize];
    let mut x0 = f64::MAX;
    let mut x1 = f64::MIN;
    let mut z0 = f64::MAX;
    let mut z1 = f64::MIN;
    for i in 0..CHUNK {
        for k in 0..CHUNK {
            let (x, z) = center(q0 + i as i64, r0 + k as i64);
            xz[(i * CHUNK + k) as usize] = (x, z);
            x0 = x0.min(x);
            x1 = x1.max(x);
            z0 = z0.min(z);
            z1 = z1.max(z);
        }
    }
    let reach = rmax * 1.25;
    let ci0 = ((x0 - reach) / period).floor() as i64;
    let ci1 = ((x1 + reach) / period).floor() as i64;
    let cj0 = ((z0 - reach) / period).floor() as i64;
    let cj1 = ((z1 + reach) / period).floor() as i64;
    let mut isles = Vec::new();
    for ci in ci0..=ci1 {
        for cj in cj0..=cj1 {
            if rand01(ci, cj, gen.h.wrapping_add(salt)) >= accept {
                continue;
            }
            let px = (ci as f64 + 0.5 + (rand01(ci, cj, gen.h.wrapping_add(salt + 1)) - 0.5) * 0.45) * period;
            let pz = (cj as f64 + 0.5 + (rand01(ci, cj, gen.h.wrapping_add(salt + 2)) - 0.5) * 0.45) * period;
            let rad = rmin + (rmax - rmin) * rand01(ci, cj, gen.h.wrapping_add(salt + 3));
            let alt = alt_lo + (alt_hi - alt_lo) * rand01(ci, cj, gen.h.wrapping_add(salt + 4));
            let depth = 6.0 + rad * 0.55;
            isles.push(Isle { px, pz, rad, alt, depth });
        }
    }
    for isle in &isles {
        if !isle_ok(gen, band, isle) {
            continue;
        }
        stamp_isle(gen, chunk, q0, r0, &xz, isle, band);
    }
}

fn band_params(band: Band) -> (f64, f64, u64, f64, f64, f64, f64) {
    match band {
        Band::Mid => (MID_PERIOD, 0.46, 701u64, MID_SKY_LO as f64 + 8.0, MID_SKY_HI as f64 - 12.0, 18.0, 42.0),
        Band::High => (HIGH_PERIOD, 0.34, 809u64, HIGH_SKY_LO as f64 + 10.0, HIGH_SHELF_HI as f64 - 2.0, 16.0, 36.0),
        Band::Upper => (HIGH_PERIOD, 0.38, 819u64, HIGH_UPPER_LO as f64 + 8.0, HIGH_UPPER_HI as f64 - 8.0, 16.0, 38.0),
        Band::Crown => (152.0, 0.30, 829u64, CROWN_LO as f64 + 10.0, CROWN_HI as f64 - 2.0, 14.0, 32.0),
    }
}

fn band_span(band: Band) -> (i32, i32) {
    match band {
        Band::Mid => (MID_SKY_LO, MID_SKY_HI),
        Band::High => (HIGH_SKY_LO, HIGH_SHELF_HI),
        Band::Upper => (HIGH_UPPER_LO, HIGH_UPPER_HI),
        Band::Crown => (CROWN_LO, CROWN_HI),
    }
}

fn earlier_bands(band: Band) -> &'static [Band] {
    match band {
        Band::Mid => &[],
        Band::High => &[Band::Mid],
        Band::Upper => &[Band::Mid, Band::High],
        Band::Crown => &[Band::Mid, Band::High, Band::Upper],
    }
}

fn isle_at(gen: &Generator, band: Band, ci: i64, cj: i64) -> Option<Isle> {
    let (period, accept, salt, alt_lo, alt_hi, rmin, rmax) = band_params(band);
    if rand01(ci, cj, gen.h.wrapping_add(salt)) >= accept {
        return None;
    }
    let px = (ci as f64 + 0.5 + (rand01(ci, cj, gen.h.wrapping_add(salt + 1)) - 0.5) * 0.45) * period;
    let pz = (cj as f64 + 0.5 + (rand01(ci, cj, gen.h.wrapping_add(salt + 2)) - 0.5) * 0.45) * period;
    let rad = rmin + (rmax - rmin) * rand01(ci, cj, gen.h.wrapping_add(salt + 3));
    let alt = alt_lo + (alt_hi - alt_lo) * rand01(ci, cj, gen.h.wrapping_add(salt + 4));
    let depth = 6.0 + rad * 0.55;
    Some(Isle { px, pz, rad, alt, depth })
}

fn isles_overlap(a: &Isle, b: &Isle) -> bool {
    let dist = (a.px - b.px).hypot(a.pz - b.pz);
    if dist > a.rad + b.rad + 3.0 {
        return false;
    }
    let a_bot = a.alt - a.depth - 6.0;
    let a_top = a.alt + 10.0;
    let b_bot = b.alt - b.depth - 6.0;
    let b_top = b.alt + 10.0;
    a_bot <= b_top && b_bot <= a_top
}

thread_local! {
    static ISLE_OK: RefCell<HashMap<(u64, u8, i64, i64), bool>> = RefCell::new(HashMap::new());
}

/// Keep or reject a whole strata island. The decision is a pure function of
/// the seed and the island cell, so both sides of a chunk border agree.
fn isle_ok(gen: &Generator, band: Band, isle: &Isle) -> bool {
    let key = (gen.h, band as u8, isle.px.to_bits() as i64, isle.pz.to_bits() as i64);
    if let Some(v) = ISLE_OK.with(|c| c.borrow().get(&key).copied()) {
        return v;
    }
    let ok = isle_ok_uncached(gen, band, isle);
    ISLE_OK.with(|c| c.borrow_mut().insert(key, ok));
    ok
}

fn isle_ok_uncached(gen: &Generator, band: Band, isle: &Isle) -> bool {
    let (period, _, _, _, _, _, rmax) = band_params(band);
    let reach = (isle.rad * 1.15).ceil() as i64 + 2;
    let (cq, cr) = crate::hex::cell_at(isle.px, isle.pz);
    let bot = (isle.alt - isle.depth - 6.0).floor() as i32;
    let top = (isle.alt + 10.0).ceil() as i32;
    for dq in -reach..=reach {
        for dr in -reach..=reach {
            let q = cq + dq;
            let r = cr + dr;
            let (x, z) = center(q, r);
            if (x - isle.px).hypot(z - isle.pz) > isle.rad * 1.05 {
                continue;
            }
            let col = gen.sample(q, r);
            if col.land && (col.top + 6) >= bot && (col.bottom - 6) <= top {
                return false;
            }
        }
    }
    // Earlier islands in the same global (ci, cj) order win. Recompute the
    // neighbourhood from world space so a chunk edge cannot keep one half.
    let window = ((isle.rad + rmax + period) / period).ceil() as i64 + 1;
    let ci = (isle.px / period).floor() as i64;
    let cj = (isle.pz / period).floor() as i64;
    for a in (ci - window)..=(ci + window) {
        for b in (cj - window)..=(cj + window) {
            if a > ci || (a == ci && b >= cj) {
                continue;
            }
            if let Some(other) = isle_at(gen, band, a, b) {
                if isles_overlap(isle, &other) && isle_ok(gen, band, &other) {
                    return false;
                }
            }
        }
    }
    for &earlier in earlier_bands(band) {
        let (prev_period, _, _, _, _, _, prev_rmax) = band_params(earlier);
        let prev_window = ((isle.rad + prev_rmax + prev_period) / prev_period).ceil() as i64 + 1;
        let pci = (isle.px / prev_period).floor() as i64;
        let pcj = (isle.pz / prev_period).floor() as i64;
        for a in (pci - prev_window)..=(pci + prev_window) {
            for b in (pcj - prev_window)..=(pcj + prev_window) {
                if let Some(other) = isle_at(gen, earlier, a, b) {
                    if isles_overlap(isle, &other) && isle_ok(gen, earlier, &other) {
                        return false;
                    }
                }
            }
        }
    }
    let mut cache = crate::tiers::TierCache::new();
    for dq in -reach..=reach {
        for dr in -reach..=reach {
            let q = cq + dq;
            let r = cr + dr;
            let (x, z) = center(q, r);
            if (x - isle.px).hypot(z - isle.pz) > isle.rad * 1.05 {
                continue;
            }
            if crate::tiers::column_hits_tier(gen, &mut cache, q, r, bot, top) {
                return false;
            }
        }
    }
    true
}

fn stamp_isle(
    gen: &Generator,
    chunk: &mut Chunk,
    q0: i64,
    r0: i64,
    xz: &[(f64, f64); (CHUNK * CHUNK) as usize],
    isle: &Isle,
    band: Band,
) {
    for i in 0..CHUNK {
        for k in 0..CHUNK {
            let (x, z) = xz[(i * CHUNK + k) as usize];
            let dx = x - isle.px;
            let dz = z - isle.pz;
            let warp = 0.10 * isle.rad * gen.fbm_detail(x / 13.0, z / 13.0, 2);
            let u = ((dx * dx + dz * dz).sqrt() + warp) / isle.rad;
            if u >= 1.0 {
                continue;
            }
            let e = (1.0 - u).clamp(0.0, 1.0);
            let dome = e.sqrt();
            let terrace = match band {
                Band::Mid => ((dome * 4.0).floor() / 4.0) * 5.0,
                Band::High | Band::Upper | Band::Crown => 3.0 * dome,
            };
            let mut top = (isle.alt + terrace + 2.0 * gen.fbm_hill(x / 36.0, z / 36.0, 2) * e).floor() as i32;
            let (lo, hi) = band_span(band);
            top = top.clamp(lo, hi.min(LAYERS - 4));
            let tail = 0.5 * (1.0 - (std::f64::consts::PI * e).cos());
            let depth = 3.0 + tail * isle.depth * (0.85 + 0.3 * e);
            let mut bot = (top - depth.floor() as i32).max(4);
            if bot >= top {
                bot = top - 2;
            }
            let (surf, mid, body) = palette(band, gen, q0 + i as i64, r0 + k as i64, top);
            for y in bot..=top {
                if !(0..LAYERS).contains(&y) {
                    continue;
                }
                let mat = if y == top {
                    surf
                } else if y >= top - 2 {
                    mid
                } else {
                    body
                };
                if crate::materials::is_solid(chunk.get(i, y, k)) {
                    continue;
                }
                chunk.set(i, y, k, mat);
            }
            decorate(gen, chunk, i, k, q0, r0, top, bot, e, band);
        }
    }
}

fn palette(band: Band, gen: &Generator, q: i64, r: i64, top: i32) -> (u8, u8, u8) {
    let n = rand01(q, r, gen.h.wrapping_add(880 + top as u64));
    match band {
        Band::Mid => {
            if n > 0.72 {
                (id::TURF, id::LOAM, id::SLATE)
            } else if n > 0.40 {
                (id::PALE_STONE, id::PALE_STONE, id::SLATE)
            } else {
                (id::TURF, id::LOAM, id::STONE)
            }
        }
        Band::High | Band::Upper => {
            if n > 0.55 {
                (id::SNOW, id::PALE_STONE, id::STARSTONE)
            } else {
                (id::TURF, id::LOAM, id::STARSTONE)
            }
        }
        Band::Crown => {
            if n > 0.48 {
                (id::SNOW, id::PALE_STONE, id::STARSTONE)
            } else {
                (id::PALE_STONE, id::STARSTONE, id::STARSTONE)
            }
        }
    }
}

fn decorate(
    gen: &Generator,
    chunk: &mut Chunk,
    i: i32,
    k: i32,
    q0: i64,
    r0: i64,
    top: i32,
    bot: i32,
    e: f64,
    band: Band,
) {
    let q = q0 + i as i64;
    let r = r0 + k as i64;
    if top + 1 < LAYERS && chunk.get(i, top + 1, k) == 0 {
        let roll = rand01(q, r, gen.h.wrapping_add(901));
        match band {
            Band::Mid => {
                if roll < 0.10 {
                    chunk.set(i, top + 1, k, id::CRYSTAL);
                } else if roll < 0.18 {
                    chunk.set(i, top + 1, k, id::WILDFLOWER);
                } else if roll < 0.26 {
                    chunk.set(i, top + 1, k, id::GRASS);
                }
            }
            Band::High | Band::Upper => {
                if roll < 0.14 {
                    chunk.set(i, top + 1, k, id::WILDFLOWER);
                } else if roll < 0.20 {
                    chunk.set(i, top + 1, k, id::CRYSTAL);
                } else if roll < 0.24 {
                    chunk.set(i, top + 1, k, id::BLOOM);
                }
            }
            Band::Crown => {
                if roll < 0.18 {
                    chunk.set(i, top + 1, k, id::CRYSTAL);
                } else if roll < 0.26 {
                    chunk.set(i, top + 1, k, id::BLOOM);
                } else if roll < 0.32 {
                    chunk.set(i, top + 1, k, id::WILDFLOWER);
                }
            }
        }
    }
    if matches!(band, Band::Mid) && e < 0.22 && rand01(q, r, gen.h.wrapping_add(911)) < 0.18 {
        let fall_lo = (bot - 28).max(crate::config::CLOUD_SEA);
        for y in fall_lo..bot {
            if chunk.get(i, y, k) == 0 {
                chunk.set(i, y, k, id::WATER);
            }
        }
    }
    if matches!(band, Band::High | Band::Upper | Band::Crown) {
        for y in (bot + 1)..top.saturating_sub(2) {
            let idn = chunk.get(i, y, k);
            if !crate::materials::is_solid(idn) {
                continue;
            }
            if gen.ore_at(q as f64, r as f64, y as f64, top - y) == Some(id::AETHERITE_ORE)
                || rand01(q, r * 3 + y as i64, gen.h.wrapping_add(921)) < 0.035
            {
                chunk.set(i, y, k, if rand01(q, y as i64, gen.h.wrapping_add(922)) < 0.5 {
                    id::AETHERITE_ORE
                } else {
                    id::CRYSTAL
                });
            }
        }
        let spire_chance = if matches!(band, Band::Crown) { 0.07 } else { 0.04 };
        if e > 0.55 && top + 8 < LAYERS && rand01(q, r, gen.h.wrapping_add(931)) < spire_chance {
            let h = 5 + (hash_ints(gen.h, &[q, r, 19]) % 5) as i32;
            for y in top + 1..=(top + h).min(LAYERS - 2) {
                if chunk.get(i, y, k) == 0 {
                    chunk.set(i, y, k, if y > top + h - 2 { id::CRYSTAL } else { id::STARSTONE });
                }
            }
        }
    }
    if bot > 2 && chunk.get(i, bot, k) != 0 && chunk.get(i, bot - 1, k) == 0 {
        if rand01(q, r, gen.h.wrapping_add(941)) < 0.03 {
            chunk.set(i, bot - 1, k, id::LUMEN_SHARD);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chunk::generate;
    use crate::settings::Settings;

    #[test]
    fn mid_and_high_strata_exist_on_seed_7() {
        let g = Generator::new(7, Settings::default());
        let mut mid = 0;
        let mut high = 0;
        let mut crown = 0;
        for cq in -7..=7 {
            for cr in -7..=7 {
                let chunk = generate(&g, cq, cr);
                for i in 0..CHUNK {
                    for k in 0..CHUNK {
                        for y in MID_SKY_LO..MID_SKY_HI {
                            if crate::materials::is_solid(chunk.get(i, y, k)) {
                                mid += 1;
                            }
                        }
                        for y in HIGH_SKY_LO..CROWN_LO {
                            if crate::materials::is_solid(chunk.get(i, y, k)) {
                                high += 1;
                            }
                        }
                        for y in CROWN_LO..=CROWN_HI.min(LAYERS - 1) {
                            if crate::materials::is_solid(chunk.get(i, y, k)) {
                                crown += 1;
                            }
                        }
                    }
                }
            }
        }
        assert!(mid > 80, "expected mid-sky solids, got {mid}");
        assert!(high > 40, "expected high-sky solids, got {high}");
        assert!(crown > 20, "expected crown solids, got {crown}");
    }
}
