//! Score wide camera poses for README vistas.
//!
//! Samples generator columns and a sparse set of generated chunks so stacked
//! sky-tier islands count toward the view, then prints the best poses as JSON.

use std::collections::HashMap;
use std::env;

use tidewake_core::chunk::{self, Chunk};
use tidewake_core::columns::Generator;
use tidewake_core::config::{CHUNK, LAYER};
use tidewake_core::hex::{self, cell_at, center};
use tidewake_core::settings::Settings;

#[derive(Clone)]
struct Pose {
    seed: i64,
    x: f64,
    y: f64,
    z: f64,
    yaw: f32,
    pitch: f32,
    score: f64,
    islands: i32,
    falls: i32,
    height_span: i32,
    high: i32,
}

fn main() {
    let mut seeds: Vec<i64> = Vec::new();
    let mut top_n = 8usize;
    let args: Vec<String> = env::args().skip(1).collect();
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--top" => {
                top_n = args.get(i + 1).and_then(|s| s.parse().ok()).unwrap_or(8);
                i += 2;
            }
            s => {
                if let Ok(v) = s.parse::<i64>() {
                    seeds.push(v);
                }
                i += 1;
            }
        }
    }
    if seeds.is_empty() {
        seeds = vec![
            7, 42, 1, 99, 123, 256, 512, 777, 1024, 2026, 4096, 9001, 12345, 31415, 65535, 8675309,
            424242, 99991, -17, -404, -1565669544,
        ];
    }

    let mut all = Vec::new();
    for seed in seeds {
        let mut poses = scout_seed(seed);
        poses.sort_by(|a, b| b.score.partial_cmp(&a.score).unwrap());
        poses.truncate(top_n);
        all.extend(poses);
    }
    all.sort_by(|a, b| b.score.partial_cmp(&a.score).unwrap());
    println!("[");
    for (i, p) in all.iter().enumerate() {
        let comma = if i + 1 == all.len() { "" } else { "," };
        println!(
            "  {{\"seed\":{},\"x\":{:.2},\"y\":{:.2},\"z\":{:.2},\"yaw\":{:.1},\"pitch\":{:.1},\"score\":{:.2},\"islands\":{},\"falls\":{},\"height_span\":{},\"high\":{}}}{}",
            p.seed, p.x, p.y, p.z, p.yaw, p.pitch, p.score, p.islands, p.falls, p.height_span, p.high, comma
        );
    }
    println!("]");
}

