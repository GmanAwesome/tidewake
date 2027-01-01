//! Packed section meshes: `PackVert` opaque, cutout, and translucent passes.
//!
//! Lighting follows `mesher.py`: corner AO on caps, sky light from roofs, and
//! emissive values that propagate across the one-cell border so a lantern in
//! the next section still reaches this one.

use tidewake_core::config::{CHUNK, LAYER};
use tidewake_core::hex::{self, center};
use tidewake_core::materials::{self, id, KIND_FULL, KIND_GLASS, KIND_SLAB, KIND_WATER};

use super::{pad_index, MeshData, PackVert, PackedMesh, PointLight, PACK_SCALE};

const LAYER_F: f32 = LAYER as f32;

struct Mesh {
    opaque: PackedMesh,
    cutout: PackedMesh,
    trans: PackedMesh,
    lights: Vec<PointLight>,
    origin_x: f64,
    origin_y: f64,
    origin_z: f64,
}

pub fn build(snap: &tidewake_core::stream::PaddedSnapshot, lod: bool) -> MeshData {
    let at = |lx: i32, ly: i32, lz: i32| -> u8 {
        if (-1..17).contains(&lx) && (-1..17).contains(&ly) && (-1..17).contains(&lz) {
            snap.blocks[pad_index(lx, ly, lz)]
        } else {
            0
        }
    };
    let (sky, torch) = light_grids(&at, &snap.sky_span);
    let q0 = snap.key.cq as i64 * CHUNK as i64;
    let r0 = snap.key.cr as i64 * CHUNK as i64;
    let (ox, oz) = center(q0, r0);
    let corners = hex::corners();
    let y_base = snap.key.sy * 16;
    let mut mesh = Mesh {
        opaque: PackedMesh::empty(),
        cutout: PackedMesh::empty(),
        trans: PackedMesh::empty(),
        lights: Vec::new(),
        origin_x: ox,
        origin_y: y_base as f64 * LAYER,
        origin_z: oz,
    };
    for lq in 0..CHUNK {
        for lr in 0..CHUNK {
            let (cx, cz) = center(q0 + lq as i64, r0 + lr as i64);
            let realm = realm_of(snap, lq, lr);
            if lod {
                lod_column(&mut mesh, &at, &sky, &torch, &corners, lq, lr, cx, cz, y_base, realm);
            } else {
                for ly in 0..16 {
                    let bid = at(lq, ly, lr);
                    if bid == 0 {
                        continue;
                    }
                    cell(&mut mesh, &at, &sky, &torch, &corners, lq, ly, lr, cx, cz, y_base, realm, bid);
                }
            }
        }
    }
    mesh.lights.sort_by(|a, b| b.pos_rad[3].partial_cmp(&a.pos_rad[3]).unwrap_or(std::cmp::Ordering::Equal));
    mesh.lights.truncate(32);
    MeshData {
        opaque: super::CpuMesh { verts: Vec::new(), idx: Vec::new() },
        cutout: super::CpuMesh { verts: Vec::new(), idx: Vec::new() },
        translucent: super::CpuMesh { verts: Vec::new(), idx: Vec::new() },
        lights: mesh.lights,
        packed_opaque: mesh.opaque,
        packed_cutout: mesh.cutout,
        packed_translucent: mesh.trans,
    }
}

fn realm_of(snap: &tidewake_core::stream::PaddedSnapshot, lq: i32, lr: i32) -> u8 {
    if (0..CHUNK).contains(&lq) && (0..CHUNK).contains(&lr) {
        snap.realm[(lq * CHUNK + lr) as usize].min(19)
    } else {
        0
    }
}

fn cell(
    mesh: &mut Mesh,
    at: &dyn Fn(i32, i32, i32) -> u8,
    sky: &[u8],
    torch: &[u8],
    corners: &[(f64, f64); 6],
    lq: i32,
    ly: i32,
    lr: i32,
    cx: f64,
    cz: f64,
    y_base: i32,
    realm: u8,
    bid: u8,
) {
    let mat = materials::get(bid);
    let yb = (y_base + ly) as f32 * LAYER_F;
    let bits = (bid as u16) | ((realm as u16) << 8);
    let sway = sway_of(bid);
    let emit = emit_byte(bid);
    if let Some((rgb, rad)) = light_of(bid) {
        let local = local_from_world(mesh, cx, (yb + LAYER_F * 0.55) as f64, cz);
        mesh.lights.push(PointLight {
            pos_rad: [local[0], local[1], local[2], rad],
            rgb_emit: [rgb[0], rgb[1], rgb[2], 1.0],
        });
    }
    if mat.kind == materials::KIND_DECO {
        deco_prisms(mesh, cx, cz, yb, bid, bits, sway, sample(sky, lq, ly, lr), emit, corners);
        return;
    }
    let pass = if is_leaf(bid) {
        Pass::Cutout
    } else if mat.kind == KIND_WATER || mat.kind == KIND_GLASS {
        Pass::Trans
    } else {
        Pass::Opaque
    };
    let top_h = if mat.kind == KIND_SLAB { 0.5 } else { 1.0 };
    let mut yt = yb + top_h * LAYER_F;
    if mat.kind == KIND_WATER && !is_water(at(lq, ly + 1, lr)) {
        yt = yb + 0.82 * LAYER_F;
    }
    let above = at(lq, ly + 1, lr);
    let below = at(lq, ly - 1, lr);
    if show_cap(bid, above, true) {
        let (e, s) = face_light(emit, sky, torch, lq, ly + 1, lr);
        // Python water prisms pass ao=None, so pool tops stay even across chunk borders.
        let ao = if mat.kind == KIND_WATER { [0; 6] } else { top_ao(at, lq, ly, lr) };
        cap(mesh, pass, corners, cx, cz, yt, true, bits, ao, s, e, sway);
    }
    if show_cap(bid, below, false) {
        let (e, s) = face_light(emit, sky, torch, lq, ly - 1, lr);
        let ao = if mat.kind == KIND_WATER { [0; 6] } else { [2; 6] };
        cap(mesh, pass, corners, cx, cz, yb, false, bits, ao, s, e, sway);
    }
    for (d, (dq, dr)) in hex::DIRS.iter().enumerate() {
        let nid = at(lq + dq, ly, lr + dr);
        if hide_side(bid, nid) {
            continue;
        }
        let (e, s) = face_light(emit, sky, torch, lq + dq, ly, lr + dr);
        side(mesh, pass, corners, cx, cz, yb, yt, d, bits, s, e, sway);
    }
}

fn lod_column(
    mesh: &mut Mesh,
    at: &dyn Fn(i32, i32, i32) -> u8,
    sky: &[u8],
    torch: &[u8],
    corners: &[(f64, f64); 6],
    lq: i32,
    lr: i32,
    cx: f64,
    cz: f64,
    y_base: i32,
    realm: u8,
) {
    let mut ly = 0;
    while ly < 16 {
        let bid = at(lq, ly, lr);
        let class = lod_class(bid);
        if class == 0 {
            ly += 1;
            continue;
        }
        let y0 = ly;
        while ly + 1 < 16 && at(lq, ly + 1, lr) == bid {
            ly += 1;
        }
        let y1 = ly;
        ly += 1;
        let pass = if class == 1 { Pass::Cutout } else if class == 2 || class == 3 { Pass::Trans } else { Pass::Opaque };
        let bits = (bid as u16) | ((realm as u16) << 8);
        let sway = if class == 1 { 60 } else { 0 };
        let yb = (y_base + y0) as f32 * LAYER_F;
        let mut yt = (y_base + y1 + 1) as f32 * LAYER_F;
        if class == 2 && !is_water(at(lq, y1 + 1, lr)) {
            yt -= 0.18 * LAYER_F;
        }
        let above = at(lq, y1 + 1, lr);
        let below = at(lq, y0 - 1, lr);
        if !lod_covers(above, class) {
            let (e, s) = face_light(0, sky, torch, lq, y1 + 1, lr);
            cap(mesh, pass, corners, cx, cz, yt, true, bits, [0; 6], s, e, sway);
        }
        if !lod_covers(below, class) {
            let (e, s) = face_light(0, sky, torch, lq, y0 - 1, lr);
            cap(mesh, pass, corners, cx, cz, yb, false, bits, [2; 6], s, e, sway);
        }
        for (d, (dq, dr)) in hex::DIRS.iter().enumerate() {
            let mut run: Option<i32> = None;
            for y in y0..=y1 {
                let nid = at(lq + dq, y, lr + dr);
                let blocked = lod_covers(nid, class);
                if blocked {
                    if let Some(s0) = run.take() {
                        let (e, sk) = face_light(0, sky, torch, lq + dq, y, lr + dr);
                        side(mesh, pass, corners, cx, cz, (y_base + s0) as f32 * LAYER_F, (y_base + y) as f32 * LAYER_F, d, bits, sk, e, sway);
                    }
                } else if run.is_none() {
                    run = Some(y);
                }
            }
            if let Some(s0) = run {
                let (e, sk) = face_light(0, sky, torch, lq + dq, y1, lr + dr);
                // Water tops sit at 0.82 of a layer. Keep LOD sides on that same
                // plane so a far pool does not grow a lip along the chunk rim.
                let y_top = if class == 2 && !is_water(at(lq, y1 + 1, lr)) {
                    (y_base + y1) as f32 * LAYER_F + 0.82 * LAYER_F
                } else {
                    (y_base + y1 + 1) as f32 * LAYER_F
                };
                side(mesh, pass, corners, cx, cz, (y_base + s0) as f32 * LAYER_F, y_top, d, bits, sk, e, sway);
            }
        }
    }
}

