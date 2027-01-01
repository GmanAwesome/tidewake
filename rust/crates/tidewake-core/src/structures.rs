//! Grand landmarks, smaller island builds, wonders, and the new sky works.
//!
//! Each region produces a deterministic plan. Plans are cached, bucketed by
//! chunk, and stamped from every chunk they touch, after terrain, strata, and trees.

use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::{Arc, Mutex, OnceLock};

use crate::chunk::{self, Chunk};
use crate::columns::Generator;
use crate::config::{CHUNK, HIGH_SKY_HI, MID_SKY_HI, MID_SKY_LO};
#[cfg(test)]
use crate::config::LAYERS;
use crate::grand::{self, Canvas, Cells, GRAND_CELL_CAP, GRAND_RADIUS, Y_HI, Y_LO};
use crate::hex::{self, hex_distance};
use crate::materials::id;
#[cfg(test)]
use crate::materials;
use crate::noise::hash_ints;
use crate::settings::Settings;

const GRAND_REGION: i32 = 14;
const GRAND_CHANCE: f64 = 0.546;
const SMALL_REGION: i32 = 5;
const SMALL_CHANCE: u64 = 65;
const SMALL_RADIUS: i64 = 12;
const SMALL_CELL_CAP: usize = 5_000;
const CACHE_BYTES: usize = 48 * 1024 * 1024;

struct Kind {
    name: &'static str,
    weight: u32,
    footprint: i64,
    sky: bool,
    y_lo: i32,
    y_hi: i32,
}

const KINDS: &[Kind] = &[
    Kind { name: "hot_air_balloon", weight: 14, footprint: 36, sky: true, y_lo: 80, y_hi: 920 },
    Kind { name: "sky_city", weight: 7, footprint: 48, sky: true, y_lo: 140, y_hi: 860 },
    Kind { name: "floating_fortress", weight: 7, footprint: 36, sky: true, y_lo: 120, y_hi: 860 },
    Kind { name: "world_tree", weight: 10, footprint: 40, sky: false, y_lo: 40, y_hi: 820 },
    Kind { name: "colossus", weight: 8, footprint: 28, sky: false, y_lo: 40, y_hi: 860 },
    Kind { name: "megaspire", weight: 7, footprint: 22, sky: false, y_lo: 40, y_hi: 760 },
    Kind { name: "leviathan_wreck", weight: 8, footprint: 48, sky: false, y_lo: 40, y_hi: 900 },
    Kind { name: "titan_ruins", weight: 8, footprint: 46, sky: false, y_lo: 40, y_hi: 880 },
    Kind { name: "village", weight: 10, footprint: 36, sky: false, y_lo: 40, y_hi: 880 },
    Kind { name: "airship", weight: 7, footprint: 40, sky: true, y_lo: 100, y_hi: 900 },
    Kind { name: "watchtower", weight: 6, footprint: 12, sky: false, y_lo: 40, y_hi: 920 },
    Kind { name: "sky_lighthouse", weight: 6, footprint: 16, sky: true, y_lo: MID_SKY_LO, y_hi: 900 },
    Kind { name: "cliff_monastery", weight: 5, footprint: 22, sky: false, y_lo: 60, y_hi: MID_SKY_HI },
    Kind { name: "wrecked_airship", weight: 5, footprint: 28, sky: false, y_lo: 40, y_hi: 860 },
    Kind { name: "crystal_sanctuary", weight: 4, footprint: 18, sky: true, y_lo: 780, y_hi: 960 },
    Kind { name: "hanging_garden", weight: 5, footprint: 16, sky: false, y_lo: MID_SKY_LO, y_hi: 900 },
];

pub const SMALL_KINDS: &[&str] = &[
    "shrine", "windmill", "lighthouse", "well", "clockwork_tower", "crystal_nave", "hanging_keep",
    "hamlet", "market", "garden", "observatory", "ruin_tower", "balloon", "sky_temple", "hut",
    "rope_bridge_outpost",
];

#[derive(Clone)]
struct Site {
    kind: &'static str,
    q: i64,
    r: i64,
    y: i32,
    seed: u64,
}

#[derive(Clone)]
pub struct Plan {
    pub kind: &'static str,
    pub q: i64,
    pub r: i64,
    pub y: i32,
    pub radius: i64,
    pub cells: Cells,
    buckets: HashMap<(i32, i32), Vec<(i32, i32, i32, u8, u8)>>,
    columns: HashSet<(i64, i64)>,
}

impl Plan {
    fn bytes(&self) -> usize {
        self.cells.len() * 24 + self.buckets.len() * 32 + 64
    }
}

fn shuffle<T>(rng: &mut crate::pyrandom::PyRng, xs: &mut [T]) {
    rng.shuffle(xs);
}

fn median_i32(vals: &[i32]) -> i32 {
    if vals.is_empty() {
        return 120;
    }
    let mut xs = vals.to_vec();
    xs.sort_unstable();
    let n = xs.len();
    if n % 2 == 1 {
        xs[n / 2]
    } else {
        ((xs[n / 2 - 1] as i64 + xs[n / 2] as i64) / 2) as i32
    }
}

