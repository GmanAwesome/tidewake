//! Filled v6 chunks: solid islands, surface materials, pools, waterfalls, trees.
//!
//! Spike cleanup follows `generator.generate` for version 6: lone rim columns stay
//! shallow, and a column may hang at most four layers below its deepest neighbour.
//! Waterfalls are water, so they are not treated as rock pillars.

use crate::columns::{Column, Generator};
use crate::config::{CHUNK, CLOUD_SEA, LAYERS, SECTION_COUNT, SECTION_H};
use crate::hex::DIRS;
use crate::materials::id;
use crate::noise::{hash_ints, rand01};
use crate::pyrandom::PyRng;
use crate::tiers;

pub const PAD: i32 = 4;

pub use crate::config::{SECTION_COUNT as CHUNK_SECTIONS, SECTION_H as CHUNK_SECTION_H};
const SECTION_VOL: usize = 16 * 16 * 16;

#[derive(Clone)]
enum Store {
    Uniform(u8),
    Dense(Box<[u8; SECTION_VOL]>),
}

impl Store {
    fn get(&self, lq: i32, ly: i32, lr: i32) -> u8 {
        match self {
            Store::Uniform(v) => *v,
            Store::Dense(d) => d[section_index(lq, ly, lr)],
        }
    }

    fn set(&mut self, lq: i32, ly: i32, lr: i32, value: u8) {
        if let Store::Uniform(v) = *self {
            if v == value {
                return;
            }
            let mut dense = Box::new([v; SECTION_VOL]);
            dense[section_index(lq, ly, lr)] = value;
            *self = Store::Dense(dense);
            return;
        }
        if let Store::Dense(d) = self {
            d[section_index(lq, ly, lr)] = value;
        }
    }

    fn is_air(&self) -> bool {
        match self {
            Store::Uniform(v) => *v == 0,
            Store::Dense(d) => d.iter().all(|&v| v == 0),
        }
    }
}

fn section_index(lq: i32, ly: i32, lr: i32) -> usize {
    ((lq as usize) * 16 + ly as usize) * 16 + lr as usize
}

#[derive(Clone)]
struct Section {
    blocks: Store,
    meta: Store,
}

/// One chunk column: 63 sections of 16×16×16, empty sections stay absent.
#[derive(Clone)]
pub struct Chunk {
    pub cq: i32,
    pub cr: i32,
    sections: [Option<Box<Section>>; SECTION_COUNT],
    pub realm: Vec<u8>,
    /// Min/max non-empty section index. Meshing, skylight sweeps, and culling
    /// skip air outside this range. `None` means the column is empty air.
    pub solid_sy_range: Option<(u8, u8)>,
    /// Far columns skip caves, ores, trees, and structures so the LOD ring can fill quickly.
    pub coarse: bool,
}

impl Chunk {
    pub fn index(lq: i32, y: i32, lr: i32) -> usize {
        ((lq as usize) * LAYERS as usize + y as usize) * CHUNK as usize + lr as usize
    }

    fn section_index_of(y: i32) -> Option<usize> {
        if !(0..LAYERS).contains(&y) {
            return None;
        }
        let sy = (y / SECTION_H) as usize;
        if sy >= SECTION_COUNT {
            None
        } else {
            Some(sy)
        }
    }

    fn section_mut(&mut self, y: i32) -> Option<&mut Section> {
        let sy = Self::section_index_of(y)?;
        if self.sections[sy].is_none() {
            self.sections[sy] = Some(Box::new(Section {
                blocks: Store::Uniform(0),
                meta: Store::Uniform(0),
            }));
        }
        self.sections[sy].as_mut().map(|s| s.as_mut())
    }

    pub fn get(&self, lq: i32, y: i32, lr: i32) -> u8 {
        if lq < 0 || lr < 0 || lq >= CHUNK || lr >= CHUNK {
            return 0;
        }
        let Some(sy) = Self::section_index_of(y) else {
            return 0;
        };
        match &self.sections[sy] {
            None => 0,
            Some(s) => s.blocks.get(lq, y % SECTION_H, lr),
        }
    }

    pub fn set(&mut self, lq: i32, y: i32, lr: i32, mat: u8) {
        if lq < 0 || lr < 0 || lq >= CHUNK || lr >= CHUNK {
            return;
        }
        let Some(sy) = Self::section_index_of(y) else {
            return;
        };
        if mat == 0 && self.sections[sy].is_none() {
            return;
        }
        if let Some(section) = self.section_mut(y) {
            section.blocks.set(lq, y % SECTION_H, lr, mat);
        }
        self.refresh_section(sy);
    }

    /// Write a block without rebuilding `solid_sy_range`. Call `finish_bulk` after the batch.
    pub fn set_bulk(&mut self, lq: i32, y: i32, lr: i32, mat: u8) {
        if lq < 0 || lr < 0 || lq >= CHUNK || lr >= CHUNK {
            return;
        }
        let Some(sy) = Self::section_index_of(y) else {
            return;
        };
        if mat == 0 && self.sections[sy].is_none() {
            return;
        }
        if let Some(section) = self.section_mut(y) {
            section.blocks.set(lq, y % SECTION_H, lr, mat);
        }
    }

    /// Drop emptied sections and rebuild the occupied span after `set_bulk`.
    pub fn finish_bulk(&mut self) {
        for sy in 0..SECTION_COUNT {
            if let Some(section) = self.sections[sy].as_ref() {
                if Self::section_is_air(section) {
                    self.sections[sy] = None;
                }
            }
        }
        self.recompute_solid_sy_range();
    }

    pub fn get_meta(&self, lq: i32, y: i32, lr: i32) -> u8 {
        if lq < 0 || lr < 0 || lq >= CHUNK || lr >= CHUNK {
            return 0;
        }
        let Some(sy) = Self::section_index_of(y) else {
            return 0;
        };
        match &self.sections[sy] {
            None => 0,
            Some(s) => s.meta.get(lq, y % SECTION_H, lr),
        }
    }

    pub fn set_meta(&mut self, lq: i32, y: i32, lr: i32, meta: u8) {
        if lq < 0 || lr < 0 || lq >= CHUNK || lr >= CHUNK {
            return;
        }
        let Some(sy) = Self::section_index_of(y) else {
            return;
        };
        if meta == 0 && self.sections[sy].is_none() {
            return;
        }
        if let Some(section) = self.section_mut(y) {
            section.meta.set(lq, y % SECTION_H, lr, meta);
        }
        self.refresh_section(sy);
    }

    fn section_is_air(section: &Section) -> bool {
        section.blocks.is_air() && section.meta.is_air()
    }

    fn refresh_section(&mut self, sy: usize) {
        if sy >= SECTION_COUNT {
            return;
        }
        if let Some(section) = self.sections[sy].as_ref() {
            if Self::section_is_air(section) {
                self.sections[sy] = None;
            }
        }
        self.recompute_solid_sy_range();
    }

    /// Rebuild `solid_sy_range` from occupied sections. Call after bulk generation.
    pub fn recompute_solid_sy_range(&mut self) {
        let mut min_sy: Option<u8> = None;
        let mut max_sy: Option<u8> = None;
        for (i, section) in self.sections.iter().enumerate() {
            let Some(section) = section.as_ref() else { continue };
            if Self::section_is_air(section) {
                continue;
            }
            let sy = i as u8;
            min_sy = Some(min_sy.map(|m| m.min(sy)).unwrap_or(sy));
            max_sy = Some(max_sy.map(|m| m.max(sy)).unwrap_or(sy));
        }
        self.solid_sy_range = match (min_sy, max_sy) {
            (Some(lo), Some(hi)) => Some((lo, hi)),
            _ => None,
        };
    }

    /// Inclusive section span that can contain solids, or `None` if the column is air.
    pub fn occupied_sy_span(&self) -> Option<(i32, i32)> {
        self.solid_sy_range.map(|(lo, hi)| (lo as i32, hi as i32))
    }

    pub fn get_index(&self, ix: usize) -> u8 {
        let chunk = CHUNK as usize;
        let layers = LAYERS as usize;
        let lr = (ix % chunk) as i32;
        let y = ((ix / chunk) % layers) as i32;
        let lq = (ix / (chunk * layers)) as i32;
        self.get(lq, y, lr)
    }

    pub fn set_index(&mut self, ix: usize, mat: u8) {
        let chunk = CHUNK as usize;
        let layers = LAYERS as usize;
        let lr = (ix % chunk) as i32;
        let y = ((ix / chunk) % layers) as i32;
        let lq = (ix / (chunk * layers)) as i32;
        self.set(lq, y, lr, mat);
    }

    /// Dense block ids, for cave carving and tests. Empty sections are air.
    pub fn pack_blocks(&self) -> Vec<u8> {
        let n = (CHUNK * LAYERS * CHUNK) as usize;
        let mut out = vec![0u8; n];
        for lq in 0..CHUNK {
            for y in 0..LAYERS {
                for lr in 0..CHUNK {
                    let idn = self.get(lq, y, lr);
                    if idn != 0 {
                        out[Self::index(lq, y, lr)] = idn;
                    }
                }
            }
        }
        out
    }

    pub fn occupied_sections(&self) -> usize {
        self.sections.iter().filter(|s| s.is_some()).count()
    }

    /// Section indices that contain something other than air.
    pub fn solid_sections(&self) -> Vec<i32> {
        let Some((lo, hi)) = self.solid_sy_range else {
            return Vec::new();
        };
        (lo as i32..=hi as i32)
            .filter(|&sy| {
                let Some(section) = self.sections[sy as usize].as_ref() else {
                    return false;
                };
                !matches!(section.blocks, Store::Uniform(0))
            })
            .collect()
    }

    pub fn blank(cq: i32, cr: i32) -> Self {
        Self {
            cq,
            cr,
            sections: std::array::from_fn(|_| None),
            realm: vec![0; (CHUNK * CHUNK) as usize],
            solid_sy_range: None,
            coarse: false,
        }
    }
}

/// One ancient spire. `wants` is the offering list Python stores on the site.
#[derive(Clone, Copy, Debug)]
pub struct SpireSite {
    pub q: i64,
    pub r: i64,
    pub top: i32,
    pub height: i32,
    pub realm: u8,
    pub wants: [u8; 3],
    pub want_count: u8,
}

const SPIRE_REGION: i64 = 88;