/// 0 skip, 1 leaf, 2 water, 3 glass, 4 solid terrain.
/// Wood is solid terrain here so far trees keep a visible trunk under the canopy.
fn lod_class(bid: u8) -> u8 {
    if bid == 0 || materials::get(bid).kind == materials::KIND_DECO {
        0
    } else if is_leaf(bid) {
        1
    } else if is_water(bid) {
        2
    } else if materials::get(bid).kind == KIND_GLASS {
        3
    } else if is_wood(bid) || materials::get(bid).kind == KIND_FULL || materials::get(bid).kind == KIND_SLAB {
        4
    } else {
        0
    }
}

/// Leaves still do not hide terrain. Wood covers wood so a far trunk stays a
/// single prism instead of a stack of internal faces.
fn lod_covers(bid: u8, class: u8) -> bool {
    if class == 2 {
        return is_water(bid) || (occludes(bid) && !is_leaf(bid));
    }
    if class == 3 {
        return materials::get(bid).kind == KIND_GLASS || (occludes(bid) && !is_leaf(bid));
    }
    if class == 1 {
        return is_leaf(bid) || occludes(bid) || is_wood(bid);
    }
    (occludes(bid) || is_wood(bid)) && !is_leaf(bid)
}

#[derive(Clone, Copy)]
enum Pass { Opaque, Cutout, Trans }

fn buf<'a>(mesh: &'a mut Mesh, pass: Pass) -> &'a mut PackedMesh {
    match pass {
        Pass::Opaque => &mut mesh.opaque,
        Pass::Cutout => &mut mesh.cutout,
        Pass::Trans => &mut mesh.trans,
    }
}

fn snapped_origin(mesh: &Mesh) -> [i32; 3] {
    [
        super::pack_coord(mesh.origin_x),
        super::pack_coord(mesh.origin_y),
        super::pack_coord(mesh.origin_z),
    ]
}

fn local_from_world(mesh: &Mesh, x: f64, y: f64, z: f64) -> [f32; 3] {
    let o = snapped_origin(mesh);
    let s = PACK_SCALE;
    [
        (super::pack_coord(x) - o[0]) as f32 / s,
        (super::pack_coord(y) - o[1]) as f32 / s,
        (super::pack_coord(z) - o[2]) as f32 / s,
    ]
}

fn push(mesh: &mut Mesh, pass: Pass, pos: [f64; 3], nidx: u8, ao: u8, sky: u8, emit: u8, uv: u8, sway: u8, mat: u16) {
    let o = snapped_origin(mesh);
    buf(mesh, pass).verts.push(PackVert {
        pos: [
            (super::pack_coord(pos[0]) - o[0]) as i16,
            (super::pack_coord(pos[1]) - o[1]) as i16,
            (super::pack_coord(pos[2]) - o[2]) as i16,
        ],
        normal_idx: nidx,
        ao,
        sky,
        emit,
        uv_corner: uv,
        sway,
        mat_id: mat,
        reserved: 0,
    });
}

fn cap(mesh: &mut Mesh, pass: Pass, corners: &[(f64, f64); 6], cx: f64, cz: f64, y: f32, up: bool, mat: u16, ao: [u8; 6], sky: u8, emit: u8, sway: u8) {
    let nidx = if up { 6 } else { 7 };
    let order = if up { [0usize, 5, 4, 3, 2, 1] } else { [0, 1, 2, 3, 4, 5] };
    let b = buf(mesh, pass).verts.len() as u32;
    for i in order {
        let p = [cx + corners[i].0, y as f64, cz + corners[i].1];
        push(mesh, pass, p, nidx, ao[i], sky, emit, i as u8, sway, mat);
    }
    let dst = buf(mesh, pass);
    for i in 1..5 {
        dst.idx.extend([b, b + i, b + i + 1]);
    }
}

fn side(mesh: &mut Mesh, pass: Pass, corners: &[(f64, f64); 6], cx: f64, cz: f64, yb: f32, yt: f32, d: usize, mat: u16, sky: u8, emit: u8, sway: u8) {
    let i0 = (d + 5) % 6;
    let i1 = d;
    let a = [cx + corners[i0].0, yb as f64, cz + corners[i0].1];
    let e = [cx + corners[i0].0, yt as f64, cz + corners[i0].1];
    let c = [cx + corners[i1].0, yt as f64, cz + corners[i1].1];
    let b = [cx + corners[i1].0, yb as f64, cz + corners[i1].1];
    let base = buf(mesh, pass).verts.len() as u32;
    for (p, uv) in [(a, 0u8), (e, 1), (c, 2), (b, 3)] {
        push(mesh, pass, p, d as u8, 0, sky, emit, uv, sway, mat);
    }
    buf(mesh, pass).idx.extend([base, base + 1, base + 2, base, base + 2, base + 3]);
}

fn deco_prisms(mesh: &mut Mesh, cx: f64, cz: f64, yb: f32, bid: u8, mat: u16, sway: u8, sky: u8, emit: u8, corners: &[(f64, f64); 6]) {
    let parts = parts_of(bid);
    // Python draws these little prisms with the opaque chunk mesh, not crossed quads.
    let pass = Pass::Opaque;
    for (rad, a, b, top) in parts {
        let y0 = yb + a * LAYER_F;
        let y1 = yb + b * LAYER_F;
        let mut scaled = [(0.0, 0.0); 6];
        for i in 0..6 {
            scaled[i] = (corners[i].0 * (*rad as f64), corners[i].1 * (*rad as f64));
        }
        let part_emit = if *top == 2 { emit.max(4) } else { emit };
        let start = mesh.opaque.verts.len();
        cap(mesh, pass, &scaled, cx, cz, y1, true, mat, [0; 6], sky, part_emit, sway);
        cap(mesh, pass, &scaled, cx, cz, y0, false, mat, [1; 6], sky, part_emit, sway);
        for d in 0..6 {
            side(mesh, pass, &scaled, cx, cz, y0, y1, d, mat, sky, part_emit, sway);
        }
        // `top == 2` is Python's gold flower core. The packed shader reads this flag.
        if *top == 2 {
            for v in &mut mesh.opaque.verts[start..] {
                v.reserved = 1;
            }
        }
    }
}

/// `(radius, y0, y1, top)` from `materials.PARTS`. `top` 2 marks a flower core.
fn parts_of(bid: u8) -> &'static [(f32, f32, f32, u8)] {
    use id::*;
    match bid {
        CRYSTAL => &[(0.42, 0.0, 0.72, 1), (0.24, 0.72, 1.05, 1)],
        VINE => &[(0.78, 0.0, 1.0, 1)],
        BLOOM => &[(0.07, 0.0, 0.46, 0), (0.20, 0.30, 0.40, 0), (0.36, 0.44, 0.52, 1), (0.13, 0.52, 0.60, 2)],
        LANTERN => &[(0.18, 0.15, 0.22, 0), (0.30, 0.22, 0.72, 1), (0.16, 0.72, 0.80, 0)],
        SPROUT => &[(0.07, 0.0, 0.38, 0), (0.22, 0.32, 0.50, 1)],
        GLOWCAP => &[(0.13, 0.0, 0.62, 0), (0.56, 0.60, 0.86, 1)],
        LUMEN_SHARD => &[(0.30, 0.45, 1.0, 1), (0.16, 0.12, 0.45, 1)],
        PETALS => &[(0.05, 0.0, 0.30, 0), (0.24, 0.30, 0.36, 1), (0.09, 0.36, 0.42, 2)],
        BEDROLL => &[(0.80, 0.0, 0.16, 0), (0.62, 0.16, 0.30, 1), (0.26, 0.30, 0.42, 0)],
        GLOWSTICK => &[(0.07, 0.0, 0.62, 0), (0.13, 0.62, 0.86, 1)],
        BERRY_BUSH => &[(0.10, 0.0, 0.20, 0), (0.52, 0.18, 0.62, 1), (0.30, 0.62, 0.78, 1)],
        SKYWHEAT => &[(0.05, 0.0, 0.55, 0), (0.10, 0.50, 0.92, 1), (0.14, 0.82, 1.02, 2)],
        SWEETROOT_CROP => &[(0.08, 0.0, 0.28, 0), (0.28, 0.22, 0.62, 1), (0.16, 0.50, 0.78, 1)],
        BERRY_CROP => &[(0.08, 0.0, 0.22, 0), (0.36, 0.18, 0.58, 1), (0.22, 0.50, 0.78, 1)],
        GRASS => &[(0.04, 0.0, 0.36, 0), (0.06, 0.20, 0.58, 1), (0.05, 0.30, 0.70, 1)],
        WILDFLOWER => &[(0.05, 0.0, 0.34, 0), (0.20, 0.32, 0.42, 1), (0.08, 0.42, 0.50, 2)],
        MUSHROOM => &[(0.08, 0.0, 0.28, 0), (0.28, 0.26, 0.44, 1)],
        PEBBLE => &[(0.22, 0.0, 0.16, 0), (0.14, 0.10, 0.22, 1), (0.10, 0.0, 0.12, 0)],
        SHRUB => &[(0.10, 0.0, 0.18, 0), (0.42, 0.14, 0.52, 1), (0.28, 0.48, 0.70, 1)],
        REEDS => &[(0.04, 0.0, 0.85, 0), (0.05, 0.20, 1.05, 1), (0.04, 0.40, 0.95, 1)],
        DOOR | LADDER => &[(0.72, 0.0, 1.0, 1)],
        SIGNPOST => &[(0.08, 0.0, 0.92, 0), (0.36, 0.62, 0.86, 1)],
        _ => &[(0.35, 0.0, 0.75, 1)],
    }
}

