//! Hex-prism meshes. Near chunks are one prism per cell. Far chunks are one
//! prism per vertical run, so stacked islands stay separate in the fog.

use tidewake_core::chunk::Chunk;
use tidewake_core::config::{CHUNK, LAYER};
use tidewake_core::hex::{self, center};
use tidewake_core::materials::{self, hides_face};

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub struct Vert {
    pub pos: [f32; 3],
    pub nrm: [f32; 3],
    pub col: [f32; 3],
    /// Atlas UV inside one 64×64 tile.
    pub uv: [f32; 2],
    /// x = material id, y = 0 top / 1 side. Negative material means untextured.
    pub tex: [f32; 2],
}

impl Vert {
    pub fn plain(pos: [f32; 3], nrm: [f32; 3], col: [f32; 3]) -> Self {
        Self { pos, nrm, col, uv: [0.0, 0.0], tex: [-1.0, 0.0] }
    }
}

pub struct CpuMesh {
    pub verts: Vec<Vert>,
    pub idx: Vec<u32>,
}

/// What a section mesh carries. Opaque is the solid world. Cutout and
/// translucent stay empty until plants and water get their own passes.
pub struct MeshData {
    pub opaque: CpuMesh,
    pub cutout: CpuMesh,
    pub translucent: CpuMesh,
    pub lights: Vec<PointLight>,
}

/// One point light. 32 bytes and 16-byte aligned so it can sit in a WGSL array.
/// `pos_rad` is xyz position plus radius. `rgb_emit` is colour plus strength.
#[repr(C, align(16))]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub struct PointLight {
    pub pos_rad: [f32; 4],
    pub rgb_emit: [f32; 4],
}

/// Section-local positions are stored as `world_delta * PACK_SCALE`.
/// A 16×16×16 section stays inside ±127.99, so `i16` cannot overflow the way
/// a Y=0..500 column would. The section's world offset goes to `RenderWorld`.
pub const PACK_SCALE: f32 = 256.0;

/// Packed section vertex. Exactly 16 bytes.
///
/// ```text
/// offset  size  field
///  0       6    pos: [i16; 3]   section-local, units of 1/PACK_SCALE
///  6       1    normal_idx      0..5 side, 6 up, 7 down
///  7       1    ao              0..3
///  8       1    sky             sky light 0..15
///  9       1    emit            block light 0..15
/// 10       1    uv_corner       face corner 0..3
/// 11       1    sway            1 if the material sways
/// 12       2    mat_id          low byte = material id, high byte reserved for biome/tint
/// 14       2    reserved        keeps the vertex 16 bytes
/// ```
///
/// The live terrain shader still uploads `Vert`. This layout is the Phase 0
/// contract the packed shader will read.
#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub struct PackVert {
    pub pos: [i16; 3],
    pub normal_idx: u8,
    pub ao: u8,
    pub sky: u8,
    pub emit: u8,
    pub uv_corner: u8,
    pub sway: u8,
    pub mat_id: u16,
    pub reserved: u16,
}

pub fn combine(parts: Vec<MeshData>) -> CpuMesh {
    let mut verts = Vec::new();
    let mut idx = Vec::new();
    for data in parts {
        let base = verts.len() as u32;
        verts.extend(data.opaque.verts);
        idx.extend(data.opaque.idx.into_iter().map(|i| i + base));
    }
    CpuMesh { verts, idx }
}

impl MeshData {
    pub fn from_opaque(opaque: CpuMesh) -> Self {
        Self {
            opaque,
            cutout: CpuMesh { verts: Vec::new(), idx: Vec::new() },
            translucent: CpuMesh { verts: Vec::new(), idx: Vec::new() },
            lights: Vec::new(),
        }
    }
}

fn value_noise(x: f32, z: f32) -> f32 {
    let x0 = x.floor() as i64;
    let z0 = z.floor() as i64;
    let fx = x - x0 as f32;
    let fz = z - z0 as f32;
    let s = |ix: i64, iz: i64| tidewake_core::noise::rand01(ix, iz, 3) as f32;
    let ux = fx * fx * (3.0 - 2.0 * fx);
    let uz = fz * fz * (3.0 - 2.0 * fz);
    let a = s(x0, z0);
    let b = s(x0 + 1, z0);
    let c = s(x0, z0 + 1);
    let d = s(x0 + 1, z0 + 1);
    let ab = a + (b - a) * ux;
    let cd = c + (d - c) * ux;
    ab + (cd - ab) * uz
}

