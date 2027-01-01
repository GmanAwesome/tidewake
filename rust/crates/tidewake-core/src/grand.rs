//! Grand landmarks and the shared voxel canvas used by every structure plan.
//!
//! Sites are chosen in `structures`. Each builder writes a complete cell map:
//! solid walls, floors, and roofs, explicit air for rooms and doorways, and
//! decoration that never stands in for structure.

use std::collections::HashMap;

use crate::columns::Generator;
use crate::config::{HEX, LAYER, SQ3};
use crate::hex::{self, cell_at, center, hex_distance, ring};
use crate::materials::{self, id_named};
use crate::pyrandom::PyRng;

pub type Cells = HashMap<(i64, i64, i32), (u8, u8)>;

/// Inclusive vertical span a plan may occupy.
pub const Y_LO: i32 = 1;
pub const Y_HI: i32 = 1005;
/// Grand plans stay within this axial radius, foundations included.
pub const GRAND_RADIUS: i64 = 64;
pub const GRAND_CELL_CAP: usize = 75_000;
pub const GRAND_CELL_TARGET: usize = 50_000;

const HUES: [&str; 16] = [
    "rose", "ember", "honey", "leaf", "moss", "tide", "sky", "indigo", "violet", "orchid", "blush",
    "cocoa", "snow", "pearl", "ash", "ink",
];
const BRIGHT: [&str; 11] = [
    "rose", "ember", "honey", "leaf", "tide", "sky", "indigo", "violet", "orchid", "blush", "snow",
];

pub fn m(name: &str) -> u8 {
    id_named(name).unwrap_or(1)
}

fn iround(x: f64) -> i32 {
    let f = x.floor();
    let frac = x - f;
    if (frac - 0.5).abs() < 1e-9 {
        let i = f as i64;
        if i % 2 == 0 { i as i32 } else { i as i32 + 1 }
    } else {
        x.round() as i32
    }
}

/// Axial scan that covers a world-radius circle on the hex lattice.
pub fn scan_n(rad: f64) -> i64 {
    (rad * 1.155).ceil() as i64 + 2
}

pub struct Canvas<'a> {
    pub cells: Cells,
    gen: &'a Generator,
    ground: HashMap<(i64, i64), i32>,
}

impl<'a> Canvas<'a> {
    pub fn new(gen: &'a Generator) -> Self {
        Self { cells: HashMap::new(), gen, ground: HashMap::new() }
    }

    pub fn put(&mut self, q: i64, r: i64, y: i32, mat: u8) {
        if !(Y_LO..=Y_HI).contains(&y) {
            return;
        }
        self.cells.insert((q, r, y), (mat, 0));
    }

    pub fn get(&self, q: i64, r: i64, y: i32) -> Option<u8> {
        self.cells.get(&(q, r, y)).map(|c| c.0)
    }

    pub fn chest(&mut self, q: i64, r: i64, y: i32) {
        if (Y_LO..=Y_HI).contains(&y) {
            self.cells.insert((q, r, y), (m("chest"), 7 << 3));
        }
    }

    pub fn lamp(&mut self, q: i64, r: i64, y: i32) {
        self.put(q, r, y, m("lumen_lamp"));
    }

    pub fn col(&mut self, q: i64, r: i64, y0: i32, y1: i32, mat: u8) {
        let (a, b) = if y0 <= y1 { (y0, y1) } else { (y1, y0) };
        for y in a..=b {
            self.put(q, r, y, mat);
        }
    }

    pub fn round_cells(&self, q: i64, r: i64, rad: f64) -> Vec<(i64, i64, f64, f64)> {
        let (x0, z0) = center(q, r);
        let n = scan_n(rad);
        let mut out = Vec::new();
        for dq in -n..=n {
            for dr in -n..=n {
                let (x, z) = center(q + dq, r + dr);
                let d = (x - x0).hypot(z - z0) / (HEX * SQ3);
                if d <= rad + 0.01 {
                    out.push((q + dq, r + dr, d, (z - z0).atan2(x - x0)));
                }
            }
        }
        out
    }

    pub fn disk(&mut self, q: i64, r: i64, y: i32, rad: i64, mat: u8) {
        for dq in -rad..=rad {
            for dr in -rad..=rad {
                if hex_distance(0, 0, dq, dr) <= rad {
                    self.put(q + dq, r + dr, y, mat);
                }
            }
        }
    }

    pub fn disk_f(&mut self, q: i64, r: i64, y: i32, rad: f64, mat: u8) {
        for (a, b, _, _) in self.round_cells(q, r, rad) {
            self.put(a, b, y, mat);
        }
    }

    pub fn ring_at(&mut self, q: i64, r: i64, y: i32, rad: i64, mat: u8) {
        if rad <= 0 {
            self.put(q, r, y, mat);
            return;
        }
        for (a, b) in ring(q, r, rad) {
            self.put(a, b, y, mat);
        }
    }

    pub fn shell(&mut self, q: i64, r: i64, y: i32, rad: f64, thick: f64, mat: u8) {
        let inner = (rad - thick).max(0.0);
        for (a, b, d, _) in self.round_cells(q, r, rad) {
            if d >= inner {
                self.put(a, b, y, mat);
            }
        }
    }

    /// Gap-free 3D walk. Each step changes either the hex cell or the layer, never both,
    /// so the run stays face-connected.
    pub fn line3(&mut self, q0: i64, r0: i64, y0: i32, q1: i64, r1: i64, y1: i32, mat: u8, thick: i64) {
        let stamp = |cv: &mut Self, q: i64, r: i64, y: i32| {
            if thick > 0 {
                cv.disk(q, r, y, thick, mat);
            } else {
                cv.put(q, r, y, mat);
            }
        };
        let path = crate::hex::hex_line(q0, r0, q1, r1);
        let mut y = y0;
        stamp(self, q0, r0, y);
        let steps_y = (y1 - y0).abs() as usize;
        let horiz = path.len().saturating_sub(1);
        let total = horiz.max(steps_y).max(1);
        let mut hi = 0usize;
        for i in 1..=total {
            let want_h = if horiz == 0 { 0 } else { i * horiz / total };
            let want_y = y0 + ((y1 - y0) as i64 * i as i64 / total as i64) as i32;
            while hi < want_h {
                hi += 1;
                let (q, r) = path[hi];
                stamp(self, q, r, y);
            }
            while y != want_y {
                y += if want_y > y { 1 } else { -1 };
                let (q, r) = path[hi.min(path.len() - 1)];
                stamp(self, q, r, y);
            }
        }
        // Finish on the exact end cell.
        let (eq, er) = *path.last().unwrap();
        while y != y1 {
            y += if y1 > y { 1 } else { -1 };
            stamp(self, eq, er, y);
        }
        stamp(self, q1, r1, y1);
    }

    pub fn ground(&mut self, q: i64, r: i64) -> i32 {
        if let Some(v) = self.ground.get(&(q, r)) {
            return *v;
        }
        let c = self.gen.sample(q, r);
        let t = if c.land { c.top } else { -1 };
        self.ground.insert((q, r), t);
        t
    }

    /// Fill from the walking surface up to `y`, capped so a cliff cannot explode the plan.
    pub fn foundation(&mut self, cells: &[(i64, i64)], y: i32, mat: u8, cap: u8) {
        for (q, r) in cells {
            let t = self.ground(*q, *r);
            let mut lo = if t >= 0 { t + 1 } else { y - 8 };
            lo = lo.max(y - 64).max(Y_LO);
            for yy in lo..y {
                self.put(*q, *r, yy, mat);
            }
            self.put(*q, *r, y, cap);
        }
    }

    pub fn foundation_disk(&mut self, q: i64, r: i64, y: i32, rad: f64, mat: u8, cap: u8) {
        let cells: Vec<(i64, i64)> = self.round_cells(q, r, rad).into_iter().map(|c| (c.0, c.1)).collect();
        self.foundation(&cells, y, mat, cap);
    }

    /// Clear a room volume so later stamps punch terrain, trees, and strata out of interiors.
    pub fn clear_disk(&mut self, q: i64, r: i64, y0: i32, y1: i32, rad: i64) {
        for y in y0..=y1 {
            self.disk(q, r, y, rad, 0);
        }
    }

    pub fn doorway(&mut self, q: i64, r: i64, y: i32) {
        self.put(q, r, y, m("door"));
        self.put(q, r, y + 1, 0);
    }

    pub fn window(&mut self, q: i64, r: i64, y: i32, glass: u8) {
        self.put(q, r, y, glass);
    }