fn show_cap(self_id: u8, neighbor: u8, top: bool) -> bool {
    let k = materials::get(self_id).kind;
    if k == KIND_WATER {
        return !is_water(neighbor) && !occludes(neighbor);
    }
    if k == KIND_GLASS {
        return materials::get(neighbor).kind != KIND_GLASS && !occludes(neighbor);
    }
    if k == KIND_SLAB {
        return !occludes(neighbor) || !top;
    }
    !occludes(neighbor)
}

fn hide_side(self_id: u8, neighbor: u8) -> bool {
    let k = materials::get(self_id).kind;
    if k == KIND_SLAB {
        return false;
    }
    if k == KIND_WATER {
        // Water hides against water and full solids, including the padded
        // neighbour that lives across a chunk, section, or LOD border.
        return is_water(neighbor) || occludes(neighbor);
    }
    if k == KIND_GLASS {
        return materials::get(neighbor).kind == KIND_GLASS || occludes(neighbor);
    }
    occludes(neighbor)
}

fn occludes(bid: u8) -> bool {
    materials::get(bid).kind == KIND_FULL
}

fn is_water(bid: u8) -> bool {
    materials::get(bid).kind == KIND_WATER
}

fn is_ore(bid: u8) -> bool {
    matches!(bid, id::EMBERITE_ORE | id::VERDIGRIS_ORE | id::SILVERINE_ORE | id::AETHERITE_ORE)
}

fn is_leaf(bid: u8) -> bool {
    matches!(bid, id::CANOPY | id::BLOSSOM_CANOPY | id::AUTUMN_CANOPY | id::FROST_CANOPY | id::VIOLET_CANOPY | id::GOLDEN_CANOPY)
}

fn is_wood(bid: u8) -> bool {
    matches!(bid, id::HEARTWOOD | id::CEDAR_HEARTWOOD | id::PALE_HEARTWOOD | id::DARK_HEARTWOOD)
}

fn is_plant(bid: u8) -> bool {
    matches!(
        bid,
        id::GRASS | id::WILDFLOWER | id::SPROUT | id::VINE | id::REEDS | id::PETALS | id::BLOOM | id::SKYWHEAT | id::SWEETROOT_CROP | id::BERRY_CROP
    )
}

fn sway_of(bid: u8) -> u8 {
    match bid {
        id::CANOPY | id::BLOSSOM_CANOPY | id::AUTUMN_CANOPY | id::FROST_CANOPY | id::VIOLET_CANOPY | id::GOLDEN_CANOPY => 60,
        id::VINE | id::SPROUT | id::REEDS => 200,
        id::BLOOM => 160,
        id::BERRY_BUSH | id::BERRY_CROP => 90,
        id::PETALS => 120,
        id::GRASS => 180,
        id::WILDFLOWER => 140,
        id::SHRUB => 80,
        id::SKYWHEAT | id::SWEETROOT_CROP => 150,
        _ => 0,
    }
}

fn emit_byte(bid: u8) -> u8 {
    (materials::get(bid).emit * 15.0).round().clamp(0.0, 15.0) as u8
}

fn light_of(bid: u8) -> Option<([f32; 3], f32)> {
    use id::*;
    let known = match bid {
        CRYSTAL => Some(([0.45, 0.80, 1.0], 7.0)),
        BLOOM => Some(([1.0, 0.55, 0.75], 5.0)),
        LANTERN => Some(([1.0, 0.78, 0.45], 11.0)),
        GLOWCAP => Some(([0.40, 1.0, 0.85], 6.0)),
        AWAKE_SPIRE => Some(([0.80, 0.70, 1.0], 16.0)),
        LUMEN_SHARD => Some(([0.70, 0.55, 1.0], 6.0)),
        CLOUDSTUFF => Some(([0.9, 0.9, 1.0], 3.0)),
        GLOWSTICK => Some(([1.0, 0.72, 0.40], 9.0)),
        AETHERITE_ORE => Some(([0.75, 0.50, 1.0], 4.0)),
        EMBERITE_ORE => Some(([1.0, 0.50, 0.25], 3.0)),
        LUMEN_LAMP => Some(([1.0, 0.86, 0.60], 13.0)),
        KILN => Some(([1.0, 0.55, 0.30], 4.0)),
        EMBER_LAMP => Some(([1.0, 0.50, 0.22], 13.0)),
        AETHER_LAMP => Some(([0.72, 0.48, 1.0], 13.0)),
        VERDIGRIS_LAMP => Some(([0.35, 0.90, 0.75], 13.0)),
        STARSTONE => Some(([0.50, 0.40, 0.90], 4.0)),
        POLISHED_STARSTONE => Some(([0.55, 0.45, 0.95], 5.0)),
        STARSTONE_TILES => Some(([0.50, 0.40, 0.90], 4.0)),
        WAYSTONE => Some(([0.75, 0.65, 1.0], 10.0)),
        TIDEWELL => Some(([1.0, 0.84, 0.45], 12.0)),
        _ => None,
    };
    if known.is_some() {
        return known;
    }
    let m = materials::get(bid);
    if m.emit >= 0.45 {
        Some((m.top, 4.0 + m.emit * 4.0))
    } else {
        None
    }
}

fn top_ao(at: &dyn Fn(i32, i32, i32) -> u8, lq: i32, ly: i32, lr: i32) -> [u8; 6] {
    let mut occ = [false; 6];
    for (d, (dq, dr)) in hex::DIRS.iter().enumerate() {
        occ[d] = occludes(at(lq + dq, ly + 1, lr + dr));
    }
    let mut ao = [0u8; 6];
    for i in 0..6 {
        ao[i] = u8::from(occ[i]) + u8::from(occ[(i + 5) % 6]);
    }
    ao
}

fn sample(grid: &[u8], lx: i32, ly: i32, lz: i32) -> u8 {
    if (-1..17).contains(&lx) && (-1..17).contains(&ly) && (-1..17).contains(&lz) {
        grid[pad_index(lx, ly, lz)]
    } else {
        15
    }
}

fn face_light(block_emit: u8, sky: &[u8], torch: &[u8], lx: i32, ly: i32, lz: i32) -> (u8, u8) {
    (block_emit.max(sample(torch, lx, ly, lz)), sample(sky, lx, ly, lz))
}

/// Fill `sky_span` from the full column, including layers outside this section.
pub fn fill_sky_span(snap: &mut tidewake_core::stream::PaddedSnapshot, sample: &dyn Fn(i32, i32, i32) -> u8) {
    let y0 = snap.key.sy * 16;
    let layers = tidewake_core::config::LAYERS;
    for lz in -1..17 {
        for lx in -1..17 {
            let mut roof = false;
            let mut leaf = false;
            let mut y = y0 + 17;
            while y < layers {
                let bid = sample(lx, y, lz);
                if blocks_sky(bid) {
                    roof = true;
                    break;
                }
                if is_leaf(bid) {
                    leaf = true;
                }
                y += 1;
            }
            let mut floor = false;
            let mut yb = y0 - 2;
            while yb >= 0 {
                if blocks_sky(sample(lx, yb, lz)) {
                    floor = true;
                    break;
                }
                yb -= 1;
            }
            snap.sky_span[tidewake_core::stream::sky_span_index(lx, lz)] =
                u8::from(roof) | (u8::from(leaf) << 1) | (u8::from(floor) << 2);
        }
    }
}

const SKY_WORDS: usize = (tidewake_core::config::LAYERS as usize + 63) / 64;

/// Per-column sky occupancy. Built once when a column loads and patched on edits
/// so remesh snapshots do not walk all `LAYERS` on the main thread.
#[derive(Clone)]
pub struct SkyBits {
    block: Vec<u64>,
    leaf: Vec<u64>,
}

impl SkyBits {
    fn idx(lq: i32, lr: i32) -> usize {
        (lq as usize) * CHUNK as usize + lr as usize
    }

    pub fn from_chunk(chunk: &tidewake_core::chunk::Chunk) -> Self {
        let mut bits = Self {
            block: vec![0; 256 * SKY_WORDS],
            leaf: vec![0; 256 * SKY_WORDS],
        };
        let layers = tidewake_core::config::LAYERS;
        for lq in 0..CHUNK {
            for lr in 0..CHUNK {
                for y in 0..layers {
                    bits.set_cell(lq, lr, y, chunk.get(lq, y, lr));
                }
            }
        }
        bits
    }

    pub fn set_cell(&mut self, lq: i32, lr: i32, y: i32, bid: u8) {
        if !(0..CHUNK).contains(&lq) || !(0..CHUNK).contains(&lr) {
            return;
        }
        if !(0..tidewake_core::config::LAYERS).contains(&y) {
            return;
        }
        let cell = Self::idx(lq, lr);
        let word = (y as usize) / 64;
        let mask = 1u64 << ((y as usize) % 64);
        let b = cell * SKY_WORDS + word;
        if blocks_sky(bid) {
            self.block[b] |= mask;
        } else {
            self.block[b] &= !mask;
        }
        if is_leaf(bid) {
            self.leaf[b] |= mask;
        } else {
            self.leaf[b] &= !mask;
        }
    }