pub fn spire_at(gen: &Generator, rq: i64, rr: i64) -> Option<SpireSite> {
    let hsh = hash_ints(gen.h, &[rq, rr, 77]);
    if (hsh & 0xFFFF) as f64 / 65536.0 >= gen.spire_rate {
        return None;
    }
    let m = SPIRE_REGION - 20;
    let q = rq * SPIRE_REGION + 10 + ((hsh >> 16) % m as u64) as i64;
    let r = rr * SPIRE_REGION + 10 + ((hsh >> 32) % m as u64) as i64;
    let col = gen.sample(q, r);
    if !(col.land && !col.skerry && col.e > 0.07 && !col.pool) {
        return None;
    }
    let mut rng = PyRng::seed_u64(hsh);
    let n = if rng.random() < 0.7 { 2 } else { 3 };
    let mut pool = [id::CRYSTAL, id::BLOOM, id::VINE, id::CLAY, id::MOSSROCK, id::CLOUDSTUFF, id::LANTERN, id::WATER];
    let mut wants = [0u8; 3];
    for i in 0..n {
        let j = rng.randbelow((pool.len() - i) as u64) as usize;
        wants[i] = pool[j];
        pool[j] = pool[pool.len() - 1 - i];
    }
    Some(SpireSite {
        q,
        r,
        top: col.top,
        height: 7 + ((hsh >> 48) % 6) as i32,
        realm: col.realm,
        wants,
        want_count: n as u8,
    })
}

fn spires_near(gen: &Generator, q: i64, r: i64, regions: i64) -> Vec<SpireSite> {
    let rq0 = q.div_euclid(SPIRE_REGION);
    let rr0 = r.div_euclid(SPIRE_REGION);
    let mut out = Vec::new();
    for a in (rq0 - regions)..=(rq0 + regions) {
        for b in (rr0 - regions)..=(rr0 + regions) {
            if let Some(s) = spire_at(gen, a, b) {
                out.push(s);
            }
        }
    }
    out
}

/// Spires whose footprint can touch this chunk, matching `generate`'s filter.
fn chunk_spires(gen: &Generator, cq: i32, cr: i32) -> Vec<SpireSite> {
    let q0 = cq as i64 * CHUNK as i64;
    let r0 = cr as i64 * CHUNK as i64;
    spires_near(gen, q0 + CHUNK as i64 / 2, r0 + CHUNK as i64 / 2, 1)
        .into_iter()
        .filter(|s| {
            q0 - 8 <= s.q && s.q < q0 + CHUNK as i64 + 8 && r0 - 8 <= s.r && s.r < r0 + CHUNK as i64 + 8
        })
        .collect()
}

/// Where a new sky puts the wanderer. Matches `session.find_spawn`.
///
/// Feet sit on `(top + 1) * 0.85 + 0.001`. Yaw, in radians, looks at the
/// mid-height spire the site was picked from. Pitch is +4 degrees.
#[derive(Clone, Copy, Debug)]
pub struct Spawn {
    pub q: i64,
    pub r: i64,
    pub top: i32,
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub yaw: f32,
    pub pitch: f32,
    pub realm: u8,
    /// Spire the site was picked from, if any. Used to face the wanderer after settling.
    pub spire: Option<(i64, i64)>,
}

pub fn find_spawn(gen: &Generator) -> Spawn {
    use crate::hex::ring;
    const MID_LO: i32 = 80;
    const MID_HI: i32 = 170;
    let mid = (MID_LO + MID_HI) / 2;
    let prefer = |realm: u8| matches!(realm, 0 | 2 | 3 | 4 | 6);

    let around = |sp: &SpireSite, mid_only: bool| -> Option<Spawn> {
        for rad in 16..48 {
            let pts = ring(sp.q, sp.r, rad);
            let mut open = Vec::new();
            let mut any = Vec::new();
            for (i, (q, r)) in pts.iter().copied().enumerate() {
                let c = gen.sample(q, r);
                let mut ok = c.land && !c.skerry && !c.pool && !c.fall && c.e > 0.05 && (c.top - sp.top).abs() < 8;
                if mid_only {
                    ok = ok && (MID_LO..=MID_HI).contains(&c.top);
                }
                if !ok {
                    continue;
                }
                any.push(i);
                if prefer(c.realm) {
                    open.push(i);
                }
            }
            if any.is_empty() {
                continue;
            }
            let i = if open.is_empty() { any[any.len() / 2] } else { open[open.len() / 2] };
            let (q, r) = pts[i];
            return Some(spawn_at(gen, q, r, Some(sp)));
        }
        None
    };

    let mut mid_spires: Vec<SpireSite> = Vec::new();
    let mut any_spires: Vec<SpireSite> = Vec::new();
    for radius in [1i64, 2, 4, 6] {
        let cands = spires_near(gen, 0, 0, radius);
        any_spires.extend(cands.iter().copied());
        mid_spires.extend(cands.into_iter().filter(|s| (MID_LO..=MID_HI).contains(&s.top)));
        if !mid_spires.is_empty() {
            break;
        }
    }
    if !mid_spires.is_empty() {
        let sp = nearest_spire(&mid_spires);
        if let Some(found) = around(&sp, true) {
            return found;
        }
    }
    let mut any_land: Option<(i64, i64)> = None;
    for rad in (0..400).step_by(3) {
        for (q, r) in ring(0, 0, rad) {
            let c = gen.sample(q, r);
            if !(c.land && !c.skerry && !c.pool && c.e > 0.08) {
                continue;
            }
            if any_land.is_none() {
                any_land = Some((q, r));
            }
            if (c.top - mid).abs() <= 24 {
                return spawn_at(gen, q, r, None);
            }
        }
    }
    if !any_spires.is_empty() {
        let sp = nearest_spire(&any_spires);
        if let Some(found) = around(&sp, false) {
            return found;
        }
    }
    if let Some((q, r)) = any_land {
        return spawn_at(gen, q, r, None);
    }
    Spawn {
        q: 0,
        r: 0,
        top: 60,
        x: 0.0,
        y: 61.0 * crate::config::LAYER + 0.001,
        z: 0.0,
        yaw: 0.0,
        pitch: 4.0f32.to_radians(),
        realm: 0,
        spire: None,
    }
}

fn nearest_spire(spires: &[SpireSite]) -> SpireSite {
    *spires.iter().min_by_key(|s| s.q * s.q + s.r * s.r + s.q * s.r).unwrap()
}

fn spawn_at(gen: &Generator, q: i64, r: i64, sp: Option<&SpireSite>) -> Spawn {
    use crate::hex::center;
    let col = gen.sample(q, r);
    let top = if col.land { col.top } else { 60 };
    let (x, z) = center(q, r);
    let mut yaw = 0.0f32;
    if let Some(sp) = sp {
        let (sx, sz) = center(sp.q, sp.r);
        yaw = (sx - x).atan2(-(sz - z)) as f32;
    }
    Spawn {
        q,
        r,
        top,
        x,
        y: (top as f64 + 1.0) * crate::config::LAYER + 0.001,
        z,
        yaw,
        pitch: 4.0f32.to_radians(),
        realm: col.realm,
        spire: sp.map(|s| (s.q, s.r)),
    }
}

fn chunk_local(q: i64, r: i64) -> ((i32, i32), i32, i32) {
    let cq = q.div_euclid(CHUNK as i64) as i32;
    let cr = r.div_euclid(CHUNK as i64) as i32;
    let lq = q.rem_euclid(CHUNK as i64) as i32;
    let lr = r.rem_euclid(CHUNK as i64) as i32;
    ((cq, cr), lq, lr)
}

fn world_get(chunks: &std::collections::HashMap<(i32, i32), Chunk>, q: i64, r: i64, y: i32) -> Option<u8> {
    let (key, lq, lr) = chunk_local(q, r);
    chunks.get(&key).map(|c| c.get(lq, y, lr))
}

fn world_column_top_below(
    chunks: &std::collections::HashMap<(i32, i32), Chunk>,
    q: i64,
    r: i64,
    y_hi: i32,
) -> Option<i32> {
    let (key, lq, lr) = chunk_local(q, r);
    let chunk = chunks.get(&key)?;
    let hi = y_hi.min(LAYERS);
    for y in (0..hi).rev() {
        if crate::materials::is_solid(chunk.get(lq, y, lr)) {
            return Some(y);
        }
    }
    Some(-1)
}

fn world_realm(chunks: &std::collections::HashMap<(i32, i32), Chunk>, q: i64, r: i64) -> Option<u8> {
    let (key, lq, lr) = chunk_local(q, r);
    let chunk = chunks.get(&key)?;
    chunk.realm.get((lq * CHUNK + lr) as usize).copied()
}

/// After a new sky loads, stand on an open generated clearing.
///
/// `find_spawn` uses the generator column top, which is the main island. Sky-tier
/// islands sit above that, so Python `session.finish_loading` searches nearby
/// using `world.column_top` (the highest solid) and moves the wanderer there.
pub fn settle_spawn(chunks: &std::collections::HashMap<(i32, i32), Chunk>, site: Spawn) -> Spawn {
    use crate::hex::{center, spiral};
    use crate::materials::id;
    let ground = [id::TURF, id::SAND, id::SNOW, id::STONE, id::BASALT, id::ROSESTONE, id::LOAM];

    let good = |a: i64, b: i64, open_r: i64, picky: bool| -> Option<i32> {
        // Stay on the lowland clearing. Mid-sky and high-sky islands sit above
        // this cap, so Seed-7 still wakes on its sunlit shelf at layer 221.
        let top = world_column_top_below(chunks, a, b, crate::config::LOWLAND_HI)?;
        if top < 0 {
            return None;
        }
        let surface = world_get(chunks, a, b, top)?;
        if !ground.contains(&surface) {
            return None;
        }
        if picky {
            let realm = world_realm(chunks, a, b)?;
            if matches!(realm, 1 | 5 | 7) {
                return None;
            }
        }
        let above1 = world_get(chunks, a, b, top + 1)?;
        let above2 = world_get(chunks, a, b, top + 2)?;
        if above1 != 0 && above1 != id::PETALS {
            return None;
        }
        if above2 != 0 {
            return None;
        }
        for (c, d) in spiral(a, b, open_r) {
            let t = world_column_top_below(chunks, c, d, crate::config::LOWLAND_HI)?;
            if t > top + 1 {
                return None;
            }
        }
        Some(top)
    };

    let mut spot = None;
    for (open_r, picky, reach) in [(4, true, 22), (2, false, 20)] {
        for (a, b) in spiral(site.q, site.r, reach) {
            if let Some(top) = good(a, b, open_r, picky) {
                spot = Some((a, b, top));
                break;
            }
        }
        if spot.is_some() {
            break;
        }
    }

    let mut out = site;
    if let Some((a, b, top)) = spot {
        let (x, z) = center(a, b);
        out.q = a;
        out.r = b;
        out.top = top;
        out.x = x;
        out.z = z;
        out.y = (top as f64 + 1.0) * crate::config::LAYER + 0.001;
        out.realm = world_realm(chunks, a, b).unwrap_or(site.realm);
        if let Some((sq, sr)) = site.spire {
            let (sx, sz) = center(sq, sr);
            out.yaw = (sx - x).atan2(-(sz - z)) as f32;
        }
    }
    out
}