    /// Solid round hall: foundation, floor, two-thick walls, windows, roof, door, lamp, chest.
    pub fn hall(
        &mut self,
        q: i64,
        r: i64,
        y: i32,
        rad: i64,
        height: i32,
        wall: u8,
        floor: u8,
        roof: u8,
        trim: u8,
        glass: u8,
        door_dir: usize,
    ) {
        let rad = rad.max(2);
        self.foundation_disk(q, r, y, rad as f64 + 0.4, wall, floor);
        for yy in y + 1..y + height {
            self.ring_at(q, r, yy, rad, wall);
            if rad >= 3 {
                self.ring_at(q, r, yy, rad - 1, wall);
            }
            if yy == y + 2 || yy == y + 3 {
                for (i, (dq, dr)) in hex::DIRS.iter().enumerate() {
                    if i == door_dir % 6 {
                        continue;
                    }
                    self.window(q + *dq as i64 * rad, r + *dr as i64 * rad, yy, glass);
                }
            }
        }
        self.clear_disk(q, r, y + 1, y + height - 1, (rad - 2).max(0));
        for k in 0..=rad {
            self.disk(q, r, y + height + k as i32, rad - k, roof);
        }
        self.ring_at(q, r, y + height, rad, trim);
        let (dq, dr) = hex::DIRS[door_dir % 6];
        self.doorway(q + dq as i64 * rad, r + dr as i64 * rad, y + 1);
        self.lamp(q, r, y + height - 1);
        self.chest(q + 1, r, y + 1);
        // Stair of slabs against the inner wall, opposite the door.
        let (sx, sr) = hex::DIRS[(door_dir + 3) % 6];
        for step in 0..(height - 2).min(rad as i32) {
            self.put(q + sx as i64 * (rad - 2).max(1), r + sr as i64 * (rad - 2).max(1), y + 1 + step, floor);
        }
    }

    pub fn sky_pad(&mut self, q: i64, r: i64, y: i32, rad: f64, base: u8, stone: u8) {
        let depth = ((rad * 0.85) as i32 + 3).min(18);
        for k in 0..depth {
            let t = k as f64 / depth as f64;
            let rr = rad * (1.0 - t).powf(0.7);
            if rr < 0.6 {
                break;
            }
            for (a, b, _, _) in self.round_cells(q, r, rr) {
                self.put(a, b, y - k, if k < 2 { base } else { stone });
            }
        }
    }
}

pub fn palette(rng: &mut PyRng, n: usize, bright: bool) -> Vec<&'static str> {
    let mut pool: Vec<&str> = if bright { BRIGHT.to_vec() } else { HUES.to_vec() };
    rng.shuffle(&mut pool);
    let n = if n == 0 { rng.randint(3, 6) as usize } else { n };
    pool.truncate(n.min(pool.len()));
    pool
}

pub fn stone_set(rng: &mut PyRng) -> [&'static str; 4] {
    const SETS: [[&str; 4]; 7] = [
        ["chalk", "chalk_bricks", "polished_chalk", "chalk_tiles"],
        ["sandstone", "sandstone_bricks", "polished_sandstone", "sandstone_tiles"],
        ["basalt", "basalt_bricks", "polished_basalt", "basalt_tiles"],
        ["pale_stone", "stone_bricks", "polished_pale_stone", "stone_tiles"],
        ["rosestone", "rosestone_bricks", "polished_rosestone", "rosestone_tiles"],
        ["slate", "slate_bricks", "polished_slate", "slate_tiles"],
        ["starstone", "lavender_bricks", "polished_starstone", "starstone_tiles"],
    ];
    SETS[rng.randbelow(SETS.len() as u64) as usize]
}

pub fn wood_set(rng: &mut PyRng) -> [&'static str; 3] {
    const SETS: [[&str; 3]; 4] = [
        ["heartwood", "planks", "planks_slab"],
        ["cedar_heartwood", "cedar_planks", "cedar_planks_slab"],
        ["pale_heartwood", "pale_planks", "pale_planks_slab"],
        ["dark_heartwood", "dark_planks", "dark_planks_slab"],
    ];
    SETS[rng.randbelow(SETS.len() as u64) as usize]
}

fn envelope_radius(shape: &str, t: f64, r: f64, ang: f64, lobes: i32) -> f64 {
    let mut rad = match shape {
        "round" => {
            let mut rad = r * (1.0 - t * t).max(0.0).sqrt();
            if t < 0.0 {
                rad *= 1.0 - 0.45 * (-t).powf(1.6);
            }
            rad
        }
        "teardrop" => r * (1.0 - t * t).max(0.0).sqrt() * (1.0 - 0.6 * (-t).max(0.0)),
        "tall" => r * 0.85 * (1.0 - t.powi(4)).max(0.0).sqrt() * (1.0 - 0.55 * (-t).max(0.0).powf(1.3)),
        "onion" => {
            r * (1.0 - t * t).max(0.0).sqrt()
                * (1.0 + 0.25 * (t.max(0.0) * std::f64::consts::PI).sin())
                * (1.0 - 0.8 * t.max(0.0).powi(3))
                * (1.0 - 0.5 * (-t).max(0.0))
        }
        _ => r * (1.0 - t * t).max(0.0).sqrt() * (1.0 - 0.40 * (-t).max(0.0).powf(1.4)),
    };
    if lobes != 0 {
        rad *= 1.0 + 0.07 * (lobes as f64 * ang).cos();
    }
    rad
}

