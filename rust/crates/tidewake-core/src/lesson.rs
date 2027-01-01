//! The lesson island: a larger, detailed tutorial grounds with a guided route.
//!
//! Land, path, stations and showpieces keep the 1.4.6 layout, scaled so the
//! footprint is about three times the old island. New lesson yards sit on the
//! extra ground, and a tiled path leads from one lesson to the next.

use crate::chunk::Chunk;
use crate::config::{CHUNK, LAYERS};
use crate::hex::{cube_round, hex_distance, hex_line, DIRS};
use crate::materials::{id, id_named};
use crate::showpieces::{self, SURF};
pub use crate::showpieces::SURF as SURFACE;

const BOT: i32 = 42;
/// Linear scale. Old land times SCALE² plus the new yards is about three times the footprint.
pub const SCALE: f64 = 1.62;
/// Old island land-cell count, used by the size test.
pub const OLD_LAND_CELLS: usize = 8411;

pub const RAW_HOPMEAT: u16 = 267;
pub const ROAST_HOPMEAT: u16 = 268;
pub const STONE_PICK: u16 = 278;
pub const TINKER_BENCH_ITEM: u16 = 27;
pub const HEARTWOOD_ITEM: u16 = 9;
pub const SKYWHEAT_ITEM: u16 = 315;

/// Scale an old lesson cell onto the larger island.
pub fn scaled(q: i64, r: i64) -> (i64, i64) {
    cube_round(q as f64 * SCALE, r as f64 * SCALE)
}

pub fn scaled_rad(rad: i64) -> i64 {
    ((rad as f64) * SCALE).round() as i64
}

fn mat(name: &str) -> u8 {
    id_named(name).unwrap_or(id::STONE)
}

fn blob(q: i64, r: i64, cq: i64, cr: i64, rad: i64) -> bool {
    let (sq, sr) = scaled(cq, cr);
    hex_distance(q, r, sq, sr) <= scaled_rad(rad)
}

pub fn in_land(q: i64, r: i64) -> bool {
    let (kq, kr) = scaled(10, -58);
    if hex_distance(q, r, kq, kr) <= scaled_rad(10) {
        return true;
    }
    if causeway_set().contains(&(q, r)) {
        return true;
    }
    let gap_lo = ((-48.0) * SCALE).round() as i64;
    let gap_hi = ((-39.0) * SCALE).round() as i64;
    let (bq, _) = scaled(8, -43);
    if (gap_lo..=gap_hi).contains(&r) && (q - bq).abs() > 3 {
        return false;
    }
    blob(q, r, 0, 0, 18)
        || blob(q, r, 38, 12, 32)
        || blob(q, r, 56, 28, 14)
        || blob(q, r, 20, 48, 26)
        || blob(q, r, -22, 36, 18)
        || blob(q, r, 6, -28, 14)
        || blob(q, r, 16, 30, 20)
        || blob(q, r, 0, 24, 14)
        || blob(q, r, 20, -10, 16)
        || blob(q, r, -4, 42, 16)
        || blob(q, r, 28, 22, 12)
        || extra_land(q, r)
}

/// Extra yards for the new lessons, sitting on the grown rim.
fn extra_land(q: i64, r: i64) -> bool {
    for (cq, cr, rad) in extra_yards() {
        if hex_distance(q, r, cq, cr) <= rad {
            return true;
        }
    }
    false
}

fn extra_yards() -> [(i64, i64, i64); 8] {
    [
        yard(72, 18, 8),    // Ada workshop
        yard(78, 48, 7),    // Orrin chests
        yard(-48, 8, 9),    // Pip meadow
        yard(88, -8, 8),    // Hollis pasture
        yard(92, 62, 7),    // cooking camp
        yard(-52, -18, 8),  // Vesper dusk pen
        yard(18, 78, 7),    // south shore
        yard(-8, -8, 6),    // west grove
    ]
}

fn yard(q: i64, r: i64, rad: i64) -> (i64, i64, i64) {
    let (sq, sr) = scaled(q, r);
    (sq, sr, scaled_rad(rad))
}

fn rim(q: i64, r: i64) -> bool {
    in_land(q, r) && DIRS.iter().any(|(dq, dr)| !in_land(q + *dq as i64, r + *dr as i64))
}

fn gap_rows() -> (i64, i64) {
    (((-48.0) * SCALE).round() as i64, ((-39.0) * SCALE).round() as i64)
}

/// Lesson yards in progression order: step, name, q, r, radius.
pub fn areas() -> [Area; 15] {
    let spots = lesson_spots();
    [
        Area { step: 0, name: "plaza", q: spots[0].2, r: spots[0].3, rad: 10 },
        Area { step: 1, name: "grove", q: spots[1].2, r: spots[1].3, rad: 8 },
        Area { step: 2, name: "craft", q: spots[2].2, r: spots[2].3, rad: 8 },
        Area { step: 3, name: "workshop", q: spots[3].2, r: spots[3].3, rad: 8 },
        Area { step: 4, name: "kiln", q: spots[4].2, r: spots[4].3, rad: 8 },
        Area { step: 5, name: "chests", q: spots[5].2, r: spots[5].3, rad: 7 },
        Area { step: 6, name: "build", q: spots[6].2, r: spots[6].3, rad: 8 },
        Area { step: 7, name: "meadow", q: spots[7].2, r: spots[7].3, rad: 10 },
        Area { step: 8, name: "pasture", q: spots[8].2, r: spots[8].3, rad: 9 },
        Area { step: 9, name: "cook", q: spots[9].2, r: spots[9].3, rad: 7 },
        Area { step: 10, name: "dock", q: spots[10].2, r: spots[10].3, rad: 8 },
        Area { step: 11, name: "farm", q: spots[11].2, r: spots[11].3, rad: 8 },
        Area { step: 12, name: "dusk-pen", q: spots[12].2, r: spots[12].3, rad: 8 },
        Area { step: 13, name: "shrine", q: spots[13].2, r: spots[13].3, rad: 8 },
        Area { step: 14, name: "clocktower", q: spots[14].2, r: spots[14].3, rad: 8 },
    ]
}

#[derive(Clone, Copy, Debug)]
pub struct Area {
    pub step: u8,
    pub name: &'static str,
    pub q: i64,
    pub r: i64,
    pub rad: i64,
}

