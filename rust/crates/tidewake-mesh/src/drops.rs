//! Juicy 3D dropped-item meshes: mini hex prisms, extruded item silhouettes,
//! contact shadows, stack clusters, magnet shrink, and rare-drop sparkle.

use tidewake_core::craft;
use tidewake_core::drops::{DroppedItem, COLLECT_RANGE, MAGNET_RANGE};
use tidewake_core::hex;
use tidewake_core::materials::{self, KIND_DECO};

use super::{CpuMesh, Vert};

/// One clustered mini-prism (or sprite) that belongs to a dropped stack.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DropInstance {
    pub ox: f32,
    pub oy: f32,
    pub oz: f32,
    pub scale: f32,
    pub yaw: f32,
    pub tilt: f32,
}

/// How many clustered visuals a merged stack draws. 1, 2, or 3.
pub fn cluster_count(count: u16) -> u8 {
    if count <= 1 {
        1
    } else if count < 8 {
        2
    } else {
        3
    }
}

/// Layout of the clustered instances for one drop, in local metres.
pub fn cluster_instances(item: &DroppedItem, player: (f64, f64, f64)) -> Vec<DropInstance> {
    let n = cluster_count(item.count);
    let bob = item.bob() as f32;
    let yaw = item.age * 1.7 + item.born as f32 * 0.37;
    let tilt = 12.0_f32.to_radians();
    let shrink = magnet_scale(item, player);
    let base = 0.28 * shrink;
    let mut out = Vec::with_capacity(n as usize);
    for i in 0..n {
        let (ox, oz) = cluster_offset(i, n);
        out.push(DropInstance {
            ox,
            oy: bob + i as f32 * 0.015,
            oz,
            scale: base * (1.0 - i as f32 * 0.06),
            yaw: yaw + i as f32 * 0.55,
            tilt,
        });
    }
    out
}

fn cluster_offset(i: u8, n: u8) -> (f32, f32) {
    if n <= 1 {
        return (0.0, 0.0);
    }
    let a = i as f32 * std::f32::consts::TAU / n as f32 + 0.4;
    (a.cos() * 0.07, a.sin() * 0.07)
}

fn magnet_scale(item: &DroppedItem, player: (f64, f64, f64)) -> f32 {
    if item.age < item.pickup_at {
        return 1.0;
    }
    let dx = item.x - player.0;
    let dy = item.y - (player.1 + 0.9);
    let dz = item.z - player.2;
    let dist = (dx * dx + dy * dy + dz * dz).sqrt();
    if dist >= MAGNET_RANGE {
        1.0
    } else {
        let t = ((dist - COLLECT_RANGE) / (MAGNET_RANGE - COLLECT_RANGE)).clamp(0.0, 1.0) as f32;
        0.28 + 0.72 * t
    }
}

pub fn is_block_drop(id: u16) -> bool {
    (id as usize) < materials::N && id != 0
}

pub fn is_rare_drop(id: u16) -> bool {
    matches!(
        id,
        12 | 24 | 36 | 37 | 38 | 39 | 246 | 252 | 257 | 258 | 259 | 260 | 263 | 264
    ) || (id < materials::N as u16 && materials::get(id as u8).emit >= 0.45)
}

/// Opaque drop bodies plus a translucent FX mesh (shadows and sparkles).
/// Vertices are camera-relative.
pub fn dropped_item_meshes(
    items: &[DroppedItem],
    cam: [f64; 3],
    player: (f64, f64, f64),
    time: f32,
    shadows: bool,
) -> (CpuMesh, CpuMesh) {
    let mut body = CpuMesh { verts: Vec::new(), idx: Vec::new() };
    let mut fx = CpuMesh { verts: Vec::new(), idx: Vec::new() };
    for item in items {
        let instances = cluster_instances(item, player);
        let hover = item.bob() as f32;
        if shadows {
            let ground_y = item.y as f32 - 0.04;
            let shadow_r = 0.16 + 0.05 * hover.max(0.0) / 0.08;
            let shadow_a = (0.42 - hover.max(0.0) * 1.4).clamp(0.18, 0.46);
            append_shadow(
                &mut fx,
                [
                    (item.x - cam[0]) as f32,
                    (ground_y as f64 - cam[1]) as f32,
                    (item.z - cam[2]) as f32,
                ],
                shadow_r * magnet_scale(item, player),
                shadow_a,
            );
        }
        for inst in &instances {
            let mut local = if is_block_drop(item.id) {
                block_prism(item.id as u8, inst.scale)
            } else {
                item_silhouette(item.id, inst.scale)
            };
            transform_drop(&mut local, inst.yaw, inst.tilt);
            place_cam(
                &mut body,
                &local,
                [
                    item.x + inst.ox as f64,
                    item.y + inst.oy as f64,
                    item.z + inst.oz as f64,
                ],
                cam,
            );
        }
        if is_rare_drop(item.id) {
            append_sparkle(
                &mut fx,
                [
                    (item.x - cam[0]) as f32,
                    (item.y as f32 + hover + 0.16 - cam[1] as f32),
                    (item.z - cam[2]) as f32,
                ],
                time,
                item.born,
            );
        }
    }
    (body, fx)
}