    fn any_in(words: &[u64], cell: usize, y0: i32, y1: i32) -> bool {
        let layers = tidewake_core::config::LAYERS;
        let lo = y0.max(0);
        let hi = y1.min(layers - 1);
        if lo > hi {
            return false;
        }
        let base = cell * SKY_WORDS;
        let mut y = lo;
        while y <= hi {
            let word = (y as usize) / 64;
            let bit = (y as usize) % 64;
            let mut mask = !0u64 << bit;
            let last = ((hi as usize) / 64) == word;
            if last {
                let end_bit = (hi as usize) % 64;
                mask &= if end_bit == 63 { !0 } else { (1u64 << (end_bit + 1)) - 1 };
            }
            if words[base + word] & mask != 0 {
                return true;
            }
            y = ((word + 1) * 64) as i32;
        }
        false
    }

    fn first_block_at_or_above(&self, cell: usize, y0: i32) -> Option<i32> {
        let layers = tidewake_core::config::LAYERS;
        let mut y = y0.max(0);
        while y < layers {
            let word = (y as usize) / 64;
            let bit = (y as usize) % 64;
            let bits = self.block[cell * SKY_WORDS + word] >> bit;
            if bits != 0 {
                return Some(y + bits.trailing_zeros() as i32);
            }
            y = ((word + 1) * 64) as i32;
        }
        None
    }
}

/// Fill `sky_span` from cached column bits, including padded neighbour cells.
pub fn fill_sky_span_cached<'a>(
    snap: &mut tidewake_core::stream::PaddedSnapshot,
    sky_at: &dyn Fn(i32, i32) -> Option<(&'a SkyBits, i32, i32)>,
) {
    let y0 = snap.key.sy * 16;
    for lz in -1..17 {
        for lx in -1..17 {
            let (roof, leaf, floor) = if let Some((bits, lq, lr)) = sky_at(lx, lz) {
                let cell = SkyBits::idx(lq, lr);
                let first = bits.first_block_at_or_above(cell, y0 + 17);
                let roof = first.is_some();
                let leaf_hi = first.map(|y| y - 1).unwrap_or(tidewake_core::config::LAYERS - 1);
                let leaf = SkyBits::any_in(&bits.leaf, cell, y0 + 17, leaf_hi);
                let floor = SkyBits::any_in(&bits.block, cell, 0, y0 - 2);
                (roof, leaf, floor)
            } else {
                (false, false, false)
            };
            snap.sky_span[tidewake_core::stream::sky_span_index(lx, lz)] =
                u8::from(roof) | (u8::from(leaf) << 1) | (u8::from(floor) << 2);
        }
    }
}

fn span_bits(span: &[u8; 18 * 18], lx: i32, lz: i32) -> u8 {
    if (-1..17).contains(&lx) && (-1..17).contains(&lz) {
        span[tidewake_core::stream::sky_span_index(lx, lz)]
    } else {
        0
    }
}

fn light_grids(at: &dyn Fn(i32, i32, i32) -> u8, span: &[u8; 18 * 18]) -> (Vec<u8>, Vec<u8>) {
    let n = 18 * 18 * 18;
    let mut sky = vec![15u8; n];
    let mut torch = vec![0u8; n];
    for ly in -1..17 {
        for lz in -1..17 {
            for lx in -1..17 {
                let bid = at(lx, ly, lz);
                if bid < materials::N as u8 && materials::get(bid).emit > 0.0 {
                    torch[pad_index(lx, ly, lz)] = emit_byte(bid);
                }
            }
        }
    }
    for lx in -1..17 {
        for lz in -1..17 {
            let bits = span_bits(span, lx, lz);
            let roof_up = bits & 1 != 0;
            let leaf_up = bits & 2 != 0;
            let floor_dn = bits & 4 != 0;
            for ly in -1..17 {
                // Python scans the whole column: a sky-tier island many sections
                // above still counts as a roof, and land far below still counts as a floor.
                let above = roof_up || (ly + 1..17).any(|y| blocks_sky(at(lx, y, lz)));
                let below = floor_dn || (-1..ly).any(|y| blocks_sky(at(lx, y, lz)));
                let leaf = leaf_up || (ly + 1..17).any(|y| is_leaf(at(lx, y, lz)));
                // 0.22, 0.62, 0.78, 1.0 from mesher.py, stored as 0..15.
                let s = if above && below {
                    3
                } else if above {
                    9
                } else if leaf {
                    12
                } else {
                    15
                };
                sky[pad_index(lx, ly, lz)] = s;
            }
        }
    }
    for _ in 0..12 {
        let prev = torch.clone();
        for ly in -1..17 {
            for lz in -1..17 {
                for lx in -1..17 {
                    if blocks_torch(at(lx, ly, lz)) {
                        continue;
                    }
                    let i = pad_index(lx, ly, lz);
                    let mut m = prev[i];
                    for (dx, dy, dz) in [(1, 0, 0), (-1, 0, 0), (0, 1, 0), (0, -1, 0), (0, 0, 1), (0, 0, -1)] {
                        let nx = lx + dx;
                        let ny = ly + dy;
                        let nz = lz + dz;
                        if !((-1..17).contains(&nx) && (-1..17).contains(&ny) && (-1..17).contains(&nz)) {
                            continue;
                        }
                        let p = prev[pad_index(nx, ny, nz)];
                        if p > 0 {
                            m = m.max(p - 1);
                        }
                    }
                    torch[i] = m;
                }
            }
        }
    }
    (sky, torch)
}

fn blocks_sky(bid: u8) -> bool {
    occludes(bid) && !is_leaf(bid)
}

fn blocks_torch(bid: u8) -> bool {
    occludes(bid) && !is_leaf(bid)
}

/// RGBA8 material lookup, 256 wide and 2 tall. Row 0 is the top colour with
/// emission in alpha. Row 1 is the side colour with a flag in alpha:
/// 1 glass, 2 water, 3 leaf, 4 crossed plant.
pub fn material_lut() -> Vec<u8> {
    let mut px = vec![0u8; 256 * 2 * 4];
    for i in 0..materials::N.min(256) {
        let m = materials::get(i as u8);
        let flag: u8 = if is_leaf(i as u8) {
            3
        } else if m.kind == KIND_GLASS {
            1
        } else if m.kind == KIND_WATER {
            2
        } else if is_plant(i as u8) {
            4
        } else {
            0
        };
        let top = i * 4;
        px[top] = (m.top[0] * 255.0) as u8;
        px[top + 1] = (m.top[1] * 255.0) as u8;
        px[top + 2] = (m.top[2] * 255.0) as u8;
        px[top + 3] = (m.emit.clamp(0.0, 1.0) * 255.0) as u8;
        let side = 256 * 4 + i * 4;
        // mesher.py: ore cliff faces use the warm top colour, not the charcoal side.
        let side_rgb = if is_ore(i as u8) {
            [m.top[0] * 0.9, m.top[1] * 0.9, m.top[2] * 0.9]
        } else {
            m.side
        };
        px[side] = (side_rgb[0] * 255.0) as u8;
        px[side + 1] = (side_rgb[1] * 255.0) as u8;
        px[side + 2] = (side_rgb[2] * 255.0) as u8;
        px[side + 3] = flag;
    }
    px
}

/// 64×1 RGBA8. 0..19 turf, 20..39 canopy, 40..44 rose bands. From `materials.py`.
pub fn realm_tints() -> Vec<u8> {
    const TURF: [[f32; 3]; 20] = [
        [0.56, 0.80, 0.44], [0.82, 0.76, 0.46], [0.72, 0.78, 0.48], [0.93, 0.96, 1.0],
        [0.47, 0.66, 0.47], [0.40, 0.62, 0.36], [0.88, 0.82, 0.58], [0.62, 0.50, 0.86],
        [0.78, 0.74, 0.58], [0.30, 0.48, 0.34], [0.72, 0.58, 0.82], [0.22, 0.20, 0.20],
        [0.90, 0.88, 0.78], [0.28, 0.24, 0.48], [0.82, 0.90, 0.94], [0.22, 0.58, 0.50],
        [0.66, 0.84, 0.54], [0.74, 0.56, 0.30], [0.40, 0.70, 0.80], [0.86, 0.74, 0.36],
    ];
    const CANOPY: [[f32; 3]; 20] = [
        [0.42, 0.70, 0.40], [0.93, 0.66, 0.38], [0.62, 0.74, 0.40], [0.48, 0.66, 0.62],
        [0.38, 0.58, 0.40], [0.50, 0.72, 0.42], [0.78, 0.80, 0.46], [0.84, 0.56, 0.92],
        [0.62, 0.66, 0.40], [0.22, 0.40, 0.28], [0.86, 0.56, 0.78], [0.28, 0.22, 0.22],
        [0.70, 0.78, 0.58], [0.62, 0.48, 0.90], [0.70, 0.86, 0.88], [0.18, 0.62, 0.48],
        [0.96, 0.70, 0.82], [0.92, 0.46, 0.22], [0.62, 0.84, 0.96], [0.96, 0.80, 0.30],
    ];
    const ROSE: [[f32; 3]; 5] = [
        [0.93, 0.64, 0.56], [0.97, 0.80, 0.67], [0.84, 0.54, 0.52], [0.98, 0.88, 0.76], [0.90, 0.70, 0.60],
    ];
    let mut px = vec![0u8; 64 * 4];
    let put = |px: &mut [u8], i: usize, c: [f32; 3]| {
        px[i * 4] = (c[0] * 255.0) as u8;
        px[i * 4 + 1] = (c[1] * 255.0) as u8;
        px[i * 4 + 2] = (c[2] * 255.0) as u8;
        px[i * 4 + 3] = 255;
    };
    for (i, c) in TURF.iter().enumerate() {
        put(&mut px, i, *c);
    }
    for (i, c) in CANOPY.iter().enumerate() {
        put(&mut px, 20 + i, *c);
    }
    for (i, c) in ROSE.iter().enumerate() {
        put(&mut px, 40 + i, *c);
    }
    px
}

