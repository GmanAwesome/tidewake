//! Ambient distant sky-jellies and sky-whales for open vistas.
//!
//! These are visual only: they do not spawn gameplay mobs, collide, or save.
//! Python 1.4.6 keeps a couple of whales and a few jellies drifting in the
//! open air around the camera (`session._try_spawn_flyers`). The renderer
//! draws the same silhouettes so a snow-island vista is not an empty sky.

use tidewake_core::hex;
use tidewake_mesh::{CpuMesh, Vert};

/// Camera-relative mesh of drifting sky creatures around `cam`.
pub fn ambient_mesh(time: f32, cam: [f32; 3]) -> CpuMesh {
    let mut mesh = CpuMesh { verts: Vec::new(), idx: Vec::new() };
    for i in 0..2 {
        let (wx, wy, wz, yaw) = whale_pose(i, time, cam);
        let body = skywhale(time + i as f32 * 1.7);
        append_placed(&mut mesh, &body, yaw, [wx, wy, wz], cam, 3.4);
    }
    for i in 0..3 {
        let (wx, wy, wz, yaw) = jelly_pose(i, time, cam);
        let body = skyjelly(time + i as f32 * 0.9);
        append_placed(&mut mesh, &body, yaw, [wx, wy, wz], cam, 1.35);
    }
    mesh
}

fn whale_pose(i: usize, time: f32, cam: [f32; 3]) -> (f32, f32, f32, f32) {
    let phase = i as f32 * 2.4;
    let dist = 52.0 + i as f32 * 14.0;
    let ang = time * 0.035 + phase;
    let x = cam[0] + ang.cos() * dist + (time * 0.11 + phase).sin() * 4.0;
    let z = cam[2] + ang.sin() * dist + (time * 0.09 + phase).cos() * 3.5;
    let y = cam[1] + 10.0 + i as f32 * 3.5 + (time * 0.18 + phase).sin() * 1.4;
    (x, y, z, ang + 1.2)
}

fn jelly_pose(i: usize, time: f32, cam: [f32; 3]) -> (f32, f32, f32, f32) {
    let phase = i as f32 * 1.9 + 0.6;
    let dist = 28.0 + i as f32 * 7.0;
    let ang = time * 0.055 + phase;
    let x = cam[0] + ang.cos() * dist + (time * 0.22 + phase).sin() * 2.2;
    let z = cam[2] + ang.sin() * dist * 0.92 + (time * 0.18 + phase).cos() * 2.0;
    let y = cam[1] + 5.5 + i as f32 * 1.8 + (time * 0.55 + phase).sin() * 1.1;
    (x, y, z, ang)
}

fn skywhale(time: f32) -> CpuMesh {
    let tail = (time * 1.4).sin() * 0.16;
    let flap = (time * 0.9).sin() * 0.06;
    let skin = [0.78, 0.88, 0.94];
    let belly = [0.94, 0.96, 0.98];
    let mark = [0.62, 0.74, 0.86];
    let eye = [0.12, 0.16, 0.22];
    let mut mesh = CpuMesh { verts: Vec::new(), idx: Vec::new() };
    prisms(&mut mesh, &[0.0], &[-1.35], 0.38, 0.78, 0.18, skin, belly);
    prisms(&mut mesh, &[0.0], &[-1.55], 0.48, 0.68, 0.10, scale(skin, 0.96), belly);
    prisms(&mut mesh, &[-0.16, 0.16], &[-1.38, -1.38], 0.62, 0.70, 0.035, eye, eye);
    prisms(&mut mesh, &[0.0], &[-0.85], 0.32, 0.84, 0.26, skin, belly);
    prisms(&mut mesh, &[0.0], &[-0.15], 0.28, 0.86, 0.32, skin, belly);
    prisms(&mut mesh, &[0.0], &[-0.20], 0.20, 0.42, 0.22, belly, belly);
    prisms(&mut mesh, &[0.0], &[0.50], 0.34, 0.80, 0.22, skin, mark);
    prisms(&mut mesh, &[0.0], &[0.95 + tail * 0.4], 0.40, 0.72, 0.12, skin, mark);
    prisms(&mut mesh, &[-0.42, 0.42], &[1.28 + tail, 1.28 + tail], 0.52, 0.64, 0.10, mark, skin);
    prisms(&mut mesh, &[0.0], &[1.42 + tail], 0.50, 0.66, 0.08, mark, skin);
    prisms(&mut mesh, &[-0.55, 0.55], &[-0.15, -0.15], 0.40 + flap, 0.50 + flap, 0.16, mark, skin);
    prisms(&mut mesh, &[-0.78, 0.78], &[0.05, 0.05], 0.38 + flap, 0.46 + flap, 0.10, mark, skin);
    prisms(&mut mesh, &[0.0], &[-0.10], 0.84, 0.98, 0.06, mark, mark);
    mesh
}

fn skyjelly(time: f32) -> CpuMesh {
    let pulse = 0.02 * (time * 2.2).sin();
    let trail = (time * 2.4).sin() * 0.06;
    let bell = [0.72, 0.88, 1.0];
    let glow = [0.95, 0.80, 1.0];
    let tent = [0.80, 0.70, 0.95];
    let mut mesh = CpuMesh { verts: Vec::new(), idx: Vec::new() };
    prisms(&mut mesh, &[0.0], &[0.0], 0.42 + pulse, 0.78 + pulse, 0.32, bell, scale(bell, 0.85));
    prisms(&mut mesh, &[0.0], &[0.0], 0.34 + pulse, 0.50 + pulse, 0.22, glow, glow);
    prisms(&mut mesh, &[0.0], &[0.0], 0.70 + pulse, 0.84 + pulse, 0.18, scale(bell, 1.05), glow);
    for (x, z, s) in [(-0.16, -0.08, 1.0), (0.16, -0.08, -1.0), (-0.08, 0.16, 1.0), (0.08, 0.16, -1.0), (0.0, -0.18, 0.5)] {
        prisms(&mut mesh, &[x], &[z], 0.0, 0.42 + trail * s, 0.035, tent, tent);
    }
    mesh
}