fn block_prism(id: u8, scale: f32) -> CpuMesh {
    let mat = materials::get(id);
    let rad = if mat.kind == KIND_DECO { 0.55 } else { 1.0 } * scale;
    let h = if mat.kind == KIND_DECO { 0.70 } else { 0.85 } * scale;
    let mut mesh = CpuMesh { verts: Vec::new(), idx: Vec::new() };
    textured_prism(&mut mesh, rad, h, id, mat.top, mat.side, mat.emit);
    mesh
}

fn item_silhouette(id: u16, scale: f32) -> CpuMesh {
    let mut mesh = CpuMesh { verts: Vec::new(), idx: Vec::new() };
    let name = craft::name_of(id).to_ascii_lowercase();
    let col = item_color(id, &name);
    if craft::kind_of(id) == "tool" || craft::kind_of(id) == "hoe" || craft::kind_of(id) == "rod" {
        extruded_bar(&mut mesh, scale, col);
    } else if name.contains("ingot") || name == "emberite" || name == "aetherite" || name == "brick" {
        untextured_prism(&mut mesh, 0.55 * scale, 0.22 * scale, col, scale3(col, 0.82));
    } else if name == "glimmer" || name.contains("lumen") || name.contains("glow") || name.contains("aether") {
        untextured_prism(&mut mesh, 0.28 * scale, 0.62 * scale, col, scale3(col, 0.9));
    } else {
        sprite_card(&mut mesh, scale, col);
    }
    mesh
}

fn item_color(id: u16, name: &str) -> [f32; 3] {
    if name.contains("aether") {
        [0.78, 0.58, 0.98]
    } else if name.contains("silver") {
        [0.86, 0.90, 0.96]
    } else if name.contains("verdigris") {
        [0.38, 0.78, 0.68]
    } else if name.contains("ember") {
        [0.92, 0.48, 0.28]
    } else if name.contains("glimmer") {
        [0.95, 0.86, 0.40]
    } else if name.contains("stick") {
        [0.62, 0.44, 0.26]
    } else {
        let pal = [
            [0.95, 0.55, 0.35],
            [0.45, 0.72, 0.95],
            [0.55, 0.78, 0.42],
            [0.95, 0.82, 0.40],
            [0.86, 0.55, 0.86],
            [0.70, 0.55, 0.38],
        ];
        pal[(id as usize) % pal.len()]
    }
}