/// Guide name, prompt, q, r for each lesson, in order.
pub fn lesson_spots() -> [(&'static str, &'static str, i64, i64); 15] {
    let w = scaled(6, 2);
    let b = scaled(34, -8);
    let t = scaled(58, 8);
    let ada = scaled(72, 18);
    let c = scaled(60, 32);
    let orrin = scaled(78, 48);
    let m = scaled(38, 52);
    let pip = scaled(-48, 8);
    let hollis = scaled(88, -8);
    let nia = scaled(92, 62);
    let f = scaled(6, 54);
    let s = scaled(-26, 38);
    let vesper = scaled(-52, -18);
    let l = scaled(6, -32);
    let clock = scaled(28, 20);
    [
        ("Willow", "Walk with W A S D, look with the mouse, follow the tiled path.", w.0, w.1),
        ("Bram", "Hold left click on a tree; stone needs a pick.", b.0, b.1),
        ("Tess", "Open your backpack with E. Heartwood makes planks, and planks make a Tinker Bench.", t.0, t.1),
        ("Ada", "Right-click the Tinker Bench for the 3x3 grid. Click a recipe to fill it, then make a stone pick.", ada.0, ada.1),
        ("Cole", "Right-click the kiln. Fuel goes underneath. Shift-click sends items to the right slot.", c.0, c.1),
        ("Orrin", "Chests hold 27 things. Shift-click moves a stack.", orrin.0, orrin.1),
        ("Mira", "Right-click to place a block. A door needs two empty cells, then right-click to open it.", m.0, m.1),
        ("Pip", "Every creature has a mood. Crouch to creep closer; hold skywheat. Islekits are shy, woolhops curious.", pip.0, pip.1),
        ("Hollis", "Strike with a tool, then walk over what drops. Only take what you need.", hollis.0, hollis.1),
        ("Nia", "Raw meat cooks in the kiln. Eat with right-click when hunger dips.", nia.0, nia.1),
        ("Finn", "Take the fishing rod. Right-click the pool, wait for the dip, then reel.", f.0, f.1),
        ("Sela", "A hoe tills turf or loam. Plant the seeds, then wait. A pool nearby helps.", s.0, s.1),
        ("Vesper", "Gloomlings wake at dusk. Lanterns keep them back, a bed skips the night.", vesper.0, vesper.1),
        ("Lumen", "Walk into a mote to catch Glimmer. A waystone costs 1. The Tidewell spends 2 to 4.", l.0, l.1),
        ("Aster", "The sky is yours. Leave the lesson to dream a new sky.", clock.0 + 5, clock.1),
    ]
}

pub fn guides() -> [(&'static str, &'static str, i64, i64); 15] {
    lesson_spots()
}

pub fn prompt_for(step: u8) -> &'static str {
    lesson_spots().get(step as usize).map(|s| s.1).unwrap_or("The sky is yours. Leave the lesson to dream a new sky.")
}

pub fn next_toast(step: u8) -> String {
    match lesson_spots().get(step as usize + 1) {
        Some((name, _, _, _)) => {
            let place = match step + 1 {
                1 => "grove",
                2 => "workshop",
                3 => "workshop",
                4 => "kiln",
                5 => "chest alcove",
                6 => "house",
                7 => "meadow",
                8 => "pasture",
                9 => "cookfire",
                10 => "dock",
                11 => "farm",
                12 => "dusk pen",
                13 => "shrine",
                14 => "clocktower",
                _ => "path",
            };
            format!("Nice. Next: {name} at the {place}")
        }
        None => "Nice. The lesson is done. Leave to dream a new sky.".into(),
    }
}

fn waypoints() -> Vec<(i64, i64)> {
    let mut pts = vec![(0, 0)];
    pts.extend(lesson_spots().iter().map(|s| (s.2, s.3)));
    pts.push(clocktower());
    pts
}

fn causeway_set() -> &'static std::collections::HashSet<(i64, i64)> {
    static SET: std::sync::OnceLock<std::collections::HashSet<(i64, i64)>> = std::sync::OnceLock::new();
    SET.get_or_init(|| {
        let mut set = std::collections::HashSet::new();
        let marks = waypoints();
        for w in marks.windows(2) {
            for (q, r) in hex_line(w[0].0, w[0].1, w[1].0, w[1].1) {
                for dq in -2..=2 {
                    for dr in -2..=2 {
                        if hex_distance(0, 0, dq, dr) <= 2 {
                            set.insert((q + dq, r + dr));
                        }
                    }
                }
            }
        }
        set
    })
}

pub fn path_cells() -> Vec<(i64, i64)> {
    let mut pts = Vec::new();
    let marks = waypoints();
    for w in marks.windows(2) {
        pts.extend(hex_line(w[0].0, w[0].1, w[1].0, w[1].1));
    }
    let (a, b) = (scaled(8, -38), scaled(8, -48));
    pts.extend(hex_line(a.0, a.1, b.0, b.1));
    let knoll = scaled(10, -58);
    pts.extend(hex_line(scaled(8, -48).0, scaled(8, -48).1, knoll.0, knoll.1));
    pts
}

fn local(origin: (i64, i64), q: i64, r: i64, oq: i64, or: i64) -> (i64, i64) {
    (origin.0 + q - oq, origin.1 + r - or)
}

pub fn chest_loot() -> Vec<(i64, i64, i32, Vec<(u16, u16)>)> {
    let y = SURF + 1;
    let grove = local(scaled(34, -8), 33, -10, 34, -8);
    let kiln = local(scaled(60, 28), 59, 31, 60, 28);
    let house = local(scaled(38, 48), 37, 51, 38, 48);
    let dock = local(scaled(6, 54), 7, 55, 6, 54);
    let farm = local(scaled(-26, 41), -25, 39, -26, 41);
    let shrine = local(scaled(6, -32), 5, -31, 6, -32);
    let hunt = local(scaled(88, -8), 86, -6, 88, -8);
    let cook = local(scaled(92, 62), 90, 60, 92, 62);
    let dusk = local(scaled(-52, -18), -50, -16, -52, -18);
    let meadow = local(scaled(-48, 8), -46, 10, -48, 8);
    vec![
        (grove.0, grove.1, y, vec![(275, 1), (9, 8), (256, 8)]),
        (kiln.0, kiln.1, y, vec![(257, 6), (267, 2), (1, 16), (9, 8)]),
        (house.0, house.1, y, vec![(26, 16), (43, 2), (44, 6)]),
        (dock.0, dock.1, y, vec![(294, 1), (266, 4)]),
        (farm.0, farm.1, y, vec![(311, 1), (312, 6), (313, 4), (314, 4)]),
        (shrine.0, shrine.1, y, vec![(263, 4)]),
        (hunt.0, hunt.1, y, vec![(275, 1), (315, 4)]),
        (cook.0, cook.1, y, vec![(9, 8), (256, 8)]),
        (dusk.0, dusk.1, y, vec![(34, 6)]),
        (meadow.0, meadow.1, y, vec![(315, 6), (266, 4)]),
    ]
}

