//! First-person held items, matching `models.item_model` and `session._held_model`.
//!
//! Blocks are small hex prisms. Tools are pixel sprites extruded into hex columns.
//! The mesh is built in camera space: lower right of the view, with walk bob and swing.

use tidewake_core::hex;
use tidewake_core::materials::{self, KIND_DECO};

use super::{CpuMesh, Vert};

/// Camera and animation inputs for the item in hand.
#[derive(Clone, Copy)]
pub struct HeldPose {
    pub yaw: f32,
    pub pitch: f32,
    pub bob: f32,
    /// 0 idle, 1 at the start of a mine or use swing. Python `session.swing`.
    pub swing: f32,
    pub item: u16,
}

/// Camera-relative mesh of the held item, or the empty-hand mitten when `item` is 0.
pub fn held_item_mesh(pose: HeldPose) -> CpuMesh {
    let sw = if pose.swing > 0.0 { (pose.swing * std::f32::consts::PI).sin() } else { 0.0 };
    let (fwd, right, up) = basis(pose.yaw, pose.pitch);
    let yaw = pose.yaw.to_degrees();
    let pitch = pose.pitch.to_degrees();
    if pose.item == 0 {
        let mut mesh = CpuMesh { verts: Vec::new(), idx: Vec::new() };
        prism(&mut mesh, 0.0, 0.0, -0.18, 0.18, 0.12, [0.98, 0.80, 0.70], [0.92, 0.72, 0.62]);
        let offset = add(add(scale(fwd, 0.55), scale(right, 0.38)), scale(up, -(0.42 + pose.bob)));
        return transform(mesh, yaw + 10.0, pitch - 60.0 + sw * 40.0, 0.0, 1.0, offset);
    }
    let mesh = item_model(pose.item);
    let pos = add(
        add(scale(fwd, 0.62 - sw * 0.06), scale(right, 0.36 - sw * 0.08)),
        scale(up, -(0.30 + pose.bob + sw * 0.05)),
    );
    if sprite_held(pose.item) {
        transform(mesh, yaw + 18.0, pitch - 50.0 - sw * 70.0, -8.0 + sw * 12.0, 0.42, pos)
    } else {
        transform(mesh, yaw + 12.0, pitch - 18.0 - sw * 40.0, 0.0, 0.24, pos)
    }
}

fn sprite_held(item: u16) -> bool {
    matches!(item, 256 | 262 | 274..=294 | 311)
}

fn item_model(item: u16) -> CpuMesh {
    let mut mesh = CpuMesh { verts: Vec::new(), idx: Vec::new() };
    if item < 256 {
        let id = (item as u8).min((materials::N - 1) as u8);
        let mat = materials::get(id);
        if mat.kind == KIND_DECO {
            prism(&mut mesh, 0.0, 0.0, -0.35, 0.25, 0.28, mat.top, scale3(mat.side, 0.9));
        } else {
            prism(&mut mesh, 0.0, 0.0, -0.35, 0.35, 0.5, mat.top, mat.side);
        }
        return mesh;
    }
    match item {
        256 | 116 => sprite(&mut mesh, STICK, [0.66, 0.50, 0.34], [0.66, 0.50, 0.34]),
        257 => lump(&mut mesh, [0.98, 0.52, 0.30], [0.30, 0.28, 0.32]),
        258 => ingot(&mut mesh, [0.38, 0.84, 0.70]),
        259 => ingot(&mut mesh, [0.88, 0.92, 1.00]),
        260 => gem(&mut mesh, [0.80, 0.56, 1.00]),
        261 => lump(&mut mesh, [0.99, 0.95, 0.90], [0.95, 0.90, 0.86]),
        262 => sprite(&mut mesh, STICK, [0.98, 0.86, 0.70], [0.98, 0.86, 0.70]),
        263 => gem(&mut mesh, [1.00, 0.86, 0.45]),
        264 => lump(&mut mesh, [0.42, 0.30, 0.62], [0.32, 0.22, 0.48]),
        265 => ingot(&mut mesh, [0.82, 0.46, 0.40]),
        266 => berries(&mut mesh, [0.62, 0.36, 0.86]),
        274..=293 => {
            let tier = ((item - 274) / 4) as usize;
            let kind = ((item - 274) % 4) as usize;
            let col = TIER_COL[tier.min(4)];
            let rows = match kind {
                0 => PICK,
                1 => AXE,
                2 => SPADE,
                _ => BLADE,
            };
            sprite(&mut mesh, rows, col, [0.66, 0.50, 0.34]);
        }
        294 => sprite_rod(&mut mesh),
        311 => sprite(&mut mesh, HOE, [0.70, 0.68, 0.66], [0.66, 0.50, 0.34]),
        _ => {
            let name_col = [0.80, 0.78, 0.72];
            prism(&mut mesh, 0.0, 0.0, -0.3, 0.3, 0.3, name_col, scale3(name_col, 0.85));
        }
    }
    mesh
}