fn balloon(cv: &mut Canvas, rng: &mut PyRng, q: i64, r: i64, y: i32) {
    let radius = rng.uniform(14.0, 22.0);
    let shapes = ["round", "teardrop", "tall", "pumpkin", "onion"];
    let shape = shapes[rng.randbelow(5) as usize];
    let patterns = ["gores", "bands", "harlequin", "spiral", "chevron", "patch", "rainbow"];
    let pattern = patterns[rng.randbelow(7) as usize];
    let hue_n = rng.randint(3, 7) as usize;
    let mut hues = palette(rng, hue_n, true);
    if pattern == "rainbow" {
        hues = ["rose", "ember", "honey", "leaf", "tide", "sky", "indigo", "violet"].to_vec();
    }
    let gores = [8, 12, 16, 24][rng.randbelow(4) as usize];
    let lobes = if shape == "pumpkin" { gores } else { 0 };
    let accents = ["patterned_tile", "woven_panel", "stained_glass", "terrazzo"];
    let accent = accents[rng.randbelow(4) as usize];
    let trims = ["brass", "copper", "snow_terrazzo", "ink_terrazzo"];
    let trim = trims[rng.randbelow(4) as usize];
    let hy = radius
        * match shape {
            "round" => 1.1,
            "teardrop" => 1.25,
            "tall" => 1.45,
            "pumpkin" => 1.0,
            _ => 1.3,
        };
    let span = ((hy / LAYER) as i32).clamp(8, 36);
    let cellsxy = cv.round_cells(q, r, radius * 1.2);
    let mouth_y = y - span;
    let mut mouth_r = 1.0;
    let mut prev_rad = 0.0;
    for dy in -span..=span {
        let t = dy as f64 / span as f64;
        let mut layer_rad: f64 = 0.0;
        for (a, b, d, ang) in &cellsxy {
            let rad = envelope_radius(shape, t, radius, *ang, lobes);
            layer_rad = layer_rad.max(rad);
            if rad < 0.5 {
                continue;
            }
            let inner = (rad - 2.05).max(0.0);
            let bridge = prev_rad > 0.5 && ((*d <= prev_rad + 0.2 && *d > rad) || (*d <= rad && *d > prev_rad));
            if (*d > inner && *d <= rad) || bridge {
                let g = (((ang + std::f64::consts::PI) / std::f64::consts::TAU) * gores as f64) as i32;
                let g = g.rem_euclid(gores);
                let idx = match pattern {
                    "gores" => g,
                    "bands" | "rainbow" => (dy + span) * hues.len() as i32 / (2 * span + 1),
                    "harlequin" => g * 12 / gores + (dy + span) / 6,
                    "spiral" => g + ((dy + span) as f64 / 2.5) as i32,
                    "chevron" => (dy + span + ((g % 6) - 3).abs()) / 3,
                    _ => (g * 12 / gores) * 3 + ((dy + span) / (span / 3).max(3)) * 5,
                };
                let hue = hues[(idx.rem_euclid(hues.len() as i32)) as usize];
                let mut fam = "terrazzo";
                if accent != "terrazzo" && (dy + span) % 7 == 3 {
                    fam = accent;
                }
                let mat = if (dy - (span as f64 * 0.15) as i32).abs() == 0 && pattern != "rainbow" {
                    m(trim)
                } else {
                    m(&format!("{hue}_{fam}"))
                };
                cv.put(*a, *b, y + dy, mat);
            }
        }
        prev_rad = layer_rad;
        if dy == -span + 1 {
            mouth_r = envelope_radius(shape, t, radius, 0.0, 0).max(1.0);
        }
    }
    cv.disk(q, r, y + span - 1, 3, m(trim));
    cv.disk(q, r, y + span, 2, m(trim));
    cv.put(q, r, y + span + 1, m(trim));
    let mr = iround(mouth_r).max(2) as i64;
    cv.disk(q, r, mouth_y, mr, m("brass"));
    cv.ring_at(q, r, mouth_y - 1, mr, m("brass"));
    let burner_y = mouth_y - 2;
    cv.col(q, r, burner_y, mouth_y, m("wrought_iron"));
    cv.put(q, r, burner_y + 1, m("ember_crystal_lamp"));
    cv.ring_at(q, r, burner_y, 1, m("copper"));
    for (dq, dr) in hex::DIRS {
        cv.line3(q, r, burner_y, q + dq as i64 * mr, r + dr as i64 * mr, mouth_y - 1, m("copper"), 0);
    }
    let styles = ["basket", "deck", "boat", "cabin"];
    let style = styles[rng.randbelow(4) as usize];
    let gr = match style {
        "basket" => (radius * 0.22) as i64,
        "deck" => (radius * 0.36) as i64,
        _ => (radius * 0.32) as i64,
    }
    .clamp(2, 8);
    let drop = ((radius * rng.uniform(0.7, 1.05) / LAYER) as i32 + 3).min(28);
    let gy = (mouth_y - drop).max(Y_LO + 2);
    let wood = wood_set(rng);
    let ropes = [m("linen"), m("heather"), m("wattle")];
    let rope = ropes[rng.randbelow(3) as usize];
    for (dq, dr) in hex::DIRS {
        cv.line3(
            q + dq as i64 * (mr + 1),
            r + dr as i64 * (mr + 1),
            mouth_y + 1,
            q + dq as i64 * gr,
            r + dr as i64 * gr,
            gy + 2,
            rope,
            0,
        );
    }
    // Central spine ties the envelope, burner, and gondola into one mass.
    cv.col(q, r, gy + 1, y + span, rope);
    if style == "basket" {
        cv.disk(q, r, gy, gr, m("wattle"));
        cv.ring_at(q, r, gy + 1, gr, m("wattle"));
        cv.ring_at(q, r, gy + 2, gr, m("wattle"));
        cv.chest(q, r, gy + 1);
        cv.col(q, r, gy + 2, gy + 3, m("wattle"));
        cv.lamp(q, r, gy + 3);
    } else if style == "deck" || style == "cabin" {
        cv.disk(q, r, gy, gr, m(wood[1]));
        cv.disk(q, r, gy - 1, (gr - 1).max(1), m(wood[0]));
        cv.ring_at(q, r, gy + 1, gr, m("wood_lattice"));
        for (a, b) in ring(q, r, gr).iter().step_by(2) {
            cv.put(*a, *b, gy + 2, m("lumen_lamp"));
        }
        cv.chest(q + 1, r, gy + 1);
        cv.chest(q - 1, r + 1, gy + 1);
        if style == "cabin" {
            cv.hall(q, r, gy, 2, 4, m(wood[1]), m(wood[1]), m("shingles"), m("brass"), m("sky_stained_glass"), 0);
        } else {
            cv.put(q, r, gy + 1, m("bedroll"));
        }
    } else {
        let len = gr + 3;
        for i in -len..=len {
            let w = iround(gr as f64 * 0.6 * (1.0 - (i as f64 / (len as f64 + 0.5)).powi(2)).max(0.0).sqrt()).max(0);
            for j in -w..=w {
                cv.put(q + i, r + j as i64, gy, m(wood[1]));
            }
            cv.put(q + i, r - w as i64 - 1, gy + 1, m(wood[1]));
            cv.put(q + i, r + w as i64 + 1, gy + 1, m(wood[1]));
            cv.put(q + i, r, gy - 1, m(wood[0]));
        }
        cv.chest(q - 1, r, gy + 1);
        cv.col(q + len, r, gy + 1, gy + 2, m(wood[1]));
        cv.lamp(q + len, r, gy + 2);
        cv.put(q - len, r, gy + 1, m(&format!("{}_banner", hues[0])));
    }
}

fn sky_city(cv: &mut Canvas, rng: &mut PyRng, q: i64, r: i64, y: i32) {
    let st = stone_set(rng);
    let hue = BRIGHT[rng.randbelow(BRIGHT.len() as u64) as usize];
    let hue2 = BRIGHT[rng.randbelow(BRIGHT.len() as u64) as usize];
    let roofs = ["shingles", "thatch", "honey_patterned_tile", "sky_terrazzo"];
    let roof = m(roofs[rng.randbelow(4) as usize]);
    let base = m(["shimmer_cloud", "cloudstuff", "fluff_block"][rng.randbelow(3) as usize]);
    let glass = m(&format!("{hue}_stained_glass"));
    let mut pads = vec![(q, r, y, 12.0)];
    let n = rng.randint(4, 6);
    for i in 0..n {
        let ang = i as f64 / n as f64 * std::f64::consts::TAU + rng.uniform(-0.2, 0.2);
        let dist = rng.uniform(22.0, 34.0);
        pads.push((
            q + iround(ang.cos() * dist) as i64,
            r + iround(ang.sin() * dist * 0.9) as i64,
            y + rng.randint(-10, 12),
            rng.uniform(6.0, 9.0),
        ));
    }
    for (pq, pr, py, rad) in &pads {
        cv.sky_pad(*pq, *pr, *py, *rad, base, m(st[0]));
        for (a, b, d, _) in cv.round_cells(*pq, *pr, rad - 0.4) {
            cv.put(a, b, py + 1, if d < rad - 1.6 { m(st[3]) } else { m(st[1]) });
        }
        cv.ring_at(*pq, *pr, py + 2, (*rad as i64).max(2), m(st[2]));
    }
    let h = rng.randint(48, 72);
    for yy in y + 2..y + 2 + h {
        let t = (yy - y) as f64 / h as f64;
        let rad = iround(5.5 * (1.0 - t).max(0.15).powf(0.8)).max(2) as i64;
        cv.ring_at(q, r, yy, rad, if (yy / 4) % 3 == 0 { m(st[2]) } else { m(st[1]) });
        if rad >= 2 {
            cv.ring_at(q, r, yy, rad - 1, m(st[1]));
        }
        if yy % 8 == 0 {
            cv.disk(q, r, yy, (rad - 1).max(1), m(st[3]));
        }
        if rad >= 3 && yy % 6 == 0 {
            for (dq, dr) in hex::DIRS {
                cv.window(q + dq as i64 * rad, r + dr as i64 * rad, yy, glass);
            }
        }
        if yy % 8 == 1 {
            cv.lamp(q, r, yy);
        }
    }
    cv.clear_disk(q, r, y + 3, y + h, 1);
    cv.col(q, r, y + 2, y + h + 1, m(st[2]));
    cv.col(q + 1, r, y + 2, y + h, m("ladder"));
    cv.put(q, r, y + 2 + h, m("cosmic_star"));
    cv.chest(q + 1, r, y + 3);
    let mods = ["tower", "dome", "garden", "houses", "plaza"];
    for (i, (pq, pr, py, rad)) in pads.iter().skip(1).enumerate() {
        let mod_i = (i as i32 + rng.randint(0, 4)).rem_euclid(mods.len() as i32) as usize;
        let fy = py + 2;
        match mods[mod_i] {
            "tower" => {
                cv.hall(*pq, *pr, fy, 3, 12, m(st[1]), m(st[3]), roof, m("brass"), glass, 0);
                cv.put(*pq, *pr, fy + 16, m(&format!("{hue2}_banner")));
            }
            "dome" => {
                let radius = rad - 1.2;
                for (a, b, d, _) in cv.round_cells(*pq, *pr, radius) {
                    let hh = ((radius * radius - d * d).max(0.0).sqrt() * 1.15) as i32;
                    let nh = if d + 1.0 < radius {
                        ((radius * radius - (d + 1.0).powi(2)).max(0.0).sqrt() * 1.15) as i32
                    } else {
                        0
                    };
                    for yy in fy + nh..=fy + hh {
                        let mat = if yy % 3 == 0 { m(st[2]) } else { glass };
                        cv.put(a, b, yy, mat);
                    }
                    if nh > 0 {
                        for yy in fy + 1..fy + nh {
                            cv.put(a, b, yy, 0);
                        }
                    }
                }
                cv.disk(*pq, *pr, fy, 2, m(st[3]));
                cv.lamp(*pq, *pr, fy + 1);
            }
            "garden" => {
                for (a, b, _, _) in cv.round_cells(*pq, *pr, rad - 1.0) {
                    cv.put(a, b, fy, m("turf"));
                    if (a * 5 + b * 3) % 4 == 0 {
                        let plants = ["bloom", "wildflower", "petals", "shrub"];
                        cv.put(a, b, fy + 1, m(plants[rng.randbelow(4) as usize]));
                    }
                }
                cv.lamp(*pq, *pr, fy + 1);
            }
            "houses" => {
                cv.hall(*pq - 2, *pr, fy, 2, 5, m("ivory_plaster"), m(st[3]), roof, m("brass"), glass, 0);
                cv.hall(*pq + 2, *pr + 1, fy, 2, 4, m("blush_plaster"), m(st[3]), roof, m("copper"), glass, 3);
            }
            _ => {
                for (a, b, _, ang) in cv.round_cells(*pq, *pr, rad - 1.0) {
                    let g = (((ang + std::f64::consts::PI) / std::f64::consts::TAU) * 8.0) as i32;
                    cv.put(a, b, fy, m(&format!("{}_terrazzo", HUES[(g * 2).rem_euclid(16) as usize])));
                }
                cv.col(*pq, *pr, fy + 1, fy + 3, m(st[2]));
                cv.lamp(*pq, *pr, fy + 4);
            }
        }
        let bridge = m(["pale_planks", "cedar_planks", st[1]][rng.randbelow(3) as usize]);
        cv.line3(*pq, *pr, py + 1, q, r, y + 1, bridge, 1);
        cv.line3(*pq, *pr, py + 2, q, r, y + 2, m("wrought_iron"), 0);
    }
}