/// Cloud sea from `shaders.py`: period 1024, the two scrolled samples, and a
/// 9-unit rise. Colours are the tide's cloud top and cloud deep.
pub fn cloud_sea(time: f32, cam: [f64; 3]) -> CpuMesh {
    let n = 40i32;
    let step = 10.0f32;
    let cloud_y = (12.0 * 0.85) as f32;
    let atmo = tidewake_core::tide::atmosphere(time);
    let mut verts = Vec::new();
    let mut idx = Vec::new();
    let sample_h = |x: f32, z: f32| {
        let period = 1024.0;
        let a = value_noise((x + time * 1.1) / period, (z + time * 0.4) / period);
        let b = value_noise((x * 4.0 - time * 2.3) / period, (z * 4.0 + time * 1.7) / period);
        a * 0.75 + b * 0.25
    };
    let color = |h: f32| {
        let t = ((h - 0.25) / 0.60).clamp(0.0, 1.0);
        let t = t * t * (3.0 - 2.0 * t);
        [
            atmo.deep[0] + (atmo.cloud[0] - atmo.deep[0]) * t,
            atmo.deep[1] + (atmo.cloud[1] - atmo.deep[1]) * t,
            atmo.deep[2] + (atmo.cloud[2] - atmo.deep[2]) * t,
        ]
    };
    for iz in -n..n {
        for ix in -n..n {
            let x0 = cam[0] as f32 + ix as f32 * step;
            let z0 = cam[2] as f32 + iz as f32 * step;
            let x1 = x0 + step;
            let z1 = z0 + step;
            let b = verts.len() as u32;
            for (x, z) in [(x0, z0), (x1, z0), (x1, z1), (x0, z1)] {
                let h = sample_h(x, z);
                let y = cloud_y + (h - 0.5) * 9.0;
                let pos = [x - cam[0] as f32, y - cam[1] as f32, z - cam[2] as f32];
                verts.push(Vert::plain(pos, [0.0, 1.0, 0.0], color(h)));
            }
            idx.extend([b, b + 1, b + 2, b, b + 2, b + 3]);
        }
    }
    CpuMesh { verts, idx }
}

struct Lamp {
    x: f32,
    y: f32,
    z: f32,
    rgb: [f32; 3],
    e: f32,
}

fn collect_lamps(chunk: &Chunk) -> Vec<Lamp> {
    let mut out = Vec::new();
    let q0 = chunk.cq as i64 * CHUNK as i64;
    let r0 = chunk.cr as i64 * CHUNK as i64;
    let (ox, oz) = center(q0, r0);
    for lq in 0..CHUNK as i32 {
        for lr in 0..CHUNK as i32 {
            let (cx, cz) = center(q0 + lq as i64, r0 + lr as i64);
            let dx = (cx - ox) as f32;
            let dz = (cz - oz) as f32;
            for y in 0..tidewake_core::config::LAYERS {
                let id = chunk.get(lq, y, lr);
                let mat = materials::get(id);
                if mat.emit > 0.4 && out.len() < 48 {
                    out.push(Lamp {
                        x: dx,
                        y: (y as f32 + 0.5) * LAYER as f32,
                        z: dz,
                        rgb: mat.top,
                        e: mat.emit,
                    });
                }
            }
        }
    }
    out
}

/// Self-glow plus nearby lamps. A lantern lights the faces around it.
fn brighten(col: [f32; 3], emit: f32, p: [f32; 3], lamps: &[Lamp]) -> [f32; 3] {
    let mut c = [col[0] + emit * 0.35, col[1] + emit * 0.28, col[2] + emit * 0.18];
    for lamp in lamps {
        let dx = p[0] - lamp.x;
        let dy = p[1] - lamp.y;
        let dz = p[2] - lamp.z;
        let d2 = dx * dx + dy * dy + dz * dz;
        if !(0.04..64.0).contains(&d2) {
            continue;
        }
        let f = (1.0 - d2.sqrt() / 8.0).max(0.0).powi(2) * lamp.e;
        c[0] += lamp.rgb[0] * f;
        c[1] += lamp.rgb[1] * f;
        c[2] += lamp.rgb[2] * f;
    }
    c
}

pub fn build(chunk: &Chunk, neighbors: NeighborFn<'_>, lod: bool) -> CpuMesh {
    build_span(chunk, neighbors, lod, 0, tidewake_core::config::LAYERS)
}