const TIER_COL: [[f32; 3]; 5] = [
    [0.80, 0.62, 0.42],
    [0.70, 0.68, 0.66],
    [0.38, 0.84, 0.70],
    [0.86, 0.90, 1.00],
    [0.78, 0.55, 1.00],
];

const PICK: &[&str] = &["..MMMMM..", ".MD.H.DM.", "M...H...M", "....H....", "....H....", "....H....", "....H....", "....H...."];
const AXE: &[&str] = &[".MMH.....", "MMMH.....", "MMDH.....", ".MMH.....", "...H.....", "...H.....", "...H.....", "...H....."];
const SPADE: &[&str] = &["...MMM...", "...MDM...", "...MMM...", "....M....", "....H....", "....H....", "....H....", "...HHH..."];
const BLADE: &[&str] = &["....M....", "...MDM...", "...MDM...", "...MDM...", "...MDM...", "...MDM...", "..HHHHH..", "....H....", "....H...."];
const STICK: &[&str] = &["......H", ".....H.", "....H..", "...H...", "..H....", ".H.....", "H......"];
const HOE: &[&str] = &["...MMMM..", "...M..M..", "....H....", "....H....", "....H....", "....H....", "....H....", "...HHH..."];
const ROD: &[&str] = &[".......M.", "......M.L", ".....M..L", "....H...L", "...H.....", "..H......", ".H.......", "H........"];

fn sprite(mesh: &mut CpuMesh, rows: &[&str], metal: [f32; 3], handle: [f32; 3]) {
    sprite_colored(mesh, rows, metal, handle, [0.95, 0.92, 0.85]);
}

fn sprite_rod(mesh: &mut CpuMesh) {
    sprite_colored(mesh, ROD, [0.72 * 0.85, 0.56 * 0.85, 0.36 * 0.85], [0.66, 0.50, 0.34], [0.95, 0.92, 0.85]);
}

fn sprite_colored(mesh: &mut CpuMesh, rows: &[&str], metal: [f32; 3], handle: [f32; 3], line: [f32; 3]) {
    let h = rows.len() as f32;
    let w = rows.iter().map(|r| r.len()).max().unwrap_or(1) as f32;
    let px = 0.11;
    let depth = 0.11;
    let dark = scale3(metal, 0.75);
    let mut local = CpuMesh { verts: Vec::new(), idx: Vec::new() };
    for (j, row) in rows.iter().enumerate() {
        for (i, ch) in row.chars().enumerate() {
            let col = match ch {
                'M' => metal,
                'D' => dark,
                'H' => handle,
                'L' => line,
                _ => continue,
            };
            let x = (i as f32 - (w - 1.0) * 0.5) * px;
            let y = ((h - 1.0) * 0.5 - j as f32) * px;
            prism(&mut local, x, -y, -depth * 0.5, depth * 0.5, px * 0.6, col, scale3(col, 0.85));
        }
    }
    let rotated = transform(local, 0.0, 90.0, 0.0, 1.0, [0.0, 0.0, 0.0]);
    let base = mesh.verts.len() as u32;
    mesh.verts.extend(rotated.verts);
    mesh.idx.extend(rotated.idx.into_iter().map(|i| i + base));
}

fn lump(mesh: &mut CpuMesh, c1: [f32; 3], c2: [f32; 3]) {
    prism(mesh, 0.0, 0.0, -0.22, 0.06, 0.28, c1, scale3(c1, 0.85));
    prism(mesh, 0.06, 0.04, 0.06, 0.22, 0.18, scale3(c1, 1.05), scale3(c2, 0.95));
}