fn append_placed(dst: &mut CpuMesh, src: &CpuMesh, yaw: f32, feet: [f32; 3], cam: [f32; 3], scale_k: f32) {
    let (s, c) = (yaw.sin(), yaw.cos());
    let base = dst.verts.len() as u32;
    for v in &src.verts {
        let (x, y, z) = (v.pos[0] * scale_k, v.pos[1] * scale_k, v.pos[2] * scale_k);
        let wx = x * c + z * s;
        let wz = -x * s + z * c;
        let nwx = v.nrm[0] * c + v.nrm[2] * s;
        let nwz = -v.nrm[0] * s + v.nrm[2] * c;
        dst.verts.push(Vert {
            pos: [wx + feet[0] - cam[0], y + feet[1] - cam[1], wz + feet[2] - cam[2]],
            nrm: [nwx, v.nrm[1], nwz],
            col: v.col,
            uv: [0.0, 0.0],
            tex: [-1.0, 0.0],
        });
    }
    dst.idx.extend(src.idx.iter().map(|i| i + base));
}

fn prisms(mesh: &mut CpuMesh, xs: &[f32], zs: &[f32], y0: f32, y1: f32, rad: f32, top: [f32; 3], side: [f32; 3]) {
    let corners = hex::corners();
    for (x, z) in xs.iter().zip(zs.iter()) {
        hex_prism(mesh, *x, *z, y0, y1, rad, &corners, top, side);
    }
}

fn hex_prism(
    mesh: &mut CpuMesh,
    x: f32,
    z: f32,
    y0: f32,
    y1: f32,
    rad: f32,
    corners: &[(f64, f64); 6],
    top: [f32; 3],
    side: [f32; 3],
) {
    let mut ring = [[0.0f32; 2]; 6];
    for i in 0..6 {
        ring[i] = [x + corners[i].0 as f32 * rad, z + corners[i].1 as f32 * rad];
    }
    let up = [0.0, 1.0, 0.0];
    let dn = [0.0, -1.0, 0.0];
    let c_top = mesh.verts.len() as u32;
    mesh.verts.push(Vert::plain([x, y1, z], up, top));
    for i in 0..6 {
        mesh.verts.push(Vert::plain([ring[i][0], y1, ring[i][1]], up, top));
    }
    for i in 0..6 {
        let a = c_top + 1 + i as u32;
        let b = c_top + 1 + ((i + 1) % 6) as u32;
        mesh.idx.extend([c_top, b, a]);
    }
    let c_bot = mesh.verts.len() as u32;
    mesh.verts.push(Vert::plain([x, y0, z], dn, scale(side, 0.8)));
    for i in 0..6 {
        mesh.verts.push(Vert::plain([ring[i][0], y0, ring[i][1]], dn, scale(side, 0.8)));
    }
    for i in 0..6 {
        let a = c_bot + 1 + i as u32;
        let b = c_bot + 1 + ((i + 1) % 6) as u32;
        mesh.idx.extend([c_bot, a, b]);
    }
    for i in 0..6 {
        let j = (i + 1) % 6;
        let n = side_n(i);
        let base = mesh.verts.len() as u32;
        mesh.verts.push(Vert::plain([ring[i][0], y0, ring[i][1]], n, scale(side, 0.80)));
        mesh.verts.push(Vert::plain([ring[j][0], y0, ring[j][1]], n, scale(side, 0.80)));
        mesh.verts.push(Vert::plain([ring[j][0], y1, ring[j][1]], n, side));
        mesh.verts.push(Vert::plain([ring[i][0], y1, ring[i][1]], n, side));
        mesh.idx.extend([base, base + 1, base + 2, base, base + 2, base + 3]);
    }
}

fn side_n(d: usize) -> [f32; 3] {
    match d {
        0 => [1.0, 0.0, 0.0],
        1 => [0.5, 0.0, 0.8660254],
        2 => [-0.5, 0.0, 0.8660254],
        3 => [-1.0, 0.0, 0.0],
        4 => [-0.5, 0.0, -0.8660254],
        _ => [0.5, 0.0, -0.8660254],
    }
}

fn scale(c: [f32; 3], k: f32) -> [f32; 3] {
    [c[0] * k, c[1] * k, c[2] * k]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ambient_sky_life_drifts_and_stays_camera_relative() {
        let a = ambient_mesh(0.0, [10.0, 40.0, -6.0]);
        let b = ambient_mesh(2.5, [10.0, 40.0, -6.0]);
        assert!(a.idx.len() > 200, "whales and jellies tessellate");
        assert_eq!(a.verts.len(), b.verts.len());
        let moved = a.verts.iter().zip(b.verts.iter()).any(|(p, q)| {
            (p.pos[0] - q.pos[0]).abs() + (p.pos[1] - q.pos[1]).abs() + (p.pos[2] - q.pos[2]).abs() > 0.05
        });
        assert!(moved, "gentle drift changes vertex positions over time");
        let far = a.verts.iter().any(|v| v.pos[0].hypot(v.pos[2]) > 20.0);
        assert!(far, "creatures sit out in the open sky, not on the camera");
    }
}