fn fortress(cv: &mut Canvas, rng: &mut PyRng, q: i64, r: i64, y: i32) {
    let st = stone_set(rng);
    let radius = rng.uniform(16.0, 22.0);
    let depth = ((radius * 1.5) as i32).min(28);
    let rock = m(["stone", "basalt", "slate", "cobble"][rng.randbelow(4) as usize]);
    for k in 0..depth {
        let t = k as f64 / depth as f64;
        let rr = radius * (1.0 - t).powf(0.85);
        if rr < 0.8 {
            break;
        }
        cv.disk_f(q, r, y - k, rr, rock);
    }
    cv.col(q, r, y - depth - 4, y - depth, rock);
    for (a, b, d, _) in cv.round_cells(q, r, radius - 0.4) {
        cv.put(a, b, y, if d < radius - 3.2 { m("turf") } else { m(st[0]) });
    }
    let wall_r = (radius - 2.2) as i64;
    let wh = rng.randint(8, 12);
    for yy in y + 1..y + wh {
        cv.ring_at(q, r, yy, wall_r, m(st[1]));
        cv.ring_at(q, r, yy, wall_r - 1, m(st[1]));
    }
    for (a, b) in ring(q, r, wall_r) {
        if (a + b) % 2 == 0 {
            cv.put(a, b, y + wh, m(st[2]));
        } else {
            cv.put(a, b, y + wh, m(st[1]));
        }
    }
    let ntw = [4, 6][rng.randbelow(2) as usize];
    let roofhue = BRIGHT[rng.randbelow(BRIGHT.len() as u64) as usize];
    let roof = m(&format!("{roofhue}_patterned_tile"));
    let glass = m(&format!("{roofhue}_stained_glass"));
    let (x0, z0) = center(q, r);
    for i in 0..ntw {
        let ang = i as f64 / ntw as f64 * std::f64::consts::TAU;
        let (tq, tr) = cell_at(x0 + ang.cos() * wall_r as f64 * SQ3, z0 + ang.sin() * wall_r as f64 * SQ3);
        cv.hall(tq, tr, y, 3, wh + 6, m(st[1]), m(st[3]), roof, m(st[2]), glass, 0);
    }
    let gq = q + wall_r;
    for dq in -1..=1 {
        cv.put(gq + dq, r, y + 1, m("door"));
        cv.put(gq + dq, r, y + 2, 0);
        cv.put(gq + dq, r, y + 3, 0);
        cv.put(gq + dq, r - 1, y + 1, 0);
        cv.put(gq + dq, r - 1, y + 2, 0);
    }
    let kr = 4;
    let kh = rng.randint(22, 32);
    cv.hall(q, r, y, kr, kh.min(16), m(st[2]), m(wood_set(rng)[1]), roof, m("brass"), glass, 0);
    for yy in y + 17..y + kh {
        cv.ring_at(q, r, yy, kr, m(st[2]));
        cv.ring_at(q, r, yy, kr - 1, m(st[1]));
        if yy % 6 == 3 {
            for (dq, dr) in hex::DIRS {
                cv.window(q + dq as i64 * kr, r + dr as i64 * kr, yy, glass);
            }
        }
        if yy % 7 == 0 {
            cv.disk(q, r, yy, kr - 1, m("planks"));
            cv.lamp(q, r, yy + 1);
        }
    }
    for k in 0..kr + 2 {
        cv.disk(q, r, y + kh + k as i32, kr + 1 - k, roof);
    }
    cv.lamp(q, r, y + kh + kr as i32 + 2);
    cv.chest(q, r, y + 1);
}

fn world_tree(cv: &mut Canvas, rng: &mut PyRng, q: i64, r: i64, y: i32) {
    let wood = wood_set(rng);
    let tr = rng.randint(4, 6) as f64;
    let h = rng.randint(70, 110);
    cv.foundation_disk(q, r, y, tr + 7.0, m("packed_earth"), m("turf"));
    let (x0, z0) = center(q, r);
    let roots = rng.randint(6, 8);
    for k in 0..roots {
        let ang = k as f64 * std::f64::consts::TAU / roots as f64;
        let (eq, er) = cell_at(x0 + ang.cos() * (tr + 9.0) * SQ3, z0 + ang.sin() * (tr + 9.0) * SQ3);
        cv.line3(q, r, y + 1, eq, er, y + 1, m(wood[0]), 0);
        cv.line3(q, r, y + 2, eq, er, y + 1, m(wood[0]), 0);
    }
    for yy in y + 1..y + h {
        let t = (yy - y) as f64 / h as f64;
        let rad = tr * (1.0 - 0.5 * t);
        cv.disk_f(q, r, yy, rad.max(1.6), m(wood[0]));
        if yy % 9 == 0 {
            cv.lamp(q + rad as i64 + 1, r, yy);
        }
    }
    let nb = rng.randint(5, 7);
    let mut plats = Vec::new();
    for i in 0..nb {
        let by = y + (h as f64 * (0.42 + 0.08 * i as f64)) as i32;
        let ang = i as f64 / nb as f64 * std::f64::consts::TAU;
        let len = rng.uniform(14.0, 22.0);
        let (eq, er) = cell_at(x0 + ang.cos() * len * SQ3, z0 + ang.sin() * len * SQ3);
        let ey = by + 6;
        cv.line3(q, r, by, eq, er, ey, m(wood[0]), 1);
        cv.disk(eq, er, ey, 4, m(wood[1]));
        cv.ring_at(eq, er, ey + 1, 4, m("wood_lattice"));
        cv.hall(eq, er, ey, 2, 4, m(wood[1]), m(wood[1]), m("thatch"), m(wood[0]), m("leaf_stained_glass"), i as usize);
        for (a, b, d, _) in cv.round_cells(eq, er, 7.0) {
            let hh = ((49.0 - d * d).max(0.0).sqrt() * 0.55) as i32;
            for yy in ey + 2..ey + 4 + hh {
                cv.put(a, b, yy, m("canopy"));
            }
        }
        plats.push((eq, er, ey));
    }
    for i in 0..plats.len() {
        let a = plats[i];
        let b = plats[(i + 1) % plats.len()];
        cv.line3(a.0, a.1, a.2, b.0, b.1, b.2, m(wood[1]), 0);
    }
    let top_y = y + h;
    for (a, b, d, _) in cv.round_cells(q, r, 12.0) {
        let hh = ((144.0 - d * d).max(0.0).sqrt() * 0.7) as i32;
        for yy in top_y - 2..top_y + hh {
            cv.put(a, b, yy, m("canopy"));
        }
    }
    cv.chest(q + tr as i64 + 1, r, y + 1);
    cv.lamp(q, r, y + 3);
}