fn scout_seed(seed: i64) -> Vec<Pose> {
    let gen = Generator::new(seed, Settings::default());
    let spawn = chunk::find_spawn(&gen);
    let mut cols = HashMap::new();
    let step = 6i64;
    let radius = 220i64;
    for dq in (-radius..=radius).step_by(step as usize) {
        for dr in (-radius..=radius).step_by(step as usize) {
            let q = spawn.q + dq;
            let r = spawn.r + dr;
            cols.insert((q, r), gen.sample(q, r));
        }
    }

    let mut chunks: HashMap<(i32, i32), Chunk> = HashMap::new();
    for cq in -8..=8 {
        for cr in -8..=8 {
            if (cq * cq + cr * cr) % 3 == 0 {
                let c = chunk::generate(&gen, spawn.q as i32 / CHUNK + cq, spawn.r as i32 / CHUNK + cr);
                chunks.insert((c.cq, c.cr), c);
            }
        }
    }

    let mut land = Vec::new();
    for (&(q, r), col) in &cols {
        if col.land {
            land.push((q, r, col.top, col.fall, col.island_r));
        }
    }
    if land.len() < 12 {
        return Vec::new();
    }

    let mut poses = Vec::new();
    let heights = [220.0, 340.0, 460.0, 620.0, 780.0];
    let offsets = [90.0, 170.0, 260.0];
    let mut anchors = land.clone();
    anchors.sort_by(|a, b| b.4.partial_cmp(&a.4).unwrap_or(std::cmp::Ordering::Equal));
    anchors.truncate(8);
    for &(q, r, top, _, _) in land.iter().step_by(11).take(8) {
        anchors.push((q, r, top, false, 8.0));
    }

    for &(aq, ar, atop, _, _) in &anchors {
        let (ax, az) = center(aq, ar);
        for &dist in &offsets {
            for k in 0..6 {
                let ang = k as f64 * std::f64::consts::TAU / 6.0;
                let x = ax + ang.cos() * dist;
                let z = az + ang.sin() * dist;
                let (cq, cr) = cell_at(x, z);
                let here = gen.sample(cq, cr);
                for &y in &heights {
                    let layer = (y / LAYER).floor() as i32;
                    if here.land && layer <= here.top + 4 && layer >= here.bottom - 2 {
                        continue;
                    }
                    if occupied_at(&chunks, cq, cr, layer) {
                        continue;
                    }
                    for yaw_i in 0..8 {
                        let yaw = yaw_i as f32 * 45.0;
                        for &pitch in &[-8.0f32, -18.0, 12.0] {
                            if let Some(pose) = score_pose(seed, x, y, z, yaw, pitch, &gen, &cols, &chunks, atop) {
                                if pose.score > 18.0 {
                                    poses.push(pose);
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    poses
}

fn occupied_at(chunks: &HashMap<(i32, i32), Chunk>, q: i64, r: i64, layer: i32) -> bool {
    let cq = q.div_euclid(CHUNK as i64) as i32;
    let cr = r.div_euclid(CHUNK as i64) as i32;
    let Some(chunk) = chunks.get(&(cq, cr)) else { return false };
    let lq = q.rem_euclid(CHUNK as i64) as i32;
    let lr = r.rem_euclid(CHUNK as i64) as i32;
    chunk.get(lq, layer, lr) != 0
}

fn score_pose(
    seed: i64,
    x: f64,
    y: f64,
    z: f64,
    yaw_deg: f32,
    pitch_deg: f32,
    gen: &Generator,
    cols: &HashMap<(i64, i64), tidewake_core::columns::Column>,
    chunks: &HashMap<(i32, i32), Chunk>,
    _anchor_top: i32,
) -> Option<Pose> {
    let yaw = yaw_deg.to_radians();
    let pitch = pitch_deg.to_radians();
    let (fx, fy, fz) = look(yaw, pitch);
    let mut islands = 0;
    let mut falls = 0;
    let mut high = 0;
    let mut min_top = 999;
    let mut max_top = 0;
    let mut near_block = 0;
    let mut seen = std::collections::HashSet::new();

    for step in 1..48 {
        let dist = 18.0 + step as f64 * 16.0;
        for side in [-0.35, -0.18, 0.0, 0.18, 0.35] {
            let rx = x + (fx as f64 * dist) + (-fz as f64) * dist * side;
            let rz = z + (fz as f64 * dist) + (fx as f64) * dist * side;
            let ry = y + fy as f64 * dist;
            let (q, r) = cell_at(rx, rz);
            if !seen.insert((q, r)) {
                continue;
            }
            let col = cols.get(&(q, r)).copied().unwrap_or_else(|| gen.sample(q, r));
            let layer = (ry / LAYER).floor() as i32;
            if col.land {
                if dist < 28.0 && layer <= col.top + 2 && layer >= col.bottom {
                    near_block += 1;
                }
                if (col.top as f64 * LAYER - ry).abs() < 90.0 || dist > 40.0 {
                    islands += 1;
                    min_top = min_top.min(col.top);
                    max_top = max_top.max(col.top);
                    if col.top > 280 {
                        high += 1;
                    }
                    if col.fall {
                        falls += 1;
                    }
                }
            }
            if let Some(top) = sky_top(chunks, q, r) {
                if top > 300 {
                    high += 1;
                    max_top = max_top.max(top);
                    islands += 1;
                }
            }
        }
    }

    if near_block > 3 || islands < 10 {
        return None;
    }
    let span = (max_top - min_top).max(0);
    let score = islands as f64 * 1.4
        + falls as f64 * 3.5
        + span as f64 * 0.08
        + high as f64 * 1.1
        + (y / 40.0)
        - near_block as f64 * 4.0
        + if pitch_deg < 0.0 { 2.0 } else { 0.0 };
    Some(Pose { seed, x, y, z, yaw: yaw_deg, pitch: pitch_deg, score, islands, falls, height_span: span, high })
}

fn sky_top(chunks: &HashMap<(i32, i32), Chunk>, q: i64, r: i64) -> Option<i32> {
    let cq = q.div_euclid(CHUNK as i64) as i32;
    let cr = r.div_euclid(CHUNK as i64) as i32;
    let chunk = chunks.get(&(cq, cr))?;
    let lq = q.rem_euclid(CHUNK as i64) as i32;
    let lr = r.rem_euclid(CHUNK as i64) as i32;
    for y in (280..1000).rev() {
        if chunk.get(lq, y, lr) != 0 {
            return Some(y);
        }
    }
    None
}

fn look(yaw: f32, pitch: f32) -> (f32, f32, f32) {
    let cp = pitch.cos();
    (yaw.sin() * cp, pitch.sin(), -yaw.cos() * cp)
}

#[allow(dead_code)]
fn _hex_center(q: i64, r: i64) -> (f64, f64) {
    hex::center(q, r)
}
