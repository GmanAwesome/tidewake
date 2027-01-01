//! Hex-prism meshes. Near chunks are one prism per cell. Far chunks are one
//! prism per vertical run, so stacked islands stay separate in the fog.

mod drops;
mod held;
mod pack;
mod wind;
pub use drops::{cluster_count, cluster_instances, dropped_item_meshes, DropInstance};
pub use held::{held_item_mesh, HeldPose};
pub use wind::wind_column_mesh;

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

/// What a section mesh carries.
///
/// The GPU draws `packed_opaque`, `packed_cutout`, and `packed_translucent`.
pub struct MeshData {
    pub opaque: CpuMesh,
    pub cutout: CpuMesh,
    pub translucent: CpuMesh,
    pub lights: Vec<PointLight>,
    pub packed_opaque: PackedMesh,
    pub packed_cutout: PackedMesh,
    pub packed_translucent: PackedMesh,
}

/// Section geometry in 16-byte `PackVert`s.
pub struct PackedMesh {
    pub verts: Vec<PackVert>,
    pub idx: Vec<u32>,
}

impl PackedMesh {
    pub fn empty() -> Self {
        Self { verts: Vec::new(), idx: Vec::new() }
    }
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
/// a full-height column would. The section's world offset goes to `RenderWorld`.
pub const PACK_SCALE: f32 = 256.0;

/// Snap a section origin onto the packed 1/`PACK_SCALE` grid so neighbouring
/// chunks reconstruct the same world position for a shared hex corner.
pub fn snap_section_origin(x: f64, y: f64, z: f64) -> [f32; 3] {
    let s = PACK_SCALE as f64;
    [
        ((x * s).round() / s) as f32,
        ((y * s).round() / s) as f32,
        ((z * s).round() / s) as f32,
    ]
}

/// Packed integer coordinate on the `PACK_SCALE` grid.
pub fn pack_coord(v: f64) -> i32 {
    (v * PACK_SCALE as f64).round() as i32
}

/// Packed section vertex. Exactly 16 bytes.
///
/// ```text
/// offset  size  field
///  0       6    pos: [i16; 3]   section-local, units of 1/PACK_SCALE
///  6       1    normal_idx      0..5 side, 6 up, 7 down
///  7       1    ao              0..3
///  8       1    sky             sky light 0..15
///  9       1    emit            block light 0..15
/// 10       1    uv_corner       side corner 0..3, cap corner 0..5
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
            packed_opaque: PackedMesh::empty(),
            packed_cutout: PackedMesh::empty(),
            packed_translucent: PackedMesh::empty(),
        }
    }
}