pub fn generate(gen: &Generator, cq: i32, cr: i32) -> Chunk {
    generate_inner(gen, cq, cr, false)
}

/// Far-terrain column: island masses and sky tiers only. Close walking upgrades
/// the column with `generate` so caves, trees, and builds appear inside the detail radius.
pub fn generate_lod(gen: &Generator, cq: i32, cr: i32) -> Chunk {
    generate_inner(gen, cq, cr, true)
}

fn generate_inner(gen: &Generator, cq: i32, cr: i32, lod: bool) -> Chunk {
    let side = CHUNK + PAD * 2;
    let q0 = cq as i64 * CHUNK as i64;
    let r0 = cr as i64 * CHUNK as i64;
    let mut cols = Vec::with_capacity((side * side) as usize);
    for i in 0..side {
        for k in 0..side {
            let q = q0 - PAD as i64 + i as i64;
            let r = r0 - PAD as i64 + k as i64;
            cols.push(gen.sample(q, r));
        }
    }
    let at = |cols: &[Column], i: i32, k: i32| -> Column {
        let i = i.rem_euclid(side);
        let k = k.rem_euclid(side);
        cols[(i * side + k) as usize]
    };

    let mut bottom = vec![0i32; (side * side) as usize];
    let mut top = vec![0i32; (side * side) as usize];
    let mut land = vec![false; (side * side) as usize];
    for i in 0..side {
        for k in 0..side {
            let c = at(&cols, i, k);
            let ix = (i * side + k) as usize;
            bottom[ix] = c.bottom;
            top[ix] = c.top;
            land[ix] = c.land;
        }
    }
    // Lone rim columns (0 or 1 land neighbours) stay a shallow nub.
    for i in 0..side {
        for k in 0..side {
            let ix = (i * side + k) as usize;
            if !land[ix] {
                continue;
            }
            let mut n = 0;
            for (dq, dr) in DIRS {
                if at_flag(&land, side, i + dq, k + dr) {
                    n += 1;
                }
            }
            if n <= 1 {
                bottom[ix] = bottom[ix].max(top[ix] - 2);
            }
        }
    }
    for _ in 0..3 {
        let mut nbmin = vec![1_000_000i32; (side * side) as usize];
        for i in 0..side {
            for k in 0..side {
                let ix = (i * side + k) as usize;
                let mut m = 1_000_000;
                for (dq, dr) in DIRS {
                    let ni = (i + dq).rem_euclid(side);
                    let nk = (k + dr).rem_euclid(side);
                    let nx = (ni * side + nk) as usize;
                    let b = if land[nx] { bottom[nx] } else { 1_000_000 };
                    m = m.min(b);
                }
                nbmin[ix] = m;
            }
        }
        for i in 0..(side * side) as usize {
            if land[i] {
                bottom[i] = top[i].saturating_sub(1).min(bottom[i].max(nbmin[i] - 4));
            }
        }
    }

    let mut chunk = Chunk::blank(cq, cr);
    for i in 0..CHUNK {
        for k in 0..CHUNK {
            let c = at(&cols, i + PAD, k + PAD);
            let ix = ((i + PAD) * side + (k + PAD)) as usize;
            chunk.realm[(i * CHUNK + k) as usize] = c.realm;
            if !c.land {
                continue;
            }
            let top_y = c.top;
            let bot_y = bottom[ix];
            let realm = c.realm as i64;
            let (qx, rx) = (q0 + i as i64, r0 + k as i64);
            let det = gen.fbm_detail(qx as f64 / 7.0, rx as f64 / 7.0, 2);
            let body = body_of(realm);
            let mid = mid_of(realm, body);
            let surf = surf_of(realm, body, det, c.peak);
            let thick = (top_y - bot_y).max(1);
            for y in bot_y..=top_y {
                if y < 0 || y >= LAYERS {
                    continue;
                }
                let d = top_y - y;
                let mut mat = body;
                if d <= 3 && d >= 1 {
                    mat = mid;
                }
                if d == 0 {
                    mat = surf;
                }
                let from_bot = y - bot_y;
                if realm == crate::biomes::CLOUDSTEP && from_bot as f64 <= thick as f64 * 0.34 && d >= 2 {
                    mat = id::CLOUDSTUFF;
                }
                chunk.set(i, y, k, mat);
            }
            if c.pool && (0..LAYERS).contains(&top_y) {
                chunk.set(i, top_y, k, id::WATER);
            }
            if c.fall {
                let lo = CLOUD_SEA.max(bot_y - 40);
                for y in lo..=top_y {
                    if (0..LAYERS).contains(&y) {
                        chunk.set(i, y, k, id::WATER);
                    }
                }
            }
        }
    }

    if !lod {
        decorate_v2(gen, &mut chunk, &cols, &bottom, q0, r0, side);

        // Python `generate` plants trees after caves. Carving first keeps cave
        // `top` on the terrain, so a later trunk is never eaten into a floating canopy.
        place_ores(gen, &mut chunk, q0, r0);
        carve_caves(gen, &mut chunk, q0, r0);

        // Trees may be rooted in the padded margin and spill into this chunk.
        // Nothing grows within 14 axial steps of a spire (`abs dq+dr+d(q+r) < 14`).
        let spires = chunk_spires(gen, cq, cr);
        for i in 0..side {
            for k in 0..side {
                let c = at(&cols, i, k);
                if !c.land || c.pool || c.fall || c.skerry || c.e <= 0.035 {
                    continue;
                }
                let q = q0 - PAD as i64 + i as i64;
                let r = r0 - PAD as i64 + k as i64;
                if spires.iter().any(|s| {
                    let dq = q - s.q;
                    let dr = r - s.r;
                    dq.abs() + dr.abs() + (dq + dr).abs() < 14
                }) {
                    continue;
                }
                let rate = TREE_RATE[c.realm as usize] * gen.tree_mul;
                if rand01(q, r, gen.h.wrapping_add(7)) >= rate {
                    continue;
                }
                let lq = (q - q0) as i32;
                let lr = (r - r0) as i32;
                if !(-3..CHUNK + 3).contains(&lq) || !(-3..CHUNK + 3).contains(&lr) {
                    continue;
                }
                let hsh = hash_ints(gen.h, &[q, r, 9]);
                let mut rng = PyRng::seed_u64(hsh);
                plant_tree(&mut chunk, lq, lr, c.top, c.realm as i64, &mut rng);
            }
        }

        stamp_spires(gen, &mut chunk);
    }
    tiers::stamp(gen, cq, cr, &mut chunk);
    if !lod {
        crate::trees::stamp(gen, &mut chunk);
        crate::strata::stamp(gen, cq, cr, &mut chunk);
        // Structures win over terrain, strata islands, trees, and decorations.
        crate::structures::stamp(gen, &mut chunk);
    }
    chunk.coarse = lod;
    chunk.recompute_solid_sy_range();
    chunk
}

fn at_flag(land: &[bool], side: i32, i: i32, k: i32) -> bool {
    land[(i.rem_euclid(side) * side + k.rem_euclid(side)) as usize]
}

const TREE_RATE: [f64; 20] = [
    0.016, 0.05, 0.006, 0.02, 0.004, 0.022, 0.002, 0.03, 0.004, 0.045, 0.012, 0.003, 0.005, 0.018,
    0.008, 0.024, 0.034, 0.042, 0.012, 0.006,
];

fn body_of(realm: i64) -> u8 {
    use crate::biomes::*;
    match realm {
        ROSE => id::ROSESTONE,
        BASALT => id::BASALT,
        CINDER => id::CINDER,
        VERDIGRIS => id::MOSSROCK,
        CHALK => id::CHALK,
        SALTWIND => id::SANDSTONE,
        STARFALL => id::STARSTONE,
        CLOUDSTEP => id::PALE_STONE,
        AZURE => id::SLATE,
        GOLDEN => id::SANDSTONE,
        BLOSSOM => id::ROSESTONE,
        _ => id::STONE,
    }
}

fn mid_of(realm: i64, body: u8) -> u8 {
    use crate::biomes::*;
    if matches!(realm, MEADOW | AMBER | FEN | LUMEN | CEDAR | LAVENDER | VERDIGRIS | BLOSSOM | AUTUMN | AZURE | GOLDEN) {
        return id::LOAM;
    }
    match realm {
        DUNE => id::SAND,
        SALTWIND => id::SANDSTONE,
        CHALK => id::CHALK,
        FROST => id::SNOW,
        CLOUDSTEP => id::PALE_STONE,
        STARFALL => id::STARSTONE,
        CINDER => id::CINDER,
        _ => body,
    }
}

fn surf_of(realm: i64, body: u8, det: f64, peak: bool) -> u8 {
    use crate::biomes::*;
    let mut surf = if matches!(
        realm,
        MEADOW | AMBER | FEN | LUMEN | CEDAR | LAVENDER | VERDIGRIS | STARFALL | CLOUDSTEP | BLOSSOM | AUTUMN | AZURE | GOLDEN
    ) {
        id::TURF
    } else {
        body
    };
    if realm == DUNE { surf = id::SAND; }
    if realm == CHALK { surf = id::CHALK; }
    if realm == SALTWIND { surf = id::SANDSTONE; }
    if realm == FROST { surf = id::SNOW; }
    if realm == CINDER { surf = id::CINDER; }
    if realm == BASALT && det > 0.1 { surf = id::TURF; }
    if realm == ROSE && det > 0.15 { surf = id::TURF; }
    if realm == FROST && det > 0.35 { surf = id::ICE; }
    if realm == FEN && det < -0.32 { surf = id::CLAY; }
    if realm == SALTWIND && det < 0.05 { surf = id::CLAY; }
    if realm == CEDAR && det < -0.2 { surf = id::MOSSROCK; }
    if realm == CHALK && det > 0.25 { surf = id::COBBLE; }
    if realm == CLOUDSTEP && det > 0.2 { surf = id::SNOW; }
    if realm == VERDIGRIS && det > 0.15 { surf = id::MOSSROCK; }
    if realm == CINDER && det > 0.35 { surf = id::BASALT; }
    if realm == SALTWIND && det < 0.0 { surf = id::SALT_BLOCK; }
    if realm == LAVENDER && det > 0.22 { surf = id::HEATHER; }
    if realm == STARFALL && det < -0.2 { surf = id::STARSTONE; }
    if realm == AZURE && det > 0.30 { surf = id::ICE; }
    if realm == GOLDEN && det < -0.30 { surf = id::SAND; }
    if realm == AUTUMN && det > 0.32 { surf = id::CLAY; }
    if realm == CEDAR && det > 0.28 { surf = id::SLATE; }
    if peak && !matches!(realm, DUNE | LUMEN | SALTWIND | CINDER | CHALK) {
        surf = id::SNOW;
    }
    surf
}