pub fn chests() -> Vec<(i64, i64)> {
    chest_loot().into_iter().map(|(q, r, _, _)| (q, r)).collect()
}

/// Peaceful lesson creatures: kind, q, r, hover layers, tether.
pub fn cast() -> Vec<(&'static str, i64, i64, f64, f64)> {
    let mut out = Vec::new();
    let base = [
        ("woolhop", 2, 30, 0.0, 8.0),
        ("woolhop", 6, 28, 0.0, 8.0),
        ("woolhop", 18, 40, 0.0, 8.0),
        ("woolhop", -8, 30, 0.0, 8.0),
        ("mossturtle", 18, 12, 0.0, 6.0),
        ("mossturtle", 10, 18, 0.0, 6.0),
        ("islekit", 20, 62, 0.0, 7.0),
        ("islekit", 28, 66, 0.0, 7.0),
        ("islekit", 24, 58, 0.0, 7.0),
        ("crystalbeetle", 40, 20, 0.0, 6.0),
        ("crystalbeetle", 50, 30, 0.0, 6.0),
        ("crystalbeetle", 44, 32, 0.0, 6.0),
        ("pebblebeak", 14, 52, 0.0, 6.0),
        ("pebblebeak", 2, 58, 0.0, 6.0),
        ("skyjelly", 26, 4, 10.0, 10.0),
        ("skyjelly", 32, 10, 14.0, 10.0),
        ("skyjelly", 18, 30, 12.0, 10.0),
        ("fairy", 10, 34, 3.0, 5.0),
        ("fairy", 8, 32, 4.0, 5.0),
        ("cloudray", 30, 20, 30.0, 18.0),
    ];
    for (kind, q, r, hover, tether) in base {
        let (sq, sr) = scaled(q, r);
        out.push((kind, sq, sr, hover, tether * SCALE));
    }
    let meadow = scaled(-48, 8);
    let pasture = scaled(88, -8);
    for (i, kind) in ["islekit", "islekit", "woolhop", "woolhop", "woolhop", "pebblebeak"].iter().enumerate() {
        out.push((*kind, meadow.0 + (i as i64 % 3) - 1, meadow.1 + (i as i64 / 3) - 1, 0.0, 7.0));
    }
    for (i, kind) in ["woolhop", "woolhop", "woolhop", "woolhop", "mossturtle"].iter().enumerate() {
        out.push((*kind, pasture.0 + (i as i64 % 3) - 1, pasture.1 + (i as i64 / 3), 0.0, 8.0));
    }
    out
}

pub fn practice_gloom() -> (i64, i64) {
    scaled(-52, -18)
}

pub fn spawn() -> (f64, f64, f64) {
    let (x, z) = crate::hex::center(0, 0);
    let feet = (SURF as f64 + 1.0) * crate::config::LAYER + 0.02;
    (x, feet, z)
}

pub fn clocktower() -> (i64, i64) {
    scaled(28, 20)
}

pub fn waystone() -> (i64, i64) {
    local(scaled(6, -32), 8, -32, 6, -32)
}

pub fn tidewell() -> (i64, i64) {
    local(scaled(6, -32), 4, -33, 6, -32)
}

/// Saved tutorial step. Defaults keep older `the-lesson` JSON loading.
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct LessonProgress {
    #[serde(default)]
    pub step: u8,
    #[serde(default)]
    pub walk_m: f32,
    #[serde(default)]
    pub heartwood: u16,
    #[serde(default)]
    pub flags: u32,
    #[serde(default)]
    pub follow_s: f32,
}

impl Default for LessonProgress {
    fn default() -> Self {
        Self { step: 0, walk_m: 0.0, heartwood: 0, flags: 0, follow_s: 0.0 }
    }
}

impl LessonProgress {
    pub fn done(&self, bit: u32) -> bool {
        self.flags & (1 << bit) != 0
    }

    pub fn mark(&mut self, bit: u32) {
        self.flags |= 1 << bit;
    }
}

fn pond_cells() -> Vec<(i64, i64, i64)> {
    let mut out = Vec::new();
    let ponds = [scaled(10, 60), scaled(18, 78), scaled(-20, 20)];
    let rads = [scaled_rad(5), scaled_rad(4), scaled_rad(3)];
    for (i, (q, r)) in ponds.iter().enumerate() {
        out.push((*q, *r, rads[i]));
    }
    out
}

pub fn is_pond(q: i64, r: i64) -> bool {
    pond_cells().iter().any(|(pq, pr, rad)| hex_distance(q, r, *pq, *pr) <= *rad)
}

fn hash(q: i64, r: i64) -> u32 {
    ((q.wrapping_mul(73856093) ^ r.wrapping_mul(19349663)) as u32) & 0xFFFF
}

fn surface_of(q: i64, r: i64) -> i32 {
    let (kq, kr) = scaled(10, -58);
    let knoll = hex_distance(q, r, kq, kr) <= scaled_rad(10);
    let mut top = SURF + if rim(q, r) { 1 } else { 0 } + if knoll { 2 } else { 0 };
    if !near_lesson(q, r) && !is_pond(q, r) {
        let h = hash(q, r);
        if h % 11 == 0 {
            top += 1;
        }
        if h % 29 == 0 {
            top += 1;
        }
    }
    top
}

fn near_lesson(q: i64, r: i64) -> bool {
    areas().iter().any(|a| hex_distance(q, r, a.q, a.r) <= a.rad)
        || path_cells_set().contains(&(q, r))
        || causeway_set().contains(&(q, r))
}

fn path_cells_set() -> &'static std::collections::HashSet<(i64, i64)> {
    static SET: std::sync::OnceLock<std::collections::HashSet<(i64, i64)>> = std::sync::OnceLock::new();
    SET.get_or_init(|| path_cells().into_iter().collect())
}

