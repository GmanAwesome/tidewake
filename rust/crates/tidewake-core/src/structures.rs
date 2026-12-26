//! Grand landmarks and the smaller island builds.
//!
//! Grand structures fill 54.6% of regions (the 1.4.6 rate, 30% above 1.4.5).
//! Smaller builds fill 65% of their regions and skip any chunk a grand
//! structure already covers, so the two never overlap.
//! Wonders replace about one in ten small-structure rolls.

use std::collections::{HashMap, HashSet};

use crate::chunk::Chunk;
use crate::columns::Generator;
use crate::config::{CHUNK, LAYERS};
use crate::hex::{self, hex_distance};
use crate::materials::id;
use crate::noise::hash_ints;
use crate::pyrandom::PyRng;

const GRAND_REGION: i32 = 14;
const GRAND_CHANCE: f64 = 0.546;
const SMALL_REGION: i32 = 5;
const SMALL_CHANCE: u64 = 65;

struct Kind {
    name: &'static str,
    weight: u32,
    footprint: i64,
    sky: bool,
}

const KINDS: &[Kind] = &[
    Kind { name: "hot_air_balloon", weight: 18, footprint: 26, sky: true },
    Kind { name: "sky_city", weight: 8, footprint: 44, sky: true },
    Kind { name: "floating_fortress", weight: 8, footprint: 26, sky: true },
    Kind { name: "world_tree", weight: 12, footprint: 34, sky: false },
    Kind { name: "colossus", weight: 10, footprint: 22, sky: false },
    Kind { name: "megaspire", weight: 9, footprint: 18, sky: false },
    Kind { name: "leviathan_wreck", weight: 10, footprint: 46, sky: false },
    Kind { name: "titan_ruins", weight: 11, footprint: 44, sky: false },
    Kind { name: "village", weight: 12, footprint: 30, sky: false },
    Kind { name: "airship", weight: 9, footprint: 36, sky: true },
    Kind { name: "watchtower", weight: 8, footprint: 8, sky: false },
];

#[derive(Clone)]
#[allow(dead_code)]
struct Site {
    kind: &'static str,
    q: i64,
    r: i64,
    y: i32,
    footprint: i64,
    sky: bool,
    seed: u64,
}

fn shuffle<T>(rng: &mut PyRng, xs: &mut [T]) {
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

/// `grand.site`. The RNG is `random.Random(f"grand|{h}|{rq}|{rr}")`.
fn grand_site(gen: &Generator, rq: i32, rr: i32) -> Option<Site> {
    let mut rng = PyRng::seed_py_str(&format!("grand|{}|{rq}|{rr}", gen.h));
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
    let fp = kind.footprint as f64;
    let lo = kind.footprint + 4;
    let hi = span - kind.footprint - 4;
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
            if blocked {
                continue;
            }
            let y = (ref_top + rng.randint(18, 70)).clamp(crate::config::CLOUD_SEA + 60, crate::config::CLASSIC_LAYERS - 90);
            return Some(Site { kind: kind.name, q, r, y, footprint: kind.footprint, sky: true, seed });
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
            for d in [fp * 0.3, fp * 0.6] {
                pts.push((q + (ang.cos() * d) as i64, r + (ang.sin() * d) as i64));
            }
        }
        let ring: Vec<_> = pts.iter().map(|(a, b)| gen.sample(*a, *b)).collect();
        let inner = &ring[..13];
        if !inner.iter().all(|c| c.land) {
            continue;
        }
        let land_n = ring.iter().filter(|c| c.land).count();
        if (land_n as f64) / (ring.len() as f64) < 0.8 {
            continue;
        }
        if inner.iter().any(|c| c.pool) {
            continue;
        }
        let tops: Vec<i32> = ring.iter().filter(|c| c.land).map(|c| c.top).collect();
        if tops.iter().copied().max().unwrap_or(0) - tops.iter().copied().min().unwrap_or(0) > 22 {
            continue;
        }
        let y = median_i32(&tops);
        if kind.name == "megaspire" && y > crate::config::CLASSIC_LAYERS - 150 {
            continue;
        }
        if kind.name == "world_tree" && y > crate::config::CLASSIC_LAYERS - 140 {
            continue;
        }
        return Some(Site { kind: kind.name, q, r, y, footprint: kind.footprint, sky: false, seed });
    }
    None
}