fn put(chunk: &mut Chunk, lq: i32, y: i32, lr: i32, mat: u8, only_air: bool) {
    if !(0..CHUNK).contains(&lq) || !(0..CHUNK).contains(&lr) || !(0..LAYERS).contains(&y) {
        return;
    }
    let cur = chunk.get(lq, y, lr);
    if !only_air || cur == 0 || cur == id::PETALS {
        chunk.set(lq, y, lr, mat);
    }
}

fn disk(chunk: &mut Chunk, lq: i32, lr: i32, y: i32, radius: i32, mat: u8) {
    for dq in -radius..=radius {
        let lo = (-radius).max(-dq - radius);
        let hi = radius.min(-dq + radius);
        for dr in lo..=hi {
            put(chunk, lq + dq, y, lr + dr, mat, true);
        }
    }
}

fn plant_tree(chunk: &mut Chunk, lq: i32, lr: i32, top: i32, realm: i64, rng: &mut PyRng) {
    use crate::biomes::*;
    if tree_v6(chunk, lq, lr, top, realm, rng) {
        return;
    }
    let mut wood = id::HEARTWOOD;
    let leaf = id::CANOPY;
    if realm == CEDAR {
        wood = id::CEDAR_HEARTWOOD;
    } else if matches!(realm, SALTWIND | CHALK | CLOUDSTEP) {
        wood = id::PALE_HEARTWOOD;
    } else if matches!(realm, AMBER | VERDIGRIS) {
        wood = id::DARK_HEARTWOOD;
    }
    if realm == LUMEN {
        let hgt = rng.randint(6, 9);
        for y in top + 1..top + 1 + hgt {
            put(chunk, lq, y, lr, wood, true);
        }
        disk(chunk, lq, lr, top + hgt, 2, leaf);
        disk(chunk, lq, lr, top + hgt + 1, 1, leaf);
        for (dq, dr) in [(2, 0), (-2, 0), (0, 2), (0, -2), (2, -2), (-2, 2)] {
            put(chunk, lq + dq, top + hgt - 1, lr + dr, id::GLOWCAP, true);
        }
        return;
    }
    if realm == FROST {
        let hgt = rng.randint(8, 12);
        for y in top + 1..top + hgt {
            put(chunk, lq, y, lr, wood, true);
        }
        for (i, y) in (top + 5..=top + hgt).enumerate() {
            disk(chunk, lq, lr, y, (2 - (i as i32) / 2).max(0), leaf);
        }
        return;
    }
    if realm == DUNE || realm == CINDER {
        let h = rng.randint(3, 5);
        for y in top + 1..top + h {
            put(chunk, lq, y, lr, if realm == DUNE { id::CRYSTAL } else { id::BASALT }, true);
        }
        if realm == CINDER {
            put(chunk, lq, top + rng.randint(2, 4), lr, id::CRYSTAL, true);
        }
        return;
    }
    if realm == STARFALL {
        let hgt = rng.randint(6, 9);
        for y in top + 1..top + hgt {
            let m = if y > top + hgt - 3 { id::CRYSTAL } else { wood };
            put(chunk, lq, y, lr, m, true);
        }
        disk(chunk, lq, lr, top + hgt, 2, leaf);
        put(chunk, lq, top + hgt + 1, lr, id::LUMEN_SHARD, true);
        return;
    }
    if realm == CEDAR || realm == CLOUDSTEP {
        let hgt = if realm == CEDAR { rng.randint(9, 13) } else { rng.randint(7, 10) };
        for y in top + 1..top + hgt {
            put(chunk, lq, y, lr, wood, true);
        }
        for (i, y) in (top + 5..=top + hgt).enumerate() {
            let base = if realm == CEDAR { 2 } else { 1 };
            disk(chunk, lq, lr, y, (base - (i as i32) / 2).max(0), leaf);
        }
        return;
    }
    if realm == CHALK || realm == SALTWIND {
        let hgt = rng.randint(6, 8);
        for y in top + 1..top + hgt {
            put(chunk, lq, y, lr, wood, true);
        }
        disk(chunk, lq, lr, top + hgt, 1, leaf);
        return;
    }
    let hgt = rng.randint(7, 10) + if matches!(realm, AMBER | VERDIGRIS) { 2 } else { 0 };
    for y in top + 1..=top + hgt {
        put(chunk, lq, y, lr, wood, true);
    }
    let rad = if realm == ROSE { 1 } else { 2 };
    disk(chunk, lq, lr, top + hgt, rad, leaf);
    disk(chunk, lq, lr, top + hgt + 1, rad, leaf);
    disk(chunk, lq, lr, top + hgt + 2, (rad - 1).max(1), leaf);
    if matches!(realm, FEN | VERDIGRIS) {
        for (dq, dr) in [(2, 0), (-2, 0), (0, 2), (0, -2), (2, -2), (-2, 2)] {
            let drop = rng.randint(0, 1);
            for y in (top + hgt - 1 - drop)..(top + hgt + 1) {
                put(chunk, lq + dq, y, lr + dr, id::VINE, true);
            }
        }
    }
}

fn tree_v6(chunk: &mut Chunk, lq: i32, lr: i32, top: i32, realm: i64, rng: &mut PyRng) -> bool {
    use crate::biomes::*;
    let size = rng.random();
    if !matches!(realm, BLOSSOM | AUTUMN | AZURE | GOLDEN | LAVENDER) {
        if size < 0.30 && !matches!(realm, LUMEN | DUNE | CINDER | STARFALL) {
            let wood = if realm == CEDAR { id::CEDAR_HEARTWOOD } else { id::HEARTWOOD };
            let h = rng.randint(2, 4);
            for y in top + 1..top + 1 + h {
                put(chunk, lq, y, lr, wood, true);
            }
            disk(chunk, lq, lr, top + h + 1, 1, id::CANOPY);
            put(chunk, lq, top + h + 2, lr, id::CANOPY, true);
            return true;
        }
        return false;
    }
    let (wood, leaf, form) = if realm == BLOSSOM {
        (id::PALE_HEARTWOOD, id::BLOSSOM_CANOPY, "round")
    } else if realm == AUTUMN {
        (id::DARK_HEARTWOOD, id::AUTUMN_CANOPY, "tall")
    } else if realm == AZURE {
        (id::PALE_HEARTWOOD, id::FROST_CANOPY, "cone")
    } else if realm == GOLDEN {
        (id::HEARTWOOD, id::GOLDEN_CANOPY, "flat")
    } else if size < 0.35 {
        (id::DARK_HEARTWOOD, id::VIOLET_CANOPY, "round")
    } else {
        return false;
    };
    let big = size > 0.65;
    if form == "round" {
        let h = rng.randint(5, 7) + if big { 2 } else { 0 };
        for y in top + 1..=top + h {
            put(chunk, lq, y, lr, wood, true);
        }
        let rad = if big { 3 } else { 2 };
        disk(chunk, lq, lr, top + h, rad, leaf);
        disk(chunk, lq, lr, top + h + 1, rad, leaf);
        disk(chunk, lq, lr, top + h + 2, rad - 1, leaf);
    } else if form == "tall" {
        let h = rng.randint(9, 12) + if big { 3 } else { 0 };
        for y in top + 1..=top + h {
            put(chunk, lq, y, lr, wood, true);
        }
        for y in (top + h - 4)..(top + h + 2) {
            disk(chunk, lq, lr, y, if y < top + h { 2 } else { 1 }, leaf);
        }
    } else if form == "cone" {
        let h = rng.randint(8, 12) + if big { 3 } else { 0 };
        for y in top + 1..top + h {
            put(chunk, lq, y, lr, wood, true);
        }
        for (i, y) in (top + 3..=top + h).enumerate() {
            let rad = ((if big { 3 } else { 2 }) - (i as i32) / 3).max(0);
            disk(chunk, lq, lr, y, rad, leaf);
        }
    } else {
        let h = rng.randint(6, 8) + if big { 2 } else { 0 };
        for y in top + 1..=top + h {
            put(chunk, lq, y, lr, wood, true);
        }
        disk(chunk, lq, lr, top + h + 1, if big { 3 } else { 2 }, leaf);
    }
    true
}

fn decorate_v2(gen: &Generator, chunk: &mut Chunk, cols: &[Column], bottom: &[i32], q0: i64, r0: i64, side: i32) {
    use crate::biomes::*;
    // (biome, rate, block, patch threshold). Checked against the surface before any swap.
    let cover = [
        (LAVENDER, 0.18, id::HEATHER, 0.05),
        (VERDIGRIS, 0.12, id::MOSSROCK, -0.05),
        (FEN, 0.10, id::MOSSROCK, -0.1),
        (CHALK, 0.12, id::COBBLE, 0.1),
        (CEDAR, 0.08, id::MOSSROCK, -0.15),
        (SALTWIND, 0.08, id::SALT_BLOCK, 0.0),
        (MEADOW, 0.05, id::HEATHER, 0.2),
    ];
    let bush_rate = [
        0.010, 0.018, 0.003, 0.0, 0.005, 0.016, 0.0, 0.003, 0.006, 0.020, 0.012, 0.0, 0.003, 0.004, 0.004, 0.010,
    ];
    let mut pool = [false; (CHUNK * CHUNK) as usize];
    for i in 0..CHUNK {
        for k in 0..CHUNK {
            let c = &cols[((i + PAD) * side + (k + PAD)) as usize];
            pool[(i * CHUNK + k) as usize] = c.pool;
        }
    }
    for i in 0..CHUNK {
        for k in 0..CHUNK {
            let c = &cols[((i + PAD) * side + (k + PAD)) as usize];
            let ix = ((i + PAD) * side + (k + PAD)) as usize;
            let top = c.top;
            let bot = bottom[ix];
            let realm = c.realm as i64;
            let q = q0 + i as i64;
            let r = r0 + k as i64;
            let free = c.land && !c.pool && !c.fall && top + 1 < LAYERS;
            if !c.land {
                continue;
            }
            let orig = if (0..LAYERS).contains(&top) { chunk.get(i, top, k) } else { 0 };
            if free && orig == id::TURF {
                let patch = gen.fbm_spice(q as f64 / 18.0, r as f64 / 18.0, 2);
                for (bio, rate, mat, lo) in cover {
                    if realm == bio && patch > lo && rand01(q, r, gen.h.wrapping_add(41 + bio as u64)) < rate {
                        chunk.set(i, top, k, mat);
                    }
                }
            }
            let surf = if (0..LAYERS).contains(&top) { chunk.get(i, top, k) } else { 0 };
            let plantable = free
                && matches!(
                    surf,
                    id::TURF | id::SNOW | id::SAND | id::HEATHER | id::MOSSROCK | id::CHALK | id::CINDER | id::PALE_STONE
                );
            let mut planted = false;
            for_flora(realm, |rows| {
                for (j, (mat, rate)) in rows.iter().copied().enumerate() {
                    let rnd = rand01(q, r, gen.h.wrapping_add(50 + realm as u64 * 8 + j as u64));
                    let clump = gen.fbm_detail((q as f64 + 13.0 * j as f64) / 5.0, (r as f64 - 7.0 * j as f64) / 5.0, 2) > 0.32
                        && rnd < rate * 2.2;
                    if plantable && !planted && (rnd < rate || clump) {
                        let y = top + 1;
                        if (0..LAYERS).contains(&y) && chunk.get(i, y, k) == 0 {
                            chunk.set(i, y, k, mat);
                            planted = true;
                        }
                    }
                }
            });
            let bush = bush_rate[realm.clamp(0, 15) as usize];
            if plantable && !planted && rand01(q, r, gen.h.wrapping_add(6)) < bush {
                let y = top + 1;
                if (0..LAYERS).contains(&y) && chunk.get(i, y, k) == 0 {
                    chunk.set(i, y, k, id::BERRY_BUSH);
                }
            }
            if c.land && rand01(q, r, gen.h.wrapping_add(6)) < 0.02 && bot > CLOUD_SEA + 3 && !c.fall {
                let y = bot - 1;
                if y > 0 && chunk.get(i, bot, k) != 0 && chunk.get(i, y, k) == 0 {
                    chunk.set(i, y, k, id::LUMEN_SHARD);
                }
            }
            if plantable
                && !planted
                && matches!(realm, CEDAR | FEN | VERDIGRIS | MEADOW | BASALT)
                && rand01(q, r, gen.h.wrapping_add(77)) < 0.018
            {
                let y = top + 1;
                if (0..LAYERS).contains(&y) && chunk.get(i, y, k) == 0 {
                    chunk.set(i, y, k, id::MUSHROOM);
                }
            }
            let wet = free && matches!(realm, FEN | SALTWIND | VERDIGRIS | MEADOW | LAVENDER);
            let mut beside = false;
            if !c.pool {
                for (di, dk) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
                    let a = i + di;
                    let b = k + dk;
                    if (0..CHUNK).contains(&a) && (0..CHUNK).contains(&b) && pool[(a * CHUNK + b) as usize] {
                        beside = true;
                        break;
                    }
                }
            }
            if wet && beside && rand01(q, r, gen.h.wrapping_add(79)) < 0.35 {
                let y = top + 1;
                if (0..LAYERS).contains(&y) && chunk.get(i, y, k) == 0 {
                    chunk.set(i, y, k, id::REEDS);
                }
            }
        }
    }
}