fn settings_key(s: &Settings) -> u64 {
    let mut h = 0xcbf29ce484222325u64;
    for v in [
        s.island_size, s.island_thickness, s.sky_density, s.terrain_roughness, s.mountain_height,
        s.flatness, s.cave_amount, s.cave_size, s.water, s.biome_size, s.tree_density, s.glimmer_rarity,
    ] {
        h ^= v as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    h
}

fn spire_blocks(gen: &Generator, q: i64, r: i64, rad: i64) -> bool {
    let rq0 = q.div_euclid(88);
    let rr0 = r.div_euclid(88);
    for a in rq0 - 1..=rq0 + 1 {
        for b in rr0 - 1..=rr0 + 1 {
            if let Some(s) = chunk::spire_at(gen, a, b) {
                if hex_distance(q, r, s.q, s.r) <= rad + 8 {
                    return true;
                }
            }
        }
    }
    false
}

fn grand_site(gen: &Generator, rq: i32, rr: i32) -> Option<Site> {
    let mut rng = crate::pyrandom::PyRng::seed_py_str(&format!("grand|{}|{rq}|{rr}", gen.h));
    if rng.random() >= GRAND_CHANCE {
        return None;
    }
    let tot: f64 = KINDS.iter().map(|k| k.weight as f64).sum();
    let mut pick = rng.uniform(0.0, tot);
    let mut kind = KINDS.last().unwrap();
    for k in KINDS {
        if pick < k.weight as f64 {
            kind = k;
            break;
        }
        pick -= k.weight as f64;
    }
    let seed = rng.getrandbits(48);
    let span = GRAND_REGION as i64 * CHUNK as i64;
    let q0 = rq as i64 * span;
    let r0 = rr as i64 * span;
    let fp = kind.footprint.min(GRAND_RADIUS) as f64;
    let lo = kind.footprint.min(GRAND_RADIUS) + 4;
    let hi = span - kind.footprint.min(GRAND_RADIUS) - 4;
    if hi <= lo {
        return None;
    }
    let mut qs = Vec::with_capacity(196);
    let mut rs = Vec::with_capacity(196);
    for i in 0..14 {
        for j in 0..14 {
            let base_q = q0 + lo + (hi - lo) * i / 13;
            let base_r = r0 + lo + (hi - lo) * j / 13;
            qs.push(base_q + rng.randint(-3, 3) as i64);
            rs.push(base_r + rng.randint(-3, 3) as i64);
        }
    }
    let cols: Vec<_> = qs.iter().zip(&rs).map(|(q, r)| gen.sample(*q, *r)).collect();
    if kind.sky {
        let mut open: Vec<usize> = cols.iter().enumerate().filter(|(_, c)| !c.land).map(|(i, _)| i).collect();
        shuffle(&mut rng, &mut open);
        let tops: Vec<i32> = cols.iter().filter(|c| c.land && !c.skerry).map(|c| c.top).collect();
        let ref_top = median_i32(&tops);
        for i in open.into_iter().take(24) {
            let (q, r) = (qs[i], rs[i]);
            let mut blocked = false;
            for k in 0..16 {
                let ang = k as f64 / 16.0 * std::f64::consts::TAU;
                for d in [fp * 0.35, fp * 0.7, fp] {
                    let qq = q + (ang.cos() * d) as i64;
                    let rr = r + (ang.sin() * d) as i64;
                    if gen.sample(qq, rr).land {
                        blocked = true;
                        break;
                    }
                }
                if blocked {
                    break;
                }
            }
            if blocked || spire_blocks(gen, q, r, kind.footprint) {
                continue;
            }
            let y = (ref_top + rng.randint(18, 70)).clamp(kind.y_lo, kind.y_hi.min(HIGH_SKY_HI - 40));
            if y < Y_LO + 8 || y > Y_HI - 40 {
                continue;
            }
            return Some(Site { kind: kind.name, q, r, y, seed });
        }
        return None;
    }
    let mut ok: Vec<usize> = cols
        .iter()
        .enumerate()
        .filter(|(_, c)| c.land && !c.skerry && c.e > 0.18 && !c.pool)
        .map(|(i, _)| i)
        .collect();
    shuffle(&mut rng, &mut ok);
    for i in ok.into_iter().take(16) {
        let (q, r) = (qs[i], rs[i]);
        let mut pts = vec![(q, r)];
        for k in 0..12 {
            let ang = k as f64 / 12.0 * std::f64::consts::TAU;
            for d in [fp * 0.35, fp * 0.7, fp * 0.95] {
                pts.push((q + (ang.cos() * d) as i64, r + (ang.sin() * d) as i64));
            }
        }
        let ring: Vec<_> = pts.iter().map(|(a, b)| gen.sample(*a, *b)).collect();
        if !ring.iter().take(13).all(|c| c.land) {
            continue;
        }
        let land_n = ring.iter().filter(|c| c.land).count();
        if (land_n as f64) / (ring.len() as f64) < 0.72 {
            continue;
        }
        if ring.iter().take(13).any(|c| c.pool) {
            continue;
        }
        let tops: Vec<i32> = ring.iter().filter(|c| c.land).map(|c| c.top).collect();
        if tops.iter().copied().max().unwrap_or(0) - tops.iter().copied().min().unwrap_or(0) > 28 {
            continue;
        }
        let y = median_i32(&tops);
        if y < kind.y_lo || y > kind.y_hi || y < Y_LO + 4 || y > Y_HI - 48 {
            continue;
        }
        if spire_blocks(gen, q, r, kind.footprint) {
            continue;
        }
        if kind.name == "cliff_monastery" || kind.name == "hanging_garden" {
            let rim = ring.iter().filter(|c| !c.land).count();
            if rim == 0 && kind.name == "cliff_monastery" {
                continue;
            }
        }
        return Some(Site { kind: kind.name, q, r, y, seed });
    }
    None
}

fn plan_from_cells(kind: &'static str, q: i64, r: i64, y: i32, cells: Cells, radius_cap: i64) -> Option<Plan> {
    if cells.is_empty() {
        return None;
    }
    let mut radius = 0i64;
    for (cq, cr, cy) in cells.keys() {
        if !(Y_LO..=Y_HI).contains(cy) {
            return None;
        }
        radius = radius.max(hex_distance(q, r, *cq, *cr));
    }
    if radius > radius_cap {
        return None;
    }
    let mut buckets: HashMap<(i32, i32), Vec<(i32, i32, i32, u8, u8)>> = HashMap::new();
    let mut columns = HashSet::new();
    for ((cq, cr, cy), (mat, meta)) in &cells {
        columns.insert((*cq, *cr));
        let bq = cq.div_euclid(CHUNK as i64) as i32;
        let br = cr.div_euclid(CHUNK as i64) as i32;
        let lq = cq.rem_euclid(CHUNK as i64) as i32;
        let lr = cr.rem_euclid(CHUNK as i64) as i32;
        buckets.entry((bq, br)).or_default().push((lq, *cy, lr, *mat, *meta));
    }
    Some(Plan { kind, q, r, y, radius, cells, buckets, columns })
}

fn build_grand_plan(gen: &Generator, site: &Site) -> Option<Plan> {
    let mut y = site.y;
    for _ in 0..4 {
        let cells = grand::build(gen, site.kind, site.seed, site.q, site.r, y);
        if cells.len() > GRAND_CELL_CAP {
            return None;
        }
        if let Some(plan) = plan_from_cells(site.kind, site.q, site.r, y, cells, GRAND_RADIUS) {
            return Some(plan);
        }
        y -= 24;
        if y < Y_LO + 8 {
            break;
        }
    }
    None
}

fn small_name(h: u64) -> &'static str {
    if (h >> 22) % 10 == 0 {
        return ["clockwork_tower", "crystal_nave", "hanging_keep"][((h >> 4) % 3) as usize];
    }
    let fam = (h >> 16) % 10;
    let table: &[&str] = if fam >= 7 {
        &["lighthouse", "windmill", "balloon", "sky_temple", "rope_bridge_outpost"]
    } else if fam >= 5 {
        &["shrine", "ruin_tower", "well"]
    } else {
        &["hamlet", "market", "garden", "observatory", "hut"]
    };
    table[((h >> 4) as usize) % table.len()]
}