/// Mesh only the non-air 16-layer sections. Empty air is not scanned.
pub fn mesh_solid_sections(chunk: &Chunk, neighbors: NeighborFn<'_>, lod: bool) -> Vec<(i32, MeshData)> {
    chunk.solid_sections().into_iter().filter_map(|sy| {
        let y0 = sy * 16;
        let y1 = (y0 + 16).min(tidewake_core::config::LAYERS);
        let cpu = build_span(chunk, neighbors, lod, y0, y1);
        if cpu.idx.is_empty() { None } else { Some((sy, MeshData::from_opaque(cpu))) }
    }).collect()
}

fn build_span(chunk: &Chunk, neighbors: NeighborFn<'_>, lod: bool, y_lo: i32, y_hi: i32) -> CpuMesh {
    let mut verts = Vec::new();
    let mut idx = Vec::new();
    let q0 = chunk.cq as i64 * CHUNK as i64;
    let r0 = chunk.cr as i64 * CHUNK as i64;
    let (ox, oz) = center(q0, r0);
    let corners = hex::corners();
    let layer = LAYER as f32;
    let lamps = if lod { Vec::new() } else { collect_lamps(chunk) };
    let sample = |lq: i32, y: i32, lr: i32| -> u8 {
        if (0..CHUNK).contains(&lq) && (0..CHUNK).contains(&lr) && (0..tidewake_core::config::LAYERS).contains(&y) {
            chunk.get(lq, y, lr)
        } else {
            neighbors(lq, y, lr)
        }
    };

    for lq in 0..CHUNK {
        for lr in 0..CHUNK {
            let (cx, cz) = center(q0 + lq as i64, r0 + lr as i64);
            let dx = (cx - ox) as f32;
            let dz = (cz - oz) as f32;
            if lod {
                let mut y = y_lo;
                while y < y_hi.min(tidewake_core::config::LAYERS) {
                    let id = chunk.get(lq, y, lr);
                    if !draw_id(id) {
                        y += 1;
                        continue;
                    }
                    let y0 = y;
                    let mut y1 = y;
                    while y + 1 < y_hi.min(tidewake_core::config::LAYERS) && chunk.get(lq, y + 1, lr) == id {
                        y += 1;
                        y1 = y;
                    }
                    y += 1;
                    prism(&mut verts, &mut idx, &corners, dx, dz, y0, y1, layer, id, id);
                }
            } else {
                for y in y_lo..y_hi.min(tidewake_core::config::LAYERS) {
                    let id = chunk.get(lq, y, lr);
                    if !draw_id(id) {
                        continue;
                    }
                    let mat = materials::get(id);
                    let yb = y as f32 * layer;
                    if mat.kind == materials::KIND_DECO {
                        let col = brighten(mat.top, mat.emit, [dx, yb + layer * 0.4, dz], &lamps);
                        part(&mut verts, &mut idx, dx, dz, yb, layer, col, id);
                        continue;
                    }
                    let top_h = if mat.kind == materials::KIND_SLAB { 0.5 } else { 1.0 };
                    let yt = yb + top_h * layer;
                    let top_c = brighten(mat.top, mat.emit, [dx, yt, dz], &lamps);
                    let side_c = brighten(mat.side, mat.emit * 0.6, [dx, (yb + yt) * 0.5, dz], &lamps);
                    let up = sample(lq, y + 1, lr);
                    let dn = sample(lq, y - 1, lr);
                    if top_h < 1.0 || !hides_face(up, id) {
                        cap(&mut verts, &mut idx, &corners, dx, dz, yt, true, top_c, id, 0.0);
                    }
                    if !hides_face(dn, id) {
                        cap(&mut verts, &mut idx, &corners, dx, dz, yb, false, side_c, id, 1.0);
                    }
                    for (d, (dq, dr)) in hex::DIRS.iter().enumerate() {
                        let nid = sample(lq + dq, y, lr + dr);
                        if top_h >= 1.0 && hides_face(nid, id) {
                            continue;
                        }
                        side(&mut verts, &mut idx, &corners, dx, dz, yb, yt, d, side_c, id);
                    }
                }
            }
        }
    }
    CpuMesh { verts, idx }
}

pub type NeighborFn<'a> = &'a dyn Fn(i32, i32, i32) -> u8;

fn draw_id(id: u8) -> bool {
    id != 0
}