fn in_generate_box(q0: i64, r0: i64) -> bool {
    !(q0 > 160 || (q0 + CHUNK as i64) < -120 || r0 > 160 || (r0 + CHUNK as i64) < -140)
}

pub fn generate(cq: i32, cr: i32) -> Chunk {
    let mut chunk = Chunk::blank(cq, cr);
    let q0 = cq as i64 * CHUNK as i64;
    let r0 = cr as i64 * CHUNK as i64;
    if !in_generate_box(q0, r0) {
        return chunk;
    }
    for lq in 0..CHUNK {
        for lr in 0..CHUNK {
            let q = q0 + lq as i64;
            let r = r0 + lr as i64;
            if !in_land(q, r) {
                continue;
            }
            let (kq, kr) = scaled(10, -58);
            let knoll = hex_distance(q, r, kq, kr) <= scaled_rad(10);
            let top = surface_of(q, r);
            let fill = if knoll { mat("carved_stone") } else { id::STONE };
            for y in BOT..top {
                chunk.set(lq, y, lr, if y >= top - 1 { id::LOAM } else { fill });
            }
            let cap = if knoll {
                if hex_distance(q, r, kq, kr) >= scaled_rad(8) { mat("carved_stone") } else { id::TURF }
            } else if hex_distance(q, r, 0, 0) <= scaled_rad(8) {
                mat("pearl_terrazzo")
            } else if is_pond(q, r) || rim(q, r) {
                id::SAND
            } else if hash(q, r) % 17 == 0 {
                mat("mossrock")
            } else {
                id::TURF
            };
            chunk.set(lq, top, lr, cap);
        }
    }

    let tile = mat("honey_patterned_tile");
    let mut seen = std::collections::HashSet::new();
    let (gap_lo, gap_hi) = gap_rows();
    for (q, r) in path_cells() {
        for (dq, dr) in std::iter::once((0_i32, 0)).chain(DIRS.iter().copied()) {
            let (qq, rr) = (q + dq as i64, r + dr as i64);
            if !seen.insert((qq, rr)) {
                continue;
            }
            if !in_land(qq, rr) && !(gap_lo..=gap_hi).contains(&rr) {
                continue;
            }
            paint(&mut chunk, qq, rr, SURF, tile);
            for y in SURF + 1..SURF + 4 {
                paint(&mut chunk, qq, rr, y, 0);
            }
        }
    }
    for area in areas() {
        paint(&mut chunk, area.q, area.r, SURF, tile);
        paint(&mut chunk, area.q + 1, area.r, SURF, tile);
        paint(&mut chunk, area.q + 1, area.r, SURF + 1, mat("signpost"));
    }
    plaza(&mut chunk);
    stations(&mut chunk);
    showpieces::apply(&mut chunk);
    scenery(&mut chunk);
    for (q, r) in chests() {
        paint(&mut chunk, q, r, SURF + 1, mat("chest"));
    }
    solidify(&mut chunk);
    clear_lesson_feet(&mut chunk);
    chunk
}

fn clear_lesson_feet(chunk: &mut Chunk) {
    let mut spots = vec![(0, 0, 10), scaled_spot(0, 6, 4)];
    for g in guides() {
        spots.push((g.2, g.3, 3));
    }
    for (q, r) in [scaled(58, 4), scaled(72, 18), scaled(60, 28), scaled(38, 48), scaled(78, 48), scaled(92, 62), scaled(-26, 41)] {
        spots.push((q, r, 7));
    }
    spots.push({
        let (q, r) = practice_gloom();
        (q, r, 4)
    });
    for (q, r, rad) in spots {
        for dq in -rad..=rad {
            for dr in -rad..=rad {
                if hex_distance(0, 0, dq, dr) > rad {
                    continue;
                }
                for y in SURF + 1..=SURF + 8 {
                    let mat_id = chunk_get(chunk, q + dq, r + dr, y);
                    let sign = mat_id == mat("signpost") && dq == 1 && dr == 0 && y == SURF + 1;
                    if !sign && (mat_id == id::HEARTWOOD || mat_id == id::CANOPY || mat_id == mat("pale_heartwood") || mat_id == mat("cedar_heartwood") || mat_id == mat("dark_heartwood")) {
                        paint(chunk, q + dq, r + dr, y, 0);
                    }
                }
            }
        }
    }
}

fn scaled_spot(q: i64, r: i64, rad: i64) -> (i64, i64, i64) {
    let (sq, sr) = scaled(q, r);
    (sq, sr, rad)
}

fn chunk_get(chunk: &Chunk, q: i64, r: i64, y: i32) -> u8 {
    let q0 = chunk.cq as i64 * CHUNK as i64;
    let r0 = chunk.cr as i64 * CHUNK as i64;
    let lq = q - q0;
    let lr = r - r0;
    if (0..CHUNK as i64).contains(&lq) && (0..CHUNK as i64).contains(&lr) {
        chunk.get(lq as i32, y, lr as i32)
    } else {
        0
    }
}

fn paint(chunk: &mut Chunk, q: i64, r: i64, y: i32, mat_id: u8) {
    if !(0..LAYERS).contains(&y) {
        return;
    }
    let q0 = chunk.cq as i64 * CHUNK as i64;
    let r0 = chunk.cr as i64 * CHUNK as i64;
    let lq = q - q0;
    let lr = r - r0;
    if (0..CHUNK as i64).contains(&lq) && (0..CHUNK as i64).contains(&lr) {
        if y == SURF && chunk.get(lq as i32, SURF, lr as i32) == 0 && mat_id != 0 {
            for yy in BOT..SURF {
                chunk.set(lq as i32, yy, lr as i32, if yy >= SURF - 1 { id::LOAM } else { id::STONE });
            }
        }
        chunk.set(lq as i32, y, lr as i32, mat_id);
    }
}