fn textured_prism(mesh: &mut CpuMesh, rad: f32, height: f32, mat: u8, top: [f32; 3], side: [f32; 3], emit: f32) {
    let corners = hex::corners();
    let y0 = 0.0;
    let y1 = height;
    let glow = 1.0 + emit * 0.35;
    let top_c = [top[0] * glow, top[1] * glow, top[2] * glow];
    let side_c = [side[0] * glow, side[1] * glow, side[2] * glow];
    let n_up = [0.0, 1.0, 0.0];
    let b = mesh.verts.len() as u32;
    mesh.verts.push(Vert {
        pos: [0.0, y1, 0.0],
        nrm: n_up,
        col: top_c,
        uv: [0.5, 0.5],
        tex: [mat as f32, 0.0],
    });
    for i in 0..6 {
        let ox = corners[i].0 as f32 * rad;
        let oz = corners[i].1 as f32 * rad;
        mesh.verts.push(Vert {
            pos: [ox, y1, oz],
            nrm: n_up,
            col: top_c,
            uv: [0.5 + ox / (rad * 1.7320508), 0.5 + oz * 0.5 / rad.max(1e-4)],
            tex: [mat as f32, 0.0],
        });
    }
    // hex::corners() walks counter-clockwise in XZ, which is clockwise when
    // viewed from +Y. FrontFace::Ccw therefore needs the reverse fan so the
    // top cap is a front face from above.
    for i in 0..6 {
        mesh.idx.extend([b, b + 1 + ((i + 1) % 6), b + 1 + i]);
    }
    let n_dn = [0.0, -1.0, 0.0];
    let b = mesh.verts.len() as u32;
    mesh.verts.push(Vert {
        pos: [0.0, y0, 0.0],
        nrm: n_dn,
        col: side_c,
        uv: [0.5, 0.5],
        tex: [mat as f32, 1.0],
    });
    for i in 0..6 {
        let ox = corners[i].0 as f32 * rad;
        let oz = corners[i].1 as f32 * rad;
        mesh.verts.push(Vert {
            pos: [ox, y0, oz],
            nrm: n_dn,
            col: side_c,
            uv: [0.5 + ox / (rad * 1.7320508), 0.5 + oz * 0.5 / rad.max(1e-4)],
            tex: [mat as f32, 1.0],
        });
    }
    for i in 0..6 {
        mesh.idx.extend([b, b + 1 + i, b + 1 + ((i + 1) % 6)]);
    }
    for d in 0..6 {
        let i0 = (d + 5) % 6;
        let i1 = d;
        let a = [corners[i0].0 as f32 * rad, y0, corners[i0].1 as f32 * rad];
        let btm = [corners[i1].0 as f32 * rad, y0, corners[i1].1 as f32 * rad];
        let top_b = [corners[i1].0 as f32 * rad, y1, corners[i1].1 as f32 * rad];
        let top_a = [corners[i0].0 as f32 * rad, y1, corners[i0].1 as f32 * rad];
        let ex = btm[0] - a[0];
        let ez = btm[2] - a[2];
        let len = (ex * ex + ez * ez).sqrt().max(1e-5);
        let mut nrm = [ez / len, 0.0, -ex / len];
        let mid_x = (a[0] + btm[0]) * 0.5;
        let mid_z = (a[2] + btm[2]) * 0.5;
        if nrm[0] * mid_x + nrm[2] * mid_z < 0.0 {
            nrm = [-nrm[0], 0.0, -nrm[2]];
        }
        let base = mesh.verts.len() as u32;
        for (p, uv) in [
            (a, [0.0, 0.0]),
            (top_a, [0.0, 1.0]),
            (top_b, [1.0, 1.0]),
            (btm, [1.0, 0.0]),
        ] {
            mesh.verts.push(Vert { pos: p, nrm, col: side_c, uv, tex: [mat as f32, 1.0] });
        }
        mesh.idx.extend([base, base + 1, base + 2, base, base + 2, base + 3]);
    }
}

fn untextured_prism(mesh: &mut CpuMesh, rad: f32, height: f32, top: [f32; 3], side: [f32; 3]) {
    let before = mesh.verts.len();
    textured_prism(mesh, rad, height, 0, top, side, 0.0);
    for v in &mut mesh.verts[before..] {
        v.tex = [-1.0, 0.0];
    }
}

fn extruded_bar(mesh: &mut CpuMesh, scale: f32, col: [f32; 3]) {
    untextured_prism(mesh, 0.10 * scale / 0.28, 0.72 * scale / 0.28 * 0.28, col, scale3(col, 0.8));
    // A short cross-guard so tools read as tools rather than sticks.
    let mut guard = CpuMesh { verts: Vec::new(), idx: Vec::new() };
    untextured_prism(&mut guard, 0.22 * scale / 0.28, 0.08, scale3(col, 1.05), scale3(col, 0.85));
    for v in &mut guard.verts {
        v.pos[1] += 0.42 * scale / 0.28 * 0.28;
    }
    let base = mesh.verts.len() as u32;
    mesh.verts.extend(guard.verts);
    mesh.idx.extend(guard.idx.into_iter().map(|i| i + base));
}