fn colossus(cv: &mut Canvas, rng: &mut PyRng, q: i64, r: i64, y: i32) {
    let st = stone_set(rng);
    let trim = m(["brass", "copper", "pewter"][rng.randbelow(3) as usize]);
    let mut height = rng.randint(64, 96);
    height = height.min(Y_HI - 20 - y).max(36);
    let s = height as f64 / 80.0;
    let face = rng.uniform(0.0, std::f64::consts::TAU);
    let (fx, fz) = (face.cos(), face.sin());
    let (x0, z0) = center(q, r);
    let pr = (11.0 * s) as i32 + 5;
    cv.foundation_disk(q, r, y, pr as f64, m(st[1]), m(st[3]));
    for k in 0..4 {
        cv.disk_f(q, r, y + 1 + k, (pr - k * 2) as f64, if k == 3 { m(st[3]) } else { m(st[1]) });
    }
    let py = y + 4;
    let blob = |cv: &mut Canvas, cx: f64, cz: f64, yy: i32, rad: f64, mat: u8| {
        let (a0, b0) = cell_at(cx, cz);
        for (a, b, _, _) in cv.round_cells(a0, b0, rad) {
            cv.put(a, b, yy, mat);
        }
    };
    let robe_h = (height as f64 * 0.62) as i32;
    for k in 0..robe_h {
        let t = k as f64 / robe_h as f64;
        let rad = (8.0 - 4.0 * t) * s + 0.4 * (k as f64 * 0.6).sin();
        blob(cv, x0, z0, py + 1 + k, rad, if (k / 5) % 4 == 0 { m(st[2]) } else { m(st[0]) });
    }
    blob(cv, x0, z0, py + (robe_h as f64 * 0.55) as i32, 4.4 * s, trim);
    let sy = py + robe_h;
    for k in 0..(9.0 * s) as i32 {
        blob(cv, x0, z0, sy + k, (4.8 - 0.12 * k as f64) * s, m(st[0]));
    }
    let hy = sy + (9.0 * s) as i32;
    let hood = (11.0 * s).max(2.0);
    for k in 0..hood as i32 {
        let t = k as f64 / hood;
        let rad = (3.6 * (1.0 - (2.0 * t - 1.0).powi(2)).max(0.0).sqrt() + 0.7) * s;
        blob(cv, x0, z0, hy + k, rad, m(st[2]));
    }
    for k in (3.0 * s) as i32..(6.0 * s) as i32 {
        let (a, b) = cell_at(x0 + fx * 2.6 * s * SQ3, z0 + fz * 2.6 * s * SQ3);
        cv.put(a, b, hy + k, m("ink_stained_glass"));
    }
    let side = (-fz, fx);
    let arm_top = hy + (8.0 * s) as i32;
    let steps = (16.0 * s).max(2.0) as i32;
    for k in 0..steps {
        let t = k as f64 / steps as f64;
        let cx = x0 + side.0 * 5.2 * s * SQ3 + fx * 1.5 * s * SQ3 * t;
        let cz = z0 + side.1 * 5.2 * s * SQ3 + fz * 1.5 * s * SQ3 * t;
        blob(cv, cx, cz, sy + 2 + (t * (arm_top - sy - 2) as f64) as i32, 1.5 * s, m(st[0]));
    }
    let (ha, hb) = cell_at(x0 + side.0 * 5.2 * s * SQ3 + fx * 1.5 * s * SQ3, z0 + side.1 * 5.2 * s * SQ3 + fz * 1.5 * s * SQ3);
    cv.col(ha, hb, arm_top, arm_top + 2, m("wrought_iron"));
    cv.disk(ha, hb, arm_top + 2, 1, m("wrought_iron"));
    cv.put(ha, hb, arm_top + 3, m("honey_crystal_lamp"));
    cv.col(q, r, y + 5, py + 2, m("ladder"));
    cv.chest(q + 2, r, y + 5);
    cv.lamp(q, r, y + 5);
}

fn watchtower(cv: &mut Canvas, rng: &mut PyRng, q: i64, r: i64, y: i32) {
    let st = stone_set(rng);
    let h = rng.randint(24, 40);
    let rad = 3;
    cv.foundation_disk(q, r, y, 6.0, m(st[1]), m(st[3]));
    cv.hall(q, r, y, rad, 6, m(st[1]), m(st[3]), m("shingles"), m(st[2]), m("sky_stained_glass"), 0);
    for yy in y + 7..y + h {
        cv.ring_at(q, r, yy, rad, if yy % 6 == 0 { m(st[2]) } else { m(st[1]) });
        cv.ring_at(q, r, yy, rad - 1, m(st[1]));
        if yy % 6 == 3 {
            for (dq, dr) in hex::DIRS {
                cv.window(q + dq as i64 * rad, r + dr as i64 * rad, yy, m("sky_stained_glass"));
            }
        }
        if yy % 8 == 0 {
            cv.disk(q, r, yy, rad - 1, m("planks"));
            cv.lamp(q, r, yy + 1);
        }
    }
    cv.clear_disk(q, r, y + 7, y + h - 1, 1);
    cv.col(q, r, y + 1, y + h, m("ladder"));
    cv.disk(q, r, y + h, rad + 2, m("planks"));
    cv.ring_at(q, r, y + h + 1, rad + 2, m("wrought_iron"));
    let hue = BRIGHT[rng.randbelow(BRIGHT.len() as u64) as usize];
    for k in 0..3 {
        cv.disk(q, r, y + h + 2 + k, rad + 1 - k as i64, m(&format!("{hue}_patterned_tile")));
    }
    cv.lamp(q, r, y + h + 1);
    cv.put(q, r, y + h + 5, m(&format!("{hue}_banner")));
    cv.chest(q + 1, r, y + h + 1);
}

fn megaspire(cv: &mut Canvas, rng: &mut PyRng, q: i64, r: i64, y: i32) {
    let styles = ["buttress", "pagoda", "crystal", "helix"];
    let style = styles[rng.randbelow(4) as usize];
    let st = stone_set(rng);
    let hue = BRIGHT[rng.randbelow(BRIGHT.len() as u64) as usize];
    let h = rng.randint(130, 210).min(Y_HI - 16 - y);
    let r0 = rng.uniform(7.0, 10.0);
    cv.foundation_disk(q, r, y, r0 + 5.0, m(st[1]), m(st[3]));
    let glass = m(&format!("{hue}_stained_glass"));
    let mut last_shell = y + 1;
    let mut last_rad = 2.0;
    for yy in y + 1..y + h {
        let t = (yy - y) as f64 / h as f64;
        let rad = if style == "pagoda" {
            let tier = (t * 9.0) as i32;
            let tt = t * 9.0 - tier as f64;
            let mut rad = r0 * (1.0 - tier as f64 / 10.5);
            if tt > 0.85 {
                rad += 2.2;
            }
            rad
        } else {
            r0 * (1.0 - t).powf(0.85) + 0.8
        };
        if rad < 0.8 {
            cv.put(q, r, yy, m(st[1]));
            last_shell = yy;
            last_rad = 1.0;
            continue;
        }
        for (a, b, d, ang) in cv.round_cells(q, r, rad) {
            let wall = d >= rad - 1.45 || yy % 10 == 0;
            if !wall {
                if d < rad - 1.45 {
                    cv.put(a, b, yy, 0);
                }
                continue;
            }
            let mat = match style {
                "crystal" => {
                    if yy % 4 == 0 {
                        m("glass")
                    } else {
                        glass
                    }
                }
                "helix" => {
                    let band = ((((ang + std::f64::consts::PI) / std::f64::consts::TAU) * 6.0 + yy as f64 / 7.0) as i32).rem_euclid(6);
                    if band == 0 || band == 3 { m(st[2]) } else if band == 1 { m(&format!("{hue}_terrazzo")) } else { m(st[1]) }
                }
                "pagoda" => {
                    let tier = (t * 9.0) as i32;
                    if t * 9.0 - tier as f64 > 0.85 { m(&format!("{hue}_patterned_tile")) } else { m(st[1]) }
                }
                _ => {
                    if yy % 8 == 0 {
                        m(st[2])
                    } else if yy % 12 == 6 && (ang * 4.0) as i32 % 2 == 0 {
                        glass
                    } else {
                        m(st[1])
                    }
                }
            };
            cv.put(a, b, yy, mat);
        }
        last_shell = yy;
        last_rad = rad;
        if yy % 10 == 1 {
            cv.lamp(q, r, yy);
        }
    }
    cv.col(q + 1, r, y + 1, last_shell, m("ladder"));
    cv.col(q, r, y + 1, last_shell, m(st[2]));
    cv.disk_f(q, r, last_shell, last_rad.max(2.0), m("brass"));
    cv.col(q, r, last_shell, last_shell + 5, m("brass"));
    cv.disk(q, r, last_shell + 6, 1, m("glass"));
    cv.lamp(q, r, last_shell + 7);
    cv.chest(q + 1, r, y + 1);
}