fn covers(site: &Site, cq: i32, cr: i32) -> bool {
    let sq = site.q.div_euclid(CHUNK as i64) as i32;
    let sr = site.r.div_euclid(CHUNK as i64) as i32;
    let reach = (site.footprint / CHUNK as i64) as i32 + 1;
    (cq - sq).abs() <= reach && (cr - sr).abs() <= reach
}

fn grand_covers(gen: &Generator, cq: i32, cr: i32) -> bool {
    let rq = cq.div_euclid(GRAND_REGION);
    let rr = cr.div_euclid(GRAND_REGION);
    for a in rq - 1..=rq + 1 {
        for b in rr - 1..=rr + 1 {
            if let Some(site) = grand_site(gen, a, b) {
                if covers(&site, cq, cr) {
                    return true;
                }
            }
        }
    }
    false
}

struct Pen {
    cells: HashMap<(i64, i64, i32), u8>,
}

impl Pen {
    fn put(&mut self, q: i64, r: i64, y: i32, mat: u8) {
        if (1..LAYERS - 2).contains(&y) {
            self.cells.insert((q, r, y), mat);
        }
    }
    fn disk(&mut self, q: i64, r: i64, y: i32, rad: i64, mat: u8) {
        for dq in -rad..=rad {
            for dr in -rad..=rad {
                if hex_distance(0, 0, dq, dr) <= rad {
                    self.put(q + dq, r + dr, y, mat);
                }
            }
        }
    }
    fn col(&mut self, q: i64, r: i64, y0: i32, y1: i32, mat: u8) {
        for y in y0..=y1 {
            self.put(q, r, y, mat);
        }
    }
    fn walls(&mut self, q: i64, r: i64, y: i32, rad: i64, h: i32, mat: u8) {
        for dq in -rad..=rad {
            for dr in -rad..=rad {
                let d = hex_distance(0, 0, dq, dr);
                if d == rad || d == rad - 1 {
                    self.col(q + dq, r + dr, y, y + h, mat);
                }
            }
        }
    }
}

fn build_grand(gen: &Generator, site: &Site) -> HashMap<(i64, i64, i32), (u8, u8)> {
    crate::grand::build(gen, site.kind, site.seed, site.q, site.r, site.y)
}

fn stamp_built(chunk: &mut Chunk, cells: &HashMap<(i64, i64, i32), (u8, u8)>) {
    let q0 = chunk.cq as i64 * CHUNK as i64;
    let r0 = chunk.cr as i64 * CHUNK as i64;
    for ((q, r, y), (mat, meta)) in cells {
        let lq = (*q - q0) as i32;
        let lr = (*r - r0) as i32;
        if (0..CHUNK).contains(&lq) && (0..CHUNK).contains(&lr) {
            chunk.set(lq, *y, lr, *mat);
            chunk.set_meta(lq, *y, lr, *meta);
        }
    }
}