#[cfg(test)]
mod tests {
    use super::*;
    use tidewake_core::stream::{PaddedSnapshot, SectionKey};

    fn snap(cells: &[((i32, i32, i32), u8)]) -> PaddedSnapshot {
        let mut blocks = Box::new([0u8; 18 * 18 * 18]);
        for ((x, y, z), id) in cells {
            blocks[pad_index(*x, *y, *z)] = *id;
        }
        PaddedSnapshot {
            key: SectionKey { cq: 0, cr: 0, sy: 3, lod: 0 },
            blocks,
            realm: [0; 256],
            version: 0,
            edit: 0,
            sky_span: [0; 18 * 18],
        }
    }

    #[test]
    fn meadow_turf_is_lime_and_azure_is_cyan() {
        let px = realm_tints();
        let meadow = &px[0..3];
        assert!(meadow[0] > meadow[2] && meadow[1] > meadow[0], "meadow lime {meadow:?}");
        let azure = &px[18 * 4..18 * 4 + 3];
        assert!(azure[2] > azure[1] && azure[1] > azure[0], "azure cyan {azure:?}");
        // Bytes of REALM_TURF[0] = (0.56, 0.80, 0.44).
        assert!((meadow[0] as i32 - 143).abs() <= 1);
        assert!((meadow[1] as i32 - 204).abs() <= 1);
        assert!((meadow[2] as i32 - 112).abs() <= 1);
    }

    #[test]
    fn shared_side_of_two_stones_is_culled_and_the_underside_remains() {
        let s = snap(&[((0, 0, 0), id::STONE), ((1, 0, 0), id::STONE)]);
        let data = build(&s, false);
        assert_eq!(data.packed_opaque.idx.len(), 108, "two cells, one shared side gone");
        assert!(data.packed_opaque.verts.iter().any(|v| v.normal_idx == 7), "taper underside");
        assert!(data.packed_cutout.idx.is_empty());
    }

    #[test]
    fn ore_cliff_sides_use_the_warm_top_palette() {
        let px = material_lut();
        let emberite = id::EMBERITE_ORE as usize;
        let top = &px[emberite * 4..emberite * 4 + 3];
        let side = &px[256 * 4 + emberite * 4..256 * 4 + emberite * 4 + 3];
        assert!(top[0] > 200 && top[0] > top[2], "emberite top stays copper {top:?}");
        assert!(side[0] > side[2] && side[0] > 180, "emberite cliff sides stay warm copper {side:?}");
        assert!(side[0] as i32 * 10 >= top[0] as i32 * 8, "side is top * 0.9");
        let stone_side = &px[256 * 4 + 4..256 * 4 + 7];
        assert!(stone_side[0] < 200, "plain stone keeps its grey side {stone_side:?}");
    }

    #[test]
    fn flower_cores_are_flagged_for_the_gold_cap() {
        let flower = build(&snap(&[((5, 1, 5), id::WILDFLOWER)]), false);
        assert!(flower.packed_opaque.verts.iter().any(|v| v.reserved == 1), "wildflower core");
        assert!(flower.packed_opaque.verts.iter().any(|v| v.reserved == 0), "stem and petals stay unflagged");
        let bloom = build(&snap(&[((6, 1, 6), id::BLOOM)]), false);
        assert!(bloom.packed_opaque.verts.iter().any(|v| v.reserved == 1), "bloom core");
    }

    #[test]
    fn adjacent_water_chunks_cull_internal_faces_and_match_border_shading() {
        use tidewake_core::chunk::Chunk;
        use tidewake_core::materials::id;

        let mut left = Chunk::blank(0, 0);
        let mut right = Chunk::blank(1, 0);
        // A fen-pool strip that crosses the q chunk border, plus one interior water hex.
        for lr in 3..8 {
            left.set(14, 6, lr, id::WATER);
            left.set(15, 6, lr, id::WATER);
            right.set(0, 6, lr, id::WATER);
            right.set(1, 6, lr, id::WATER);
        }

        let lookup = |home: &Chunk, other: &Chunk, other_cq: i32, lq: i32, y: i32, lr: i32| -> u8 {
            if (0..CHUNK).contains(&lq) && (0..CHUNK).contains(&lr) {
                home.get(lq, y, lr)
            } else {
                let q = home.cq as i64 * CHUNK as i64 + lq as i64;
                let r = home.cr as i64 * CHUNK as i64 + lr as i64;
                let cq = q.div_euclid(CHUNK as i64) as i32;
                let cr = r.div_euclid(CHUNK as i64) as i32;
                let nlq = q.rem_euclid(CHUNK as i64) as i32;
                let nlr = r.rem_euclid(CHUNK as i64) as i32;
                if cq == other_cq && cr == other.cr {
                    other.get(nlq, y, nlr)
                } else {
                    0
                }
            }
        };

        let mesh_chunk = |home: &Chunk, other: &Chunk| {
            let neighbors = |lq: i32, y: i32, lr: i32| lookup(home, other, other.cq, lq, y, lr);
            let snap = crate::snapshot_of(home, &neighbors, 0, false, 0, 0);
            crate::mesh_snapshot(&snap, false)
        };

        let left_mesh = mesh_chunk(&left, &right);
        let right_mesh = mesh_chunk(&right, &left);
        let side_faces = |data: &crate::MeshData| {
            data.packed_translucent.verts.iter().filter(|v| v.normal_idx < 6).count()
        };
        // Each isolated water hex has 6 sides. Shared interior and chunk-border sides must vanish.
        let left_sides = side_faces(&left_mesh);
        let right_sides = side_faces(&right_mesh);
        assert!(
            left_sides < 10 * 24 && right_sides < 10 * 24,
            "joined water kept too many side faces: left {left_sides} right {right_sides}"
        );

        let open_left = {
            let neighbors = |_lq: i32, _y: i32, _lr: i32| 0u8;
            let snap = crate::snapshot_of(&left, &neighbors, 0, false, 0, 0);
            crate::mesh_snapshot(&snap, false)
        };
        assert!(
            side_faces(&left_mesh) < side_faces(&open_left),
            "cross-chunk water neighbour must hide the shared border: joined {} open {}",
            side_faces(&left_mesh),
            side_faces(&open_left)
        );

        let top_keys = |data: &crate::MeshData| {
            let mut keys: Vec<(u8, u8, u8)> = data
                .packed_translucent
                .verts
                .iter()
                .filter(|v| v.normal_idx == 6)
                .map(|v| (v.ao, v.sky, v.emit))
                .collect();
            keys.sort();
            keys.dedup();
            keys
        };
        assert_eq!(
            top_keys(&left_mesh),
            top_keys(&right_mesh),
            "border water tops must share AO/sky/emit with the neighbouring chunk"
        );
        assert!(
            left_mesh.packed_translucent.verts.iter().filter(|v| v.normal_idx == 6).all(|v| v.ao == 0),
            "water tops carry no corner AO"
        );

        // Hex diagonal seam: local (15, 0) looks at neighbour (1, -1) in chunk (1, -1).
        let mut diag_home = Chunk::blank(0, 0);
        let mut diag_other = Chunk::blank(1, -1);
        diag_home.set(15, 6, 0, id::WATER);
        diag_other.set(0, 6, 15, id::WATER);
        let diag_neighbors = |lq: i32, y: i32, lr: i32| {
            if (0..CHUNK).contains(&lq) && (0..CHUNK).contains(&lr) {
                diag_home.get(lq, y, lr)
            } else {
                let q = lq as i64;
                let r = lr as i64;
                let cq = q.div_euclid(CHUNK as i64) as i32;
                let cr = r.div_euclid(CHUNK as i64) as i32;
                if cq == 1 && cr == -1 {
                    diag_other.get(q.rem_euclid(CHUNK as i64) as i32, y, r.rem_euclid(CHUNK as i64) as i32)
                } else {
                    0
                }
            }
        };
        let diag_open = {
            let snap = crate::snapshot_of(&diag_home, &|_, _, _| 0, 0, false, 0, 0);
            crate::mesh_snapshot(&snap, false)
        };
        let diag_joined = {
            let snap = crate::snapshot_of(&diag_home, &diag_neighbors, 0, false, 0, 0);
            crate::mesh_snapshot(&snap, false)
        };
        assert!(
            side_faces(&diag_joined) < side_faces(&diag_open),
            "hex diagonal water across a chunk corner must hide the shared side"
        );
    }

    #[test]
    fn water_across_a_chunk_border_culls_the_shared_side() {
        let open = build(&snap(&[((15, 1, 4), id::WATER)]), false);
        let joined = build(&snap(&[((15, 1, 4), id::WATER), ((16, 1, 4), id::WATER)]), false);
        assert!(
            joined.packed_translucent.idx.len() < open.packed_translucent.idx.len(),
            "padded neighbour water hides the chunk-edge face: open {} joined {}",
            open.packed_translucent.idx.len(),
            joined.packed_translucent.idx.len()
        );
        let top_ao = joined
            .packed_translucent
            .verts
            .iter()
            .filter(|v| v.normal_idx == 6)
            .map(|v| v.ao)
            .max()
            .unwrap_or(0);
        assert_eq!(top_ao, 0, "Python water tops carry no corner AO");
    }