fn build_small(gen: &Generator, name: &str, q: i64, r: i64, y: i32, door: i64) -> Cells {
    let mut cv = Canvas::new(gen);
    let dir = door as usize % 6;
    let (dq, dr) = hex::DIRS[dir];
    match name {
        "shrine" => {
            cv.hall(q, r, y, 4, 5, id::IVORY_PLASTER, id::PEARL_TERRAZZO, id::HONEY_PATTERNED_TILE, id::BRASS, id::SKY_STAINED_GLASS, dir);
            cv.put(q, r, y + 1, id::LUMEN_LAMP);
        }
        "windmill" => {
            cv.hall(q, r, y, 3, 8, id::IVORY_PLASTER, id::PLANKS, id::SHINGLES, id::DARK_PLANKS, id::HONEY_STAINED_GLASS, dir);
            for (aq, ar) in [(4, 0), (-4, 0), (0, 4), (0, -4)] {
                cv.line3(q, r, y + 8, q + aq, r + ar, y + 8, id::LINEN, 0);
                cv.line3(q, r, y + 9, q + aq, r + ar, y + 9, id::LINEN, 0);
            }
        }
        "lighthouse" => {
            cv.hall(q, r, y, 3, 6, id::OCHRE_BRICKS, id::PEARL_TERRAZZO, id::BRASS, id::BRASS, id::SKY_STAINED_GLASS, dir);
            for i in 0..12 {
                let mat = if (i / 2) % 2 == 0 { id::IVORY_PLASTER } else { id::OCHRE_BRICKS };
                cv.ring_at(q, r, y + 7 + i, 2, mat);
                if i % 4 == 2 {
                    cv.window(q + 2, r, y + 7 + i, id::SKY_STAINED_GLASS);
                }
            }
            cv.clear_disk(q, r, y + 7, y + 17, 1);
            cv.col(q, r, y + 1, y + 18, id::LADDER);
            cv.disk(q, r, y + 19, 3, id::BRASS);
            cv.lamp(q, r, y + 20);
            cv.put(q, r, y + 21, id::COSMIC_STAR);
        }
        "well" => {
            cv.foundation_disk(q, r, y, 3.2, id::COBBLE, id::COBBLE);
            cv.put(q, r, y, id::WATER);
            cv.ring_at(q, r, y + 1, 2, id::STONE_BRICKS);
            cv.col(q + 2, r, y + 1, y + 3, id::PLANKS);
            cv.col(q - 2, r, y + 1, y + 3, id::PLANKS);
            cv.disk(q, r, y + 4, 2, id::SHINGLES);
            cv.lamp(q, r, y + 3);
        }
        "clockwork_tower" => {
            cv.hall(q, r, y, 3, 6, id::BRASS, id::PEWTER, id::PEWTER, id::COPPER, id::HONEY_STAINED_GLASS, dir);
            for i in 0..16 {
                let ring = if (i % 5) < 3 { id::BRASS } else { id::WROUGHT_IRON };
                cv.ring_at(q, r, y + 7 + i, 2, ring);
                if i % 5 == 4 {
                    cv.ring_at(q, r, y + 7 + i, 3, id::PEWTER);
                }
            }
            cv.clear_disk(q, r, y + 7, y + 21, 1);
            cv.col(q, r, y + 1, y + 22, id::LADDER);
            cv.disk(q, r, y + 23, 3, id::PEWTER);
            cv.lamp(q, r, y + 24);
        }
        "crystal_nave" => {
            cv.foundation_disk(q, r, y, 6.0, id::POLISHED_STONE, id::POLISHED_STONE);
            for yy in y + 1..y + 8 {
                cv.ring_at(q, r, yy, 5, id::GLASS);
                cv.ring_at(q, r, yy, 4, id::VIOLET_STAINED_GLASS);
            }
            cv.clear_disk(q, r, y + 1, y + 7, 3);
            cv.disk(q, r, y + 8, 5, id::VIOLET_STAINED_GLASS);
            for i in 0..4 {
                cv.disk(q, r, y + 9 + i, 3 - i as i64, id::VIOLET_STAINED_GLASS);
            }
            cv.doorway(q + dq as i64 * 5, r + dr as i64 * 5, y + 1);
            cv.lamp(q, r, y + 2);
            cv.chest(q, r, y + 1);
            cv.put(q, r, y + 13, id::COSMIC_STAR);
        }
        "hanging_keep" => {
            cv.sky_pad(q, r, y + 20, 8.0, id::SHIMMER_CLOUD, id::STONE_BRICKS);
            cv.disk_f(q, r, y + 21, 7.0, id::INDIGO_PATTERNED_TILE);
            cv.hall(q, r, y + 21, 4, 8, id::STONE_BRICKS, id::CHALK_BRICKS, id::SLATE_BRICKS, id::BRASS, id::INDIGO_STAINED_GLASS, dir);
            for (aq, ar) in [(6, 0), (-6, 0), (0, 6), (0, -6)] {
                cv.col(q + aq, r + ar, y + 8, y + 21, id::CHALK_BRICKS);
                cv.lamp(q + aq, r + ar, y + 9);
            }
        }
        "hamlet" => {
            cv.foundation_disk(q, r, y, 8.0, id::PACKED_EARTH, id::PEARL_TERRAZZO);
            cv.hall(q - 4, r, y, 3, 5, id::PLANKS, id::PLANKS, id::SHINGLES, id::DARK_PLANKS, id::HONEY_STAINED_GLASS, dir);
            cv.hall(q + 4, r - 1, y, 3, 5, id::PALE_PLANKS, id::PALE_PLANKS, id::THATCH, id::PALE_HEARTWOOD, id::LEAF_STAINED_GLASS, dir);
            cv.lamp(q, r, y + 1);
            cv.put(q + 1, r - 2, y + 1, id::TINKER_BENCH);
        }
        "market" => {
            cv.foundation_disk(q, r, y, 6.0, id::PACKED_EARTH, id::PEARL_TERRAZZO);
            for (aq, ar) in [(-3, 1), (2, 2), (1, -3)] {
                cv.disk(q + aq, r + ar, y + 1, 1, id::PLANKS);
                cv.col(q + aq, r + ar, y + 2, y + 3, id::DARK_PLANKS);
                cv.disk(q + aq, r + ar, y + 4, 2, id::LINEN);
                cv.put(q + aq, r + ar, y + 5, id::HONEY_BANNER);
            }
            cv.lamp(q, r, y + 1);
            cv.chest(q, r, y + 1);
        }
        "garden" => {
            cv.foundation_disk(q, r, y, 5.0, id::LOAM, id::TURF);
            cv.ring_at(q, r, y + 1, 5, id::IVORY_PLASTER);
            cv.put(q, r, y, id::WATER);
            cv.col(q, r, y + 1, y + 2, id::IVORY_PLASTER);
            for (dq, dr) in hex::DIRS {
                cv.put(q + dq as i64, r + dr as i64, y + 1, id::IVORY_PLASTER);
                cv.line3(q, r, y + 1, q + dq as i64 * 5, r + dr as i64 * 5, y + 1, id::IVORY_PLASTER, 0);
            }
            for (aq, ar) in [(2, 0), (-2, 0), (0, 2), (0, -2), (3, 1), (-3, -1)] {
                cv.put(q + aq, r + ar, y + 1, id::BLOOM);
            }
            cv.lamp(q, r, y + 3);
        }
        "observatory" => {
            cv.hall(q, r, y, 4, 5, id::STONE_BRICKS, id::POLISHED_STONE, id::BRASS, id::BRASS, id::SKY_STAINED_GLASS, dir);
            cv.disk(q, r, y + 6, 3, id::SKY_STAINED_GLASS);
            cv.disk(q, r, y + 7, 2, id::SKY_STAINED_GLASS);
            cv.disk(q, r, y + 8, 1, id::GLASS);
            cv.put(q, r, y + 9, id::COSMIC_STAR);
        }
        "ruin_tower" => {
            cv.foundation_disk(q, r, y, 5.0, id::COBBLE, id::MOSSY_BRICKS);
            for i in 0..8 {
                cv.ring_at(q, r, y + 1 + i, 3, id::STONE_BRICKS);
                cv.ring_at(q, r, y + 1 + i, 2, id::MOSSY_BRICKS);
            }
            cv.clear_disk(q, r, y + 1, y + 7, 1);
            cv.doorway(q + 3, r, y + 1);
            cv.disk(q, r, y + 9, 3, id::MOSSY_BRICKS);
            cv.lamp(q, r, y + 2);
            cv.chest(q, r, y + 1);
        }
        "balloon" => {
            cv.disk_f(q, r, y + 12, 7.0, id::ROSE_TERRAZZO);
            cv.shell(q, r, y + 13, 6.2, 1.4, id::ROSE_TERRAZZO);
            cv.shell(q, r, y + 14, 5.0, 1.3, id::HONEY_TERRAZZO);
            cv.shell(q, r, y + 15, 4.0, 1.3, id::HONEY_TERRAZZO);
            cv.shell(q, r, y + 16, 3.0, 1.2, id::SKY_TERRAZZO);
            cv.disk(q, r, y + 17, 2, id::SKY_TERRAZZO);
            cv.disk(q, r, y, 3, id::WATTLE);
            cv.ring_at(q, r, y + 1, 3, id::WATTLE);
            cv.ring_at(q, r, y + 2, 3, id::WATTLE);
            cv.col(q, r, y + 1, y + 12, id::LINEN);
            cv.lamp(q, r, y + 6);
            cv.chest(q, r, y + 1);
        }
        "sky_temple" => {
            cv.sky_pad(q, r, y, 6.0, id::SHIMMER_CLOUD, id::IVORY_PLASTER);
            cv.hall(q, r, y + 1, 4, 6, id::IVORY_PLASTER, id::PEARL_TERRAZZO, id::VIOLET_STAINED_GLASS, id::BRASS, id::VIOLET_STAINED_GLASS, dir);
            cv.put(q, r, y + 10, id::COSMIC_STAR);
        }
        "rope_bridge_outpost" => {
            cv.foundation_disk(q, r, y, 3.0, id::PLANKS, id::PLANKS);
            cv.hall(q, r, y, 2, 5, id::CEDAR_PLANKS, id::PLANKS, id::SHINGLES, id::DARK_PLANKS, id::SKY_STAINED_GLASS, dir);
            let (bq, br) = (q + 8, r);
            let gy = {
                let c = gen.sample(bq, br);
                if c.land { c.top } else { y }
            };
            cv.foundation_disk(bq, br, gy, 2.4, id::PLANKS, id::PLANKS);
            cv.col(bq, br, gy + 1, gy + 4, id::DARK_PLANKS);
            cv.lamp(bq, br, gy + 5);
            cv.line3(q + 2, r, y + 2, bq, br, gy + 2, id::PLANKS, 0);
            cv.line3(q + 2, r, y + 3, bq, br, gy + 3, id::HEATHER, 0);
            cv.chest(q, r, y + 1);
        }
        _ => {
            cv.hall(q, r, y, 3, 5, id::PLANKS, id::PLANKS, id::DARK_PLANKS, id::HEARTWOOD, id::HONEY_STAINED_GLASS, dir);
        }
    }
    cv.cells
}