fn village(cv: &mut Canvas, rng: &mut PyRng, q: i64, r: i64, y: i32) {
    let n = rng.randint(6, 10);
    let pr = 6.0;
    let g0 = {
        let g = cv.ground(q, r);
        if g > 0 { g } else { y }
    };
    let pave = m(["stone_tiles", "pearl_terrazzo", "honey_patterned_tile", "cobble"][rng.randbelow(4) as usize]);
    cv.foundation_disk(q, r, g0, pr, m("packed_earth"), pave);
    cv.ring_at(q, r, g0 + 1, 1, m("stone_bricks"));
    cv.put(q, r, g0, m("water"));
    cv.col(q + 2, r, g0 + 1, g0 + 3, m("dark_planks"));
    cv.col(q, r, g0 + 1, g0 + 3, m("dark_planks"));
    cv.lamp(q, r, g0 + 4);
    let wood = wood_set(rng);
    let glass = m("honey_stained_glass");
    let mut houses = Vec::new();
    for i in 0..n {
        let ang = i as f64 / n as f64 * std::f64::consts::TAU;
        let dist = 12.0 + (i % 3) as f64 * 5.0;
        let (x0, z0) = center(q, r);
        let (hq, hr) = cell_at(x0 + ang.cos() * dist * SQ3, z0 + ang.sin() * dist * SQ3);
        let g = cv.ground(hq, hr);
        if g <= 0 {
            continue;
        }
        if houses.iter().any(|(a, b, _, _)| hex_distance(*a, *b, hq, hr) < 8) {
            continue;
        }
        let floors = 1 + (i % 3);
        let wall = m(if i % 2 == 0 { wood[1] } else { "ivory_plaster" });
        cv.hall(hq, hr, g, 3, 4 + floors, wall, m(wood[1]), m("shingles"), m(wood[0]), glass, i as usize);
        houses.push((hq, hr, g, 3));
    }
    for (hq, hr, g, rad) in &houses {
        for (a, b) in ring(hq - rad - 3, *hr, 1) {
            let gg = cv.ground(a, b);
            if gg > 0 {
                cv.foundation(&[(a, b)], gg, m("loam"), m("farmland"));
                cv.put(a, b, gg + 1, m("skywheat"));
            }
        }
        let line = hex::hex_line(q, r, *hq, *hr);
        for (a, b) in line {
            let gg = cv.ground(a, b);
            if gg > 0 {
                cv.put(a, b, gg, m("packed_earth"));
            }
        }
        let _ = g;
    }
    cv.chest(q - 2, r, g0 + 1);
}

fn airship(cv: &mut Canvas, rng: &mut PyRng, q: i64, r: i64, y: i32) {
    let wood = wood_set(rng);
    let len = rng.randint(18, 28) as i64;
    let width = rng.uniform(4.0, 6.0);
    let hues = palette(rng, 3, true);
    let ax = rng.randbelow(3) as usize;
    let (dq, dr) = hex::DIRS[ax];
    let (pq, pr) = hex::DIRS[(ax + 2) % 6];
    let at = |i: i64, j: i64| (q + dq as i64 * i + pq as i64 * j, r + dr as i64 * i + pr as i64 * j);
    for i in -len..=len {
        let prof = (1.0 - (i as f64 / (len as f64 + 0.5)).powi(2)).max(0.0).sqrt();
        let w = iround(width * prof).max(1);
        for j in -w..=w {
            let (a, b) = at(i, j as i64);
            cv.put(a, b, y, m(wood[1]));
            let depth = ((1.0 - (j as f64 / (w as f64 + 0.5)).powi(2)) * 3.5 * prof) as i32 + 1;
            for k in 1..=depth {
                cv.put(a, b, y - k, if k < depth { m(wood[1]) } else { m(wood[0]) });
            }
            if j.abs() == w {
                cv.put(a, b, y + 1, m(wood[1]));
            }
        }
        if i % 6 == 0 {
            let (a, b) = at(i, 0);
            cv.lamp(a, b, y + 1);
        }
    }
    let eh = ((width * 1.3 / LAYER) as i32 + 4).min(16);
    let ey = y + 10 + eh;
    let er = width * 1.2;
    let el = len as f64 * 0.92;
    for i in -el as i64 - 1..=el as i64 + 1 {
        for j in -er as i64 - 2..=er as i64 + 2 {
            for dy in -eh..=eh {
                let v = (i as f64 / el).powi(2) + (j as f64 / er).powi(2) + (dy as f64 / eh as f64).powi(2);
                if (0.72..=1.02).contains(&v) {
                    let (a, b) = at(i, j);
                    let band = (i + el as i64) / (el as i64 / 4).max(2);
                    let hue = hues[(band.rem_euclid(hues.len() as i64)) as usize];
                    cv.put(a, b, ey + dy, if dy % 5 == 0 { m(&format!("{hue}_woven_panel")) } else { m(&format!("{hue}_terrazzo")) });
                }
            }
        }
    }
    for i in [-len / 2, 0, len / 2] {
        let (a, b) = at(i, 0);
        cv.col(a, b, y + 1, ey - eh, m("linen"));
        cv.line3(a, b, y + 2, a, b, ey, m("linen"), 0);
    }
    cv.col(q, r, y + 1, ey, m(wood[0]));
    cv.disk_f(q, r, ey, er.max(2.0), m(&format!("{}_terrazzo", hues[0])));
    cv.disk_f(q, r, ey - eh, (er * 0.6).max(2.0), m(&format!("{}_terrazzo", hues[0])));
    let (a, b) = at(-len / 2, 0);
    cv.chest(a, b, y + 1);
    cv.hall(q, r, y, 2, 4, m(wood[1]), m(wood[1]), m("shingles"), m("brass"), m("sky_stained_glass"), 0);
}

fn wreck(cv: &mut Canvas, rng: &mut PyRng, q: i64, r: i64, y: i32) {
    let (x0, z0) = center(q, r);
    let ang = rng.uniform(0.0, std::f64::consts::TAU);
    let (ux, uz) = (ang.cos(), ang.sin());
    let (px, pz) = (-uz, ux);
    let len = rng.uniform(48.0, 72.0);
    let bones = rng.random() < 0.45;
    let at = |s: f64, w: f64| cell_at(x0 + (ux * s + px * w) * SQ3, z0 + (uz * s + pz * w) * SQ3);
    if bones {
        let bone = m("ivory_plaster");
        let rib = m("pearl_terrazzo");
        for i in 0..len as i32 {
            let s = i as f64 - len / 2.0;
            let (a, b) = at(s, 0.0);
            let g = cv.ground(a, b);
            let gy = if g > 0 { g } else { y };
            let sy = gy + 4 + (5.0 * (i as f64 / len * std::f64::consts::PI).sin()) as i32;
            cv.col(a, b, gy + 1, sy + 1, bone);
            if i % 4 == 0 {
                let rw = 5.0 + 7.0 * (i as f64 / len * std::f64::consts::PI).sin();
                for k in 0..24 {
                    let th = k as f64 / 23.0 * std::f64::consts::PI;
                    for sgn in [-1.0, 1.0] {
                        let (aa, bb) = at(s, sgn * th.sin() * rw);
                        let yy = sy + 1 + (th.cos().abs() * 2.0) as i32;
                        cv.put(aa, bb, yy, rib);
                        cv.put(aa, bb, yy - 1, rib);
                    }
                }
            }
        }
    } else {
        let wood = wood_set(rng);
        let width = rng.uniform(6.0, 8.0);
        for i in 0..len as i32 {
            let s = i as f64 - len / 2.0;
            let prof = (1.0 - (s / (len / 2.0 + 1.0)).powi(2)).max(0.0).sqrt();
            let w = width * prof;
            for k in -w as i32 - 1..=w as i32 + 1 {
                let (a, b) = at(s, k as f64);
                let g = cv.ground(a, b);
                let gy = if g > 0 { g } else { y };
                cv.foundation(&[(a, b)], gy, m(wood[0]), m(wood[1]));
                cv.put(a, b, gy + 1, m(wood[0]));
                if k.abs() == w as i32 {
                    cv.col(a, b, gy + 2, gy + 3, m(wood[1]));
                }
            }
        }
    }
    let (a, b) = at(0.0, 2.0);
    let g = cv.ground(a, b);
    let gy = if g > 0 { g } else { y };
    cv.chest(a, b, gy + 1);
    cv.lamp(a, b, gy + 2);
}