/// A plant, banner or other decoration: two crossed quads, not a full prism.
fn part(verts: &mut Vec<Vert>, idx: &mut Vec<u32>, dx: f32, dz: f32, yb: f32, layer: f32, col: [f32; 3], mat: u8) {
    let yt = yb + layer * 0.72;
    let w = 0.28;
    let quads = [
        ([-w, 0.0, -w], [w, 0.0, w]),
        ([-w, 0.0, w], [w, 0.0, -w]),
    ];
    for (a, b) in quads {
        let p0 = [dx + a[0], yb, dz + a[2]];
        let p1 = [dx + b[0], yb, dz + b[2]];
        let p2 = [dx + b[0], yt, dz + b[2]];
        let p3 = [dx + a[0], yt, dz + a[2]];
        let n = [0.0, 1.0, 0.0];
        let base = verts.len() as u32;
        for (pos, uv) in [(p0, [0.2, 0.9]), (p1, [0.8, 0.9]), (p2, [0.8, 0.2]), (p3, [0.2, 0.2])] {
            verts.push(Vert { pos, nrm: n, col, uv, tex: [mat as f32, 1.0] });
        }
        idx.extend([base, base + 1, base + 2, base, base + 2, base + 3, base, base + 2, base + 1, base, base + 3, base + 2]);
    }
}

fn prism(verts: &mut Vec<Vert>, idx: &mut Vec<u32>, corners: &[(f64, f64); 6], dx: f32, dz: f32, y0: i32, y1: i32, layer: f32, top_id: u8, side_id: u8) {
    let yb = y0 as f32 * layer;
    let yt = (y1 + 1) as f32 * layer;
    cap(verts, idx, corners, dx, dz, yt, true, materials::get(top_id).top, top_id, 0.0);
    cap(verts, idx, corners, dx, dz, yb, false, materials::get(side_id).side, side_id, 1.0);
    for d in 0..6 {
        side(verts, idx, corners, dx, dz, yb, yt, d, materials::get(side_id).side, side_id);
    }
}

#[cfg(test)]
mod winding {
    use super::*;

    #[test]
    fn top_and_side_triangles_face_outward() {
        let corners = hex::corners();
        let p = |i: usize, y: f32| [corners[i].0 as f32, y, corners[i].1 as f32];
        // cap() walks corners backwards for the top: (0, 5, 4).
        let a = p(0, 1.0);
        let b = p(5, 1.0);
        let c = p(4, 1.0);
        let e1 = [b[0] - a[0], 0.0, b[2] - a[2]];
        let e2 = [c[0] - a[0], 0.0, c[2] - a[2]];
        let ny = e1[2] * e2[0] - e1[0] * e2[2];
        assert!(ny > 0.0, "top fan is CCW from above, ny {ny}");

        // side(0) is the edge between corner 5 and corner 0, facing neighbor 0.
        let i0 = 5usize;
        let i1 = 0usize;
        let ba = p(i0, 0.0);
        let ta = p(i0, 1.0);
        let tb = p(i1, 1.0);
        let e1 = [ta[0] - ba[0], ta[1] - ba[1], ta[2] - ba[2]];
        let e2 = [tb[0] - ba[0], tb[1] - ba[1], tb[2] - ba[2]];
        let nx = e1[1] * e2[2] - e1[2] * e2[1];
        let nz = e1[0] * e2[1] - e1[1] * e2[0];
        let mid_x = (corners[i0].0 + corners[i1].0) as f32 * 0.5;
        let mid_z = (corners[i0].1 + corners[i1].1) as f32 * 0.5;
        assert!(nx * mid_x + nz * mid_z > 0.0, "side faces out ({nx}, {nz}) vs ({mid_x}, {mid_z})");
    }
}

#[cfg(test)]
mod pack {
    use super::*;

    #[test]
    fn packed_vertex_is_sixteen_bytes() {
        assert_eq!(std::mem::size_of::<PackVert>(), 16);
        assert_eq!(std::mem::align_of::<PackVert>(), 2);
        assert_eq!(std::mem::size_of::<PointLight>(), 32);
        assert_eq!(std::mem::align_of::<PointLight>(), 16);
        let v = PackVert {
            pos: [0, 0, 0],
            normal_idx: 6,
            ao: 3,
            sky: 15,
            emit: 1,
            uv_corner: 2,
            sway: 0,
            mat_id: 0x00_07,
            reserved: 0,
        };
        assert_eq!(v.mat_id & 0xff, 7);
        assert_eq!(PACK_SCALE, 256.0);
    }
}

fn pad_index(lx: i32, ly: i32, lz: i32) -> usize {
    let x = (lx + 1) as usize;
    let y = (ly + 1) as usize;
    let z = (lz + 1) as usize;
    (y * 18 + z) * 18 + x
}