fn sprite_card(mesh: &mut CpuMesh, scale: f32, col: [f32; 3]) {
    let w = 0.22 * scale / 0.28;
    let h = 0.28 * scale / 0.28;
    let d = 0.035;
    // Front and back so the card stays visible while it spins.
    for (z, nz) in [(d, 1.0), (-d, -1.0)] {
        let b = mesh.verts.len() as u32;
        let n = [0.0, 0.0, nz];
        for p in [[-w, 0.0, z], [w, 0.0, z], [w, h, z], [-w, h, z]] {
            mesh.verts.push(Vert::plain(p, n, col));
        }
        if nz > 0.0 {
            mesh.idx.extend([b, b + 1, b + 2, b, b + 2, b + 3]);
        } else {
            mesh.idx.extend([b, b + 2, b + 1, b, b + 3, b + 2]);
        }
    }
    untextured_prism(mesh, w * 0.55, h, scale3(col, 0.92), scale3(col, 0.78));
}

fn transform_drop(mesh: &mut CpuMesh, yaw: f32, tilt: f32) {
    let (sy, cy) = (yaw.sin(), yaw.cos());
    let (st, ct) = (tilt.sin(), tilt.cos());
    for v in &mut mesh.verts {
        let (x, y, z) = (v.pos[0], v.pos[1], v.pos[2]);
        let y1 = y * ct - z * st;
        let z1 = y * st + z * ct;
        v.pos = [x * cy - z1 * sy, y1, x * sy + z1 * cy];
        let (nx, ny, nz) = (v.nrm[0], v.nrm[1], v.nrm[2]);
        let ny1 = ny * ct - nz * st;
        let nz1 = ny * st + nz * ct;
        v.nrm = [nx * cy - nz1 * sy, ny1, nx * sy + nz1 * cy];
    }
}

fn place_cam(dst: &mut CpuMesh, src: &CpuMesh, world: [f64; 3], cam: [f64; 3]) {
    let base = dst.verts.len() as u32;
    for v in &src.verts {
        dst.verts.push(Vert {
            pos: [
                v.pos[0] + (world[0] - cam[0]) as f32,
                v.pos[1] + (world[1] - cam[1]) as f32,
                v.pos[2] + (world[2] - cam[2]) as f32,
            ],
            nrm: v.nrm,
            col: v.col,
            uv: v.uv,
            tex: v.tex,
        });
    }
    dst.idx.extend(src.idx.iter().map(|i| i + base));
}

fn append_shadow(mesh: &mut CpuMesh, pos: [f32; 3], rad: f32, alpha: f32) {
    let n = [0.0, 1.0, 0.0];
    let col = [0.10, 0.08, 0.12];
    let b = mesh.verts.len() as u32;
    mesh.verts.push(fx_vert([pos[0], pos[1] + 0.012, pos[2]], n, col, alpha));
    let segs = 10;
    for i in 0..segs {
        let a = i as f32 / segs as f32 * std::f32::consts::TAU;
        mesh.verts.push(fx_vert(
            [pos[0] + a.cos() * rad, pos[1] + 0.012, pos[2] + a.sin() * rad],
            n,
            col,
            alpha * 0.15,
        ));
    }
    for i in 0..segs {
        mesh.idx.extend([b, b + 1 + i, b + 1 + ((i + 1) % segs)]);
    }
}

fn append_sparkle(mesh: &mut CpuMesh, pos: [f32; 3], time: f32, born: u64) {
    let pulse = 0.55 + 0.45 * (time * 7.0 + born as f32).sin().abs();
    let s = 0.045 * pulse;
    let col = [1.0, 0.94, 0.62];
    let n = [0.0, 1.0, 0.0];
    let b = mesh.verts.len() as u32;
    let pts = [
        [pos[0], pos[1] + s * 1.6, pos[2]],
        [pos[0] + s, pos[1], pos[2]],
        [pos[0], pos[1] - s * 0.4, pos[2]],
        [pos[0] - s, pos[1], pos[2]],
        [pos[0], pos[1], pos[2] + s],
        [pos[0], pos[1], pos[2] - s],
    ];
    for p in pts {
        mesh.verts.push(fx_vert(p, n, col, 0.55 + 0.35 * pulse));
    }
    mesh.idx.extend([b, b + 1, b + 2, b, b + 2, b + 3, b, b + 4, b + 1, b, b + 3, b + 5]);
}

pub fn fx_vert(pos: [f32; 3], nrm: [f32; 3], col: [f32; 3], alpha: f32) -> Vert {
    Vert { pos, nrm, col, uv: [0.0, 0.0], tex: [-1.0, alpha.clamp(0.0, 1.0)] }
}

fn scale3(c: [f32; 3], k: f32) -> [f32; 3] {
    [c[0] * k, c[1] * k, c[2] * k]
}