fn plaza(chunk: &mut Chunk) {
    let terra = mat("pearl_terrazzo");
    let tile = mat("honey_patterned_tile");
    let ink = mat("ink_patterned_tile");
    let rad = scaled_rad(7);
    for dq in -rad..=rad {
        for dr in -rad..=rad {
            if hex_distance(0, 0, dq, dr) > rad || !in_land(dq, dr) {
                continue;
            }
            let ring = hex_distance(0, 0, dq, dr);
            let floor = if ring + 2 >= rad { ink } else if ring >= 3 { tile } else { terra };
            paint(chunk, dq, dr, SURF, floor);
            paint(chunk, dq, dr, SURF + 1, 0);
            paint(chunk, dq, dr, SURF + 2, 0);
        }
    }
    let ivory = mat("ivory_plaster");
    let fountain = scaled(0, 6);
    for (dq, dr) in std::iter::once((0, 0)).chain(DIRS.iter().copied()) {
        paint(chunk, fountain.0 + dq as i64, fountain.1 + dr as i64, SURF, ivory);
    }
    paint(chunk, fountain.0, fountain.1, SURF, mat("pewter"));
    paint(chunk, fountain.0, fountain.1, SURF + 1, id::WATER);
    for (dq, dr) in DIRS {
        paint(chunk, fountain.0 + dq as i64, fountain.1 + dr as i64, SURF + 1, mat("tide_stained_glass"));
        paint(chunk, fountain.0, fountain.1, SURF + 2, 0);
    }
    for (q, r, name) in [(7, 3, "rose_banner"), (7, 5, "honey_banner"), (-6, 5, "sky_banner"), (8, 1, "leaf_banner"), (-7, 3, "rose_banner")] {
        let (sq, sr) = scaled(q, r);
        paint(chunk, sq, sr, SURF + 1, mat(name));
    }
    paint(chunk, scaled(3, 2).0, scaled(3, 2).1, SURF + 1, mat("bedroll"));
    paint(chunk, scaled(2, 3).0, scaled(2, 3).1, SURF + 1, mat("glowstick"));
}

fn stations(chunk: &mut Chunk) {
    for (q, r, h) in [(32, -12, 8), (36, -12, 7), (37, -9, 8), (31, -6, 7), (38, -6, 6), (30, -11, 7)] {
        let (sq, sr) = scaled(q, r);
        tree(chunk, sq, sr, h);
    }
    for (q, r) in [(35, -5), (36, -5), (36, -4), (37, -5)] {
        let (sq, sr) = scaled(q, r);
        paint(chunk, sq, sr, SURF, id::STONE);
        paint(chunk, sq, sr, SURF + 1, mat("cobble"));
        paint(chunk, sq, sr, SURF + 2, id::STONE);
    }
    let shop = scaled(58, 4);
    workshop(chunk, shop.0, shop.1);
    let ada = scaled(72, 18);
    workshop(chunk, ada.0, ada.1);
    let kiln = scaled(60, 28);
    kiln_hall(chunk, kiln.0, kiln.1);
    let house = scaled(38, 48);
    practice_house(chunk, house.0, house.1);
    for (q, r, rad) in pond_cells() {
        pond(chunk, q, r, rad);
    }
    let dock = scaled(6, 54);
    for (q, r) in [(6, 54), (6, 55), (7, 54), (7, 56), (8, 56), (8, 57)] {
        let (sq, sr) = local(dock, q, r, 6, 54);
        paint(chunk, sq, sr, SURF, id::PLANKS);
        paint(chunk, sq, sr, SURF + 1, 0);
    }
    let lattice = local(dock, 6, 56, 6, 54);
    paint(chunk, lattice.0, lattice.1, SURF + 1, mat("wood_lattice"));
    let banner_a = local(dock, 9, 57, 6, 54);
    let banner_b = local(dock, 5, 54, 6, 54);
    paint(chunk, banner_a.0, banner_a.1, SURF + 1, mat("sky_banner"));
    paint(chunk, banner_b.0, banner_b.1, SURF + 1, mat("sky_banner"));
    farm(chunk);
    shrine(chunk);
    bridge(chunk);
    chest_alcove(chunk);
    pasture(chunk);
    campfire(chunk);
    dusk_pen(chunk);
    meadow_yard(chunk);
}

fn farm(chunk: &mut Chunk) {
    let origin = scaled(-26, 41);
    for (q, r) in [(-28, 40), (-27, 40), (-26, 40), (-25, 40), (-28, 41), (-27, 41), (-26, 41), (-25, 41), (-27, 42), (-26, 42), (-25, 42), (-24, 40), (-24, 41)] {
        let (sq, sr) = local(origin, q, r, -26, 41);
        paint(chunk, sq, sr, SURF, mat("farmland"));
        paint(chunk, sq, sr, SURF + 1, 0);
    }
    let wheat_a = local(origin, -28, 40, -26, 41);
    let berry = local(origin, -25, 41, -26, 41);
    let wheat_b = local(origin, -26, 42, -26, 41);
    paint(chunk, wheat_a.0, wheat_a.1, SURF + 1, mat("skywheat"));
    paint(chunk, berry.0, berry.1, SURF + 1, mat("berry_crop"));
    paint(chunk, wheat_b.0, wheat_b.1, SURF + 1, mat("skywheat"));
    // Keep a pool within two cells so planted seeds sit on wet soil.
    for (dq, dr) in [(3, 0), (3, 1), (4, 0)] {
        paint(chunk, origin.0 + dq, origin.1 + dr, SURF - 1, id::STONE);
        paint(chunk, origin.0 + dq, origin.1 + dr, SURF, id::WATER);
        paint(chunk, origin.0 + dq, origin.1 + dr, SURF + 1, 0);
    }
}

fn shrine(chunk: &mut Chunk) {
    let dusk = mat("dusk_plaster");
    let (cx, cr) = scaled(6, -32);
    for dq in -4..=4 {
        for dr in -4..4 {
            if hex_distance(0, 0, dq, dr) <= 4 {
                paint(chunk, cx + dq, cr + dr, SURF, dusk);
            }
        }
    }
    paint(chunk, cx, cr, SURF + 1, 0);
    let stone = waystone();
    let well = tidewell();
    paint(chunk, stone.0, stone.1, SURF + 1, mat("waystone"));
    paint(chunk, well.0, well.1, SURF + 1, mat("tidewell"));
    let lamp = local((cx, cr), 8, -34, 6, -32);
    paint(chunk, lamp.0, lamp.1, SURF + 1, mat("violet_crystal_lamp"));
    let knoll = scaled(10, -58);
    paint(chunk, knoll.0, knoll.1, SURF + 3, mat("carved_stone"));
    paint(chunk, knoll.0, knoll.1, SURF + 4, mat("waystone"));
    for (dq, dr) in DIRS {
        paint(chunk, knoll.0 + dq as i64, knoll.1 + dr as i64, SURF + 3, mat("carved_stone"));
        paint(chunk, knoll.0 + dq as i64, knoll.1 + dr as i64, SURF + 4, 0);
    }
    paint(chunk, knoll.0, knoll.1 - 2, SURF + 4, dusk);
    paint(chunk, knoll.0, knoll.1 - 2, SURF + 5, dusk);
    paint(chunk, knoll.0, knoll.1 - 2, SURF + 6, mat("cosmic_star"));
}