fn for_flora(realm: i64, mut visit: impl FnMut(&[(u8, f64)])) {
    use crate::biomes::*;
    match realm {
        MEADOW => visit(&[
            (id::GRASS, 0.28),
            (id::WILDFLOWER, 0.08),
            (id::PETALS, 0.07),
            (id::SPROUT, 0.05),
            (id::SHRUB, 0.03),
            (id::BLOOM, 0.015),
            (id::PEBBLE, 0.02),
        ]),
        AMBER => visit(&[
            (id::GRASS, 0.16),
            (id::PETALS, 0.08),
            (id::SHRUB, 0.05),
            (id::SPROUT, 0.04),
            (id::WILDFLOWER, 0.03),
            (id::PEBBLE, 0.02),
        ]),
        ROSE => visit(&[
            (id::BLOOM, 0.06),
            (id::PETALS, 0.10),
            (id::WILDFLOWER, 0.07),
            (id::GRASS, 0.08),
            (id::PEBBLE, 0.04),
            (id::SHRUB, 0.02),
        ]),
        FROST => visit(&[(id::CRYSTAL, 0.06), (id::PEBBLE, 0.08), (id::SPROUT, 0.02)]),
        BASALT => visit(&[
            (id::PEBBLE, 0.10),
            (id::GRASS, 0.08),
            (id::SPROUT, 0.04),
            (id::MUSHROOM, 0.02),
            (id::SHRUB, 0.02),
        ]),
        FEN => visit(&[
            (id::REEDS, 0.14),
            (id::GRASS, 0.12),
            (id::MUSHROOM, 0.05),
            (id::VINE, 0.04),
            (id::SPROUT, 0.05),
            (id::SHRUB, 0.03),
        ]),
        DUNE => visit(&[(id::PEBBLE, 0.08), (id::SPROUT, 0.03), (id::GRASS, 0.02)]),
        LUMEN => visit(&[
            (id::GLOWCAP, 0.10),
            (id::BLOOM, 0.05),
            (id::CRYSTAL, 0.04),
            (id::WILDFLOWER, 0.04),
            (id::GRASS, 0.06),
        ]),
        SALTWIND => visit(&[(id::REEDS, 0.10), (id::PEBBLE, 0.08), (id::GRASS, 0.05), (id::SPROUT, 0.03)]),
        CEDAR => visit(&[
            (id::MUSHROOM, 0.06),
            (id::SHRUB, 0.07),
            (id::GRASS, 0.12),
            (id::VINE, 0.03),
            (id::SPROUT, 0.04),
            (id::PETALS, 0.03),
        ]),
        LAVENDER => visit(&[
            (id::WILDFLOWER, 0.12),
            (id::PETALS, 0.10),
            (id::GRASS, 0.16),
            (id::SHRUB, 0.05),
            (id::BLOOM, 0.03),
        ]),
        CINDER => visit(&[(id::PEBBLE, 0.10), (id::CRYSTAL, 0.03), (id::SPROUT, 0.02)]),
        CHALK => visit(&[(id::PEBBLE, 0.12), (id::SPROUT, 0.03), (id::GRASS, 0.04), (id::WILDFLOWER, 0.02)]),
        STARFALL => visit(&[
            (id::CRYSTAL, 0.08),
            (id::BLOOM, 0.05),
            (id::GLOWCAP, 0.04),
            (id::WILDFLOWER, 0.04),
            (id::GRASS, 0.06),
        ]),
        CLOUDSTEP => visit(&[(id::GRASS, 0.10), (id::PETALS, 0.06), (id::CRYSTAL, 0.03), (id::WILDFLOWER, 0.03)]),
        VERDIGRIS => visit(&[
            (id::VINE, 0.06),
            (id::MUSHROOM, 0.05),
            (id::REEDS, 0.05),
            (id::GRASS, 0.10),
            (id::SHRUB, 0.04),
            (id::SPROUT, 0.04),
        ]),
        BLOSSOM => visit(&[(id::PETALS, 0.16), (id::BLOOM, 0.06), (id::WILDFLOWER, 0.08), (id::GRASS, 0.12)]),
        AUTUMN => visit(&[
            (id::MUSHROOM, 0.06),
            (id::BERRY_BUSH, 0.04),
            (id::SHRUB, 0.05),
            (id::GRASS, 0.10),
            (id::PEBBLE, 0.02),
        ]),
        AZURE => visit(&[(id::CRYSTAL, 0.05), (id::GRASS, 0.08), (id::WILDFLOWER, 0.04), (id::PEBBLE, 0.03)]),
        GOLDEN => visit(&[(id::GRASS, 0.22), (id::SKYWHEAT, 0.03), (id::PEBBLE, 0.03), (id::SHRUB, 0.02)]),
        _ => {}
    }
}

fn place_ores(gen: &Generator, chunk: &mut Chunk, q0: i64, r0: i64) {
    for lq in 0..CHUNK {
        for lr in 0..CHUNK {
            let mut top = -1;
            for y in (0..LAYERS).rev() {
                let idn = chunk.get(lq, y, lr);
                if crate::materials::is_solid(idn) && idn != id::WATER {
                    top = y;
                    break;
                }
            }
            if top < 6 {
                continue;
            }
            let q = (q0 + lq as i64) as f64;
            let r = (r0 + lr as i64) as f64;
            for y in 0..top {
                let idn = chunk.get(lq, y, lr);
                if !crate::materials::is_solid(idn) || idn == id::WATER {
                    continue;
                }
                if let Some(ore) = gen.ore_at(q, r, y as f64, top - y) {
                    chunk.set(lq, y, lr, ore);
                }
            }
        }
    }
}

fn stamp_spires(gen: &Generator, chunk: &mut Chunk) {
    let q0 = chunk.cq as i64 * CHUNK as i64;
    let r0 = chunk.cr as i64 * CHUNK as i64;
    for s in chunk_spires(gen, chunk.cq, chunk.cr) {
            let height = s.height;
            let top = s.top;
            let q = s.q;
            let r = s.r;
            for dq in -4..=4 {
                for dr in -4..=4 {
                    let dist = crate::hex::hex_distance(0, 0, dq, dr);
                    if dist > 4 {
                        continue;
                    }
                    let lq = (q + dq - q0) as i32;
                    let lr = (r + dr - r0) as i32;
                    if !(0..CHUNK).contains(&lq) || !(0..CHUNK).contains(&lr) {
                        continue;
                    }
                    for y in top + 1..top + 16 {
                        chunk.set(lq, y, lr, 0);
                    }
                    if dist <= 3 {
                        for y in top - 3..=top {
                            if chunk.get(lq, y, lr) == 0 || chunk.get(lq, y, lr) == id::WATER {
                                chunk.set(lq, y, lr, if dist <= 2 { id::PLINTH } else { id::STONE });
                            }
                        }
                        if dist <= 2 {
                            chunk.set(lq, top, lr, id::PLINTH);
                        }
                    }
                    if dist == 0 {
                        for y in top + 1..top + 1 + height {
                            chunk.set(lq, y, lr, id::DORMANT_SPIRE);
                        }
                    }
                    if dist == 3 && (dq + 2 * dr) % 2 == 0 {
                        let hp = 1 + (dq * 7 + dr * 3).unsigned_abs() as i32 % 3;
                        for y in top + 1..top + 1 + hp {
                            chunk.set(lq, y, lr, id::PLINTH);
                        }
                    }
                }
            }
    }
}