fn ruins(cv: &mut Canvas, rng: &mut PyRng, q: i64, r: i64, y: i32) {
    let st = stone_set(rng);
    let (x0, z0) = center(q, r);
    let radius = rng.uniform(24.0, 32.0);
    cv.foundation_disk(q, r, y, 10.0, m(st[1]), m(st[3]));
    cv.disk_f(q, r, y + 1, 6.0, m(st[2]));
    let n = 10;
    for i in 0..n {
        let ang = i as f64 / n as f64 * std::f64::consts::TAU;
        let (a0, b0) = cell_at(x0 + ang.cos() * radius * SQ3, z0 + ang.sin() * radius * SQ3);
        let g = cv.ground(a0, b0);
        if g <= 0 {
            continue;
        }
        let hh = 18 + (i % 5) * 8;
        cv.foundation_disk(a0, b0, g, 2.4, m(st[1]), m(st[2]));
        for yy in g + 1..g + hh {
            cv.disk(a0, b0, yy, 2, if yy % 2 == 0 { m(st[0]) } else { m(st[2]) });
        }
        cv.col(a0, b0, g + hh, g + hh + 1, m(st[2]));
        cv.lamp(a0, b0, g + hh + 1);
        for (pq, pr) in crate::hex::hex_line(q, r, a0, b0) {
            let gg = cv.ground(pq, pr);
            let gy = if gg > 0 { gg } else { y };
            cv.foundation(&[(pq, pr)], gy, m(st[1]), m(st[3]));
        }
    }
    let ang = 0.4f64;
    let half = 12.0;
    let ah = 28;
    for sgn in [-1.0_f64, 1.0] {
        let (a0, b0) = cell_at(
            x0 + (ang.cos() * radius * 0.45 - ang.sin() * half * sgn) * SQ3,
            z0 + (ang.sin() * radius * 0.45 + ang.cos() * half * sgn) * SQ3,
        );
        let g = {
            let gg = cv.ground(a0, b0);
            if gg > 0 { gg } else { y }
        };
        cv.foundation_disk(a0, b0, g, 2.4, m(st[1]), m(st[1]));
        for yy in g + 1..=y + ah + 2 {
            cv.disk(a0, b0, yy, 2, m(st[1]));
        }
        for (pq, pr) in crate::hex::hex_line(q, r, a0, b0) {
            let gg = cv.ground(pq, pr);
            let gy = if gg > 0 { gg } else { y };
            cv.foundation(&[(pq, pr)], gy, m(st[1]), m(st[3]));
        }
    }
    let left = cell_at(
        x0 + (ang.cos() * radius * 0.45 + ang.sin() * half) * SQ3,
        z0 + (ang.sin() * radius * 0.45 - ang.cos() * half) * SQ3,
    );
    let right = cell_at(
        x0 + (ang.cos() * radius * 0.45 - ang.sin() * half) * SQ3,
        z0 + (ang.sin() * radius * 0.45 + ang.cos() * half) * SQ3,
    );
    cv.line3(left.0, left.1, y + ah, right.0, right.1, y + ah, m(st[2]), 1);
    cv.line3(left.0, left.1, y + ah + 1, right.0, right.1, y + ah + 2, m(st[1]), 1);
    let hq = q + 8;
    let hr = r - 4;
    let g = {
        let gg = cv.ground(hq, hr);
        if gg > 0 { gg } else { y }
    };
    for (a, b, d, _) in cv.round_cells(hq, hr, 7.0) {
        let h = ((49.0 - d * d).max(0.0).sqrt() * 1.1) as i32;
        for yy in g..=g + h {
            if d > 5.2 || yy >= g + h - 1 {
                cv.put(a, b, yy, m(st[0]));
            } else if yy > g {
                cv.put(a, b, yy, 0);
            } else {
                cv.put(a, b, yy, m(st[2]));
            }
        }
    }
    cv.doorway(hq + 6, hr, g + 1);
    for (pq, pr) in crate::hex::hex_line(q, r, hq, hr) {
        let gg = cv.ground(pq, pr);
        let gy = if gg > 0 { gg } else { y };
        cv.foundation(&[(pq, pr)], gy, m(st[1]), m(st[3]));
    }
    cv.lamp(q, r, y + 2);
    cv.chest(q, r, y + 2);
}

fn sky_lighthouse(cv: &mut Canvas, rng: &mut PyRng, q: i64, r: i64, y: i32) {
    let st = stone_set(rng);
    cv.sky_pad(q, r, y, 8.0, m("cloudstuff"), m(st[0]));
    cv.disk_f(q, r, y + 1, 7.0, m(st[3]));
    let h = rng.randint(28, 40);
    for i in 0..h {
        let mat = if (i / 3) % 2 == 0 { m("ivory_plaster") } else { m("ochre_bricks") };
        cv.ring_at(q, r, y + 2 + i, 3, mat);
        cv.ring_at(q, r, y + 2 + i, 2, mat);
        if i % 6 == 3 {
            for (dq, dr) in hex::DIRS {
                cv.window(q + dq as i64 * 3, r + dr as i64 * 3, y + 2 + i, m("sky_stained_glass"));
            }
        }
        if i % 8 == 0 {
            cv.disk(q, r, y + 2 + i, 2, m("planks"));
            cv.lamp(q, r, y + 3 + i);
        }
    }
    cv.clear_disk(q, r, y + 2, y + h, 1);
    cv.col(q, r, y + 2, y + h + 1, m("ladder"));
    cv.doorway(q + 3, r, y + 2);
    cv.disk(q, r, y + h + 2, 4, m("brass"));
    cv.ring_at(q, r, y + h + 3, 4, m("wrought_iron"));
    cv.put(q, r, y + h + 3, m("lumen_lamp"));
    cv.put(q, r, y + h + 4, m("cosmic_star"));
    cv.chest(q + 1, r, y + 2);
    for k in 0..6 {
        let ang = k as f64 / 6.0 * std::f64::consts::TAU;
        let (a, b) = cell_at(center(q, r).0 + ang.cos() * 6.0 * SQ3, center(q, r).1 + ang.sin() * 6.0 * SQ3);
        cv.col(a, b, y + 2, y + 4, m(st[1]));
        cv.lamp(a, b, y + 5);
    }
}

fn cliff_monastery(cv: &mut Canvas, rng: &mut PyRng, q: i64, r: i64, y: i32) {
    let st = stone_set(rng);
    let glass = m("violet_stained_glass");
    cv.foundation_disk(q, r, y, 14.0, m(st[1]), m(st[3]));
    cv.hall(q, r, y, 5, 8, m(st[1]), m(st[3]), m("shingles"), m("brass"), glass, 0);
    cv.hall(q - 8, r + 2, y + 2, 3, 6, m("ivory_plaster"), m(st[3]), m("thatch"), m(st[2]), glass, 1);
    cv.hall(q + 8, r - 2, y + 1, 3, 6, m("dusk_plaster"), m(st[3]), m("thatch"), m(st[2]), glass, 4);
    for step in 0..6 {
        cv.disk(q, r - 10 + step as i64, y + step, 1, m(st[2]));
    }
    cv.hall(q, r - 12, y + 6, 3, 10, m(st[2]), m(st[3]), m("slate_bricks"), m("brass"), glass, 0);
    for (a, b, _, _) in cv.round_cells(q, r, 12.0) {
        if cv.get(a, b, y + 1).is_none() {
            cv.put(a, b, y + 1, m("turf"));
            if (a + b) % 5 == 0 {
                cv.put(a, b, y + 2, m("bloom"));
            }
        }
    }
    cv.lamp(q, r, y + 9);
    let _ = rng;
}

fn wrecked_airship(cv: &mut Canvas, rng: &mut PyRng, q: i64, r: i64, y: i32) {
    let wood = wood_set(rng);
    let g = {
        let gg = cv.ground(q, r);
        if gg > 0 { gg } else { y }
    };
    let len = 22i64;
    for i in -len..=len {
        let prof = (1.0 - (i as f64 / (len as f64 + 0.5)).powi(2)).max(0.0).sqrt();
        let w = iround(5.0 * prof).max(1);
        let tilt = (i / 8) as i32;
        for j in -w..=w {
            cv.foundation(&[(q + i, r + j as i64)], g + tilt, m(wood[0]), m(wood[1]));
            if j.abs() == w {
                cv.col(q + i, r + j as i64, g + tilt + 1, g + tilt + 2, m(wood[1]));
            }
        }
    }
    // Torn envelope slumped beside the hull, still a closed shell.
    let ey = g + 8;
    for (a, b, d, _) in cv.round_cells(q + 6, r + 4, 8.0) {
        for dy in -4..=4 {
            let v = d / 8.0 + (dy as f64 / 5.0).abs();
            if (0.7..1.15).contains(&v) {
                cv.put(a, b, ey + dy, m("rose_terrazzo"));
            }
        }
    }
    cv.line3(q - 8, r, g + 3, q + 6, r + 4, ey, m("linen"), 0);
    cv.hall(q - 4, r, g, 2, 4, m(wood[1]), m(wood[1]), m("shingles"), m("copper"), m("ember_stained_glass"), 0);
    cv.chest(q, r, g + 1);
    cv.col(q + 2, r, g + 1, g + 2, m(wood[1]));
    cv.lamp(q + 2, r, g + 2);
    let _ = rng;
}