fn tree(chunk: &mut Chunk, q: i64, r: i64, h: i32) {
    for i in 0..h {
        paint(chunk, q, r, SURF + 1 + i, id::HEARTWOOD);
    }
    for (dq, dr) in std::iter::once((0, 0)).chain(DIRS.iter().copied()) {
        for dy in h - 2..h + 2 {
            if dq == 0 && dr == 0 && dy < h {
                continue;
            }
            paint(chunk, q + dq as i64, r + dr as i64, SURF + 1 + dy, id::CANOPY);
        }
    }
}

fn workshop(chunk: &mut Chunk, q: i64, r: i64) {
    let plaster = mat("blush_plaster");
    let stain = mat("rose_stained_glass");
    for dq in -3..=3 {
        for dr in -3..3 {
            let floor = if dq == 0 && dr == 0 { mat("honey_patterned_tile") } else { plaster };
            paint(chunk, q + dq, r + dr, SURF, floor);
            paint(chunk, q + dq, r + dr, SURF + 1, 0);
            paint(chunk, q + dq, r + dr, SURF + 2, 0);
        }
    }
    for dq in -3..=3 {
        for dr in -3..3 {
            let edge = dq == -3 || dq == 3 || dr == -3;
            if edge {
                let win = (dr == -3 && (dq == -1 || dq == 1)) || ((dq == -3 || dq == 3) && dr == -1);
                paint(chunk, q + dq, r + dr, SURF + 1, plaster);
                paint(chunk, q + dq, r + dr, SURF + 2, if win { stain } else { plaster });
            }
            paint(chunk, q + dq, r + dr, SURF + 3, plaster);
        }
    }
    paint(chunk, q, r, SURF + 1, mat("tinker_bench"));
    paint(chunk, q - 3, r + 2, SURF + 1, mat("rose_banner"));
    paint(chunk, q + 3, r + 2, SURF + 1, mat("rose_banner"));
}

fn kiln_hall(chunk: &mut Chunk, q: i64, r: i64) {
    let brick = mat("ochre_bricks");
    let iron = mat("wrought_iron");
    for dq in -3..=3 {
        for dr in -3..3 {
            paint(chunk, q + dq, r + dr, SURF, brick);
            paint(chunk, q + dq, r + dr, SURF + 1, 0);
            paint(chunk, q + dq, r + dr, SURF + 2, 0);
            let edge = dq == -3 || dq == 3 || dr == -3;
            if edge {
                paint(chunk, q + dq, r + dr, SURF + 1, brick);
                paint(chunk, q + dq, r + dr, SURF + 2, if dq == 0 && dr == -3 { iron } else { brick });
            }
            paint(chunk, q + dq, r + dr, SURF + 3, brick);
            if dq.abs() == 3 || dr == -3 {
                paint(chunk, q + dq, r + dr, SURF + 4, brick);
            }
        }
    }
    paint(chunk, q, r, SURF + 1, mat("kiln"));
    paint(chunk, q + 2, r - 1, SURF + 1, mat("brass"));
}

fn practice_house(chunk: &mut Chunk, q: i64, r: i64) {
    let plaster = mat("sage_plaster");
    let stain = mat("sky_stained_glass");
    for dq in -3..=3 {
        for dr in -2..=2 {
            paint(chunk, q + dq, r + dr, SURF, plaster);
            let edge = dq == -3 || dq == 3 || dr == -2 || dr == 2;
            let door = dr == 2 && dq == 0;
            if edge && !door {
                let win = ((dr == -2 || dr == 2) && (-2..=2).contains(&dq)) || ((dq == -3 || dq == 3) && dr == 0);
                paint(chunk, q + dq, r + dr, SURF + 1, plaster);
                paint(chunk, q + dq, r + dr, SURF + 2, if win { stain } else { plaster });
                paint(chunk, q + dq, r + dr, SURF + 3, plaster);
                paint(chunk, q + dq, r + dr, SURF + 4, if win { stain } else { plaster });
            }
            if door {
                paint(chunk, q + dq, r + dr, SURF + 1, mat("door"));
                paint(chunk, q + dq, r + dr, SURF + 2, mat("door"));
                paint(chunk, q + dq, r + dr, SURF + 3, plaster);
            }
            paint(chunk, q + dq, r + dr, SURF + 5, plaster);
        }
    }
    for y in SURF + 1..SURF + 6 {
        paint(chunk, q - 4, r, y, mat("ladder"));
    }
}

fn pond(chunk: &mut Chunk, q0: i64, r0: i64, rad: i64) {
    for dq in -rad..=rad {
        for dr in -rad..=rad {
            if hex_distance(0, 0, dq, dr) <= rad {
                let (q, r) = (q0 + dq, r0 + dr);
                paint(chunk, q, r, SURF - 2, id::STONE);
                paint(chunk, q, r, SURF - 1, id::WATER);
                paint(chunk, q, r, SURF, 0);
            }
        }
    }
}

fn bridge(chunk: &mut Chunk) {
    let plank = mat("pale_planks");
    let rail = mat("wood_lattice");
    let post = mat("brass");
    let a = scaled(8, -38);
    let b = scaled(8, -48);
    for (q, r) in hex_line(a.0, a.1, b.0, b.1) {
        paint(chunk, q, r, SURF, plank);
        paint(chunk, q, r, SURF + 1, 0);
        paint(chunk, q, r, SURF + 2, 0);
        for y in SURF - 4..SURF {
            paint(chunk, q, r, y, if y == SURF - 4 { post } else { plank });
        }
        for (dq, dr) in DIRS.iter().take(2) {
            paint(chunk, q + *dq as i64, r + *dr as i64, SURF, plank);
            paint(chunk, q + *dq as i64, r + *dr as i64, SURF + 1, rail);
        }
    }
    paint(chunk, a.0, a.1, SURF + 1, post);
    paint(chunk, b.0, b.1, SURF + 1, post);
    paint(chunk, b.0, b.1, SURF + 2, mat("sky_crystal_lamp"));
}