    #[test]
    fn water_is_translucent_and_grass_is_thin_prism_with_sway() {
        let water = build(&snap(&[((2, 1, 2), id::WATER)]), false);
        assert!(water.packed_opaque.idx.is_empty());
        assert!(!water.packed_translucent.idx.is_empty());
        let grass = build(&snap(&[((3, 1, 3), id::GRASS)]), false);
        assert!(!grass.packed_opaque.idx.is_empty());
        assert!(grass.packed_cutout.idx.is_empty(), "1.4.6 grass is little prisms, not crossed quads");
        assert!(grass.packed_opaque.verts.iter().any(|v| v.sway > 0));
        assert_eq!(grass.packed_opaque.verts[0].mat_id & 0xff, id::GRASS as u16);
        let reeds = build(&snap(&[((4, 1, 4), id::REEDS)]), false);
        let reed_h = reeds.packed_opaque.verts.iter().map(|v| v.pos[1]).max().unwrap_or(0) as f32 / 256.0;
        assert!(reed_h > 0.85, "reeds rise past one layer, got {reed_h}");
        let flower = build(&snap(&[((5, 1, 5), id::WILDFLOWER)]), false);
        assert!(flower.packed_opaque.verts.len() > grass.packed_opaque.verts.len() / 2);
    }

    #[test]
    #[ignore]
    fn perf_baseline() {
        use std::time::Instant;
        let layers = tidewake_core::config::LAYERS;
        let sample = |_lq: i32, y: i32, _lr: i32| -> u8 {
            if y == 40 || y == 220 || y == 480 {
                tidewake_core::materials::id::STONE
            } else {
                0
            }
        };
        let mut snap = tidewake_core::stream::PaddedSnapshot {
            key: tidewake_core::stream::SectionKey { cq: 0, cr: 0, sy: 2, lod: 0 },
            blocks: Box::new([0u8; 18 * 18 * 18]),
            realm: [0u8; 256],
            version: 1,
            edit: 0,
            sky_span: [0; 18 * 18],
        };
        // Warm the full-column walk once, then time a neighbour-dirty remesh burst.
        fill_sky_span(&mut snap, &sample);
        let n = 64usize;
        let sections = tidewake_core::config::SECTION_COUNT as i32;
        let t0 = Instant::now();
        for sy in 0..n {
            snap.key.sy = (sy as i32) % sections;
            fill_sky_span(&mut snap, &sample);
        }
        let ms = t0.elapsed().as_secs_f64() * 1000.0;
        println!(
            "PERF remesh_snapshot+sky_span walk: {n} sections × 18×18 × {layers} layers = {ms:.3} ms ({:.3} ms/section)",
            ms / n as f64
        );
        let mut chunk = tidewake_core::chunk::Chunk::blank(0, 0);
        for y in [40, 220, 480] {
            for lq in 0..tidewake_core::config::CHUNK {
                for lr in 0..tidewake_core::config::CHUNK {
                    chunk.set(lq, y, lr, tidewake_core::materials::id::STONE);
                }
            }
        }
        let bits = SkyBits::from_chunk(&chunk);
        let t1 = Instant::now();
        for sy in 0..n {
            snap.key.sy = (sy as i32) % sections;
            fill_sky_span_cached(&mut snap, &|lx, lz| {
                if (0..tidewake_core::config::CHUNK).contains(&lx) && (0..tidewake_core::config::CHUNK).contains(&lz) {
                    Some((&bits, lx, lz))
                } else {
                    None
                }
            });
        }
        let cached = t1.elapsed().as_secs_f64() * 1000.0;
        println!(
            "PERF remesh_snapshot+sky_span cached: {n} sections = {cached:.3} ms ({:.3} ms/section)",
            cached / n as f64
        );
        assert!(ms >= 0.0);
        assert!(cached >= 0.0);
    }

    #[test]
    fn overhead_island_darkens_sky_on_the_land_below() {
        let mut open = snap(&[((2, 2, 2), id::TURF)]);
        let lit = build(&open, false);
        let open_sky = lit.packed_opaque.verts.iter().filter(|v| v.normal_idx == 6).map(|v| v.sky).min().unwrap();
        assert_eq!(open_sky, 15, "open turf keeps full sky");
        open.sky_span = [1; 18 * 18];
        let shaded = build(&open, false);
        // Top faces sample the air above the turf. That air has the turf below it
        // and the overhead island above it, so Python stores cave sky 0.22.
        let shade_sky = shaded.packed_opaque.verts.iter().filter(|v| v.normal_idx == 6).map(|v| v.sky).min().unwrap();
        assert_eq!(shade_sky, 3, "a roof in a higher section darkens the turf top");
        let side_sky = shaded.packed_opaque.verts.iter().filter(|v| v.normal_idx < 6).map(|v| v.sky).min().unwrap();
        assert_eq!(side_sky, 9, "open sides under a higher island use sky 0.62");
        open.sky_span = [1 | 4; 18 * 18];
        let cave = build(&open, false);
        let cave_sky = cave.packed_opaque.verts.iter().filter(|v| v.normal_idx == 6).map(|v| v.sky).min().unwrap();
        assert_eq!(cave_sky, 3, "roofed and floored cells use cave sky 0.22");
    }

    #[test]
    fn glass_is_see_through_and_a_lantern_is_a_point_light() {
        let glass = build(&snap(&[((1, 2, 1), id::GLASS)]), false);
        assert!(!glass.packed_translucent.idx.is_empty());
        assert!(glass.packed_opaque.idx.is_empty());
        let lamp = build(&snap(&[((4, 2, 4), id::LANTERN)]), false);
        assert_eq!(lamp.lights.len(), 1);
        assert!((lamp.lights[0].pos_rad[3] - 11.0).abs() < 1e-3);
    }

    fn fill_fen_pool(chunk: &mut tidewake_core::chunk::Chunk) {
        for lr in 0..CHUNK {
            for lq in 0..CHUNK {
                chunk.set(lq, 5, lr, id::TURF);
                chunk.set(lq, 6, lr, id::WATER);
            }
        }
    }

    fn lookup_chunk(home: &tidewake_core::chunk::Chunk, other: &tidewake_core::chunk::Chunk, lq: i32, y: i32, lr: i32) -> u8 {
        if (0..CHUNK).contains(&lq) && (0..CHUNK).contains(&lr) {
            return home.get(lq, y, lr);
        }
        let q = home.cq as i64 * CHUNK as i64 + lq as i64;
        let r = home.cr as i64 * CHUNK as i64 + lr as i64;
        let cq = q.div_euclid(CHUNK as i64) as i32;
        let cr = r.div_euclid(CHUNK as i64) as i32;
        if cq == other.cq && cr == other.cr {
            other.get(q.rem_euclid(CHUNK as i64) as i32, y, r.rem_euclid(CHUNK as i64) as i32)
        } else {
            0
        }
    }

    fn mesh_pool_chunk(home: &tidewake_core::chunk::Chunk, other: &tidewake_core::chunk::Chunk) -> crate::MeshData {
        let neighbors = |lq, y, lr| lookup_chunk(home, other, lq, y, lr);
        let snap = crate::snapshot_of(home, &neighbors, 0, false, 0, 0);
        crate::mesh_snapshot(&snap, false)
    }

    fn world_of(cq: i32, cr: i32, v: &crate::PackVert) -> [f32; 3] {
        let (ox, oz) = center(cq as i64 * CHUNK as i64, cr as i64 * CHUNK as i64);
        let origin = crate::snap_section_origin(ox, 0.0, oz);
        [
            origin[0] + v.pos[0] as f32 / PACK_SCALE,
            origin[1] + v.pos[1] as f32 / PACK_SCALE,
            origin[2] + v.pos[2] as f32 / PACK_SCALE,
        ]
    }