/// Copy one solid section and a one-cell border into a snapshot the worker can mesh
/// without the rest of the column. Cells outside this chunk come from `neighbors`.
pub fn snapshot_of(
    chunk: &Chunk,
    neighbors: NeighborFn<'_>,
    sy: i32,
    lod: bool,
    version: u64,
    edit: u64,
) -> tidewake_core::stream::PaddedSnapshot {
    let mut blocks = Box::new([0u8; 18 * 18 * 18]);
    let y0 = sy * 16;
    for ly in -1..17 {
        for lz in -1..17 {
            for lx in -1..17 {
                let y = y0 + ly;
                let id = if (0..CHUNK).contains(&lx)
                    && (0..CHUNK).contains(&lz)
                    && (0..tidewake_core::config::LAYERS).contains(&y)
                {
                    chunk.get(lx, y, lz)
                } else {
                    neighbors(lx, y, lz)
                };
                blocks[pad_index(lx, ly, lz)] = id;
            }
        }
    }
    let mut realm = [0u8; 256];
    let n = realm.len().min(chunk.realm.len());
    realm[..n].copy_from_slice(&chunk.realm[..n]);
    tidewake_core::stream::PaddedSnapshot {
        key: tidewake_core::stream::SectionKey { cq: chunk.cq, cr: chunk.cr, sy, lod: u8::from(lod) },
        blocks,
        realm,
        version,
        edit,
    }
}

/// Mesh one padded section. Empty air is not scanned: the caller only builds
/// snapshots for sections that contain blocks. Positions stay chunk-local so
/// the live shader's column offset still lines up. `PACK_SCALE` positions are
/// the packed-vertex contract, not this buffer.
pub fn mesh_snapshot(snap: &tidewake_core::stream::PaddedSnapshot, lod: bool) -> MeshData {
    let at = |lx: i32, ly: i32, lz: i32| snap.blocks[pad_index(lx, ly, lz)];
    let mut verts = Vec::new();
    let mut idx = Vec::new();
    let q0 = snap.key.cq as i64 * CHUNK as i64;
    let r0 = snap.key.cr as i64 * CHUNK as i64;
    let (ox, oz) = center(q0, r0);
    let corners = hex::corners();
    let layer = LAYER as f32;
    let y_base = snap.key.sy * 16;
    for lq in 0..CHUNK {
        for lr in 0..CHUNK {
            let (cx, cz) = center(q0 + lq as i64, r0 + lr as i64);
            let dx = (cx - ox) as f32;
            let dz = (cz - oz) as f32;
            if lod {
                let mut ly = 0;
                while ly < 16 {
                    let id = at(lq, ly, lr);
                    if !draw_id(id) {
                        ly += 1;
                        continue;
                    }
                    let y0 = y_base + ly;
                    while ly + 1 < 16 && at(lq, ly + 1, lr) == id {
                        ly += 1;
                    }
                    let y1 = y_base + ly;
                    ly += 1;
                    let above = at(lq, (y1 - y_base) + 1, lr);
                    let below = at(lq, y0 - y_base - 1, lr);
                    prism_capped(&mut verts, &mut idx, &corners, dx, dz, y0, y1, layer, id, above, below);
                }
            } else {
                for ly in 0..16 {
                    let id = at(lq, ly, lr);
                    if !draw_id(id) {
                        continue;
                    }
                    let y = y_base + ly;
                    let mat = materials::get(id);
                    let yb = y as f32 * layer;
                    if mat.kind == materials::KIND_DECO {
                        let col = mat.top;
                        part(&mut verts, &mut idx, dx, dz, yb, layer, col, id);
                        continue;
                    }
                    let top_h = if mat.kind == materials::KIND_SLAB { 0.5 } else { 1.0 };
                    let yt = yb + top_h * layer;
                    let up = at(lq, ly + 1, lr);
                    let dn = at(lq, ly - 1, lr);
                    if top_h < 1.0 || !hides_face(up, id) {
                        cap(&mut verts, &mut idx, &corners, dx, dz, yt, true, mat.top, id, 0.0);
                    }
                    if !hides_face(dn, id) {
                        cap(&mut verts, &mut idx, &corners, dx, dz, yb, false, mat.side, id, 1.0);
                    }
                    for (d, (dq, dr)) in hex::DIRS.iter().enumerate() {
                        let nid = at(lq + dq, ly, lr + dr);
                        if top_h >= 1.0 && hides_face(nid, id) {
                            continue;
                        }
                        side(&mut verts, &mut idx, &corners, dx, dz, yb, yt, d, mat.side, id);
                    }
                }
            }
        }
    }
    MeshData::from_opaque(CpuMesh { verts, idx })
}