fn chest_alcove(chunk: &mut Chunk) {
    let (q, r) = scaled(78, 48);
    let plaster = mat("ivory_plaster");
    for dq in -3..=3 {
        for dr in -2..=2 {
            paint(chunk, q + dq, r + dr, SURF, plaster);
            paint(chunk, q + dq, r + dr, SURF + 1, 0);
        }
    }
    paint(chunk, q - 1, r, SURF + 1, mat("chest"));
    paint(chunk, q + 1, r, SURF + 1, mat("chest"));
    paint(chunk, q, r - 2, SURF + 1, mat("honey_crystal_lamp"));
}

fn pasture(chunk: &mut Chunk) {
    let (q, r) = scaled(88, -8);
    for dq in -6..=6 {
        for dr in -5..=5 {
            if hex_distance(0, 0, dq, dr) == 6 {
                paint(chunk, q + dq, r + dr, SURF + 1, mat("wood_lattice"));
            }
        }
    }
    paint(chunk, q, r + 6, SURF + 1, 0);
}

fn campfire(chunk: &mut Chunk) {
    let (q, r) = scaled(92, 62);
    paint(chunk, q, r, SURF, mat("cobble"));
    paint(chunk, q, r, SURF + 1, mat("honey_crystal_lamp"));
    paint(chunk, q + 2, r, SURF + 1, mat("kiln"));
    for (dq, dr) in DIRS {
        paint(chunk, q + dq as i64, r + dr as i64, SURF, mat("cobble"));
    }
}

fn dusk_pen(chunk: &mut Chunk) {
    let (q, r) = scaled(-52, -18);
    let dusk = mat("dusk_plaster");
    for dq in -5..=5 {
        for dr in -5..=5 {
            if hex_distance(0, 0, dq, dr) <= 5 {
                paint(chunk, q + dq, r + dr, SURF, dusk);
            }
            if hex_distance(0, 0, dq, dr) == 5 {
                paint(chunk, q + dq, r + dr, SURF + 1, mat("wrought_iron"));
                paint(chunk, q + dq, r + dr, SURF + 2, mat("wrought_iron"));
            }
        }
    }
    paint(chunk, q, r + 5, SURF + 1, 0);
    paint(chunk, q, r + 5, SURF + 2, 0);
    paint(chunk, q - 3, r, SURF + 1, mat("violet_crystal_lamp"));
    paint(chunk, q + 3, r, SURF + 1, mat("bedroll"));
}

fn meadow_yard(chunk: &mut Chunk) {
    let (q, r) = scaled(-48, 8);
    for dq in -5..=5 {
        for dr in -5..=5 {
            if hex_distance(0, 0, dq, dr) <= 5 {
                paint(chunk, q + dq, r + dr, SURF, id::TURF);
                if hash(q + dq, r + dr) % 5 == 0 {
                    paint(chunk, q + dq, r + dr, SURF + 1, mat("wildflower"));
                }
            }
        }
    }
}

fn scenery(chunk: &mut Chunk) {
    let q0 = chunk.cq as i64 * CHUNK as i64;
    let r0 = chunk.cr as i64 * CHUNK as i64;
    for lq in 0..CHUNK {
        for lr in 0..CHUNK {
            let q = q0 + lq as i64;
            let r = r0 + lr as i64;
            if !in_land(q, r) || near_lesson(q, r) || is_pond(q, r) {
                continue;
            }
            let h = hash(q, r);
            if h % 41 == 0 {
                tree(chunk, q, r, 5 + (h % 4) as i32);
            } else if h % 23 == 0 && chunk.get(lq, SURF + 1, lr) == 0 {
                paint(chunk, q, r, SURF + 1, mat("wildflower"));
            }
        }
    }
    // A few small cottages on the grown rim.
    for (q, r) in [scaled(-8, -8), scaled(18, 78), scaled(-36, 52)] {
        cottage(chunk, q, r);
    }
}

fn cottage(chunk: &mut Chunk, q: i64, r: i64) {
    if !in_land(q, r) {
        return;
    }
    let plaster = mat("sage_plaster");
    for dq in -2..=2 {
        for dr in -2..=2 {
            paint(chunk, q + dq, r + dr, SURF, plaster);
            let edge = dq.abs() == 2 || dr.abs() == 2;
            if edge && !(dr == 2 && dq == 0) {
                paint(chunk, q + dq, r + dr, SURF + 1, plaster);
                paint(chunk, q + dq, r + dr, SURF + 2, plaster);
            }
            paint(chunk, q + dq, r + dr, SURF + 3, mat("cedar_planks"));
        }
    }
    paint(chunk, q, r + 2, SURF + 1, mat("door"));
    paint(chunk, q, r + 2, SURF + 2, mat("door"));
}

fn solidify(chunk: &mut Chunk) {
    let q0 = chunk.cq as i64 * CHUNK as i64;
    let r0 = chunk.cr as i64 * CHUNK as i64;
    for lq in 0..CHUNK {
        for lr in 0..CHUNK {
            let q = q0 + lq as i64;
            let r = r0 + lr as i64;
            if !in_land(q, r) {
                continue;
            }
            for y in BOT..SURF - 1 {
                if chunk.get(lq, y, lr) == 0 {
                    chunk.set(lq, y, lr, id::STONE);
                }
            }
            if chunk.get(lq, SURF - 1, lr) == 0 {
                chunk.set(lq, SURF - 1, lr, id::LOAM);
            }
            if !is_pond(q, r) && chunk.get(lq, SURF, lr) == 0 {
                chunk.set(lq, SURF, lr, id::TURF);
            }
        }
    }
}

pub fn land_cells() -> usize {
    let mut n = 0;
    for q in -120..170 {
        for r in -140..170 {
            if in_land(q, r) {
                n += 1;
            }
        }
    }
    n
}