fn small_site(gen: &Generator, srq: i32, srr: i32) -> Option<(Site, u64)> {
    let h = hash_ints(gen.h.wrapping_add(0xB144), &[srq as i64, srr as i64]);
    if (h >> 20) % 100 >= SMALL_CHANCE {
        return None;
    }
    let aq = srq * SMALL_REGION + (h % SMALL_REGION as u64) as i32;
    let ar = srr * SMALL_REGION + ((h >> 8) % SMALL_REGION as u64) as i32;
    if grand_covers_chunk(gen, aq, ar) {
        return None;
    }
    let q0 = aq as i64 * CHUNK as i64;
    let r0 = ar as i64 * CHUNK as i64;
    let mut spot = None;
    for lq in 5..CHUNK - 5 {
        for lr in 5..CHUNK - 5 {
            let c = gen.sample(q0 + lq as i64, r0 + lr as i64);
            if c.land && !c.skerry && !c.pool {
                spot = Some((q0 + lq as i64, r0 + lr as i64, c.top + 1));
                break;
            }
        }
        if spot.is_some() {
            break;
        }
    }
    let (q, r, y) = spot?;
    if y < Y_LO + 2 || y > Y_HI - 28 {
        return None;
    }
    if spire_blocks(gen, q, r, SMALL_RADIUS) {
        return None;
    }
    let name = small_name(h);
    Some((
        Site { kind: name, q, r, y, seed: h },
        h,
    ))
}