fn prism_capped(
    verts: &mut Vec<Vert>,
    idx: &mut Vec<u32>,
    corners: &[(f64, f64); 6],
    dx: f32,
    dz: f32,
    y0: i32,
    y1: i32,
    layer: f32,
    id: u8,
    above: u8,
    below: u8,
) {
    let yb = y0 as f32 * layer;
    let yt = (y1 + 1) as f32 * layer;
    let top = materials::get(id).top;
    let side_c = materials::get(id).side;
    if !hides_face(above, id) {
        cap(verts, idx, corners, dx, dz, yt, true, top, id, 0.0);
    }
    if !hides_face(below, id) {
        cap(verts, idx, corners, dx, dz, yb, false, side_c, id, 1.0);
    }
    for d in 0..6 {
        side(verts, idx, corners, dx, dz, yb, yt, d, side_c, id);
    }
}

fn hex_uv(dx: f32, dz: f32) -> [f32; 2] {
    [0.5 + dx / 1.7320508, 0.5 + dz * 0.5]
}

fn cap(verts: &mut Vec<Vert>, idx: &mut Vec<u32>, corners: &[(f64, f64); 6], dx: f32, dz: f32, y: f32, up: bool, col: [f32; 3], mat: u8, side_flag: f32) {
    let n = if up { [0.0, 1.0, 0.0] } else { [0.0, -1.0, 0.0] };
    let mut p = [[0.0; 3]; 6];
    let mut uv = [[0.0; 2]; 6];
    for i in 0..6 {
        let ox = corners[i].0 as f32;
        let oz = corners[i].1 as f32;
        p[i] = [dx + ox, y, dz + oz];
        uv[i] = hex_uv(ox, oz);
    }
    // Corners increase clockwise when seen from above, so the upward cap
    // walks them backwards. wgpu culls clockwise faces.
    let order = if up { [0, 5, 4, 3, 2, 1] } else { [0, 1, 2, 3, 4, 5] };
    let b = verts.len() as u32;
    for i in order {
        verts.push(Vert { pos: p[i], nrm: n, col, uv: uv[i], tex: [mat as f32, side_flag] });
    }
    for i in 1..5 {
        idx.extend([b, b + i, b + i + 1]);
    }
}

fn side(verts: &mut Vec<Vert>, idx: &mut Vec<u32>, corners: &[(f64, f64); 6], dx: f32, dz: f32, yb: f32, yt: f32, d: usize, col: [f32; 3], mat: u8) {
    // The edge between corner d-1 and corner d faces neighbor d, same as mesher._faces_side.
    let i0 = (d + 5) % 6;
    let i1 = d;
    let a = [dx + corners[i0].0 as f32, yb, dz + corners[i0].1 as f32];
    let b = [dx + corners[i1].0 as f32, yb, dz + corners[i1].1 as f32];
    let c = [dx + corners[i1].0 as f32, yt, dz + corners[i1].1 as f32];
    let e = [dx + corners[i0].0 as f32, yt, dz + corners[i0].1 as f32];
    let n = {
        let ex = b[0] - a[0];
        let ez = b[2] - a[2];
        let len = (ex * ex + ez * ez).sqrt().max(1e-5);
        [ez / len, 0.0, -ex / len]
    };
    // Outward normal points away from the centre. Corners are CCW from above,
    // so the right-hand side of a->b is outward in a Y-up system when XZ is
    // viewed from above... flip if the normal points inward.
    let mid_x = (a[0] + b[0]) * 0.5 - dx;
    let mid_z = (a[2] + b[2]) * 0.5 - dz;
    let n = if n[0] * mid_x + n[2] * mid_z < 0.0 { [-n[0], 0.0, -n[2]] } else { n };
    quad(verts, idx, n, col, [a, e, c, b], [[0.0, 0.0], [0.0, 1.0], [1.0, 1.0], [1.0, 0.0]], mat);
}

fn quad(verts: &mut Vec<Vert>, idx: &mut Vec<u32>, n: [f32; 3], col: [f32; 3], p: [[f32; 3]; 4], uv: [[f32; 2]; 4], mat: u8) {
    let b = verts.len() as u32;
    for i in 0..4 {
        verts.push(Vert { pos: p[i], nrm: n, col, uv: uv[i], tex: [mat as f32, 1.0] });
    }
    idx.extend([b, b + 1, b + 2, b, b + 2, b + 3]);
}