fn build_small(name: &str, q: i64, r: i64, y: i32, door: i64) -> Pen {
    let mut p = Pen { cells: HashMap::new() };
    let (dq, dr) = hex::DIRS[door as usize % 6];
    match name {
        // builds144.build_shrine
        "shrine" => {
            p.disk(q, r, y, 3, id::PEARL_TERRAZZO);
            p.walls(q, r, y + 1, 3, 2, id::IVORY_PLASTER);
            for (aq, ar) in hex::DIRS.iter().step_by(2) {
                p.put(q + *aq as i64 * 3, r + *ar as i64 * 3, y + 1, 0);
                p.put(q + *aq as i64 * 3, r + *ar as i64 * 3, y + 2, id::SKY_STAINED_GLASS);
            }
            p.disk(q, r, y + 3, 3, id::HONEY_PATTERNED_TILE);
            p.put(q, r, y + 1, id::LUMEN_LAMP);
        }
        // builds144.build_windmill
        "windmill" => {
            for i in 0..7 {
                let mat = if i < 2 { id::PLANKS } else { id::IVORY_PLASTER };
                p.walls(q, r, y + 1 + i, 2, 0, mat);
                p.put(q, r, y + 1 + i, 0);
            }
            p.disk(q, r, y + 8, 2, id::LINEN);
            for (aq, ar) in [(3, 0), (-3, 0), (0, 3), (0, -3), (2, 2), (-2, -2)] {
                for k in 1..4 {
                    p.put(q + aq * k / 2, r + ar * k / 2, y + 7, id::LINEN);
                    p.put(q + aq * k / 2, r + ar * k / 2, y + 8, id::LINEN);
                }
            }
        }
        // builds144.build_lighthouse
        "lighthouse" => {
            for i in 0..10 {
                let mat = if (i / 2) % 2 == 0 { id::IVORY_PLASTER } else { id::OCHRE_BRICKS };
                p.walls(q, r, y + 1 + i, 2, 0, mat);
                p.put(q, r, y + 1 + i, 0);
            }
            p.disk(q, r, y + 11, 2, id::BRASS);
            p.put(q, r, y + 12, id::LUMEN_LAMP);
            p.put(q, r, y + 13, id::COSMIC_STAR);
            p.put(q + dq as i64 * 2, r + dr as i64 * 2, y + 1, id::DOOR);
        }
        "well" => {
            p.disk(q, r, y, 2, id::COBBLE);
            p.put(q, r, y, id::WATER);
            p.col(q + 2, r, y + 1, y + 3, id::PLANKS);
            p.col(q - 2, r, y + 1, y + 3, id::PLANKS);
        }
        // builds145.build_clockwork_tower
        "clockwork_tower" => {
            for i in 0..16 {
                let ring = if (i % 5) < 3 { id::BRASS } else { id::WROUGHT_IRON };
                p.walls(q, r, y + 1 + i, 2, 0, ring);
                p.put(q, r, y + 1 + i, id::LADDER);
                if i % 5 == 4 {
                    p.walls(q, r, y + 1 + i, 3, 0, id::PEWTER);
                }
            }
            p.disk(q, r, y + 17, 2, id::PEWTER);
            p.put(q + 2, r, y + 14, id::SNOW_PATTERNED_TILE);
            p.put(q, r, y + 18, id::LUMEN_LAMP);
        }
        // builds145 crystal cathedral, shortened to the nave
        "crystal_nave" => {
            p.disk(q, r, y, 5, id::POLISHED_STONE);
            p.walls(q, r, y + 1, 4, 6, id::GLASS);
            for i in 0..4 {
                p.disk(q, r, y + 7 + i, 3 - i as i64, id::VIOLET_STAINED_GLASS);
            }
            p.put(q, r, y + 11, id::COSMIC_STAR);
            p.put(q + 4, r, y + 1, 0);
        }
        // builds145 upside castle: a cloud pad with towers hanging down
        "hanging_keep" => {
            p.disk(q, r, y + 18, 7, id::SHIMMER_CLOUD);
            p.walls(q, r, y + 8, 3, 10, id::STONE_BRICKS);
            for (aq, ar) in [(5, 0), (-5, 0), (0, 5), (0, -5)] {
                p.col(q + aq, r + ar, y + 4, y + 18, id::CHALK_BRICKS);
            }
            p.disk(q, r, y + 4, 2, id::INDIGO_PATTERNED_TILE);
        }
        "hamlet" => {
            p.disk(q, r, y, 6, id::PEARL_TERRAZZO);
            p.walls(q - 3, r, y + 1, 2, 3, id::PLANKS);
            p.walls(q + 3, r - 1, y + 1, 2, 3, id::PALE_PLANKS);
            p.put(q - 3 + dq as i64 * 2, r, y + 1, 0);
            p.put(q, r, y + 1, id::LUMEN_LAMP);
            p.put(q + 1, r - 2, y + 1, id::TINKER_BENCH);
        }
        "market" => {
            p.disk(q, r, y, 5, id::PEARL_TERRAZZO);
            for (aq, ar) in [(-3, 1), (2, 2), (1, -3)] {
                p.disk(q + aq, r + ar, y, 1, id::PLANKS);
                p.put(q + aq, r + ar, y + 1, id::LINEN);
                p.put(q + aq, r + ar, y + 2, id::HONEY_BANNER);
            }
            p.put(q, r, y + 1, id::LUMEN_LAMP);
        }
        "garden" => {
            p.disk(q, r, y, 4, id::TURF);
            p.walls(q, r, y, 5, 0, id::IVORY_PLASTER);
            p.put(q, r, y, id::WATER);
            p.put(q, r, y + 1, id::IVORY_PLASTER);
            for (aq, ar) in [(2, 0), (-2, 0), (0, 2), (0, -2), (3, 1), (-3, -1)] {
                p.put(q + aq, r + ar, y + 1, id::BLOOM);
            }
        }
        "observatory" => {
            for i in 0..4 {
                let mat = if i < 2 { id::STONE } else { id::BRASS };
                p.walls(q, r, y + 1 + i, 3, 0, mat);
                p.put(q, r, y + 1 + i, 0);
            }
            p.disk(q, r, y + 5, 3, id::SKY_STAINED_GLASS);
            p.disk(q, r, y + 6, 2, id::SKY_STAINED_GLASS);
            p.disk(q, r, y + 7, 1, id::SKY_STAINED_GLASS);
            p.put(q, r, y + 8, id::COSMIC_STAR);
        }
        "ruin_tower" => {
            for i in 0..6 {
                p.walls(q, r, y + 1 + i, 2, 0, id::STONE_BRICKS);
            }
            p.disk(q, r, y, 4, id::COBBLE);
            p.put(q + 2, r, y + 3, id::VINE);
        }
        "balloon" => {
            p.disk(q, r, y + 10, 6, id::ROSE_TERRAZZO);
            p.disk(q, r, y + 14, 4, id::HONEY_TERRAZZO);
            p.disk(q, r, y + 16, 2, id::SKY_TERRAZZO);
            p.disk(q, r, y, 3, id::WATTLE);
            p.col(q, r, y + 2, y + 8, id::LINEN);
            p.put(q, r, y + 6, id::EMBER_LAMP);
        }
        "sky_temple" => {
            p.disk(q, r, y, 5, id::SHIMMER_CLOUD);
            p.walls(q, r, y + 1, 3, 5, id::IVORY_PLASTER);
            p.disk(q, r, y + 6, 3, id::VIOLET_STAINED_GLASS);
            p.put(q, r, y + 7, id::COSMIC_STAR);
        }
        _ => {
            p.disk(q, r, y - 1, 2, id::PLANKS);
            p.walls(q, r, y, 2, 3, id::PLANKS);
            p.disk(q, r, y + 3, 2, id::DARK_PLANKS);
            p.put(q + dq as i64 * 2, r + dr as i64 * 2, y, 0);
            p.put(q + dq as i64 * 2, r + dr as i64 * 2, y + 1, 0);
        }
    }
    p
}