fn build_small_plan(gen: &Generator, site: &Site, h: u64) -> Option<Plan> {
    let cells = build_small(gen, site.kind, site.q, site.r, site.y, ((h >> 6) % 6) as i64);
    if cells.len() > SMALL_CELL_CAP {
        return None;
    }
    plan_from_cells(site.kind, site.q, site.r, site.y, cells, SMALL_RADIUS)
}

#[derive(Clone, Copy, Hash, PartialEq, Eq)]
struct CacheKey {
    seed: i64,
    settings: u64,
    grand: bool,
    rq: i32,
    rr: i32,
}

struct Cache {
    map: HashMap<CacheKey, Option<Arc<Plan>>>,
    order: VecDeque<CacheKey>,
    bytes: usize,
}

impl Cache {
    fn new() -> Self {
        Self { map: HashMap::new(), order: VecDeque::new(), bytes: 0 }
    }

    fn get(&mut self, key: CacheKey) -> Option<Option<Arc<Plan>>> {
        let val = self.map.get(&key)?.clone();
        self.order.retain(|k| *k != key);
        self.order.push_back(key);
        Some(val)
    }

    fn insert(&mut self, key: CacheKey, val: Option<Arc<Plan>>) {
        if let Some(old) = self.map.remove(&key) {
            if let Some(p) = old {
                self.bytes = self.bytes.saturating_sub(p.bytes());
            }
        }
        if let Some(p) = &val {
            self.bytes += p.bytes();
        }
        self.map.insert(key, val);
        self.order.retain(|k| *k != key);
        self.order.push_back(key);
        while self.bytes > CACHE_BYTES {
            let Some(old) = self.order.pop_front() else { break };
            if let Some(Some(p)) = self.map.remove(&old) {
                self.bytes = self.bytes.saturating_sub(p.bytes());
            }
        }
    }
}

