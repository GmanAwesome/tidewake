//! Rising wind-mote columns above natural geysers and placed Updraft Beacons.

use tidewake_core::config::LAYER;
use tidewake_core::hex::center;
use tidewake_core::updraft::UpdraftColumn;

use super::drops::fx_vert;
use super::CpuMesh;

/// Camera-relative translucent wind motes and upward streaks for nearby columns.
pub fn wind_column_mesh(columns: &[UpdraftColumn], cam: [f64; 3], time: f32) -> CpuMesh {
    let mut mesh = CpuMesh { verts: Vec::new(), idx: Vec::new() };
    for col in columns {
        append_column(&mut mesh, *col, cam, time);
    }
    mesh
}

fn append_column(mesh: &mut CpuMesh, col: UpdraftColumn, cam: [f64; 3], time: f32) {
    let (cx, cz) = center(col.q, col.r);
    let dx = cx - cam[0];
    let dz = cz - cam[2];
    if dx * dx + dz * dz > 140.0 * 140.0 {
        return;
    }
    let y0 = col.y0 as f32 * LAYER as f32;
    let y1 = col.y1 as f32 * LAYER as f32;
    let height = (y1 - y0).max(4.0);
    let tint = if col.beacon {
        [0.72, 0.92, 1.0]
    } else {
        [0.86, 0.94, 1.0]
    };
    let motes = if col.beacon { 28 } else { 36 };
    let seed = (col.q.wrapping_mul(31) ^ col.r.wrapping_mul(17) ^ col.y0 as i64) as u32;
    for i in 0..motes {
        let h = hash(seed, i);
        let spin = time * (0.55 + h * 0.4) + i as f32 * 0.7;
        let rise = (time * (3.4 + h * 1.6) + h * height).rem_euclid(height);
        let rad = 0.18 + h * 0.85;
        let x = (cx + spin.cos() as f64 * rad as f64 - cam[0]) as f32;
        let y = (y0 + rise - cam[1] as f32);
        let z = (cz + spin.sin() as f64 * rad as f64 - cam[2]) as f32;
        let fade = 1.0 - (rise / height) * 0.35;
        append_mote(mesh, [x, y, z], 0.045 + h * 0.03, tint, 0.28 + 0.34 * fade);
    }
    // A few taller translucent streaks so the column reads from far away.
    for i in 0..6 {
        let h = hash(seed.wrapping_add(90), i);
        let ang = time * 0.4 + i as f32 * 1.05;
        let rad = 0.35 + h * 0.4;
        let x = (cx + ang.cos() as f64 * rad as f64 - cam[0]) as f32;
        let z = (cz + ang.sin() as f64 * rad as f64 - cam[2]) as f32;
        let yb = y0 - cam[1] as f32;
        let yt = y1 - cam[1] as f32;
        append_streak(mesh, [x, yb, z], [x, yt, z], tint, 0.10 + 0.08 * h);
    }
}

fn append_mote(mesh: &mut CpuMesh, p: [f32; 3], r: f32, col: [f32; 3], alpha: f32) {
    let n = [0.0, 1.0, 0.0];
    let b = mesh.verts.len() as u32;
    let pts = [
        [p[0], p[1] + r * 1.4, p[2]],
        [p[0] + r, p[1], p[2]],
        [p[0], p[1] - r * 0.6, p[2]],
        [p[0] - r, p[1], p[2]],
    ];
    for q in pts {
        mesh.verts.push(fx_vert(q, n, col, alpha));
    }
    mesh.idx.extend([b, b + 1, b + 2, b, b + 2, b + 3]);
}

fn append_streak(mesh: &mut CpuMesh, a: [f32; 3], btm: [f32; 3], col: [f32; 3], alpha: f32) {
    let w = 0.06;
    let n = [1.0, 0.0, 0.0];
    let b = mesh.verts.len() as u32;
    let pts = [
        [a[0] - w, a[1], a[2]],
        [a[0] + w, a[1], a[2]],
        [btm[0] + w, btm[1], btm[2]],
        [btm[0] - w, btm[1], btm[2]],
    ];
    for p in pts {
        mesh.verts.push(fx_vert(p, n, col, alpha));
    }
    mesh.idx.extend([b, b + 1, b + 2, b, b + 2, b + 3, b, b + 2, b + 1, b, b + 3, b + 2]);
}

fn hash(seed: u32, i: u32) -> f32 {
    let mut x = seed.wrapping_mul(747796405).wrapping_add(i.wrapping_mul(2891336453));
    x = (x ^ (x >> 16)).wrapping_mul(2246822519);
    (x & 0x00ff_ffff) as f32 / 16_777_215.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn geyser_and_beacon_columns_emit_rising_motes() {
        let cols = [
            UpdraftColumn { q: 0, r: 0, y0: 40, y1: 140, beacon: false },
            UpdraftColumn { q: 2, r: -1, y0: 36, y1: 132, beacon: true },
        ];
        let mesh = wind_column_mesh(&cols, [0.0, 40.0, 0.0], 1.5);
        assert!(mesh.idx.len() > 80, "idx {}", mesh.idx.len());
        assert!(mesh.verts.iter().any(|v| v.tex[1] > 0.05 && v.tex[1] < 1.0));
    }
}