/// The billowing sea is drawn by the GPU cloud pass. Returning geometry here
/// would stack a second sea on top of that pass, because the frame loop still
/// uploads whatever this function returns.
pub fn cloud_sea(_time: f32, _cam: [f64; 3]) -> CpuMesh {
    CpuMesh { verts: Vec::new(), idx: Vec::new() }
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
            let Some((lo, hi)) = chunk.occupied_sy_span() else { continue };
            for sy in lo..=hi {
                let y0 = sy * tidewake_core::config::SECTION_H;
                let y1 = (y0 + tidewake_core::config::SECTION_H).min(tidewake_core::config::LAYERS);
                for y in y0..y1 {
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
        let snap = snapshot_of(chunk, neighbors, sy, lod, 0, 0);
        let data = mesh_snapshot(&snap, lod);
        if data.opaque.idx.is_empty() { None } else { Some((sy, data)) }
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

    #[test]
    fn hex_cap_uv_matches_geometric_corners() {
        let corners = hex::corners();
        let expect = [
            [1.0, 0.75],
            [0.5, 1.0],
            [0.0, 0.75],
            [0.0, 0.25],
            [0.5, 0.0],
            [1.0, 0.25],
        ];
        for i in 0..6 {
            let uv = hex_cap_uv(i as u8);
            let from_xz = hex_uv(corners[i].0 as f32, corners[i].1 as f32);
            assert!((uv[0] - from_xz[0]).abs() < 1e-6 && (uv[1] - from_xz[1]).abs() < 1e-6);
            assert!((uv[0] - expect[i][0]).abs() < 1e-5, "corner {i} u {}", uv[0]);
            assert!((uv[1] - expect[i][1]).abs() < 1e-5, "corner {i} v {}", uv[1]);
        }
    }
}

#[cfg(test)]
mod pack_layout {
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

    #[test]
    fn section_62_packing_stays_inside_i16() {
        use tidewake_core::chunk::Chunk;
        use tidewake_core::config::{LAYER, LAYERS, SECTION_COUNT, SECTION_H};
        use tidewake_core::materials::id;

        assert_eq!(SECTION_COUNT, 63);
        assert_eq!(LAYERS, 1008);
        let mut chunk = Chunk::blank(0, 0);
        let y = 62 * SECTION_H + 8;
        assert_eq!(y, 1000);
        chunk.set(4, y, 4, id::STARSTONE);
        chunk.set(4, 1007, 5, id::SNOW);
        let neighbors: NeighborFn<'_> = &|_, _, _| 0;
        let snap = snapshot_of(&chunk, neighbors, 62, false, 0, 0);
        assert_eq!(snap.key.sy, 62);
        let data = mesh_snapshot(&snap, false);
        assert!(!data.packed_opaque.verts.is_empty(), "section 62 should mesh the crown block");
        let origin_y = 62.0 * SECTION_H as f64 * LAYER;
        let snapped = snap_section_origin(0.0, origin_y, 0.0);
        for v in data.packed_opaque.verts.iter().chain(data.packed_cutout.verts.iter()) {
            let local_y = v.pos[1] as f32 / PACK_SCALE;
            assert!(local_y.abs() < 20.0, "section-local y {local_y} overflowed the packed range");
            let world_y = snapped[1] + local_y;
            assert!(world_y > 830.0 && world_y < 870.0, "unpacked world y {world_y}");
            assert!(v.pos[0] > i16::MIN && v.pos[0] < i16::MAX);
            assert!(v.pos[1] > i16::MIN && v.pos[1] < i16::MAX);
            assert!(v.pos[2] > i16::MIN && v.pos[2] < i16::MAX);
        }
        let bits = crate::pack::SkyBits::from_chunk(&chunk);
        let mut sky_snap = snapshot_of(&chunk, neighbors, 62, false, 0, 0);
        crate::pack::fill_sky_span_cached(&mut sky_snap, &|lx, lz| {
            if (0..tidewake_core::config::CHUNK).contains(&lx) && (0..tidewake_core::config::CHUNK).contains(&lz) {
                Some((&bits, lx, lz))
            } else {
                None
            }
        });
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
    let mut snap = tidewake_core::stream::PaddedSnapshot {
        key: tidewake_core::stream::SectionKey { cq: chunk.cq, cr: chunk.cr, sy, lod: u8::from(lod) },
        blocks,
        realm,
        version,
        edit,
        sky_span: [0; 18 * 18],
    };
    pack::fill_sky_span(&mut snap, &|lq, y, lr| {
        if (0..CHUNK).contains(&lq) && (0..CHUNK).contains(&lr) && (0..tidewake_core::config::LAYERS).contains(&y) {
            chunk.get(lq, y, lr)
        } else {
            neighbors(lq, y, lr)
        }
    });
    snap
}

/// Mesh one padded section into packed passes. `opaque.idx` is a keep-flag for
/// the worker, which drops a section when that list is empty.
pub fn material_lut() -> Vec<u8> {
    pack::material_lut()
}

pub fn realm_tints() -> Vec<u8> {
    pack::realm_tints()
}

/// Record roofs and floors that sit outside this section's 18-layer window.
/// Remesh snapshots from the game call this after filling `blocks`.
pub fn stamp_sky_span(snap: &mut tidewake_core::stream::PaddedSnapshot, sample: &dyn Fn(i32, i32, i32) -> u8) {
    pack::fill_sky_span(snap, sample);
}

pub use pack::{fill_sky_span_cached, SkyBits};

pub fn mesh_snapshot(snap: &tidewake_core::stream::PaddedSnapshot, lod: bool) -> MeshData {
    let mut data = pack::build(snap, lod);
    let any = !data.packed_opaque.idx.is_empty()
        || !data.packed_cutout.idx.is_empty()
        || !data.packed_translucent.idx.is_empty();
    if any && data.opaque.idx.is_empty() {
        data.opaque.idx.push(0);
    }
    if !data.packed_cutout.idx.is_empty() && data.cutout.idx.is_empty() {
        data.cutout.idx.push(0);
    }
    if !data.packed_translucent.idx.is_empty() && data.translucent.idx.is_empty() {
        data.translucent.idx.push(0);
    }
    data
}

fn hex_uv(dx: f32, dz: f32) -> [f32; 2] {
    [0.5 + dx / 1.7320508, 0.5 + dz * 0.5]
}

/// Atlas UV of hex-cap corner `i` from `hex::corners()`.
///
/// Caps store this index in `uv_corner`. The packed shader looks the same
/// table up from that index so a quantized vertex cannot land in a neighbour.
pub fn hex_cap_uv(corner: u8) -> [f32; 2] {
    let corners = hex::corners();
    let i = usize::from(corner.min(5));
    hex_uv(corners[i].0 as f32, corners[i].1 as f32)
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