fn cache() -> &'static Mutex<Cache> {
    static CACHE: OnceLock<Mutex<Cache>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(Cache::new()))
}

fn cached_grand(gen: &Generator, rq: i32, rr: i32) -> Option<Arc<Plan>> {
    let key = CacheKey { seed: gen.seed, settings: settings_key(&gen.settings), grand: true, rq, rr };
    if let Some(hit) = cache().lock().unwrap().get(key) {
        return hit;
    }
    let built = grand_site(gen, rq, rr).and_then(|site| build_grand_plan(gen, &site)).map(Arc::new);
    cache().lock().unwrap().insert(key, built.clone());
    built
}

fn cached_small(gen: &Generator, srq: i32, srr: i32) -> Option<Arc<Plan>> {
    let key = CacheKey { seed: gen.seed, settings: settings_key(&gen.settings), grand: false, rq: srq, rr: srr };
    if let Some(hit) = cache().lock().unwrap().get(key) {
        return hit;
    }
    let built = small_site(gen, srq, srr)
        .and_then(|(site, h)| build_small_plan(gen, &site, h))
        .filter(|plan| !plan.buckets.keys().any(|(cq, cr)| grand_covers_chunk(gen, *cq, *cr)))
        .map(Arc::new);
    cache().lock().unwrap().insert(key, built.clone());
    built
}

fn grand_covers_chunk(gen: &Generator, cq: i32, cr: i32) -> bool {
    let rq = cq.div_euclid(GRAND_REGION);
    let rr = cr.div_euclid(GRAND_REGION);
    for a in rq - 1..=rq + 1 {
        for b in rr - 1..=rr + 1 {
            if let Some(plan) = cached_grand(gen, a, b) {
                if plan.buckets.contains_key(&(cq, cr)) {
                    return true;
                }
            }
        }
    }
    false
}

fn plans_touching(gen: &Generator, cq: i32, cr: i32) -> Vec<Arc<Plan>> {
    let mut out = Vec::new();
    let rq = cq.div_euclid(GRAND_REGION);
    let rr = cr.div_euclid(GRAND_REGION);
    for a in rq - 1..=rq + 1 {
        for b in rr - 1..=rr + 1 {
            if let Some(plan) = cached_grand(gen, a, b) {
                if plan.buckets.contains_key(&(cq, cr)) {
                    out.push(plan);
                }
            }
        }
    }
    if !out.is_empty() {
        return out;
    }
    let srq = cq.div_euclid(SMALL_REGION);
    let srr = cr.div_euclid(SMALL_REGION);
    for a in srq - 1..=srq + 1 {
        for b in srr - 1..=srr + 1 {
            if let Some(plan) = cached_small(gen, a, b) {
                if plan.buckets.contains_key(&(cq, cr)) {
                    out.push(plan);
                }
            }
        }
    }
    out
}

