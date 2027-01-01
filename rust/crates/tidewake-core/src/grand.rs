//! Grand landmarks from `grand.py`.
//!
//! Sites are chosen in `structures`. Each builder is seeded with
//! `random.Random(site_seed)` and stamps the same modules: envelope, pads,
//! robe, trunk, wreck, village, airship, tower.

use std::collections::HashMap;

use crate::columns::Generator;
use crate::config::{HEX, LAYER, LAYERS, SQ3};
use crate::hex::{self, cell_at, center, hex_distance, hex_line, ring};
use crate::materials::id_named;
use crate::pyrandom::PyRng;

type Cells = HashMap<(i64, i64, i32), (u8, u8)>;

const HUES: [&str; 16] = [
    "rose", "ember", "honey", "leaf", "moss", "tide", "sky", "indigo", "violet", "orchid", "blush",
    "cocoa", "snow", "pearl", "ash", "ink",
];
const BRIGHT: [&str; 11] = [
    "rose", "ember", "honey", "leaf", "tide", "sky", "indigo", "violet", "orchid", "blush", "snow",
];

fn m(name: &str) -> u8 {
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

struct Canvas<'a> {
    cells: Cells,
    gen: &'a Generator,
    lamps: i32,
    ground: HashMap<(i64, i64), i32>,
}