fn ingot(mesh: &mut CpuMesh, c1: [f32; 3]) {
    prism(mesh, 0.0, 0.0, -0.12, 0.08, 0.34, c1, scale3(c1, 0.85));
    prism(mesh, 0.0, 0.0, 0.08, 0.14, 0.24, scale3(c1, 1.08), scale3(c1, 0.9));
}

fn gem(mesh: &mut CpuMesh, c1: [f32; 3]) {
    prism(mesh, 0.0, 0.0, -0.30, 0.10, 0.22, c1, scale3(c1, 0.85));
    prism(mesh, 0.0, 0.0, 0.10, 0.30, 0.12, c1, scale3(c1, 0.9));
}

fn berries(mesh: &mut CpuMesh, c1: [f32; 3]) {
    prism(mesh, -0.12, 0.05, -0.15, 0.08, 0.13, c1, scale3(c1, 0.8));
    prism(mesh, 0.12, 0.05, -0.15, 0.08, 0.13, c1, scale3(c1, 0.8));
    prism(mesh, 0.0, -0.14, -0.15, 0.08, 0.13, c1, scale3(c1, 0.8));
    prism(mesh, 0.0, 0.0, 0.08, 0.2, 0.04, [0.4, 0.6, 0.35], [0.4, 0.6, 0.35]);
}

fn prism(mesh: &mut CpuMesh, cx: f32, cz: f32, y0: f32, y1: f32, rad: f32, top: [f32; 3], side: [f32; 3]) {
    let corners = hex::corners();
    let n = [0.0, 1.0, 0.0];
    let mut ring = [[0.0f32; 3]; 6];
    for i in 0..6 {
        ring[i] = [cx + corners[i].0 as f32 * rad, y1, cz + corners[i].1 as f32 * rad];
    }
    let b = mesh.verts.len() as u32;
    mesh.verts.push(Vert::plain([cx, y1, cz], n, top));
    for p in ring {
        mesh.verts.push(Vert::plain(p, n, top));
    }
    // Same outward winding as dropped-item prisms: corners are CCW in XZ, so
    // the top fan runs the other way to stay CCW from +Y.
    for i in 0..6 {
        mesh.idx.extend([b, b + 1 + ((i + 1) % 6), b + 1 + i]);
    }
    let nd = [0.0, -1.0, 0.0];
    let b = mesh.verts.len() as u32;
    mesh.verts.push(Vert::plain([cx, y0, cz], nd, side));
    for i in 0..6 {
        let p = [cx + corners[i].0 as f32 * rad, y0, cz + corners[i].1 as f32 * rad];
        mesh.verts.push(Vert::plain(p, nd, side));
    }
    for i in 0..6 {
        mesh.idx.extend([b, b + 1 + i, b + 1 + ((i + 1) % 6)]);
    }
    for d in 0..6 {
        let i0 = (d + 5) % 6;
        let i1 = d;
        let a = [cx + corners[i0].0 as f32 * rad, y0, cz + corners[i0].1 as f32 * rad];
        let btm = [cx + corners[i1].0 as f32 * rad, y0, cz + corners[i1].1 as f32 * rad];
        let top_b = [cx + corners[i1].0 as f32 * rad, y1, cz + corners[i1].1 as f32 * rad];
        let top_a = [cx + corners[i0].0 as f32 * rad, y1, cz + corners[i0].1 as f32 * rad];
        let ex = btm[0] - a[0];
        let ez = btm[2] - a[2];
        let len = (ex * ex + ez * ez).sqrt().max(1e-5);
        let mut nrm = [ez / len, 0.0, -ex / len];
        let mid_x = (a[0] + btm[0]) * 0.5 - cx;
        let mid_z = (a[2] + btm[2]) * 0.5 - cz;
        if nrm[0] * mid_x + nrm[2] * mid_z < 0.0 {
            nrm = [-nrm[0], 0.0, -nrm[2]];
        }
        let base = mesh.verts.len() as u32;
        for p in [a, top_a, top_b, btm] {
            mesh.verts.push(Vert::plain(p, nrm, side));
        }
        mesh.idx.extend([base, base + 1, base + 2, base, base + 2, base + 3]);
    }
}