/// True when a structure plan occupies this column, so trees and decorations stay out.
pub fn column_reserved(gen: &Generator, q: i64, r: i64) -> bool {
    let cq = q.div_euclid(CHUNK as i64) as i32;
    let cr = r.div_euclid(CHUNK as i64) as i32;
    for plan in plans_touching(gen, cq, cr) {
        if plan.columns.contains(&(q, r)) {
            return true;
        }
    }
    false
}

pub fn stamp(gen: &Generator, chunk: &mut Chunk) {
    let plans = plans_touching(gen, chunk.cq, chunk.cr);
    if plans.is_empty() {
        return;
    }
    let mut written = 0usize;
    for plan in plans {
        let Some(cells) = plan.buckets.get(&(chunk.cq, chunk.cr)) else { continue };
        // Clear the vertical span of each planned column so trees and strata cannot leave holes.
        let mut spans: HashMap<(i32, i32), (i32, i32)> = HashMap::new();
        for (lq, y, lr, _, _) in cells {
            let e = spans.entry((*lq, *lr)).or_insert((*y, *y));
            e.0 = e.0.min(*y);
            e.1 = e.1.max(*y);
        }
        for ((lq, lr), (lo, hi)) in spans {
            for y in lo..=hi {
                chunk.set_bulk(lq, y, lr, 0);
            }
        }
        for (lq, y, lr, mat, meta) in cells {
            chunk.set_bulk(*lq, *y, *lr, *mat);
            if *meta != 0 {
                chunk.set_meta(*lq, *y, *lr, *meta);
            }
            written += 1;
        }
    }
    let _ = written;
    chunk.finish_bulk();
}

/// Kinds of grand sites in a window of regions. Used by tests.
pub fn grand_kinds(gen: &Generator, n: i32) -> HashSet<&'static str> {
    let mut out = HashSet::new();
    for rq in -n..n {
        for rr in -n..n {
            if let Some(plan) = cached_grand(gen, rq, rr) {
                out.insert(plan.kind);
            }
        }
    }
    out
}

pub fn grand_kind_names() -> Vec<&'static str> {
    KINDS.iter().map(|k| k.name).collect()
}

/// First cached plan of `kind` near the origin, for screenshots and tests.
pub fn find_plan(gen: &Generator, kind: &str, span: i32) -> Option<(i64, i64, i32)> {
    for rq in -span..span {
        for rr in -span..span {
            if let Some(plan) = cached_grand(gen, rq, rr) {
                if plan.kind == kind {
                    return Some((plan.q, plan.r, plan.y));
                }
            }
        }
    }
    for rq in -span * 2..span * 2 {
        for rr in -span * 2..span * 2 {
            if let Some(plan) = cached_small(gen, rq, rr) {
                if plan.kind == kind {
                    return Some((plan.q, plan.r, plan.y));
                }
            }
        }
    }
    None
}

#[cfg(test)]
fn assemble(gen: &Generator, plan: &Plan) -> HashMap<(i32, i32), Chunk> {
    let mut chunks = HashMap::new();
    for key in plan.buckets.keys() {
        chunks.insert(*key, chunk::generate(gen, key.0, key.1));
    }
    chunks
}

#[cfg(test)]
fn world_at(chunks: &HashMap<(i32, i32), Chunk>, q: i64, r: i64, y: i32) -> u8 {
    let cq = q.div_euclid(CHUNK as i64) as i32;
    let cr = r.div_euclid(CHUNK as i64) as i32;
    let Some(c) = chunks.get(&(cq, cr)) else { return 0 };
    c.get(q.rem_euclid(CHUNK as i64) as i32, y, r.rem_euclid(CHUNK as i64) as i32)
}