    fn assert_joined_fen_pool(cq: i32, cr: i32, nq: i32, nr: i32) {
        let mut home = tidewake_core::chunk::Chunk::blank(cq, cr);
        let mut other = tidewake_core::chunk::Chunk::blank(nq, nr);
        fill_fen_pool(&mut home);
        fill_fen_pool(&mut other);
        let a = mesh_pool_chunk(&home, &other);
        let b = mesh_pool_chunk(&other, &home);

        let mut world_cells = std::collections::HashMap::new();
        for chunk in [&home, &other] {
            for lr in 0..CHUNK {
                for lq in 0..CHUNK {
                    let q = chunk.cq as i64 * CHUNK as i64 + lq as i64;
                    let r = chunk.cr as i64 * CHUNK as i64 + lr as i64;
                    world_cells.insert((q, r), chunk.get(lq, 6, lr));
                }
            }
        }
        let internal_sides = |cq: i32, cr: i32, data: &crate::MeshData| {
            let mut n = 0;
            let verts = &data.packed_translucent.verts;
            let mut i = 0;
            while i < verts.len() {
                if verts[i].normal_idx >= 6 {
                    i += 1;
                    continue;
                }
                if i + 3 >= verts.len() {
                    break;
                }
                let face = &verts[i..i + 4];
                i += 4;
                let mut mx = 0.0;
                let mut mz = 0.0;
                for v in face {
                    let w = world_of(cq, cr, v);
                    mx += w[0];
                    mz += w[2];
                }
                mx /= 4.0;
                mz /= 4.0;
                let (q, r) = tidewake_core::hex::cell_at(mx as f64, mz as f64);
                let dir = face[0].normal_idx as usize;
                let (dq, dr) = hex::DIRS[dir];
                let here = world_cells.get(&(q, r)).copied().unwrap_or(0);
                let next = world_cells.get(&(q + dq as i64, r + dr as i64)).copied().unwrap_or(0);
                if here == id::WATER && next == id::WATER {
                    n += 1;
                }
            }
            n
        };
        assert_eq!(internal_sides(cq, cr, &a), 0, "chunk ({cq},{cr}) kept an internal water side");
        assert_eq!(internal_sides(nq, nr, &b), 0, "chunk ({nq},{nr}) kept an internal water side");

        let tops = |cq: i32, cr: i32, data: &crate::MeshData| {
            data.packed_translucent
                .verts
                .iter()
                .filter(|v| v.normal_idx == 6)
                .map(|v| (world_of(cq, cr, v), v.sky, v.ao, v.emit, v.uv_corner))
                .collect::<Vec<_>>()
        };
        let tops_a = tops(cq, cr, &a);
        let tops_b = tops(nq, nr, &b);
        let mut shared = 0;
        for (pa, sky_a, ao_a, emit_a, _) in &tops_a {
            if let Some((_, sky_b, ao_b, emit_b, _)) = tops_b.iter().find(|(pb, _, _, _, _)| pb == pa) {
                shared += 1;
                assert_eq!(sky_a, sky_b, "shared water vertex sky");
                assert_eq!(ao_a, ao_b, "shared water vertex ao");
                assert_eq!(emit_a, emit_b, "shared water vertex emit");
            }
        }
        assert!(shared >= 2, "fen-pool chunks ({cq},{cr})-({nq},{nr}) share too few top verts: {shared}");
        for (pa, _, _, _, _) in &tops_a {
            let nearest = tops_b
                .iter()
                .map(|(pb, _, _, _, _)| {
                    let dx = pa[0] - pb[0];
                    let dy = pa[1] - pb[1];
                    let dz = pa[2] - pb[2];
                    (dx * dx + dy * dy + dz * dz).sqrt()
                })
                .fold(f32::MAX, f32::min);
            if nearest < 0.05 {
                assert_eq!(nearest, 0.0, "shared water corner left a gap of {nearest}");
            }
        }
    }

    #[test]
    fn adjacent_fen_pool_chunks_share_water_corners_with_no_gap() {
        assert_joined_fen_pool(0, 0, 1, 0);
        assert_joined_fen_pool(0, 0, 0, 1);
        assert_joined_fen_pool(0, 0, 1, -1);
        assert_joined_fen_pool(-1, 0, 0, 0);
        assert_joined_fen_pool(-2, -3, -1, -3);
        assert_joined_fen_pool(-1, -1, -1, 0);
    }

    #[test]
    fn lod_draws_trunks_under_canopy_and_keeps_the_island_bottom() {
        let wood = build(&snap(&[((0, 4, 0), id::HEARTWOOD), ((0, 5, 0), id::HEARTWOOD)]), true);
        assert!(!wood.packed_opaque.idx.is_empty(), "far trunks stay visible under the canopy");
        let tree = build(
            &snap(&[
                ((2, 3, 2), id::HEARTWOOD),
                ((2, 4, 2), id::HEARTWOOD),
                ((2, 5, 2), id::CANOPY),
            ]),
            true,
        );
        assert!(!tree.packed_opaque.idx.is_empty(), "LOD tree lost its trunk");
        assert!(!tree.packed_cutout.idx.is_empty(), "LOD tree lost its canopy");
        let near = build(
            &snap(&[
                ((2, 3, 2), id::HEARTWOOD),
                ((2, 4, 2), id::HEARTWOOD),
                ((2, 5, 2), id::CANOPY),
            ]),
            false,
        );
        assert!(!near.packed_opaque.idx.is_empty(), "near mesh lost the trunk");
        let island = build(&snap(&[((1, 2, 1), id::STONE), ((1, 3, 1), id::TURF)]), true);
        assert!(island.packed_opaque.verts.iter().any(|v| v.normal_idx == 7));
        assert!(island.packed_opaque.verts.iter().any(|v| v.normal_idx == 6));
        let buried = island.packed_opaque.verts.iter().filter(|v| v.normal_idx == 6 || v.normal_idx == 7).count();
        // turf top, turf bottom hidden by stone, stone top hidden, stone bottom shown: one up, one down
        assert_eq!(buried, 12, "internal cap between stone and turf is gone, got {buried}");
    }

    fn water_side_face_count(data: &crate::MeshData) -> usize {
        data.packed_translucent.verts.iter().filter(|v| v.normal_idx < 6).count() / 4
    }

    #[test]
    fn adjacent_water_hexes_across_a_chunk_boundary_emit_no_interior_sides() {
        use tidewake_core::chunk::Chunk;

        let mut left = Chunk::blank(0, 0);
        let mut right = Chunk::blank(1, 0);
        left.set(15, 6, 4, id::WATER);
        right.set(0, 6, 4, id::WATER);

        let open_left = {
            let snap = crate::snapshot_of(&left, &|_, _, _| 0, 0, false, 0, 0);
            crate::mesh_snapshot(&snap, false)
        };
        assert_eq!(water_side_face_count(&open_left), 6, "an isolated water hex keeps all six vertical sides");

        let joined_left = mesh_pool_chunk(&left, &right);
        let joined_right = mesh_pool_chunk(&right, &left);
        assert_eq!(
            water_side_face_count(&joined_left),
            5,
            "left water hex kept an interior vertical side across the chunk border"
        );
        assert_eq!(
            water_side_face_count(&joined_right),
            5,
            "right water hex kept an interior vertical side across the chunk border"
        );

        // Same pair on LOD, and again on a section Y border (water at y=16).
        let lod_left = {
            let neighbors = |lq, y, lr| lookup_chunk(&left, &right, lq, y, lr);
            let snap = crate::snapshot_of(&left, &neighbors, 0, true, 0, 0);
            crate::mesh_snapshot(&snap, true)
        };
        assert_eq!(water_side_face_count(&lod_left), 5, "LOD water kept a chunk-border side");

        let mut left_hi = Chunk::blank(0, 0);
        let mut right_hi = Chunk::blank(1, 0);
        left_hi.set(15, 16, 4, id::WATER);
        right_hi.set(0, 16, 4, id::WATER);
        let hi_left = {
            let neighbors = |lq, y, lr| lookup_chunk(&left_hi, &right_hi, lq, y, lr);
            let snap = crate::snapshot_of(&left_hi, &neighbors, 1, false, 0, 0);
            crate::mesh_snapshot(&snap, false)
        };
        assert_eq!(
            water_side_face_count(&hi_left),
            5,
            "section-border water kept an interior vertical side"
        );

        // Water beside a non-full reed on the far side of the border still hides
        // the shared water-water face of a neighbouring pool hex.
        let mut left_reed = Chunk::blank(0, 0);
        let mut right_reed = Chunk::blank(1, 0);
        left_reed.set(15, 6, 4, id::WATER);
        right_reed.set(0, 6, 4, id::WATER);
        right_reed.set(0, 7, 4, id::REEDS);
        let reed_left = mesh_pool_chunk(&left_reed, &right_reed);
        assert_eq!(
            water_side_face_count(&reed_left),
            5,
            "water beside a reed on the neighbour chunk kept the shared water side"
        );
    }