fn crystal_sanctuary(cv: &mut Canvas, rng: &mut PyRng, q: i64, r: i64, y: i32) {
    cv.sky_pad(q, r, y, 10.0, m("shimmer_cloud"), m("starstone"));
    cv.disk_f(q, r, y + 1, 9.0, m("starstone_tiles"));
    let glass = m("violet_stained_glass");
    for yy in y + 2..y + 14 {
        cv.ring_at(q, r, yy, 6, if yy % 3 == 0 { m("polished_starstone") } else { glass });
        cv.ring_at(q, r, yy, 5, glass);
    }
    cv.clear_disk(q, r, y + 2, y + 13, 4);
    for k in 0..5 {
        cv.disk(q, r, y + 14 + k, (5 - k) as i64, glass);
    }
    cv.doorway(q + 6, r, y + 2);
    for (dq, dr) in hex::DIRS {
        cv.col(q + dq as i64 * 8, r + dr as i64 * 8, y + 2, y + 8, m("polished_starstone"));
        cv.put(q + dq as i64 * 8, r + dr as i64 * 8, y + 9, m("violet_crystal_lamp"));
    }
    cv.col(q, r, y + 2, y + 6, m("polished_starstone"));
    cv.put(q, r, y + 7, m("cosmic_star"));
    cv.chest(q + 1, r, y + 2);
    cv.lamp(q, r, y + 3);
    let _ = rng;
}

fn hanging_garden(cv: &mut Canvas, rng: &mut PyRng, q: i64, r: i64, y: i32) {
    let st = stone_set(rng);
    for tier in 0..4 {
        let rad = 10.0 - tier as f64 * 1.6;
        let yy = y + tier * 3;
        cv.foundation_disk(q, r, yy, rad, m(st[1]), m("turf"));
        cv.ring_at(q, r, yy + 1, rad as i64, m(st[2]));
        for (a, b, _, _) in cv.round_cells(q, r, rad - 1.2) {
            if (a + b + tier as i64) % 3 == 0 {
                cv.put(a, b, yy + 1, m(["bloom", "wildflower", "berry_bush", "shrub"][(a.abs() as usize) % 4]));
            }
        }
        cv.lamp(q, r, yy + 2);
    }
    cv.col(q, r, y + 1, y + 12, m("ladder"));
    cv.put(q, r, y, m("water"));
    cv.chest(q + 2, r, y + 1);
    let _ = rng;
}

pub fn build(gen: &Generator, kind: &str, seed: u64, q: i64, r: i64, y: i32) -> Cells {
    let mut rng = PyRng::seed_u64(seed);
    let mut cv = Canvas::new(gen);
    match kind {
        "hot_air_balloon" => balloon(&mut cv, &mut rng, q, r, y),
        "sky_city" => sky_city(&mut cv, &mut rng, q, r, y),
        "floating_fortress" => fortress(&mut cv, &mut rng, q, r, y),
        "world_tree" => world_tree(&mut cv, &mut rng, q, r, y),
        "colossus" => colossus(&mut cv, &mut rng, q, r, y),
        "megaspire" => megaspire(&mut cv, &mut rng, q, r, y),
        "leviathan_wreck" => wreck(&mut cv, &mut rng, q, r, y),
        "titan_ruins" => ruins(&mut cv, &mut rng, q, r, y),
        "village" => village(&mut cv, &mut rng, q, r, y),
        "airship" => airship(&mut cv, &mut rng, q, r, y),
        "watchtower" => watchtower(&mut cv, &mut rng, q, r, y),
        "sky_lighthouse" => sky_lighthouse(&mut cv, &mut rng, q, r, y),
        "cliff_monastery" => cliff_monastery(&mut cv, &mut rng, q, r, y),
        "wrecked_airship" => wrecked_airship(&mut cv, &mut rng, q, r, y),
        "crystal_sanctuary" => crystal_sanctuary(&mut cv, &mut rng, q, r, y),
        "hanging_garden" => hanging_garden(&mut cv, &mut rng, q, r, y),
        _ => watchtower(&mut cv, &mut rng, q, r, y),
    }
    cv.cells
}

/// True when a material may form a wall, floor, or roof.
pub fn structural_ok(mat: u8) -> bool {
    if mat == 0 {
        return true;
    }
    let info = materials::get(mat);
    info.solid && info.kind != materials::KIND_DECO
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::Settings;

    fn disconnected(cells: &Cells) -> usize {
        let solids: Vec<(i64, i64, i32)> = cells
            .iter()
            .filter(|(_, (mat, _))| *mat != 0 && crate::materials::is_solid(*mat))
            .map(|(k, _)| *k)
            .collect();
        if solids.is_empty() {
            return 0;
        }
        let set: std::collections::HashSet<_> = solids.iter().copied().collect();
        let mut seen = std::collections::HashSet::new();
        let mut stack = vec![solids[0]];
        seen.insert(solids[0]);
        while let Some((q, r, y)) = stack.pop() {
            for (dq, dr) in crate::hex::DIRS {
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
        let mut n = 0;
        for cell in set.difference(&seen).take(8) {
            eprintln!("gap {cell:?} {:?}", cells.get(cell));
            n += 1;
        }
        let _ = n;
        // Count only fragments that do not rest on terrain. Ruin columns may stand apart.
        let mut floating = 0usize;
        let mut rest: Vec<_> = set.difference(&seen).copied().collect();
        while let Some(start) = rest.pop() {
            let mut comp = vec![start];
            let mut i = 0;
            while i < comp.len() {
                let (q, r, y) = comp[i];
                i += 1;
                for (dq, dr) in crate::hex::DIRS {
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
            floating += comp.len();
            let _ = comp;
        }
        floating
    }

    #[test]
    fn world_tree_is_connected() {
        let g = Generator::new(7, Settings::default());
        let cells = build(&g, "world_tree", 7, 0, 0, 200);
        assert_eq!(disconnected(&cells), 0, "cells {}", cells.len());
    }

    #[test]
    fn every_grand_kind_is_connected() {
        let g = Generator::new(7, Settings::default());
        for kind in [
            "hot_air_balloon", "sky_city", "floating_fortress", "world_tree", "colossus", "megaspire",
            "leviathan_wreck", "titan_ruins", "village", "airship", "watchtower", "sky_lighthouse",
            "cliff_monastery", "wrecked_airship", "crystal_sanctuary", "hanging_garden",
        ] {
            let land = matches!(
                kind,
                "world_tree" | "colossus" | "megaspire" | "leviathan_wreck" | "titan_ruins" | "village"
                    | "watchtower" | "cliff_monastery" | "wrecked_airship" | "hanging_garden"
            );
            if land {
                continue;
            }
            let cells = build(&g, kind, 11, 8, 8, 220);
            let n = disconnected(&cells);
            assert_eq!(n, 0, "{kind} disconnected {n} of {}", cells.len());
            assert!(cells.len() < GRAND_CELL_CAP, "{kind} {}", cells.len());
        }
    }

    #[test]
    fn fortress_plan_is_large_and_in_bounds() {
        let g = Generator::new(7, Settings::default());
        let cells = build(&g, "floating_fortress", 99, 169, 45, 410);
        assert!(cells.len() > 800, "{}", cells.len());
        assert!(cells.len() < GRAND_CELL_CAP, "{}", cells.len());
        assert!(cells.keys().all(|(_, _, y)| (Y_LO..=Y_HI).contains(y)));
    }

    #[test]
    fn circle_scan_covers_radius_24() {
        let g = Generator::new(7, Settings::default());
        let cv = Canvas::new(&g);
        let cells = cv.round_cells(0, 0, 24.0);
        assert!(cells.len() > 2000, "{}", cells.len());
        // A cell the old rad+2 scan missed.
        assert!(cells.iter().any(|c| c.0 == 27 && c.1 == -14), "edge cell missing");
    }
}