/// Open caves under a solid roof, then seal any that break the walking surface.
fn carve_caves(gen: &Generator, chunk: &mut Chunk, q0: i64, r0: i64) {
    let original = chunk.pack_blocks();
    let mut carved = vec![false; original.len()];
    for lq in 0..CHUNK {
        for lr in 0..CHUNK {
            let mut top = -1;
            for y in (0..LAYERS).rev() {
                let id = chunk.get(lq, y, lr);
                if crate::materials::is_solid(id) && id != id::WATER {
                    top = y;
                    break;
                }
            }
            if top < 8 {
                continue;
            }
            let q = q0 + lq as i64;
            let r = r0 + lr as i64;
            for y in 0..top {
                let id = chunk.get(lq, y, lr);
                if !crate::materials::is_solid(id) || id == id::WATER {
                    continue;
                }
                let d = top - y;
                if gen.cave_hole(q as f64, r as f64, y as f64, d) {
                    let ix = Chunk::index(lq, y, lr);
                    carved[ix] = true;
                    chunk.set_index(ix, 0);
                }
            }
        }
    }
    // Air, plus two hex steps of it, is "outside". Caves that touch it are filled
    // back in so the shore is not full of holes. The top five layers stay solid.
    let mut outside = vec![false; original.len()];
    for i in 0..original.len() {
        outside[i] = !crate::materials::is_solid(original[i]);
    }
    for _ in 0..2 {
        let prev = outside.clone();
        for lq in 0..CHUNK {
            for lr in 0..CHUNK {
                for y in 0..LAYERS {
                    let ix = Chunk::index(lq, y, lr);
                    if prev[ix] {
                        outside[ix] = true;
                        continue;
                    }
                    let mut touch = false;
                    for (dq, dr) in DIRS {
                        let a = lq + dq;
                        let b = lr + dr;
                        if (0..CHUNK).contains(&a) && (0..CHUNK).contains(&b) && prev[Chunk::index(a, y, b)] {
                            touch = true;
                            break;
                        }
                    }
                    if y > 0 && prev[Chunk::index(lq, y - 1, lr)] {
                        touch = true;
                    }
                    if y + 1 < LAYERS && prev[Chunk::index(lq, y + 1, lr)] {
                        touch = true;
                    }
                    outside[ix] = touch;
                }
            }
        }
    }
    for lq in 0..CHUNK {
        for lr in 0..CHUNK {
            let mut top = -1;
            for y in (0..LAYERS).rev() {
                if crate::materials::is_solid(original[Chunk::index(lq, y, lr)]) {
                    top = y;
                    break;
                }
            }
            for y in 0..LAYERS {
                let ix = Chunk::index(lq, y, lr);
                if carved[ix] && (outside[ix] || top - y < 5) {
                    chunk.set_index(ix, original[ix]);
                }
            }
        }
    }
    frame_mouths(gen, chunk, &original, q0, r0);
    // Glowcaps and crystals on cave floors.
    for lq in 0..CHUNK {
        for lr in 0..CHUNK {
            let q = q0 + lq as i64;
            let r = r0 + lr as i64;
            for y in 1..LAYERS {
                let ix = Chunk::index(lq, y, lr);
                if !carved[ix] || chunk.get_index(ix) != 0 {
                    continue;
                }
                let below = chunk.get(lq, y - 1, lr);
                if below == 0 || below == id::WATER {
                    continue;
                }
                if rand01(q, r * 7 + y as i64, gen.h.wrapping_add(31)) < 0.04 {
                    let mat = if (lq + lr + y) % 3 == 0 { id::CRYSTAL } else { id::GLOWCAP };
                    chunk.set(lq, y, lr, mat);
                }
            }
        }
    }
}

/// Cobble-framed tunnels from the cliff face into a sealed cave.
fn frame_mouths(gen: &Generator, chunk: &mut Chunk, original: &[u8], q0: i64, r0: i64) {
    let mut interior = vec![false; original.len()];
    for i in 0..original.len() {
        interior[i] = crate::materials::is_solid(original[i]) && chunk.get_index(i) == 0;
    }
    let mut reach = interior.clone();
    for _ in 0..4 {
        let prev = reach.clone();
        for lq in 0..CHUNK {
            for lr in 0..CHUNK {
                for y in 0..LAYERS {
                    let ix = Chunk::index(lq, y, lr);
                    if prev[ix] {
                        reach[ix] = true;
                        continue;
                    }
                    for (dq, dr) in DIRS {
                        let a = lq + dq;
                        let b = lr + dr;
                        if (0..CHUNK).contains(&a)
                            && (0..CHUNK).contains(&b)
                            && prev[Chunk::index(a, y, b)]
                        {
                            reach[ix] = true;
                            break;
                        }
                    }
                    if y > 0 && prev[Chunk::index(lq, y - 1, lr)] {
                        reach[ix] = true;
                    }
                    if y + 1 < LAYERS && prev[Chunk::index(lq, y + 1, lr)] {
                        reach[ix] = true;
                    }
                }
            }
        }
    }
    let mut picks: Vec<(f64, i32, i32, i32)> = Vec::new();
    for lq in 0..CHUNK {
        for lr in 0..CHUNK {
            let q = q0 + lq as i64;
            let r = r0 + lr as i64;
            let mut top = -1i32;
            let mut bot = LAYERS;
            for y in 0..LAYERS {
                if crate::materials::is_solid(original[Chunk::index(lq, y, lr)]) {
                    if top < 0 {
                        bot = y;
                    }
                    top = y;
                }
            }
            if top < 0 {
                continue;
            }
            let mut ys = Vec::new();
            for y in 0..LAYERS {
                let ix = Chunk::index(lq, y, lr);
                if !reach[ix] || !crate::materials::is_solid(original[ix]) {
                    continue;
                }
                let d = top - y;
                if d < 6 || d > 18 || y - bot < 3 {
                    continue;
                }
                let mut open = false;
                for (dq, dr) in DIRS {
                    let a = lq + dq;
                    let b = lr + dr;
                    if !(0..CHUNK).contains(&a) || !(0..CHUNK).contains(&b) {
                        open = true;
                        break;
                    }
                    if !crate::materials::is_solid(original[Chunk::index(a, y, b)]) {
                        open = true;
                        break;
                    }
                }
                if open {
                    ys.push(y);
                }
            }
            if ys.is_empty() {
                continue;
            }
            let roll = rand01(q, r, gen.h.wrapping_add(91));
            picks.push((roll, lq, lr, ys[ys.len() / 2]));
        }
    }
    if picks.is_empty() {
        return;
    }
    picks.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
    let mut chosen: Vec<_> = picks.iter().copied().filter(|p| p.0 < 0.07).collect();
    if chosen.is_empty() {
        chosen.push(picks[0]);
    }
    chosen.truncate(2);
    for (_, lq, lr, y) in chosen {
        let y2 = (y + 1).min(LAYERS - 1);
        let mut path = vec![(lq, lr)];
        let (mut ca, mut cb) = (lq, lr);
        for _ in 0..5 {
            let mut nxt = None;
            for (dq, dr) in DIRS {
                let na = ca + dq;
                let nb = cb + dr;
                if !(0..CHUNK).contains(&na) || !(0..CHUNK).contains(&nb) {
                    continue;
                }
                if !crate::materials::is_solid(original[Chunk::index(na, y, nb)]) {
                    continue;
                }
                if path.contains(&(na, nb)) {
                    continue;
                }
                nxt = Some((na, nb));
                let ix = Chunk::index(na, y, nb);
                if interior[ix] || interior[Chunk::index(na, y2, nb)] {
                    break;
                }
            }
            let Some(n) = nxt else { break };
            path.push(n);
            let ix = Chunk::index(n.0, y, n.1);
            if interior[ix] || interior[Chunk::index(n.0, y2, n.1)] {
                break;
            }
            (ca, cb) = n;
        }
        for (pa, pb) in &path {
            chunk.set(*pa, y, *pb, 0);
            chunk.set(*pa, y2, *pb, 0);
        }
        let top = (0..LAYERS)
            .rev()
            .find(|yy| crate::materials::is_solid(original[Chunk::index(lq, *yy, lr)]))
            .unwrap_or(y);
        for dy in [-1, 0, 1, 2] {
            let ny = y + dy;
            if !(0..LAYERS).contains(&ny) || top - ny < 2 {
                continue;
            }
            for (dq, dr) in DIRS {
                let na = lq + dq;
                let nb = lr + dr;
                if !(0..CHUNK).contains(&na) || !(0..CHUNK).contains(&nb) {
                    continue;
                }
                if path.iter().any(|(pa, pb)| *pa == na && *pb == nb) {
                    continue;
                }
                if chunk.get(na, ny, nb) != 0 {
                    chunk.set(na, ny, nb, id::COBBLE);
                }
            }
            if matches!(dy, -1 | 2) && chunk.get(lq, ny, lr) != 0 {
                chunk.set(lq, ny, lr, id::COBBLE);
            }
        }
    }
}