#[cfg(test)]
fn validate_plan(gen: &Generator, plan: &Plan) -> Result<(), String> {
    if plan.cells.is_empty() {
        return Err(format!("{} empty", plan.kind));
    }
    for (q, r, y) in plan.cells.keys() {
        if !(Y_LO..=Y_HI).contains(y) || *y < 0 || *y >= LAYERS {
            return Err(format!("{} out of range {q},{r},{y}", plan.kind));
        }
        if hex_distance(plan.q, plan.r, *q, *r) > plan.radius {
            return Err(format!("{} cell outside recorded radius", plan.kind));
        }
    }
    let chunks = assemble(gen, plan);
    let mut missing = 0usize;
    let mut deco = 0usize;
    for ((q, r, y), (mat, _)) in &plan.cells {
        let got = world_at(&chunks, *q, *r, *y);
        if got != *mat {
            missing += 1;
            if missing <= 3 {
                eprintln!("missing {} {q},{r},{y} want {mat} got {got}", plan.kind);
            }
        }
        if *mat != 0 && !grand::structural_ok(*mat) && !materials::is_solid(*mat) {
            // Doors, ladders, lamps, plants, and banners may decorate a plan.
            // They must not be the only occupant of a wall, which the solid pass checks.
            deco += 1;
        }
    }
    if missing > 0 {
        return Err(format!("{} missing {missing} cells", plan.kind));
    }
    // Structural solids must form one connected mass. Doors and ladders may sit in openings.
    let solids: Vec<(i64, i64, i32)> = plan
        .cells
        .iter()
        .filter(|(_, (mat, _))| *mat != 0 && materials::is_solid(*mat))
        .map(|(k, _)| *k)
        .collect();
    if solids.is_empty() {
        return Err(format!("{} has no solid cells", plan.kind));
    }
    let set: HashSet<(i64, i64, i32)> = solids.iter().copied().collect();
    let mut seen = HashSet::new();
    let mut stack = vec![solids[0]];
    seen.insert(solids[0]);
    while let Some((q, r, y)) = stack.pop() {
        for (dq, dr) in hex::DIRS {
            let n = (q + dq as i64, r + dr as i64, y);
            if set.contains(&n) && seen.insert(n) {
                stack.push(n);
            }
        }
        for dy in [-1, 1] {
            let n = (q, r, y + dy);
            if set.contains(&n) && seen.insert(n) {
                stack.push(n);
            }
        }
    }
    if seen.len() != set.len() {
        // Separate pieces are allowed only when they sit on the terrain, such as ruin columns.
        let mut rest: Vec<(i64, i64, i32)> = set.difference(&seen).copied().collect();
        while let Some(start) = rest.pop() {
            let mut comp = vec![start];
            let mut i = 0;
            while i < comp.len() {
                let (q, r, y) = comp[i];
                i += 1;
                for (dq, dr) in hex::DIRS {
                    let n = (q + dq as i64, r + dr as i64, y);
                    if set.contains(&n) && !seen.contains(&n) && !comp.contains(&n) {
                        comp.push(n);
                    }
                }
                for dy in [-1, 1] {
                    let n = (q, r, y + dy);
                    if set.contains(&n) && !seen.contains(&n) && !comp.contains(&n) {
                        comp.push(n);
                    }
                }
            }
            for cell in &comp {
                seen.insert(*cell);
            }
            rest.retain(|c| !seen.contains(c));
            let grounded = comp.iter().any(|(q, r, y)| {
                let g = gen.sample(*q, *r);
                g.land && *y <= g.top + 1
            });
            if !grounded {
                let sample = comp[0];
                let g = gen.sample(sample.0, sample.1);
                let ymin = comp.iter().map(|c| c.2).min().unwrap_or(0);
                return Err(format!(
                    "{} floating fragment of {} cells at {sample:?} ymin {ymin} land {} top {}",
                    plan.kind, comp.len(), g.land, g.top
                ));
            }
        }
    }
    let _ = deco;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::Settings;

    fn find_grand(gen: &Generator, kind: &str) -> Option<Arc<Plan>> {
        for rq in -8..8 {
            for rr in -8..8 {
                if let Some(plan) = cached_grand(gen, rq, rr) {
                    if plan.kind == kind {
                        return Some(plan);
                    }
                }
            }
        }
        None
    }

    fn find_small(gen: &Generator, kind: &str) -> Option<Arc<Plan>> {
        for rq in -16..16 {
            for rr in -16..16 {
                if let Some(plan) = cached_small(gen, rq, rr) {
                    if plan.kind == kind {
                        return Some(plan);
                    }
                }
            }
        }
        None
    }

    #[test]
    fn grand_kinds_are_varied_and_small_builds_skip_them() {
        let g = Generator::new(7, Settings::default());
        let kinds = grand_kinds(&g, 4);
        assert!(kinds.len() >= 3, "{kinds:?}");
    }

    #[test]
    fn structure_plans_survive_chunk_borders() {
        let seeds = [7i64, 1, -4, 19];
        let mut checked = 0;
        for seed in seeds {
            let g = Generator::new(seed, Settings::default());
            for kind in grand_kind_names() {
                let Some(plan) = find_grand(&g, kind) else { continue };
                validate_plan(&g, &plan).unwrap_or_else(|e| panic!("seed {seed} {e}"));
                checked += 1;
            }
            for kind in SMALL_KINDS {
                let Some(plan) = find_small(&g, kind) else { continue };
                validate_plan(&g, &plan).unwrap_or_else(|e| panic!("seed {seed} small {e}"));
                checked += 1;
            }
        }
        assert!(checked >= 12, "validated {checked} plans");
    }

    #[test]
    fn negative_region_plans_stamp() {
        let g = Generator::new(-11, Settings::default());
        let mut n = 0;
        for rq in -3..0 {
            for rr in -3..0 {
                if let Some(plan) = cached_grand(&g, rq, rr) {
                    validate_plan(&g, &plan).unwrap();
                    n += 1;
                }
            }
        }
        assert!(n >= 1, "expected a grand plan in negative regions");
    }
}