fn stamp_pen(chunk: &mut Chunk, pen: &Pen) {
    let q0 = chunk.cq as i64 * CHUNK as i64;
    let r0 = chunk.cr as i64 * CHUNK as i64;
    for ((q, r, y), mat) in &pen.cells {
        let lq = (*q - q0) as i32;
        let lr = (*r - r0) as i32;
        if (0..CHUNK).contains(&lq) && (0..CHUNK).contains(&lr) {
            chunk.set(lq, *y, lr, *mat);
        }
    }
}

fn small_name(h: u64) -> &'static str {
    // Wonders replace about one in ten rolls, matching place_v5.
    if (h >> 22) % 10 == 0 {
        return ["clockwork_tower", "crystal_nave", "hanging_keep"][((h >> 4) % 3) as usize];
    }
    let fam = (h >> 16) % 10;
    let table: &[&str] = if fam >= 7 {
        &["lighthouse", "windmill", "balloon", "sky_temple"]
    } else if fam >= 5 {
        &["shrine", "ruin_tower", "well"]
    } else {
        &["hamlet", "market", "garden", "observatory", "hut"]
    };
    table[((h >> 4) as usize) % table.len()]
}

/// Kinds of grand sites in a window of regions. Used by tests.
pub fn grand_kinds(gen: &Generator, n: i32) -> HashSet<&'static str> {
    let mut out = HashSet::new();
    for rq in -n..n {
        for rr in -n..n {
            if let Some(site) = grand_site(gen, rq, rr) {
                out.insert(site.kind);
            }
        }
    }
    out
}