/// A column of non-water cells with no solid neighbour, ten or more layers tall.
pub fn pillar_runs(chunk: &Chunk) -> usize {
    let mut runs = 0;
    for i in 1..CHUNK - 1 {
        for k in 1..CHUNK - 1 {
            let mut y = 0;
            while y < LAYERS {
                if lone_solid(chunk, i, y, k) {
                    let y0 = y;
                    while y < LAYERS && lone_solid(chunk, i, y, k) {
                        y += 1;
                    }
                    if y - y0 >= 10 {
                        let only_spire = (y0..y).all(|yy| chunk.get(i, yy, k) == id::DORMANT_SPIRE);
                        if !only_spire {
                            runs += 1;
                        }
                    }
                } else {
                    y += 1;
                }
            }
        }
    }
    runs
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::columns::{size_class, MainScale, SizeClass};
    use crate::settings::Settings;
    use std::collections::{HashMap, HashSet};

    #[test]
    fn caves_sit_under_a_solid_roof() {
        let g = Generator::new(7, Settings::default());
        let c = generate(&g, 1, 3);
        let mut holes = 0;
        for lq in 1..CHUNK - 1 {
            for lr in 1..CHUNK - 1 {
                let mut top = -1;
                for y in (0..LAYERS).rev() {
                    if crate::materials::is_solid(c.get(lq, y, lr)) {
                        top = y;
                        break;
                    }
                }
                if top < 12 {
                    continue;
                }
                for y in 2..top - 5 {
                    if c.get(lq, y, lr) == 0
                        && crate::materials::is_solid(c.get(lq, y - 1, lr))
                        && crate::materials::is_solid(c.get(lq, y + 1, lr))
                    {
                        holes += 1;
                    }
                }
            }
        }
        assert!(holes > 0, "enclosed cave cells {holes}");
        let mut ore = 0;
        for idn in &c.pack_blocks() {
            if matches!(*idn, id::EMBERITE_ORE | id::VERDIGRIS_ORE | id::SILVERINE_ORE | id::AETHERITE_ORE) {
                ore += 1;
            }
        }
        assert!(ore > 0, "no ore in a thick chunk");
    }

    #[test]
    fn chunk_is_deterministic_and_has_no_pillars() {
        let g = Generator::new(7, Settings::default());
        let t = std::time::Instant::now();
        let a = generate(&g, 0, 0);
        let ms = t.elapsed().as_secs_f64() * 1000.0;
        let b = generate(&g, 0, 0);
        assert_eq!(a.pack_blocks(), b.pack_blocks());
        assert!(a.pack_blocks().iter().any(|&c| c != 0), "chunk 0,0 should contain land or a tier");
        assert_eq!(pillar_runs(&a), 0, "chunk gen took {ms:.1} ms");
        let mut plants = 0;
        for idn in &a.pack_blocks() {
            if matches!(
                *idn,
                id::GRASS | id::WILDFLOWER | id::PETALS | id::SPROUT | id::SHRUB | id::BLOOM | id::PEBBLE | id::REEDS | id::MUSHROOM | id::BERRY_BUSH
            ) {
                plants += 1;
            }
        }
        eprintln!("chunk 0,0 plants {plants} in {ms:.1} ms");
        let mut solids = 0;
        for c in &a.pack_blocks() {
            if *c != 0 { solids += 1; }
        }
        eprintln!("chunk 0,0 solids {solids} in {ms:.1} ms");
    }

    #[test]
    fn five_size_classes_exist() {
        let g = Generator::new(7, Settings::default());
        let mut kinds = HashSet::new();
        for scale in [MainScale::Huge, MainScale::Large, MainScale::Medium, MainScale::Small] {
            let mut found = 0.0;
            for ci in -6..6 {
                for cj in -6..6 {
                    let r = g.main_island_radius(scale, ci, cj);
                    if r > found { found = r; }
                }
            }
            assert!(found > 0.0, "scale present");
            kinds.insert(size_class(found));
        }
        let tiers = crate::tiers::tier_classes(&g, 400);
        for k in tiers { kinds.insert(k); }
        for need in [SizeClass::Tiny, SizeClass::Small, SizeClass::Medium, SizeClass::Large, SizeClass::Huge] {
            assert!(kinds.contains(&need), "missing {need:?} in {kinds:?}");
        }
    }

    #[test]
    fn seed_7_spawn_matches_python_find_spawn() {
        let g = Generator::new(7, Settings::default());
        let s = find_spawn(&g);
        assert_eq!((s.q, s.r, s.top, s.realm), (341, -247, 98, 17), "spawn {:?}", (s.q, s.r, s.top, s.realm));
        assert!((s.x - 376.72105064623076).abs() < 1e-6, "{}", s.x);
        assert!((s.z - -370.5).abs() < 1e-9, "{}", s.z);
        assert!((s.y - 84.151).abs() < 1e-6, "feet {}", s.y);
        assert!((s.yaw.to_degrees() - -64.12781030451268).abs() < 0.05, "yaw {}", s.yaw.to_degrees());
        assert!((s.pitch.to_degrees() - 4.0).abs() < 1e-4);
        assert!((crate::config::LAYER - 0.85).abs() < 1e-12);
    }

    #[test]
    fn seed_7_settled_spawn_stands_on_the_upper_clearing() {
        let g = Generator::new(7, Settings::default());
        let site = find_spawn(&g);
        assert_eq!((site.q, site.r, site.top), (341, -247, 98));
        let (cq, cr) = crate::hex::chunk_of(site.q, site.r);
        let mut chunks = HashMap::new();
        for dq in -2..=2 {
            for dr in -2..=2 {
                chunks.insert((cq + dq, cr + dr), generate(&g, cq + dq, cr + dr));
            }
        }
        let settled = settle_spawn(&chunks, site);
        assert!(
            settled.y > 170.0,
            "seed 7 should settle on the upper island clearing, got y={} top={} at {},{}",
            settled.y,
            settled.top,
            settled.q,
            settled.r
        );
        assert!((settled.y - 188.701).abs() < 0.01, "Python 1.4.6 seed 7 feet {}, got {}", 188.701, settled.y);
        assert_eq!((settled.q, settled.r, settled.top), (342, -245, 221));
    }

    #[test]
    fn several_seeds_match_python_v6_find_spawn() {
        // Recorded from `session.find_spawn(Generator(seed, GS.normalize({}, new=True)))`.
        let cases = [
            (1, -421, 203, 132, 15),
            (2, 85, -54, 139, 17),
            (3, -314, 133, 102, 6),
            (7, 341, -247, 98, 17),
            (8, -302, -327, 166, 6),
            (11, -353, 129, 86, 3),
            (42, 27, 30, 101, 11),
            (99, 265, 70, 125, 3),
            (123, 28, 295, 102, 10),
        ];
        for (seed, q, r, top, realm) in cases {
            let g = Generator::new(seed, Settings::default());
            let s = find_spawn(&g);
            assert_eq!((s.q, s.r, s.top, s.realm), (q, r, top, realm), "seed {seed} spawn {:?}", (s.q, s.r, s.top, s.realm));
            assert!((s.y - ((top as f64 + 1.0) * crate::config::LAYER + 0.001)).abs() < 1e-9);
        }
    }

    fn is_wood(id: u8) -> bool {
        matches!(id, id::HEARTWOOD | id::CEDAR_HEARTWOOD | id::PALE_HEARTWOOD | id::DARK_HEARTWOOD)
    }

    fn is_leaf(id: u8) -> bool {
        matches!(
            id,
            id::CANOPY | id::BLOSSOM_CANOPY | id::AUTUMN_CANOPY | id::FROST_CANOPY | id::VIOLET_CANOPY | id::GOLDEN_CANOPY
        )
    }

    fn assert_trunks_intact(chunk: &Chunk) {
        let mut trunks = 0;
        for lq in 0..CHUNK {
            for lr in 0..CHUNK {
                let mut y = 1;
                while y < LAYERS {
                    if !is_wood(chunk.get(lq, y, lr)) {
                        y += 1;
                        continue;
                    }
                    let lo = y;
                    while y < LAYERS && is_wood(chunk.get(lq, y, lr)) {
                        y += 1;
                    }
                    let hi = y - 1;
                    if hi - lo < 2 {
                        continue;
                    }
                    trunks += 1;
                    let below = chunk.get(lq, lo - 1, lr);
                    if lo > 1 {
                        assert!(below != 0, "trunk at {},{} {lq},{lr} y={lo} is floating", chunk.cq, chunk.cr);
                    }
                }
            }
        }
        assert!(trunks > 0, "chunk {},{} grew no trunks", chunk.cq, chunk.cr);

        let mut seen = vec![false; (CHUNK * LAYERS * CHUNK) as usize];
        let idx = |lq: i32, y: i32, lr: i32| ((lq * LAYERS + y) * CHUNK + lr) as usize;
        for lq in 0..CHUNK {
            for lr in 0..CHUNK {
                for y in 1..LAYERS {
                    if !is_leaf(chunk.get(lq, y, lr)) || seen[idx(lq, y, lr)] {
                        continue;
                    }
                    let mut stack = vec![(lq, y, lr)];
                    seen[idx(lq, y, lr)] = true;
                    let mut wood = 0;
                    let mut leaves = 0;
                    let mut touches_edge = lq == 0 || lr == 0 || lq == CHUNK - 1 || lr == CHUNK - 1;
                    while let Some((q, yy, r)) = stack.pop() {
                        let id = chunk.get(q, yy, r);
                        if is_wood(id) {
                            wood += 1;
                        } else if is_leaf(id) {
                            leaves += 1;
                        } else {
                            continue;
                        }
                        if q == 0 || r == 0 || q == CHUNK - 1 || r == CHUNK - 1 {
                            touches_edge = true;
                        }
                        for (dq, dy, dr) in [
                            (1, 0, 0), (-1, 0, 0), (0, 0, 1), (0, 0, -1), (1, 0, -1), (-1, 0, 1),
                            (0, 1, 0), (0, -1, 0),
                        ] {
                            let nq = q + dq;
                            let ny = yy + dy;
                            let nr = r + dr;
                            if !(0..CHUNK).contains(&nq) || !(0..CHUNK).contains(&nr) || !(1..LAYERS).contains(&ny) {
                                continue;
                            }
                            let nid = chunk.get(nq, ny, nr);
                            if (is_wood(nid) || is_leaf(nid)) && !seen[idx(nq, ny, nr)] {
                                seen[idx(nq, ny, nr)] = true;
                                stack.push((nq, ny, nr));
                            }
                        }
                    }
                    if leaves > 0 && wood == 0 && !touches_edge {
                        panic!("floating canopy with no trunk in chunk {},{} near {lq},{y},{lr}", chunk.cq, chunk.cr);
                    }
                }
            }
        }
    }

    #[test]
    fn generated_tree_trunks_stay_solid_across_chunk_edges_and_sky_tiers() {
        let g = Generator::new(7, Settings::default());
        let mut checked = 0;
        for cq in -2..=2 {
            for cr in -2..=2 {
                let chunk = generate(&g, cq, cr);
                let mut has_tree = false;
                'scan: for lq in 0..CHUNK {
                    for lr in 0..CHUNK {
                        for y in 1..LAYERS {
                            if is_wood(chunk.get(lq, y, lr)) {
                                has_tree = true;
                                break 'scan;
                            }
                        }
                    }
                }
                if has_tree {
                    assert_trunks_intact(&chunk);
                    checked += 1;
                }
            }
        }
        assert!(checked >= 3, "expected wooded chunks around seed 7, checked {checked}");

        let mut found_edge = false;
        for gi in -8..8 {
            for gj in -8..8 {
                let Some(tree) = crate::trees::tree_at(&g, gi, gj) else { continue };
                let cq = tree.q.div_euclid(CHUNK as i64) as i32;
                let cr = tree.r.div_euclid(CHUNK as i64) as i32;
                let lq = tree.q.rem_euclid(CHUNK as i64);
                if lq != 0 && lq != (CHUNK as i64 - 1) {
                    continue;
                }
                let a = generate(&g, cq, cr);
                let b = generate(&g, cq + if lq == 0 { -1 } else { 1 }, cr);
                assert_trunks_intact(&a);
                let mut neighbor_wood = false;
                for lq2 in 0..CHUNK {
                    for lr2 in 0..CHUNK {
                        for y in 1..LAYERS {
                            if is_wood(b.get(lq2, y, lr2)) {
                                neighbor_wood = true;
                            }
                        }
                    }
                }
                assert!(neighbor_wood, "huge tree at {},{} lost wood across the chunk edge", tree.q, tree.r);
                found_edge = true;
                break;
            }
            if found_edge {
                break;
            }
        }
        assert!(found_edge, "no huge tree sat on a chunk edge for seed 7");

        let mut sky_checked = 0;
        for cq in -4..=4 {
            for cr in -4..=4 {
                let chunk = generate(&g, cq, cr);
                let mut sky_wood = false;
                for lq in 0..CHUNK {
                    for lr in 0..CHUNK {
                        for y in 180..LAYERS {
                            if is_wood(chunk.get(lq, y, lr)) {
                                sky_wood = true;
                            }
                        }
                    }
                }
                if sky_wood {
                    assert_trunks_intact(&chunk);
                    sky_checked += 1;
                }
            }
        }
        assert!(sky_checked >= 1, "no sky-tier trunks found for seed 7");
    }

    fn max_solid_y(seed: i64) -> i32 {
        let g = Generator::new(seed, Settings::default());
        let mut max_y = 0i32;
        for cq in -8..=8 {
            for cr in -8..=8 {
                let chunk = generate(&g, cq, cr);
                for i in 0..CHUNK {
                    for k in 0..CHUNK {
                        for y in (0..LAYERS).rev() {
                            if crate::materials::is_solid(chunk.get(i, y, k)) {
                                max_y = max_y.max(y);
                                break;
                            }
                        }
                    }
                }
                if max_y >= 980 {
                    return max_y;
                }
            }
        }
        max_y
    }

    #[test]
    fn islands_reach_high_sky_on_seed_7_and_42() {
        for seed in [7i64, 42] {
            let max_y = max_solid_y(seed);
            assert!(max_y >= 980, "seed {seed} max solid island Y {max_y} should reach the high sky");
            assert!(max_y <= LAYERS - 2, "seed {seed} max solid Y {max_y} overflowed the column");
        }
        let g = Generator::new(7, Settings::default());
        let site = find_spawn(&g);
        let (cq, cr) = crate::hex::chunk_of(site.q, site.r);
        let mut chunks = HashMap::new();
        for dq in -2..=2 {
            for dr in -2..=2 {
                chunks.insert((cq + dq, cr + dr), generate(&g, cq + dq, cr + dr));
            }
        }
        let settled = settle_spawn(&chunks, site);
        assert!((settled.y - 188.701).abs() < 0.01, "seed 7 spawn clearing moved to {}", settled.y);
        assert_eq!((settled.q, settled.r, settled.top), (342, -245, 221));
    }

    #[test]
    fn island_columns_fill_without_interior_dropouts_or_chunk_shear() {
        let g = Generator::new(7, Settings::default());
        let mut checked = 0usize;
        let mut dropouts = 0usize;
        let mut shears = 0usize;
        for cq in -3..=3 {
            for cr in -3..=3 {
                let chunk = generate(&g, cq, cr);
                let east = generate(&g, cq + 1, cr);
                for i in 1..CHUNK - 1 {
                    for k in 1..CHUNK - 1 {
                        let mut runs = Vec::new();
                        let mut y = 0;
                        while y < LAYERS {
                            if crate::materials::is_solid(chunk.get(i, y, k)) {
                                let y0 = y;
                                while y < LAYERS && crate::materials::is_solid(chunk.get(i, y, k)) {
                                    y += 1;
                                }
                                runs.push((y0, y - 1));
                            } else {
                                y += 1;
                            }
                        }
                        for (bot, top) in runs {
                            if top - bot < 3 {
                                continue;
                            }
                            checked += 1;
                            for yy in bot..=top {
                                if !crate::materials::is_solid(chunk.get(i, yy, k)) {
                                    dropouts += 1;
                                }
                            }
                        }
                    }
                }
                for k in 0..CHUNK {
                    // A sheared island keeps a high column on one side of the
                    // chunk border and drops the neighbouring column entirely.
                    let left_sky = (280..LAYERS).any(|y| crate::materials::is_solid(chunk.get(CHUNK - 1, y, k)));
                    let right_sky = (280..LAYERS).any(|y| crate::materials::is_solid(east.get(0, y, k)));
                    let left_mid = (200..280).any(|y| crate::materials::is_solid(chunk.get(CHUNK - 1, y, k)));
                    let right_mid = (200..280).any(|y| crate::materials::is_solid(east.get(0, y, k)));
                    if left_sky && left_mid && !right_sky && right_mid {
                        shears += 1;
                    }
                    if right_sky && right_mid && !left_sky && left_mid {
                        shears += 1;
                    }
                }
            }
        }
        assert!(checked > 40, "expected filled island columns, got {checked}");
        assert_eq!(dropouts, 0, "island columns had {dropouts} interior holes");
        assert!(shears < 8, "chunk-border sky columns sheared {shears} times");
    }

    #[test]
    fn layers_and_sections_cover_1008_without_u8_wrap() {
        assert_eq!(LAYERS, 1008);
        assert_eq!(SECTION_COUNT, 63);
        assert_eq!(SECTION_H, 16);
        assert_eq!(crate::config::SECTION_COUNT, 63);
        let mut chunk = Chunk::blank(0, 0);
        chunk.set(3, 300, 4, id::STONE);
        assert_eq!(chunk.get(3, 300, 4), id::STONE);
        chunk.set(3, 1007, 4, id::SNOW);
        assert_eq!(chunk.get(3, 1007, 4), id::SNOW);
        chunk.set(3, 1008, 4, id::TURF);
        assert_eq!(chunk.get(3, 1008, 4), 0, "layer 1008 is out of range");
        assert_eq!(chunk.get(3, 255, 4), 0);
        chunk.set(1, 255, 1, id::CRYSTAL);
        chunk.set(1, 256, 1, id::AETHERITE_ORE);
        assert_eq!(chunk.get(1, 255, 1), id::CRYSTAL);
        assert_eq!(chunk.get(1, 256, 1), id::AETHERITE_ORE);
        assert_ne!(chunk.get(1, 256, 1), chunk.get(1, 0, 1));
        chunk.set(2, 992, 2, id::STARSTONE);
        assert_eq!(chunk.get(2, 992, 2), id::STARSTONE, "section 62 must hold the top of the column");
    }

    #[test]
    fn solid_sy_range_tracks_edits_and_skips_empty_air() {
        let mut chunk = Chunk::blank(1, 2);
        assert!(chunk.solid_sy_range.is_none());
        assert!(chunk.solid_sections().is_empty());
        chunk.set(2, 10, 2, id::STONE);
        assert_eq!(chunk.solid_sy_range, Some((0, 0)));
        chunk.set(2, 400, 2, id::STARSTONE);
        assert_eq!(chunk.solid_sy_range, Some((0, 25)));
        chunk.set(2, 10, 2, 0);
        assert_eq!(chunk.solid_sy_range, Some((25, 25)));
        chunk.set(2, 400, 2, 0);
        assert!(chunk.solid_sy_range.is_none());
        assert_eq!(chunk.occupied_sections(), 0);
        let g = Generator::new(7, Settings::default());
        let gen = generate(&g, 0, 0);
        assert!(gen.solid_sy_range.is_some());
        let (lo, hi) = gen.solid_sy_range.unwrap();
        assert!(lo <= hi);
        assert!((hi as usize) < SECTION_COUNT);
        for sy in gen.solid_sections() {
            assert!(sy >= lo as i32 && sy <= hi as i32);
        }
    }

    #[test]
    fn a_waterfall_is_a_vertical_stream() {
        let g = Generator::new(7, Settings::default());
        let col = g.sample(-43, -35);
        assert!(col.fall);
        let chunk = generate(&g, -3, -3);
        let lq = (-43 - (-3 * CHUNK as i64)) as i32;
        let lr = (-35 - (-3 * CHUNK as i64)) as i32;
        let lo = CLOUD_SEA.max(col.bottom - 40);
        for y in lo..=col.top {
            assert_eq!(chunk.get(lq, y, lr), id::WATER, "gap in the fall at y={y} ({lq},{lr})");
        }
    }

    fn island_surface_histogram(seed: i64) -> ([u32; 10], i32) {
        let g = Generator::new(seed, Settings::default());
        let mut hist = [0u32; 10];
        let mut max_y = 0i32;
        for cq in -6..=6 {
            for cr in -6..=6 {
                let chunk = generate(&g, cq, cr);
                for i in 0..CHUNK {
                    for k in 0..CHUNK {
                        let mut y = LAYERS - 1;
                        while y >= 0 {
                            if crate::materials::is_solid(chunk.get(i, y, k)) {
                                let top = y;
                                max_y = max_y.max(top);
                                while y >= 0 && crate::materials::is_solid(chunk.get(i, y, k)) {
                                    y -= 1;
                                }
                                if top >= 24 && top - (y + 1) >= 2 {
                                    let band = ((top / 100).clamp(0, 9)) as usize;
                                    hist[band] += 1;
                                }
                            } else {
                                y -= 1;
                            }
                        }
                    }
                }
            }
        }
        (hist, max_y)
    }

    #[test]
    fn island_surfaces_fill_every_hundred_layer_band() {
        for seed in [7i64, 42] {
            let (hist, max_y) = island_surface_histogram(seed);
            println!("seed {seed} max_y {max_y} histogram {hist:?}");
            assert!(max_y >= 980, "seed {seed} max solid island Y {max_y}");
            assert!(max_y <= LAYERS - 2, "seed {seed} overflow {max_y}");
            let mid = hist[2].max(1);
            for band in 1..=9 {
                assert!(
                    hist[band] > 0,
                    "seed {seed} band {}-{} is empty: {hist:?}",
                    band * 100,
                    band * 100 + 99
                );
            }
            for band in 7..=9 {
                assert!(
                    hist[band] * 4 >= mid,
                    "seed {seed} band {}-{} is sparse ({} vs mid {mid}): {hist:?}",
                    band * 100,
                    band * 100 + 99,
                    hist[band]
                );
            }
        }
    }

    #[test]
    fn empty_air_sections_stay_absent_in_a_tall_column() {
        let g = Generator::new(7, Settings::default());
        let chunk = generate(&g, 0, 0);
        assert!(chunk.occupied_sections() < SECTION_COUNT);
        assert!(chunk.occupied_sections() > 0);
        let blank = Chunk::blank(3, 4);
        assert_eq!(blank.occupied_sections(), 0);
        assert!(blank.solid_sy_range.is_none());
        assert!(blank.solid_sections().is_empty());
    }

    #[test]
    fn lod_generate_keeps_island_masses_without_detail_cost() {
        let g = Generator::new(7, Settings::default());
        let full = generate(&g, 10, 0);
        let lod = generate_lod(&g, 10, 0);
        assert!(!full.coarse);
        assert!(lod.coarse);
        assert!(!lod.solid_sections().is_empty(), "LOD column lost its island mass");
        assert!(
            lod.solid_sections().iter().any(|sy| *sy >= 20),
            "LOD column lost high sky sections: {:?}",
            lod.solid_sections()
        );
        let t0 = std::time::Instant::now();
        for cq in 0..6 {
            let _ = generate(&g, cq, 2);
        }
        let full_ms = t0.elapsed().as_secs_f64() * 1000.0;
        let t1 = std::time::Instant::now();
        for cq in 0..6 {
            let _ = generate_lod(&g, cq, 2);
        }
        let lod_ms = t1.elapsed().as_secs_f64() * 1000.0;
        assert!(
            lod_ms < full_ms,
            "coarse LOD generate should beat full detail: lod {lod_ms:.1} ms full {full_ms:.1} ms"
        );
    }
}

fn lone_solid(chunk: &Chunk, i: i32, y: i32, k: i32) -> bool {
    let idn = chunk.get(i, y, k);
    if idn == 0 || idn == id::WATER || !crate::materials::is_solid(idn) {
        return false;
    }
    for (dq, dr) in DIRS {
        let n = chunk.get(i + dq, y, k + dr);
        if n != 0 && n != id::WATER && crate::materials::is_solid(n) {
            return false;
        }
    }
    true
}