pub fn chunk_range() -> (i32, i32, i32, i32) {
    (-8, 10, -9, 10)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::LAYERS;

    fn gather() -> Vec<Chunk> {
        let (q0, q1, r0, r1) = chunk_range();
        let mut out = Vec::new();
        for cq in q0..=q1 {
            for cr in r0..=r1 {
                let q_lo = cq as i64 * CHUNK as i64;
                let r_lo = cr as i64 * CHUNK as i64;
                let mut land = false;
                'scan: for lq in 0..CHUNK as i64 {
                    for lr in 0..CHUNK as i64 {
                        if in_land(q_lo + lq, r_lo + lr) {
                            land = true;
                            break 'scan;
                        }
                    }
                }
                if land {
                    out.push(generate(cq, cr));
                }
            }
        }
        out
    }

    fn cell(chunks: &[Chunk], q: i64, r: i64, y: i32) -> u8 {
        let cq = q.div_euclid(CHUNK as i64) as i32;
        let cr = r.div_euclid(CHUNK as i64) as i32;
        let Some(chunk) = chunks.iter().find(|c| c.cq == cq && c.cr == cr) else { return 0 };
        let lq = (q - cq as i64 * CHUNK as i64) as i32;
        let lr = (r - cr as i64 * CHUNK as i64) as i32;
        chunk.get(lq, y, lr)
    }

    #[test]
    fn land_is_about_three_times_the_old_footprint() {
        assert!(in_land(0, 0));
        let knoll = scaled(10, -58);
        assert!(in_land(knoll.0, knoll.1));
        let gap_r = ((-44.0) * SCALE).round() as i64;
        assert!(!in_land(0, gap_r), "bridge gap should stay open away from the span");
        let home = generate(0, 0);
        assert_eq!(home.get(0, SURF, 0), mat("pearl_terrazzo"));
        assert_eq!(home.get(0, SURF + 1, scaled(0, 6).1 as i32), id::WATER);
        let span = scaled(8, -44);
        let cq = span.0.div_euclid(CHUNK as i64) as i32;
        let cr = span.1.div_euclid(CHUNK as i64) as i32;
        let bridge = generate(cq, cr);
        let lq = (span.0 - cq as i64 * CHUNK as i64) as i32;
        let lr = (span.1 - cr as i64 * CHUNK as i64) as i32;
        assert_eq!(bridge.get(lq, SURF, lr), mat("pale_planks"), "scaled bridge span");
        let n = land_cells();
        let ratio = n as f64 / OLD_LAND_CELLS as f64;
        assert!(ratio > 2.6 && ratio < 3.6, "land {n} ratio {ratio}");
    }

    #[test]
    fn tutorial_generates_deterministically() {
        let a = generate(0, 0);
        let b = generate(0, 0);
        assert_eq!(a.pack_blocks(), b.pack_blocks());
        let c = generate(2, -3);
        let d = generate(2, -3);
        assert_eq!(c.pack_blocks(), d.pack_blocks());
    }

    #[test]
    fn every_lesson_area_exists_on_solid_land() {
        let chunks = gather();
        for area in areas() {
            assert!(in_land(area.q, area.r), "{} not on land", area.name);
            let mut found = false;
            for y in BOT..=SURF + 6 {
                if cell(&chunks, area.q, area.r, y) != 0 {
                    found = true;
                    break;
                }
            }
            assert!(found, "{} has no blocks", area.name);
            assert!(cell(&chunks, area.q, area.r, BOT) != 0, "{} missing base", area.name);
        }
        let mut star = false;
        let clock = clocktower();
        for y in SURF..=SURF + 50 {
            if cell(&chunks, clock.0, clock.1, y) == mat("cosmic_star") {
                star = true;
            }
        }
        assert!(star, "clocktower star");
        let _ = clock;
        assert_eq!(cell(&chunks, 0, 0, SURF), mat("pearl_terrazzo"));
    }

    #[test]
    fn island_has_no_holes_and_stays_in_world_bounds() {
        let chunks = gather();
        for q in -120..170 {
            for r in -140..170 {
                if !in_land(q, r) {
                    continue;
                }
                assert!(cell(&chunks, q, r, BOT) != 0, "hole at {q},{r} bot");
                for y in BOT..SURF - 1 {
                    assert!(cell(&chunks, q, r, y) != 0, "missing block {q},{r},{y}");
                }
                if !is_pond(q, r) {
                    let top = cell(&chunks, q, r, SURF);
                    let under = cell(&chunks, q, r, SURF - 1);
                    assert!(top != 0 || under == id::WATER, "open surface {q},{r}");
                }
                assert!(SURF + 6 < LAYERS);
            }
        }
        assert!(SURF + 50 < LAYERS);
        assert!(BOT > 0);
    }

    #[test]
    fn stations_and_new_yards_place_real_blocks() {
        let chunks = gather();
        let shop = scaled(58, 4);
        assert_eq!(cell(&chunks, shop.0, shop.1, SURF + 1), mat("tinker_bench"));
        let ada = scaled(72, 18);
        assert_eq!(cell(&chunks, ada.0, ada.1, SURF + 1), mat("tinker_bench"));
        let kiln = scaled(60, 28);
        assert_eq!(cell(&chunks, kiln.0, kiln.1, SURF + 1), mat("kiln"));
        let house = scaled(38, 48);
        assert_eq!(cell(&chunks, house.0, house.1 + 2, SURF + 1), mat("door"));
        let farm = scaled(-26, 41);
        assert_eq!(cell(&chunks, farm.0, farm.1, SURF), mat("farmland"), "farm soil");
        assert_eq!(cell(&chunks, farm.0 + 3, farm.1, SURF), id::WATER, "farm pool");
        let gloom = practice_gloom();
        assert!(in_land(gloom.0, gloom.1));
        assert_eq!(areas().len(), 15);
        assert_eq!(guides().len(), 15);
        for (i, line) in guides().iter().enumerate() {
            assert!(line.1.len() < 110, "prompt {i} too long: {}", line.1);
        }
        assert!(guides()[2].1.contains('E'));
        assert!(!guides().iter().any(|g| g.1.contains("Press C")));
    }

    #[test]
    fn lesson_route_reaches_every_yard() {
        use std::collections::{HashSet, VecDeque};
        let mut seen = HashSet::new();
        let mut q = VecDeque::new();
        seen.insert((0, 0));
        q.push_back((0, 0));
        while let Some((cq, cr)) = q.pop_front() {
            for (dq, dr) in DIRS {
                let next = (cq + dq as i64, cr + dr as i64);
                if seen.insert(next) && in_land(next.0, next.1) {
                    q.push_back(next);
                }
            }
        }
        for area in areas() {
            assert!(seen.contains(&(area.q, area.r)), "{} is cut off from the plaza", area.name);
        }
        let clock = clocktower();
        assert!(seen.contains(&clock), "clocktower is cut off from the plaza");
    }
}