pub fn stamp(gen: &Generator, chunk: &mut Chunk) {
    let cq = chunk.cq;
    let cr = chunk.cr;
    let rq = cq.div_euclid(GRAND_REGION);
    let rr = cr.div_euclid(GRAND_REGION);
    let mut covered = false;
    for a in rq - 1..=rq + 1 {
        for b in rr - 1..=rr + 1 {
            if let Some(site) = grand_site(gen, a, b) {
                if covers(&site, cq, cr) {
                    covered = true;
                    stamp_built(chunk, &build_grand(gen, &site));
                }
            }
        }
    }
    if covered {
        return;
    }
    let srq = cq.div_euclid(SMALL_REGION);
    let srr = cr.div_euclid(SMALL_REGION);
    let h = hash_ints(gen.h.wrapping_add(0xB144), &[srq as i64, srr as i64]);
    if (h >> 20) % 100 >= SMALL_CHANCE {
        return;
    }
    let aq = srq * SMALL_REGION + (h % SMALL_REGION as u64) as i32;
    let ar = srr * SMALL_REGION + ((h >> 8) % SMALL_REGION as u64) as i32;
    if (aq, ar) != (cq, cr) {
        return;
    }
    // A land cell near the chunk middle, if the chunk has one.
    let q0 = cq as i64 * CHUNK as i64;
    let r0 = cr as i64 * CHUNK as i64;
    let mut spot = None;
    for lq in 3..CHUNK - 3 {
        for lr in 3..CHUNK - 3 {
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
    let Some((q, r, y)) = spot else { return };
    if grand_covers(gen, cq, cr) {
        return;
    }
    let name = small_name(h);
    stamp_pen(chunk, &build_small(name, q, r, y, ((h >> 6) % 6) as i64));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::Settings;

    #[test]
    fn grand_sites_match_python_seed_7() {
        let g = Generator::new(7, Settings::default());
        assert_eq!(g.h, 8473036570567321735);
        let want = [
            (-1, 0, Some(("watchtower", -197i64, 60i64, 384i32, 93454979795313u64))),
            (-1, 2, Some(("hot_air_balloon", -146, 512, 120, 157560964299357))),
            (0, 0, Some(("floating_fortress", 169, 45, 410, 233790472110676))),
            (0, 2, Some(("colossus", 29, 556, 351, 97673031731446))),
            (1, 2, Some(("hot_air_balloon", 290, 567, 236, 17350678070007))),
            (2, -1, Some(("sky_city", 566, -58, 266, 179419818816197))),
            (2, 1, Some(("sky_city", 601, 369, 320, 135296188475988))),
            (0, 1, None),
            (-1, -1, None),
        ];
        for (rq, rr, expect) in want {
            let got = grand_site(&g, rq, rr);
            match expect {
                None => assert!(got.is_none(), "{rq},{rr} {:?}", got.as_ref().map(|s| s.kind)),
                Some((kind, q, r, y, seed)) => {
                    let s = got.unwrap_or_else(|| panic!("missing {rq},{rr}"));
                    assert_eq!(s.kind, kind, "{rq},{rr}");
                    assert_eq!((s.q, s.r, s.y, s.seed), (q, r, y, seed), "{kind}");
                }
            }
        }
    }

    #[test]
    fn grand_kinds_are_varied_and_small_builds_skip_them() {
        let g = Generator::new(7, Settings::default());
        let kinds = grand_kinds(&g, 3);
        assert!(kinds.len() >= 3, "{kinds:?}");
        assert!(kinds.contains("hot_air_balloon"), "{kinds:?}");
        // A chunk under a grand site is covered, so the small placer must not run.
        // The seed-7 fortress sits in chunk (10, 2). A distant chunk stays open.
        assert!(grand_covers(&g, 10, 2));
        assert!(!grand_covers(&g, 80, 80));
    }
}