fn transform(mesh: CpuMesh, yaw_deg: f32, pitch_deg: f32, roll_deg: f32, scale: f32, offset: [f32; 3]) -> CpuMesh {
    let r = rot_matrix(yaw_deg, pitch_deg, roll_deg);
    let mut out = CpuMesh { verts: Vec::with_capacity(mesh.verts.len()), idx: mesh.idx };
    for v in mesh.verts {
        let p = mul(&r, v.pos);
        let n = mul(&r, v.nrm);
        out.verts.push(Vert {
            pos: [p[0] * scale + offset[0], p[1] * scale + offset[1], p[2] * scale + offset[2]],
            nrm: n,
            col: v.col,
            uv: v.uv,
            tex: v.tex,
        });
    }
    out
}

fn rot_matrix(yaw: f32, pitch: f32, roll: f32) -> [[f32; 3]; 3] {
    let (a, b, c) = ((-yaw).to_radians(), pitch.to_radians(), roll.to_radians());
    let ry = [[a.cos(), 0.0, a.sin()], [0.0, 1.0, 0.0], [-a.sin(), 0.0, a.cos()]];
    let rx = [[1.0, 0.0, 0.0], [0.0, b.cos(), -b.sin()], [0.0, b.sin(), b.cos()]];
    let rz = [[c.cos(), -c.sin(), 0.0], [c.sin(), c.cos(), 0.0], [0.0, 0.0, 1.0]];
    mulm(&ry, &mulm(&rx, &rz))
}

fn mulm(a: &[[f32; 3]; 3], b: &[[f32; 3]; 3]) -> [[f32; 3]; 3] {
    let mut o = [[0.0; 3]; 3];
    for i in 0..3 {
        for j in 0..3 {
            o[i][j] = a[i][0] * b[0][j] + a[i][1] * b[1][j] + a[i][2] * b[2][j];
        }
    }
    o
}

fn mul(m: &[[f32; 3]; 3], v: [f32; 3]) -> [f32; 3] {
    [
        m[0][0] * v[0] + m[0][1] * v[1] + m[0][2] * v[2],
        m[1][0] * v[0] + m[1][1] * v[1] + m[1][2] * v[2],
        m[2][0] * v[0] + m[2][1] * v[1] + m[2][2] * v[2],
    ]
}

fn basis(yaw: f32, pitch: f32) -> ([f32; 3], [f32; 3], [f32; 3]) {
    let (sy, cy) = (yaw.sin(), yaw.cos());
    let (sp, cp) = (pitch.sin(), pitch.cos());
    let fwd = [sy * cp, sp, -cy * cp];
    let right = [cy, 0.0, sy];
    let up = [
        right[1] * fwd[2] - right[2] * fwd[1],
        right[2] * fwd[0] - right[0] * fwd[2],
        right[0] * fwd[1] - right[1] * fwd[0],
    ];
    (fwd, right, up)
}

fn add(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

fn scale(a: [f32; 3], k: f32) -> [f32; 3] {
    [a[0] * k, a[1] * k, a[2] * k]
}

fn scale3(c: [f32; 3], k: f32) -> [f32; 3] {
    [c[0] * k, c[1] * k, c[2] * k]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_held_block_and_pick_both_build_and_sit_in_front_of_the_camera() {
        let block = held_item_mesh(HeldPose { yaw: 0.0, pitch: 0.0, bob: 0.0, swing: 0.0, item: 3 });
        assert!(!block.idx.is_empty());
        let pick = held_item_mesh(HeldPose { yaw: 0.0, pitch: 0.0, bob: 0.02, swing: 0.6, item: 274 });
        assert!(pick.verts.len() > 20);
        let mid_z: f32 = pick.verts.iter().map(|v| v.pos[2]).sum::<f32>() / pick.verts.len() as f32;
        assert!(mid_z < 0.0, "yaw 0 looks down -z, held item sits ahead, z={mid_z}");
        let empty = held_item_mesh(HeldPose { yaw: 0.0, pitch: 0.0, bob: 0.0, swing: 0.0, item: 0 });
        assert!(!empty.idx.is_empty());
    }
}