impl<'a> Canvas<'a> {
    fn new(gen: &'a Generator) -> Self {
        Self { cells: HashMap::new(), gen, lamps: 0, ground: HashMap::new() }
    }
    fn put(&mut self, q: i64, r: i64, y: i32, mat: u8) {
        if mat == 0 || !(1..LAYERS - 2).contains(&y) {
            if mat == 0 && (1..LAYERS - 2).contains(&y) {
                self.cells.insert((q, r, y), (0, 0));
            }
            return;
        }
        self.cells.insert((q, r, y), (mat, 0));
    }
    fn get(&self, q: i64, r: i64, y: i32) -> Option<u8> {
        self.cells.get(&(q, r, y)).map(|c| c.0)
    }
    fn lamp(&mut self, q: i64, r: i64, y: i32, mat: u8) {
        if self.lamps < 18 {
            self.lamps += 1;
            self.put(q, r, y, mat);
        } else {
            self.put(q, r, y, m("glass"));
        }
    }
    fn chest(&mut self, q: i64, r: i64, y: i32) {
        if (1..LAYERS - 2).contains(&y) {
            self.cells.insert((q, r, y), (m("chest"), 7 << 3));
        }
    }
    fn col(&mut self, q: i64, r: i64, y0: i32, y1: i32, mat: u8) {
        for y in y0..=y1 {
            self.put(q, r, y, mat);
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
    fn ring_at(&mut self, q: i64, r: i64, y: i32, rad: i64, mat: u8) {
        for (a, b) in ring(q, r, rad) {
            self.put(a, b, y, mat);
        }
    }
    fn round_cells(&self, q: i64, r: i64, rad: f64) -> Vec<(i64, i64, f64, f64)> {
        let (x0, z0) = center(q, r);
        let n = rad as i64 + 2;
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
    fn line3(&mut self, q0: i64, r0: i64, y0: i32, q1: i64, r1: i64, y1: i32, mat: u8, thick: i64) {
        let (x0, z0) = center(q0, r0);
        let (x1, z1) = center(q1, r1);
        let n = ((hex_distance(q0, r0, q1, r1) as f64).abs().max((y1 - y0).abs() as f64 * LAYER / SQ3) * 1.5) as i32 + 1;
        let n = n.max(1);
        for i in 0..=n {
            let t = i as f64 / n as f64;
            let x = x0 + (x1 - x0) * t;
            let z = z0 + (z1 - z0) * t;
            let y = iround(y0 as f64 + (y1 - y0) as f64 * t);
            let (a, b) = cell_at(x, z);
            if thick > 0 {
                self.disk(a, b, y, thick, mat);
            } else {
                self.put(a, b, y, mat);
            }
        }
    }
    fn ground(&mut self, q: i64, r: i64) -> i32 {
        if let Some(v) = self.ground.get(&(q, r)) {
            return *v;
        }
        let c = self.gen.sample(q, r);
        let t = if c.land { c.top } else { -1 };
        self.ground.insert((q, r), t);
        t
    }
    fn foundation(&mut self, cells: &[(i64, i64)], y: i32, mat: u8, cap: u8) {
        let tops: Vec<i32> = cells.iter().map(|(q, r)| self.ground(*q, *r)).collect();
        for ((q, r), t) in cells.iter().zip(tops) {
            let mut lo = if t >= 0 { t + 1 } else { y - 6 };
            lo = lo.max(y - 40);
            for yy in lo..y {
                self.put(*q, *r, yy, mat);
            }
            self.put(*q, *r, y, cap);
        }
    }
}

fn palette(rng: &mut PyRng, n: usize, bright: bool) -> Vec<&'static str> {
    let mut pool: Vec<&str> = if bright { BRIGHT.to_vec() } else { HUES.to_vec() };
    rng.shuffle(&mut pool);
    let n = if n == 0 { rng.randint(3, 6) as usize } else { n };
    pool.truncate(n.min(pool.len()));
    pool
}

fn stone_set(rng: &mut PyRng) -> [&'static str; 4] {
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

fn wood_set(rng: &mut PyRng) -> [&'static str; 3] {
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
    let radius = rng.uniform(10.0, 19.0);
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
            "tall" => 1.55,
            "pumpkin" => 1.0,
            _ => 1.35,
        };
    let span = (hy / LAYER) as i32;
    let span = span.max(1);
    let (x0, z0) = center(q, r);
    let n = (radius * 1.35) as i64 + 2;
    let mut cellsxy = Vec::new();
    for dq in -n..=n {
        for dr in -n..=n {
            let (x, z) = center(q + dq, r + dr);
            cellsxy.push((q + dq, r + dr, (x - x0).hypot(z - z0) / SQ3, (z - z0).atan2(x - x0)));
        }
    }
    let mouth_y = y - span;
    let mut mouth_r = 1.0;
    for dy in -span..=span {
        let t = dy as f64 / span as f64;
        let tn = (dy + 1) as f64 / span as f64;
        for (a, b, d, ang) in &cellsxy {
            let rad = envelope_radius(shape, t, radius, *ang, lobes);
            if rad < 0.5 {
                continue;
            }
            let nxt = if dy >= 0 {
                envelope_radius(shape, tn.min(1.0), radius, *ang, lobes)
            } else {
                envelope_radius(shape, ((dy - 1) as f64 / span as f64).max(-1.0), radius, *ang, lobes)
            };
            let inner = nxt.max(rad - 1.15).min(rad - 0.9);
            if !(inner < *d && *d <= rad) {
                continue;
            }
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
        if dy == -span + 1 {
            mouth_r = envelope_radius(shape, t, radius, 0.0, 0).max(1.0);
        }
    }
    cv.put(q, r, y + span + 1, m(trim));
    let mr = iround(mouth_r).max(1) as i64;
    for (a, b) in ring(q, r, mr) {
        cv.put(a, b, mouth_y - 1, m("brass"));
    }
    let burner_y = mouth_y - 2;
    cv.put(q, r, burner_y, m("wrought_iron"));
    cv.lamp(q, r, burner_y + 1, m("ember_crystal_lamp"));
    for (a, b) in ring(q, r, 1) {
        cv.put(a, b, burner_y, m("copper"));
    }
    let styles = ["basket", "deck", "boat", "cabin"];
    let style = styles[rng.randbelow(4) as usize];
    let gr = match style {
        "basket" => (radius * 0.22) as i64,
        "deck" => (radius * 0.38) as i64,
        "boat" => (radius * 0.34) as i64,
        _ => (radius * 0.34) as i64,
    }
    .max(if style == "basket" { 2 } else { 3 });
    let drop = (radius * rng.uniform(0.7, 1.1) / LAYER) as i32 + 3;
    let gy = mouth_y - drop;
    let wood = wood_set(rng);
    let ropes = [m("linen"), m("heather"), m("wattle")];
    let rope = ropes[rng.randbelow(3) as usize];
    for (dq, dr) in hex::DIRS {
        let top_q = q + dq as i64 * (mr + 1);
        let top_r = r + dr as i64 * (mr + 1);
        cv.line3(top_q, top_r, mouth_y + 1, q + dq as i64 * gr, r + dr as i64 * gr, gy + 2, rope, 0);
    }
    if style == "basket" {
        cv.disk(q, r, gy, gr, m("wattle"));
        cv.ring_at(q, r, gy + 1, gr, m("wattle"));
        cv.ring_at(q, r, gy + 2, gr, m("wattle"));
        cv.chest(q, r, gy + 1);
    } else if style == "deck" || style == "cabin" {
        cv.disk(q, r, gy, gr, m(wood[1]));
        cv.disk(q, r, gy - 1, gr - 1, m(wood[0]));
        let lat = if rng.random() < 0.5 { m("wood_lattice") } else { m("pale_lattice") };
        cv.ring_at(q, r, gy + 1, gr, lat);
        let step = (gr as usize).max(1);
        for (a, b) in ring(q, r, gr).iter().step_by(step) {
            cv.lamp(*a, *b, gy + 2, m("lantern"));
        }
        cv.chest(q + 1, r, gy + 1);
        cv.chest(q - 1, r + 1, gy + 1);
        if style == "cabin" {
            for yy in gy + 1..gy + 4 {
                cv.ring_at(q, r, yy, 1, m(wood[1]));
            }
            cv.put(q + 1, r, gy + 1, 0);
            cv.put(q + 1, r, gy + 2, 0);
            cv.disk(q, r, gy + 4, 2, m("shingles"));
            cv.put(q, r, gy + 5, m("shingles_slab"));
        } else {
            cv.put(q, r, gy + 1, m("bedroll"));
        }
    } else {
        let len = gr + 2;
        for i in -len..=len {
            let w = iround(gr as f64 * 0.6 * (1.0 - (i as f64 / (len as f64 + 0.5)).powi(2)).max(0.0).sqrt()).max(0);
            for j in -w..=w {
                cv.put(q + i, r + j as i64, gy, m(wood[1]));
            }
            cv.put(q + i, r - w as i64 - 1, gy + 1, m(wood[1]));
            cv.put(q + i, r + w as i64 + 1, gy + 1, m(wood[1]));
            cv.put(q + i, r, gy - 1, m(wood[0]));
        }
        cv.put(q + len + 1, r, gy + 1, m(wood[0]));
        cv.put(q + len + 2, r, gy + 2, m(wood[0]));
        cv.chest(q - 1, r, gy + 1);
        cv.lamp(q + len, r, gy + 2, m("lantern"));
        cv.put(q - len, r, gy + 1, m(&format!("{}_banner", hues[0])));
    }
}

fn sky_pad(cv: &mut Canvas, q: i64, r: i64, y: i32, rad: f64, base: u8, stone: u8) {
    let depth = (rad * 0.9) as i32 + 2;
    for k in 0..depth {
        let t = k as f64 / depth as f64;
        let rr = rad * (1.0 - t).powf(0.7);
        if rr < 0.5 {
            break;
        }
        for (a, b, _, _) in cv.round_cells(q, r, rr) {
            cv.put(a, b, y - k, if k < 2 { base } else { stone });
        }
    }
}

fn sky_city(cv: &mut Canvas, rng: &mut PyRng, q: i64, r: i64, y: i32) {
    let st = stone_set(rng);
    let hue = BRIGHT[rng.randbelow(BRIGHT.len() as u64) as usize];
    let hue2 = BRIGHT[rng.randbelow(BRIGHT.len() as u64) as usize];
    let roofs = ["shingles", "thatch", &format!("{hue}_patterned_tile"), &format!("{hue2}_terrazzo")];
    let roof = roofs[rng.randbelow(4) as usize].to_string();
    let bases = ["shimmer_cloud", "cloudstuff", "fluff_block"];
    let base = m(bases[rng.randbelow(3) as usize]);
    let mut pads = vec![(q, r, y, rng.uniform(9.0, 13.0))];
    let n = rng.randint(3, 6);
    for i in 0..n {
        let ang = i as f64 / n as f64 * std::f64::consts::TAU + rng.uniform(-0.3, 0.3);
        let dist = rng.uniform(20.0, 32.0);
        pads.push((
            q + iround(ang.cos() * dist) as i64,
            r + iround(ang.sin() * dist * 0.9) as i64,
            y + rng.randint(-14, 16),
            rng.uniform(5.0, 9.0),
        ));
    }
    for (pq, pr, py, rad) in &pads {
        sky_pad(cv, *pq, *pr, *py, *rad, base, m(st[0]));
        for (a, b, d, _) in cv.round_cells(*pq, *pr, rad - 0.5) {
            cv.put(a, b, py + 1, if d < rad - 1.5 { m(st[3]) } else { m(st[1]) });
        }
    }
    let h = rng.randint(40, 70);
    for yy in y + 2..y + 2 + h {
        let t = (yy - y) as f64 / h as f64;
        let rad = iround(4.5 * (1.0 - t).max(0.0).powf(0.8)).max(1) as i64;
        cv.ring_at(q, r, yy, rad, if (yy / 4) % 3 == 0 { m(st[2]) } else { m(st[1]) });
        if rad >= 2 && yy % 6 == 0 {
            for (dq, dr) in hex::DIRS {
                cv.put(q + dq as i64 * rad, r + dr as i64 * rad, yy, m(&format!("{hue}_stained_glass")));
            }
        }
    }
    cv.put(q, r, y + 2 + h, m("cosmic_star"));
    for yy in [y + 14, y + 30] {
        cv.ring_at(q, r, yy, 6, m("wrought_iron"));
    }
    let mods = ["tower", "dome", "garden", "houses", "plaza"];
    for (i, (pq, pr, py, rad)) in pads.iter().skip(1).enumerate() {
        let mod_i = (i as i32 + rng.randint(0, 4)).rem_euclid(mods.len() as i32) as usize;
        let fy = py + 2;
        match mods[mod_i] {
            "tower" => {
                let th = rng.randint(14, 28);
                for yy in fy..fy + th {
                    cv.ring_at(*pq, *pr, yy, 2, m(st[1]));
                }
                let roof_m = if id_named(&roof).is_some() { m(&roof) } else { m("shingles") };
                cv.disk(*pq, *pr, fy + th, 3, roof_m);
                cv.disk(*pq, *pr, fy + th + 1, 2, roof_m);
                cv.put(*pq, *pr, fy + th + 2, m(&format!("{hue2}_banner")));
                cv.lamp(pq + 2, *pr, fy + th - 2, m(&format!("{hue}_crystal_lamp")));
            }
            "dome" => {
                let radius = rad - 1.5;
                for (a, b, d, ang) in cv.round_cells(*pq, *pr, radius) {
                    let hh = ((radius * radius - d * d).max(0.0).sqrt() * 1.2) as i32;
                    let nh = if d + 1.0 < radius {
                        ((radius * radius - (d + 1.0).powi(2)).max(0.0).sqrt() * 1.2) as i32
                    } else {
                        0
                    };
                    for yy in fy + nh..=fy + hh {
                        let mat = if yy % 3 == 0 {
                            m(st[2])
                        } else {
                            m(&format!("{}_stained_glass", HUES[((ang * 3.0) as i32 + yy).rem_euclid(16) as usize]))
                        };
                        cv.put(a, b, yy, mat);
                    }
                }
                cv.lamp(*pq, *pr, fy, m("lumen_lamp"));
            }
            "garden" => {
                for (a, b, _, _) in cv.round_cells(*pq, *pr, rad - 1.0) {
                    cv.put(a, b, fy - 1, m("turf"));
                    if (a * 5 + b * 3) % 4 == 0 {
                        let plants = ["bloom", "wildflower", "petals", "shrub", "berry_bush"];
                        cv.put(a, b, fy, m(plants[rng.randbelow(5) as usize]));
                    }
                }
            }
            "houses" => {
                let k = rng.randint(2, 3);
                for _ in 0..k {
                    let hq = pq + rng.randint(-2, 2) as i64;
                    let hr = pr + rng.randint(-2, 2) as i64;
                    let hh = rng.randint(3, 6);
                    let walls = ["ivory_plaster", "blush_plaster", "sage_plaster", "dusk_plaster"];
                    let wall = m(walls[rng.randbelow(4) as usize]);
                    for yy in fy..fy + hh {
                        cv.ring_at(hq, hr, yy, 1, wall);
                    }
                    let roof_m = if id_named(&roof).is_some() { m(&roof) } else { m("shingles") };
                    cv.disk(hq, hr, fy + hh, 2, roof_m);
                    cv.put(hq, hr, fy + hh + 1, m("shingles_slab"));
                }
            }
            _ => {
                for (a, b, _, ang) in cv.round_cells(*pq, *pr, rad - 1.0) {
                    let g = (((ang + std::f64::consts::PI) / std::f64::consts::TAU) * 8.0) as i32;
                    cv.put(a, b, fy - 1, m(&format!("{}_terrazzo", HUES[(g * 2).rem_euclid(16) as usize])));
                }
                cv.col(*pq, *pr, fy, fy + 3, m(st[2]));
                cv.lamp(*pq, *pr, fy + 4, m(&format!("{hue}_crystal_lamp")));
            }
        }
        let bridges = ["pale_planks", "cedar_planks", st[1]];
        let bridge = m(bridges[rng.randbelow(3) as usize]);
        cv.line3(*pq, *pr, py + 1, q, r, y + 1, bridge, 0);
        cv.line3(*pq, *pr, py + 2, q, r, y + 2, 0, 0);
    }
}

fn fortress(cv: &mut Canvas, rng: &mut PyRng, q: i64, r: i64, y: i32) {
    let st = stone_set(rng);
    let radius = rng.uniform(13.0, 22.0);
    let depth = (radius * rng.uniform(1.6, 2.4)) as i32;
    let rocks = ["stone", "basalt", "slate", "cobble"];
    let rock = m(rocks[rng.randbelow(4) as usize]);
    let ores = [m("emberite_ore"), m("silverine_ore"), m("aetherite_ore"), m("verdigris_ore")];
    for k in 0..depth {
        let t = k as f64 / depth as f64;
        let rr = radius * (1.0 - t).powf(0.9) * (1.0 + 0.08 * (k as f64 * 0.7).sin());
        if rr < 0.6 {
            break;
        }
        for (a, b, d, _) in cv.round_cells(q, r, rr) {
            if d > rr - 1.6 || k < 2 || k % 4 == 0 {
                let mat = if (a * 31 + b * 17 + k as i64 * 7) % 53 == 0 { ores[(a + b).rem_euclid(4) as usize] } else { rock };
                cv.put(a, b, y - k, mat);
            }
        }
    }
    cv.col(q, r, y - depth - 6, y - depth, rock);
    for (a, b, d, _) in cv.round_cells(q, r, radius - 0.5) {
        cv.put(a, b, y, if d < radius - 3.0 { m("turf") } else { m(st[0]) });
    }
    let wall_r = radius - 2.5;
    let wh = rng.randint(6, 10);
    let cells: Vec<_> = cv.round_cells(q, r, wall_r).into_iter().filter(|c| c.2 > wall_r - 1.2).collect();
    for (a, b, _, _) in &cells {
        for yy in y + 1..y + wh {
            cv.put(*a, *b, yy, m(st[1]));
        }
        if (a + b) % 2 == 0 {
            cv.put(*a, *b, y + wh, m(st[1]));
        }
    }
    let ntw = [4, 5, 6, 8][rng.randbelow(4) as usize];
    let roofhue = BRIGHT[rng.randbelow(BRIGHT.len() as u64) as usize];
    let (x0, z0) = center(q, r);
    for i in 0..ntw {
        let ang = i as f64 / ntw as f64 * std::f64::consts::TAU;
        let (tq, tr) = cell_at(x0 + ang.cos() * wall_r * SQ3, z0 + ang.sin() * wall_r * SQ3);
        let th = wh + rng.randint(6, 12);
        for yy in y + 1..y + th {
            cv.disk(tq, tr, yy, 2, if yy % 5 == 0 { m(st[2]) } else { m(st[1]) });
        }
        for k in 0..4 {
            cv.disk(tq, tr, y + th + k, 3 - k as i64, m(&format!("{roofhue}_patterned_tile")));
        }
        cv.put(tq, tr, y + th + 4, m(&format!("{roofhue}_banner")));
        cv.lamp(tq, tr, y + th - 2, m("lantern"));
    }
    let gq = q + wall_r as i64;
    for dq in -1..=1 {
        for yy in y + 1..y + 5 {
            cv.put(gq + dq, r, yy, 0);
            cv.put(gq + dq, r - 1, yy, 0);
        }
    }
    let kr = (radius * 0.3) as i64;
    let kr = kr.max(3);
    let kh = rng.randint(20, 34);
    for yy in y + 1..y + kh {
        cv.ring_at(q, r, yy, kr, if yy % 6 == 0 { m(st[1]) } else { m(st[2]) });
        if yy % 6 == 3 {
            for (dq, dr) in hex::DIRS {
                cv.put(q + dq as i64 * kr, r + dr as i64 * kr, yy, m(&format!("{roofhue}_stained_glass")));
            }
        }
        if yy % 7 == 0 {
            cv.disk(q, r, yy, kr - 1, m(wood_set(rng)[1]));
        }
    }
    for k in 0..kr + 2 {
        cv.disk(q, r, y + kh + k as i32, kr + 1 - k, m(&format!("{roofhue}_terrazzo")));
    }
    cv.lamp(q, r, y + kh + kr as i32 + 2, m("cosmic_star"));
    cv.chest(q, r, y + 1);
}

fn world_tree(cv: &mut Canvas, rng: &mut PyRng, q: i64, r: i64, y: i32) {
    let wood = wood_set(rng);
    let tr = rng.randint(3, 6) as f64;
    let h = rng.randint(60, 120);
    let foot: Vec<(i64, i64)> = cv.round_cells(q, r, tr + 6.0).into_iter().map(|c| (c.0, c.1)).collect();
    cv.foundation(&foot, y, m("packed_earth"), m("turf"));
    let (x0, z0) = center(q, r);
    let roots = rng.randint(5, 8);
    for k in 0..roots {
        let ang = k as f64 * std::f64::consts::TAU / 7.0 + rng.uniform(-0.3, 0.3);
        for s in tr as i32..(tr as i32 + 9) {
            let (a, b) = cell_at(x0 + ang.cos() * s as f64 * SQ3, z0 + ang.sin() * s as f64 * SQ3);
            cv.put(a, b, y + 1 + (tr as i32 + 4 - s).max(0) / 2, m(wood[0]));
        }
    }
    let sway_a = rng.uniform(0.0, std::f64::consts::TAU);
    for yy in y + 1..y + h {
        let t = (yy - y) as f64 / h as f64;
        let rad = tr * (1.0 - 0.55 * t);
        let off = 2.0 * (t * std::f64::consts::PI * 1.2).sin();
        let (cq, cr) = cell_at(x0 + sway_a.cos() * off * SQ3, z0 + sway_a.sin() * off * SQ3);
        for (a, b, _, _) in cv.round_cells(cq, cr, rad) {
            cv.put(a, b, yy, m(wood[0]));
        }
        let ang = yy as f64 * 0.35;
        let (sa, sb) = cell_at(
            x0 + ang.cos() * (rad + 1.5) * SQ3 + sway_a.cos() * off * SQ3,
            z0 + ang.sin() * (rad + 1.5) * SQ3 + sway_a.sin() * off * SQ3,
        );
        if yy < y + (h as f64 * 0.8) as i32 {
            cv.put(sa, sb, yy, m(wood[2]));
        }
    }
    let nb = rng.randint(4, 7);
    let mut plats = Vec::new();
    for i in 0..nb {
        let by = y + (h as f64 * rng.uniform(0.45, 0.92)) as i32;
        let ang = i as f64 / nb as f64 * std::f64::consts::TAU + rng.uniform(-0.4, 0.4);
        let len = rng.uniform(12.0, 24.0);
        let (eq, er) = cell_at(x0 + ang.cos() * len * SQ3, z0 + ang.sin() * len * SQ3);
        let ey = by + rng.randint(4, 12);
        cv.line3(q, r, by, eq, er, ey, m(wood[0]), 1);
        let cr = rng.uniform(5.0, 9.0);
        for (a, b, d, _) in cv.round_cells(eq, er, cr) {
            let hh = ((cr * cr - d * d).max(0.0).sqrt() * 0.7) as i32;
            for yy in ey + 2..ey + 3 + hh {
                cv.put(a, b, yy, m("canopy"));
            }
        }
        let pr = rng.randint(3, 4) as i64;
        cv.disk(eq, er, ey - 2, pr, m(wood[1]));
        cv.ring_at(eq, er, ey - 1, pr, m("wood_lattice"));
        plats.push((eq, er, ey - 2));
    }
    for i in 0..plats.len() {
        let a = plats[i];
        let b = plats[(i + 1) % plats.len()];
        if (a.2 - b.2).abs() < 14 {
            cv.line3(a.0, a.1, a.2, b.0, b.1, b.2, m(wood[1]), 0);
        }
    }
    let top_y = y + h;
    for (a, b, d, _) in cv.round_cells(q, r, 11.0) {
        let hh = ((121.0 - d * d).max(0.0).sqrt() * 0.8) as i32;
        for yy in top_y - 2..top_y + hh {
            cv.put(a, b, yy, m("canopy"));
        }
    }
    cv.chest(q + tr as i64 + 1, r, y + 1);
}

fn colossus(cv: &mut Canvas, rng: &mut PyRng, q: i64, r: i64, y: i32) {
    let st = stone_set(rng);
    let trim_name = {
        let bright = BRIGHT[rng.randbelow(BRIGHT.len() as u64) as usize];
        let opts = ["brass", "copper", "pewter", &format!("{bright}_terrazzo")];
        opts[rng.randbelow(4) as usize].to_string()
    };
    let trim = m(&trim_name);
    let mut height = rng.randint(55, 110);
    height = height.max(30).min(LAYERS - 40 - y);
    let s = height as f64 / 80.0;
    let ruined = rng.random() < 0.3;
    let cut = if ruined { y + (height as f64 * rng.uniform(0.45, 0.75)) as i32 } else { 1_000_000 };
    let face = rng.uniform(0.0, std::f64::consts::TAU);
    let (fx, fz) = (face.cos(), face.sin());
    let (x0, z0) = center(q, r);
    let pr = (10.0 * s) as i32 + 4;
    let base: Vec<(i64, i64)> = cv.round_cells(q, r, pr as f64).into_iter().map(|c| (c.0, c.1)).collect();
    cv.foundation(&base, y, m(st[1]), m(st[1]));
    let mut py = y;
    for k in 0..3 {
        for (a, b, _, _) in cv.round_cells(q, r, (pr - k * 2) as f64) {
            cv.put(a, b, py + 1 + k, if k == 2 { m(st[3]) } else { m(st[1]) });
        }
    }
    py += 3;
    let blob = |cv: &mut Canvas, cx: f64, cz: f64, yy: i32, rad: f64, mat: u8| {
        let (a0, b0) = cell_at(cx, cz);
        for (a, b, _, _) in cv.round_cells(a0, b0, rad) {
            if yy < cut {
                cv.put(a, b, yy, mat);
            }
        }
    };
    let robe_h = (height as f64 * 0.62) as i32;
    for k in 0..robe_h {
        let t = k as f64 / robe_h as f64;
        let rad = (7.5 - 4.0 * t) * s + 0.4 * (k as f64 * 0.6).sin();
        let mat = if (k / 5) % 4 == 0 { m(st[2]) } else { m(st[0]) };
        blob(cv, x0, z0, py + 1 + k, rad, mat);
    }
    blob(cv, x0, z0, py + (robe_h as f64 * 0.55) as i32, 4.2 * s, trim);
    let sy = py + robe_h;
    for k in 0..(8.0 * s) as i32 {
        blob(cv, x0, z0, sy + k, (4.6 - 0.15 * k as f64) * s, m(st[0]));
    }
    let hy = sy + (8.0 * s) as i32;
    let hood = (10.0 * s).max(1.0);
    for k in 0..hood as i32 {
        let t = k as f64 / hood;
        let rad = (3.4 * (1.0 - (2.0 * t - 1.0).powi(2)).max(0.0).sqrt() + 0.6) * s;
        blob(cv, x0, z0, hy + k, rad, m(st[2]));
    }
    for k in (3.0 * s) as i32..(6.0 * s) as i32 {
        let (a, b) = cell_at(x0 + fx * 2.6 * s * SQ3, z0 + fz * 2.6 * s * SQ3);
        if hy + k < cut {
            cv.put(a, b, hy + k, m("ink_terrazzo"));
        }
    }
    let holds = ["lantern", "staff", "orb"];
    let hold = holds[rng.randbelow(3) as usize];
    let side = (-fz, fx);
    let arm_top = hy + (9.0 * s) as i32;
    let steps = (14.0 * s).max(1.0) as i32;
    for k in 0..steps {
        let t = k as f64 / steps as f64;
        let cx = x0 + side.0 * 5.0 * s * SQ3 + fx * 1.5 * s * SQ3 * t;
        let cz = z0 + side.1 * 5.0 * s * SQ3 + fz * 1.5 * s * SQ3 * t;
        blob(cv, cx, cz, sy + 2 + (t * (arm_top - sy - 2) as f64) as i32, 1.3 * s, m(st[0]));
    }
    let hx = x0 + side.0 * 5.0 * s * SQ3 + fx * 1.5 * s * SQ3;
    let hz = z0 + side.1 * 5.0 * s * SQ3 + fz * 1.5 * s * SQ3;
    let (ha, hb) = cell_at(hx, hz);
    if arm_top < cut {
        match hold {
            "lantern" => {
                for k in 0..3 {
                    cv.disk(ha, hb, arm_top + 2 + k, 1, if k != 1 { m("wrought_iron") } else { m("glass") });
                }
                cv.lamp(ha, hb, arm_top + 3, m("honey_crystal_lamp"));
            }
            "staff" => {
                cv.col(ha, hb, py + 1, arm_top + (12.0 * s) as i32, trim);
                cv.disk(ha, hb, arm_top + (12.0 * s) as i32 + 1, 1, m("crystal"));
                cv.lamp(ha, hb, arm_top + (12.0 * s) as i32 + 2, m("lumen_shard"));
            }
            _ => {
                for (a, b, _, _) in cv.round_cells(ha, hb, 2.2 * s) {
                    for k in 0..(4.0 * s) as i32 {
                        let mat = if (a + b + k as i64) % 5 == 0 { m("aether_lamp") } else { m("violet_stained_glass") };
                        cv.put(a, b, arm_top + 2 + k, mat);
                    }
                }
            }
        }
    }
    if ruined {
        let polish = m(st[2]);
        for k in 0..(8.0 * s) as i32 {
            for (a, b, _, _) in cv.round_cells(q + pr as i64 + 4, r + k as i64 - (4.0 * s) as i64, 3.0 * s) {
                let g = cv.ground(a, b);
                cv.put(a, b, if g > 0 { g + 1 } else { y + 1 }, polish);
            }
        }
        for _ in 0..30 {
            let a = q + rng.randint(-pr - 6, pr + 6) as i64;
            let b = r + rng.randint(-pr - 6, pr + 6) as i64;
            let g = cv.ground(a, b);
            if g > 0 {
                let choice = ["cobble", "mossrock", st[1]][rng.randbelow(3) as usize];
                cv.put(a, b, g + 1, m(choice));
            }
        }
    }
    cv.chest(q + pr as i64 - 1, r, py + 1);
}

fn watchtower(cv: &mut Canvas, rng: &mut PyRng, q: i64, r: i64, y: i32) {
    let st = stone_set(rng);
    let h = rng.randint(18, 40);
    let rad = rng.randint(2, 3) as i64;
    let foot: Vec<(i64, i64)> = cv.round_cells(q, r, rad as f64 + 2.0).into_iter().map(|c| (c.0, c.1)).collect();
    cv.foundation(&foot, y, m(st[1]), m(st[3]));
    for yy in y + 1..y + h {
        cv.ring_at(q, r, yy, rad, if yy % 6 == 0 { m(st[2]) } else { m(st[1]) });
        cv.put(q, r, yy, m("ladder"));
    }
    cv.put(q + rad, r, y + 1, 0);
    cv.put(q + rad, r, y + 2, 0);
    let wood = wood_set(rng);
    cv.disk(q, r, y + h, rad + 2, m(wood[1]));
    cv.ring_at(q, r, y + h + 1, rad + 2, m("wrought_iron"));
    let hue = BRIGHT[rng.randbelow(BRIGHT.len() as u64) as usize];
    for k in 0..3 {
        cv.disk(q, r, y + h + 4 + k, rad + 1 - k as i64, m(&format!("{hue}_patterned_tile")));
    }
    cv.lamp(q, r, y + h + 1, m("lantern"));
    cv.put(q, r, y + h + 7, m(&format!("{hue}_banner")));
}

fn megaspire(cv: &mut Canvas, rng: &mut PyRng, q: i64, r: i64, y: i32) {
    let styles = ["buttress", "pagoda", "crystal", "helix"];
    let style = styles[rng.randbelow(4) as usize];
    let st = stone_set(rng);
    let hue = BRIGHT[rng.randbelow(BRIGHT.len() as u64) as usize];
    let h = rng.randint(120, 250).min(LAYERS - 12 - y);
    let r0 = rng.uniform(6.0, 10.0);
    let foot: Vec<(i64, i64)> = cv.round_cells(q, r, r0 + 4.0).into_iter().map(|c| (c.0, c.1)).collect();
    cv.foundation(&foot, y, m(st[1]), m(st[3]));
    for yy in y + 1..y + h {
        let t = (yy - y) as f64 / h as f64;
        let rad = if style == "pagoda" {
            let tier = (t * 9.0) as i32;
            let tt = t * 9.0 - tier as f64;
            let mut rad = r0 * (1.0 - tier as f64 / 10.5);
            if tt > 0.85 {
                rad += 2.5;
            }
            rad
        } else {
            r0 * (1.0 - t).powf(0.85) + 0.6
        };
        if rad < 0.6 {
            continue;
        }
        for (a, b, d, ang) in cv.round_cells(q, r, rad) {
            if d < rad - 1.3 && yy % 9 != 0 {
                continue;
            }
            let mat = match style {
                "crystal" => {
                    if ((ang * 3.0) as i32 + yy / 6) % 3 == 0 {
                        m("crystal")
                    } else if yy % 4 == 0 {
                        m("glass")
                    } else {
                        m(&format!("{hue}_stained_glass"))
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
                        m(&format!("{hue}_stained_glass"))
                    } else {
                        m(st[1])
                    }
                }
            };
            cv.put(a, b, yy, mat);
        }
    }
    let top = y + h;
    cv.col(q, r, top - 4, top + 6, m("brass"));
    cv.disk(q, r, top + 7, 1, m("crystal"));
    cv.lamp(q, r, top + 8, m("cosmic_star"));
    cv.chest(q, r, y + 1);
}

fn village(cv: &mut Canvas, rng: &mut PyRng, q: i64, r: i64, y: i32) {
    let n = rng.randint(5, 13);
    let pr = rng.randint(4, 6) as f64;
    let g0 = cv.ground(q, r);
    let g0 = if g0 > 0 { g0 } else { y };
    let paves = ["stone_tiles", "pearl_terrazzo", "honey_patterned_tile", "cobble"];
    let pave = m(paves[rng.randbelow(4) as usize]);
    let foot: Vec<(i64, i64)> = cv.round_cells(q, r, pr).into_iter().map(|c| (c.0, c.1)).collect();
    cv.foundation(&foot, g0, m("packed_earth"), pave);
    if rng.random() < 0.5 {
        cv.ring_at(q, r, g0 + 1, 1, m("stone_bricks"));
        cv.put(q, r, g0, m("water"));
        cv.col(q + 1, r, g0 + 2, g0 + 3, m("dark_planks"));
        cv.put(q, r, g0 + 4, m("shingles"));
    } else {
        cv.col(q, r, g0 + 1, g0 + 3, m("polished_chalk"));
        let hue = BRIGHT[rng.randbelow(BRIGHT.len() as u64) as usize];
        cv.lamp(q, r, g0 + 4, m(&format!("{hue}_crystal_lamp")));
    }
    let wood = m(wood_set(rng)[1]);
    let mut houses = Vec::new();
    for i in 0..n {
        let ang = i as f64 / n as f64 * std::f64::consts::TAU + rng.uniform(-0.25, 0.25);
        let dist = pr + 6.0 + rng.uniform(0.0, 14.0) + (i % 3) as f64 * 4.0;
        let (x0, z0) = center(q, r);
        let (hq, hr) = cell_at(x0 + ang.cos() * dist * SQ3, z0 + ang.sin() * dist * SQ3);
        let g = cv.ground(hq, hr);
        if g <= 0 {
            continue;
        }
        let rad = rng.randint(2, 3) as i64;
        let floors = [1, 1, 2, 2, 3][rng.randbelow(5) as usize];
        let foot: Vec<(i64, i64)> = cv.round_cells(hq, hr, rad as f64 + 1.0).into_iter().map(|c| (c.0, c.1)).collect();
        cv.foundation(&foot, g, m("cobble"), wood);
        let fh = 4;
        for f in 0..floors {
            let base = g + 1 + f * fh;
            for yy in base..base + fh {
                cv.ring_at(hq, hr, yy, rad, wood);
            }
            cv.disk(hq, hr, base - 1, rad - 1, wood);
        }
        let top = g + 1 + floors * fh;
        for k in 0..rad + 2 {
            cv.disk(hq, hr, top + k as i32, rad + 1 - k, m("shingles"));
        }
        cv.put(hq + rad, hr, g + 1, 0);
        cv.put(hq + rad, hr, g + 2, 0);
        houses.push((hq, hr, g, rad));
    }
    for (hq, hr, _g, rad) in &houses {
        if rng.random() < 0.5 {
            for (a, b) in ring(hq - rad - 2, *hr, 1) {
                let gg = cv.ground(a, b);
                if gg > 0 {
                    cv.put(a, b, gg, m("farmland"));
                    let crop = ["skywheat", "sweetroot_crop", "berry_crop"][rng.randbelow(3) as usize];
                    cv.put(a, b, gg + 1, m(crop));
                }
            }
        } else if rng.random() < 0.5 {
            let (a, b) = (*hq, hr + rad + 2);
            let gg = cv.ground(a, b);
            if gg > 0 {
                let hue = BRIGHT[rng.randbelow(BRIGHT.len() as u64) as usize];
                cv.col(a, b, gg + 1, gg + 2, m("dark_planks"));
                cv.disk(a, b, gg + 3, 1, m(&format!("{hue}_woven_panel")));
                cv.put(a + 1, b, gg + 1, m(&format!("{hue}_banner")));
            }
        }
    }
    for (hq, hr, _, _) in &houses {
        let line = hex_line(q, r, hq + 4, *hr);
        let start = (pr as usize).min(line.len());
        for (a, b) in line.into_iter().skip(start) {
            let gg = cv.ground(a, b);
            if gg > 0 && cv.get(a, b, gg + 1).is_none() {
                cv.put(a, b, gg, m("packed_earth"));
            }
        }
    }
    cv.chest(q - 1, r, g0 + 1);
}

fn airship(cv: &mut Canvas, rng: &mut PyRng, q: i64, r: i64, y: i32) {
    let wood = wood_set(rng);
    let len = rng.randint(14, 30) as i64;
    let width = rng.uniform(3.5, 6.0);
    let hue_n = rng.randint(2, 4) as usize;
    let hues = palette(rng, hue_n, true);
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
            let depth = ((1.0 - (j as f64 / (w as f64 + 0.5)).powi(2)) * 4.0 * prof) as i32 + 1;
            for k in 1..=depth {
                cv.put(a, b, y - k, if k < depth { m(wood[1]) } else { m(wood[0]) });
            }
        }
    }
    let eh = (width * 1.4 / LAYER) as i32 + 3;
    let ey = y + 8 + eh;
    let er = width * 1.25;
    let el = len as f64 * 0.95;
    for i in -el as i64 - 1..=el as i64 + 2 {
        for j in -er as i64 - 2..=er as i64 + 3 {
            for dy in -eh..=eh {
                let v = (i as f64 / el).powi(2) + (j as f64 / er).powi(2) + (dy as f64 / eh as f64).powi(2);
                if (0.78..1.0).contains(&v) || (v > 0.78 && v <= 1.0) {
                    let (a, b) = at(i, j);
                    let band = (i + el as i64) / (el as i64 / 4).max(2);
                    let hue = hues[(band.rem_euclid(hues.len() as i64)) as usize];
                    cv.put(a, b, ey + dy, if dy % 5 == 0 { m(&format!("{hue}_woven_panel")) } else { m(&format!("{hue}_terrazzo")) });
                }
            }
        }
    }
    let (a, b) = at(-len / 2, 0);
    cv.chest(a, b, y + 1);
}

fn wreck(cv: &mut Canvas, rng: &mut PyRng, q: i64, r: i64, y: i32) {
    let (x0, z0) = center(q, r);
    let ang = rng.uniform(0.0, std::f64::consts::TAU);
    let (ux, uz) = (ang.cos(), ang.sin());
    let (px, pz) = (-uz, ux);
    let len = rng.uniform(40.0, 80.0);
    let bones = rng.random() < 0.5;
    let at = |s: f64, w: f64| cell_at(x0 + (ux * s + px * w) * SQ3, z0 + (uz * s + pz * w) * SQ3);
    if bones {
        let bone = m("ivory_plaster");
        let rib = m("pearl_terrazzo");
        for i in 0..len as i32 {
            let s = i as f64 - len / 2.0;
            let (a, b) = at(s, 0.0);
            let g = cv.ground(a, b);
            let gy = if g > 0 { g } else { y };
            let sy = gy + (6.0 + 6.0 * (i as f64 / len * std::f64::consts::PI).sin()) as i32;
            cv.put(a, b, sy, bone);
            cv.put(a, b, sy + 1, bone);
            if i % 4 == 0 && i as f64 / len > 0.15 && i as f64 / len < 0.7 {
                let rw = 6.0 + 8.0 * (i as f64 / len * std::f64::consts::PI).sin();
                for k in 0..20 {
                    let th = k as f64 / 19.0 * std::f64::consts::PI;
                    for sgn in [-1.0, 1.0] {
                        let (aa, bb) = at(s, sgn * th.sin() * rw);
                        cv.put(aa, bb, sy + 1, rib);
                    }
                }
            }
        }
    } else {
        let wood = wood_set(rng);
        let width = rng.uniform(5.0, 8.0);
        for i in 0..len as i32 {
            let s = i as f64 - len / 2.0;
            let prof = (1.0 - (s / (len / 2.0 + 1.0)).powi(2)).max(0.0).sqrt();
            let w = width * prof;
            for k in -w as i32 - 1..=w as i32 + 2 {
                let (a, b) = at(s, k as f64);
                let g = cv.ground(a, b);
                let gy = if g > 0 { g } else { y } - 1;
                cv.put(a, b, gy, m(wood[1]));
                cv.put(a, b, gy + 1, m(wood[0]));
            }
        }
    }
    let (a, b) = at(0.0, 2.0);
    let g = cv.ground(a, b);
    cv.chest(a, b, if g > 0 { g } else { y } + 1);
}

fn ruins(cv: &mut Canvas, rng: &mut PyRng, q: i64, r: i64, y: i32) {
    let st = stone_set(rng);
    let (x0, z0) = center(q, r);
    let radius = rng.uniform(22.0, 36.0);
    let foot: Vec<(i64, i64)> = cv.round_cells(q, r, 9.0).into_iter().map(|c| (c.0, c.1)).collect();
    cv.foundation(&foot, y, m(st[1]), m(st[3]));
    for (a, b, _, _) in cv.round_cells(q, r, 6.0) {
        cv.put(a, b, y + 1, m(st[2]));
    }
    let n = rng.randint(8, 14);
    for i in 0..n {
        let ang = i as f64 / n as f64 * std::f64::consts::TAU;
        let (a0, b0) = cell_at(x0 + ang.cos() * radius * SQ3, z0 + ang.sin() * radius * SQ3);
        let g = cv.ground(a0, b0);
        if g <= 0 {
            continue;
        }
        let roll = rng.random();
        let hh = if roll < 0.75 { rng.randint(20, 60) } else { rng.randint(60, 90) };
        if roll >= 0.3 {
            for yy in g + 1..g + hh {
                cv.disk(a0, b0, yy, 2, if yy % 2 == 0 { m(st[0]) } else { m(st[2]) });
            }
        }
    }
    let ang = rng.uniform(0.0, std::f64::consts::TAU);
    let half = rng.uniform(10.0, 16.0);
    let ah = rng.randint(30, 55);
    for sgn in [-1.0_f64, 1.0] {
        let (a0, b0) = cell_at(
            x0 + (ang.cos() * radius * 0.5 - ang.sin() * half * sgn) * SQ3,
            z0 + (ang.sin() * radius * 0.5 + ang.cos() * half * sgn) * SQ3,
        );
        let g = cv.ground(a0, b0);
        let g = if g > 0 { g } else { y };
        for yy in g + 1..y + ah {
            cv.disk(a0, b0, yy, 2, m(st[1]));
        }
    }
    for k in 0..41 {
        let t = k as f64 / 40.0;
        let w = (t * 2.0 - 1.0) * half;
        let yy = y + ah + ((t * std::f64::consts::PI).sin() * 10.0) as i32;
        let (a, b) = cell_at(
            x0 + (ang.cos() * radius * 0.5 - ang.sin() * w) * SQ3,
            z0 + (ang.sin() * radius * 0.5 + ang.cos() * w) * SQ3,
        );
        for d in 0..3 {
            cv.disk(a, b, yy + d, 1, if d == 1 { m(st[2]) } else { m(st[1]) });
        }
    }
    let hq = q + (radius * 0.35) as i64;
    let hr = r - (radius * 0.2) as i64;
    let g = cv.ground(hq, hr);
    let g = if g > 0 { g } else { y };
    for (a, b, d, _) in cv.round_cells(hq, hr, 7.0) {
        let h = ((49.0 - d * d).max(0.0).sqrt() * 1.3) as i32;
        for yy in (g - 2)..(g + h) {
            cv.put(a, b, yy, m(st[0]));
        }
    }
    for dw in [-2_i64, 2] {
        cv.put(hq + 6, hr + dw, g + 5, m("ink_terrazzo"));
        cv.put(hq + 6, hr + dw, g + 6, m("ink_terrazzo"));
    }
    let span = radius as i32;
    for _ in 0..50 {
        let a = q + rng.randint(-span, span) as i64;
        let b = r + rng.randint(-span, span) as i64;
        let gg = cv.ground(a, b);
        if gg > 0 && cv.get(a, b, gg + 1).is_none() {
            let choice = ["cobble", "mossrock", st[1], "mossy_bricks", "shrub"][rng.randbelow(5) as usize];
            cv.put(a, b, gg + 1, m(choice));
        }
    }
    cv.lamp(q, r, y + 2, m("lumen_lamp"));
    cv.chest(q, r, y + 2);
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
        _ => watchtower(&mut cv, &mut rng, q, r, y),
    }
    cv.cells
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::Settings;

    #[test]
    fn builder_rng_matches_python_and_the_fortress_is_huge() {
        let mut rng = PyRng::seed_u64(233790472110676);
        let got = rng.random();
        assert!((got - 0.8080457109259064).abs() < 1e-12, "{got}");
        let g = Generator::new(7, Settings::default());
        let cells = build(&g, "floating_fortress", 233790472110676, 169, 45, 410);
        assert!(cells.len() > 400, "{}", cells.len());
        assert!(cells.values().any(|(mat, _)| *mat == m("turf") || *mat == 1));
    }
}