    #[test]
    fn adjacent_flat_water_pool_has_no_interior_border_sides_and_matching_tops() {
        use tidewake_core::chunk::Chunk;

        let mut left = Chunk::blank(0, 0);
        let mut right = Chunk::blank(1, 0);
        for lr in 0..CHUNK {
            for lq in 0..CHUNK {
                left.set(lq, 5, lr, id::TURF);
                left.set(lq, 6, lr, id::WATER);
                right.set(lq, 5, lr, id::TURF);
                right.set(lq, 6, lr, id::WATER);
            }
        }
        let a = mesh_pool_chunk(&left, &right);
        let b = mesh_pool_chunk(&right, &left);

        let border_interior_sides = |cq: i32, cr: i32, data: &crate::MeshData, other: &Chunk| {
            let mut n = 0;
            let verts = &data.packed_translucent.verts;
            let mut i = 0;
            while i < verts.len() {
                if verts[i].normal_idx >= 6 {
                    i += 1;
                    continue;
                }
                if i + 3 >= verts.len() {
                    break;
                }
                let face = &verts[i..i + 4];
                i += 4;
                let mut mx = 0.0;
                let mut mz = 0.0;
                for v in face {
                    let w = world_of(cq, cr, v);
                    mx += w[0];
                    mz += w[2];
                }
                mx /= 4.0;
                mz /= 4.0;
                let (q, r) = tidewake_core::hex::cell_at(mx as f64, mz as f64);
                let dir = face[0].normal_idx as usize;
                let (dq, dr) = hex::DIRS[dir];
                let nq = q + dq as i64;
                let nr = r + dr as i64;
                if tidewake_core::hex::chunk_of(q, r) == tidewake_core::hex::chunk_of(nq, nr) {
                    continue;
                }
                let next = if other.cq as i64 * CHUNK as i64 <= nq
                    && nq < other.cq as i64 * CHUNK as i64 + CHUNK as i64
                    && other.cr as i64 * CHUNK as i64 <= nr
                    && nr < other.cr as i64 * CHUNK as i64 + CHUNK as i64
                {
                    other.get(
                        nq.rem_euclid(CHUNK as i64) as i32,
                        6,
                        nr.rem_euclid(CHUNK as i64) as i32,
                    )
                } else {
                    0
                };
                if next == id::WATER {
                    n += 1;
                }
            }
            n
        };
        assert_eq!(
            border_interior_sides(0, 0, &a, &right),
            0,
            "left chunk kept interior water sides on the shared border"
        );
        assert_eq!(
            border_interior_sides(1, 0, &b, &left),
            0,
            "right chunk kept interior water sides on the shared border"
        );

        let tops = |cq: i32, cr: i32, data: &crate::MeshData| {
            data.packed_translucent
                .verts
                .iter()
                .filter(|v| v.normal_idx == 6)
                .map(|v| (world_of(cq, cr, v), v.sky, v.ao, v.emit, v.mat_id))
                .collect::<Vec<_>>()
        };
        let tops_a = tops(0, 0, &a);
        let tops_b = tops(1, 0, &b);
        let mut shared = 0;
        for (pa, sky_a, ao_a, emit_a, mat_a) in &tops_a {
            if let Some((pb, sky_b, ao_b, emit_b, mat_b)) = tops_b.iter().find(|(pb, _, _, _, _)| {
                (pa[0] - pb[0]).abs() < 1e-5 && (pa[2] - pb[2]).abs() < 1e-5
            }) {
                shared += 1;
                assert!((pa[1] - pb[1]).abs() < 1e-5, "shared water top height {} vs {}", pa[1], pb[1]);
                assert_eq!(sky_a, sky_b, "shared water top sky");
                assert_eq!(ao_a, ao_b, "shared water top ao");
                assert_eq!(emit_a, emit_b, "shared water top emit");
                assert_eq!(mat_a, mat_b, "shared water top material/colour bits");
            }
        }
        assert!(shared >= 2, "flat pool chunks share too few top verts: {shared}");
        assert!(tops_a.iter().all(|(p, _, ao, _, mat)| *ao == 0 && mat & 0xff == id::WATER as u16 && (p[1] - (6.0 * 0.85 + 0.82 * 0.85)).abs() < 0.01));
        assert!(tops_b.iter().all(|(p, _, ao, _, mat)| *ao == 0 && mat & 0xff == id::WATER as u16 && (p[1] - (6.0 * 0.85 + 0.82 * 0.85)).abs() < 0.01));
    }

    fn caps_of(mesh: &crate::PackedMesh) -> Vec<&[crate::PackVert]> {
        let mut out = Vec::new();
        let mut i = 0;
        while i < mesh.verts.len() {
            if mesh.verts[i].normal_idx >= 6 {
                assert!(i + 6 <= mesh.verts.len(), "truncated cap");
                out.push(&mesh.verts[i..i + 6]);
                i += 6;
            } else {
                i += 4;
            }
        }
        out
    }

    fn assert_cap_corners_match_geometry(caps: &[&[crate::PackVert]], lq: i32, lr: i32, label: &str) {
        let corners = hex::corners();
        let (cx, cz) = center(lq as i64, lr as i64);
        assert!(!caps.is_empty(), "{label} emitted no caps");
        for cap in caps {
            let up = cap[0].normal_idx == 6;
            let order = if up { [0u8, 5, 4, 3, 2, 1] } else { [0, 1, 2, 3, 4, 5] };
            let got: Vec<u8> = cap.iter().map(|v| v.uv_corner).collect();
            assert_eq!(got, order, "{label} winding {got:?}");
            let mut seen = [false; 6];
            for v in cap.iter() {
                assert!(v.uv_corner < 6, "{label} cap corner {}", v.uv_corner);
                seen[v.uv_corner as usize] = true;
                let w = world_of(0, 0, v);
                let dx = (w[0] as f64) - cx;
                let dz = (w[2] as f64) - cz;
                let radius = (dx * dx + dz * dz).sqrt();
                let mut best = 0usize;
                let mut best_d = f64::MAX;
                for (k, (ox, oz)) in corners.iter().enumerate() {
                    let d = (dx - ox * radius).hypot(dz - oz * radius);
                    if d < best_d {
                        best_d = d;
                        best = k;
                    }
                }
                assert_eq!(best, v.uv_corner as usize, "{label} corner {} sat at geometric {best} (d {best_d})", v.uv_corner);
                let uv = crate::hex_cap_uv(v.uv_corner);
                let expect = crate::hex_cap_uv(best as u8);
                assert_eq!(uv, expect, "{label} UV follows the geometric corner");
            }
            assert!(seen.iter().all(|s| *s), "{label} cap missed a corner index");
        }
    }

    /// Old packed shader path: cube-round the quantized vertex. Cap corners sit
    /// on a three-hex join, so this often picks a neighbour.
    fn rounded_hex_uv(wx: f32, wz: f32) -> [f32; 2] {
        let rf = wz / 1.5;
        let qf = wx * 0.57735026919 - rf * 0.5;
        let xf = qf;
        let zf = rf;
        let yf = -qf - rf;
        let mut cr = [xf.round(), yf.round(), zf.round()];
        let ad = [(cr[0] - xf).abs(), (cr[1] - yf).abs(), (cr[2] - zf).abs()];
        if ad[0] > ad[1] && ad[0] > ad[2] {
            cr[0] = -cr[1] - cr[2];
        } else if ad[1] > ad[2] {
            cr[1] = -cr[0] - cr[2];
        } else {
            cr[2] = -cr[0] - cr[1];
        }
        let origin = [1.73205080757 * (cr[0] + cr[2] * 0.5), 1.5 * cr[2]];
        let loc = [wx - origin[0], wz - origin[1]];
        [loc[0] / 1.73205080757 + 0.5, loc[1] * 0.5 + 0.5]
    }

    #[test]
    fn cap_corner_index_matches_geometry_after_winding() {
        let cases: &[(&str, u8, bool)] = &[
            ("near stone", id::STONE, false),
            ("lod stone", id::STONE, true),
            ("slab", id::PLANKS_SLAB, false),
            ("glass", id::GLASS, false),
            ("crystal", id::CRYSTAL, false),
            ("lumen shard", id::LUMEN_SHARD, false),
        ];
        for &(label, bid, lod) in cases {
            let data = build(&snap(&[((5, 1, 5), bid)]), lod);
            let mesh = if bid == id::GLASS { &data.packed_translucent } else { &data.packed_opaque };
            assert_cap_corners_match_geometry(&caps_of(mesh), 5, 5, label);
        }
    }

    #[test]
    fn water_caps_keep_corner_indices_and_winding() {
        let data = build(&snap(&[((4, 2, 4), id::WATER)]), false);
        let caps = caps_of(&data.packed_translucent);
        assert_cap_corners_match_geometry(&caps, 4, 4, "water");
        assert!(caps.iter().any(|c| c[0].normal_idx == 6), "water top");
        // Water packing is unchanged: each cap vertex still stores its own 0..5 index.
        for cap in &caps {
            let mut idx: Vec<u8> = cap.iter().map(|v| v.uv_corner).collect();
            idx.sort_unstable();
            assert_eq!(idx, vec![0, 1, 2, 3, 4, 5]);
        }
    }

    #[test]
    fn cap_uv_does_not_depend_on_neighbouring_cell_rounding() {
        let data = build(&snap(&[((5, 1, 5), id::STONE), ((6, 1, 5), id::HONEY_PATTERNED_TILE)]), false);
        let mut rounded_misses = 0;
        let mut caps = 0;
        for cap in caps_of(&data.packed_opaque) {
            caps += 1;
            for v in cap {
                let table = crate::hex_cap_uv(v.uv_corner);
                let again = crate::hex_cap_uv(v.uv_corner);
                assert_eq!(table, again, "cap UV is a pure function of the corner index");
                let w = world_of(0, 0, v);
                let rounded = rounded_hex_uv(w[0], w[2]);
                if (rounded[0] - table[0]).abs() > 0.02 || (rounded[1] - table[1]).abs() > 0.02 {
                    rounded_misses += 1;
                }
            }
        }
        assert!(caps >= 2, "expected caps on both blocks");
        assert!(rounded_misses > 0, "the old vertex cube-round should still miss some packed corners");
        // Decorative prisms emit 0..5, so the table maps them across the full tile.
        let crystal = build(&snap(&[((5, 1, 5), id::CRYSTAL)]), false);
        let mut us = Vec::new();
        let mut vs = Vec::new();
        for cap in caps_of(&crystal.packed_opaque) {
            for v in cap {
                let uv = crate::hex_cap_uv(v.uv_corner);
                us.push(uv[0]);
                vs.push(uv[1]);
            }
        }
        let umin = us.iter().copied().fold(f32::MAX, f32::min);
        let umax = us.iter().copied().fold(f32::MIN, f32::max);
        let vmin = vs.iter().copied().fold(f32::MAX, f32::min);
        let vmax = vs.iter().copied().fold(f32::MIN, f32::max);
        assert!(umin < 0.01 && umax > 0.99, "crystal cap U {umin}..{umax}");
        assert!(vmin < 0.01 && vmax > 0.99, "crystal cap V {vmin}..{vmax}");
    }
}