#[cfg(test)]
mod tests {
    use super::*;
    use tidewake_core::drops::DroppedItem;

    fn drop(count: u16) -> DroppedItem {
        DroppedItem {
            id: 3,
            count,
            uses: 0,
            x: 0.0,
            y: 12.0,
            z: 0.0,
            vx: 0.0,
            vy: 0.0,
            vz: 0.0,
            age: 0.4,
            pickup_at: 0.35,
            born: 1,
        }
    }

    #[test]
    fn merged_stacks_spawn_two_or_three_cluster_instances() {
        assert_eq!(cluster_count(1), 1);
        assert_eq!(cluster_instances(&drop(1), (8.0, 12.0, 8.0)).len(), 1);
        assert_eq!(cluster_count(2), 2);
        assert_eq!(cluster_instances(&drop(4), (8.0, 12.0, 8.0)).len(), 2);
        assert_eq!(cluster_count(8), 3);
        let stacked = cluster_instances(&drop(16), (8.0, 12.0, 8.0));
        assert_eq!(stacked.len(), 3);
        assert!(stacked.iter().all(|i| (i.scale - 0.28).abs() < 0.08));
        assert!(stacked.iter().all(|i| (i.tilt.to_degrees() - 12.0).abs() < 0.2));
    }

    #[test]
    fn magnet_zip_shrinks_the_drop_cluster() {
        let far = cluster_instances(&drop(1), (8.0, 12.0, 8.0));
        let near = cluster_instances(&drop(1), (0.2, 12.0, 0.0));
        assert!(near[0].scale < far[0].scale, "near {} far {}", near[0].scale, far[0].scale);
    }

    #[test]
    fn block_and_item_drops_both_build_meshes() {
        let mut items = vec![drop(3)];
        items.push(DroppedItem { id: 274, count: 1, born: 2, ..drop(1) });
        items.push(DroppedItem { id: 12, count: 1, born: 3, ..drop(1) });
        let (body, fx) = dropped_item_meshes(&items, [0.0, 12.0, 0.0], (4.0, 12.0, 4.0), 1.2, true);
        assert!(!body.idx.is_empty());
        assert!(!fx.idx.is_empty(), "shadows and crystal sparkle");
        assert!(body.verts.iter().any(|v| v.tex[0] >= 0.0), "block drops keep atlas ids");
        let (_, no_shadow) = dropped_item_meshes(&items, [0.0, 12.0, 0.0], (4.0, 12.0, 4.0), 1.2, false);
        assert!(no_shadow.idx.len() < fx.idx.len(), "shadows off skips the contact blobs");
        assert!(!no_shadow.idx.is_empty(), "rare-drop sparkle stays when shadows are off");
    }

    #[test]
    fn dropped_item_hex_prism_winding_faces_outward() {
        let mesh = block_prism(3, 0.28);
        assert!(!mesh.idx.is_empty());
        let mut cx = 0.0;
        let mut cy = 0.0;
        let mut cz = 0.0;
        for v in &mesh.verts {
            cx += v.pos[0];
            cy += v.pos[1];
            cz += v.pos[2];
        }
        let n = mesh.verts.len() as f32;
        let centroid = [cx / n, cy / n, cz / n];
        let mut faces = 0;
        for tri in mesh.idx.chunks_exact(3) {
            let a = mesh.verts[tri[0] as usize].pos;
            let b = mesh.verts[tri[1] as usize].pos;
            let c = mesh.verts[tri[2] as usize].pos;
            let e1 = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
            let e2 = [c[0] - a[0], c[1] - a[1], c[2] - a[2]];
            let nx = e1[1] * e2[2] - e1[2] * e2[1];
            let ny = e1[2] * e2[0] - e1[0] * e2[2];
            let nz = e1[0] * e2[1] - e1[1] * e2[0];
            let fx = (a[0] + b[0] + c[0]) / 3.0 - centroid[0];
            let fy = (a[1] + b[1] + c[1]) / 3.0 - centroid[1];
            let fz = (a[2] + b[2] + c[2]) / 3.0 - centroid[2];
            let outward = nx * fx + ny * fy + nz * fz;
            assert!(
                outward > 0.0,
                "triangle {tri:?} faces inward (signed normal dot centroid-offset {outward})"
            );
            faces += 1;
        }
        // 6 top + 6 bottom + 12 side triangles.
        assert_eq!(faces, 24, "hex prism triangle count");
    }
}
