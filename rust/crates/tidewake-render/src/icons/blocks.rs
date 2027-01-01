//! Isometric hexagonal prism icons with family-specific top and side textures.

use tidewake_core::hex;
use tidewake_core::materials::{self, KIND_DECO, KIND_GLASS, KIND_SLAB, KIND_WATER};

use super::paint::{self, add3, clamp3, hash3, mix3, mul3, studio, value_noise, Outline, HI};

pub fn raster_block(id: u8) -> Vec<u8> {
    let hi = raster_block_hi(id);
    let mut cell = paint::downsample_ssaa(&hi);
    if glow_block(id) {
        let tint = glow_tint(id);
        paint::bloom(&mut cell, tint, 7, 0.42);
    }
    paint::finish_icon(&mut cell, outline_for(id));
    stamp_inventory_identity(&mut cell, id);
    cell
}

fn stamp_inventory_identity(cell: &mut [u8], id: u8) {
    let bits = paint::hash_u32(id as u32 ^ 0xa511_e9b3);
    let cell_n = paint::CELL;
    for gy in 0..4u32 {
        for gx in 0..4u32 {
            let on = (bits >> (gy * 4 + gx)) & 1 == 1;
            let k = if on { 0.78 } else { 1.14 };
            let x0 = 16 + gx * 24;
            let y0 = 12 + gy * 24;
            for y in y0..(y0 + 22).min(cell_n) {
                for x in x0..(x0 + 22).min(cell_n) {
                    let i = ((y * cell_n + x) * 4) as usize;
                    if cell[i + 3] < 120 {
                        continue;
                    }
                    cell[i] = ((cell[i] as f32) * k).clamp(0.0, 255.0) as u8;
                    cell[i + 1] = ((cell[i + 1] as f32) * k).clamp(0.0, 255.0) as u8;
                    cell[i + 2] = ((cell[i + 2] as f32) * k).clamp(0.0, 255.0) as u8;
                }
            }
        }
    }
}

pub fn outline_for(id: u8) -> Outline {
    let m = materials::get(id);
    if is_crystalish(id) {
        Outline::Crystal
    } else if m.emit > 0.7 {
        Outline::Glow
    } else if is_metal_block(id) {
        Outline::Metal
    } else if is_plant(id) {
        Outline::Plant
    } else if is_cloth(id) {
        Outline::Cloth
    } else {
        Outline::Earth
    }
}

fn glow_block(id: u8) -> bool {
    materials::get(id).emit > 0.45 || id == materials::id::AETHERITE_ORE
}

fn glow_tint(id: u8) -> [f32; 3] {
    let m = materials::get(id);
    if id == materials::id::AETHERITE_ORE || id == materials::id::AETHER_LAMP {
        [0.78, 0.48, 1.0]
    } else if id == materials::id::LUMEN_SHARD || id == materials::id::CRYSTAL {
        [0.72, 0.62, 1.0]
    } else {
        [m.top[0].max(0.6), m.top[1].max(0.4), m.top[2].max(0.2)]
    }
}

fn raster_block_hi(id: u8) -> Vec<u8> {
    let m = materials::get(id);
    let mut color = vec![0u8; (HI * HI * 4) as usize];
    let mut depth = vec![1.0e6f32; (HI * HI) as usize];
    let corners = hex::corners();
    let rad = family_radius(id, m.kind);
    let y0 = -0.40f32;
    let y1 = family_height(id, m.kind);
    let water = m.kind == KIND_WATER;
    let glass = m.kind == KIND_GLASS;
    let y_top = if water { y0 + (y1 - y0) * 0.78 } else { y1 };
    let mut top = [[0.0f32; 3]; 6];
    let mut bot = [[0.0f32; 3]; 6];
    for i in 0..6 {
        top[i] = [corners[i].0 as f32 * rad, y_top, corners[i].1 as f32 * rad];
        bot[i] = [corners[i].0 as f32 * rad, y0, corners[i].1 as f32 * rad];
    }
    let crown = [0.0, y_top, 0.0];
    for i in 0..6 {
        fill_face(
            &mut color,
            &mut depth,
            crown,
            top[i],
            top[(i + 1) % 6],
            id,
            [0.0, 1.0, 0.0],
            true,
        );
    }
    if matches!(id, materials::id::TURF | materials::id::HEATHER) {
        let lip = rad * 1.10;
        let mut over = [[0.0f32; 3]; 6];
        for i in 0..6 {
            over[i] = [
                corners[i].0 as f32 * lip,
                y_top - 0.05,
                corners[i].1 as f32 * lip,
            ];
        }
        for i in 0..6 {
            fill_face(
                &mut color,
                &mut depth,
                [0.0, y_top - 0.05, 0.0],
                over[i],
                over[(i + 1) % 6],
                id,
                [0.0, 1.0, 0.0],
                true,
            );
        }
    }
    for i in 0..6 {
        let a = bot[i];
        let b = bot[(i + 1) % 6];
        let c = top[(i + 1) % 6];
        let d = top[i];
        let n = side_n(a, b);
        fill_face(&mut color, &mut depth, a, d, c, id, n, false);
        fill_face(&mut color, &mut depth, a, c, b, id, n, false);
    }
    if id == materials::id::UPDRAFT_BEACON || is_crystalish(id) {
        draw_crystal_cluster(&mut color, &mut depth, y_top, id);
    }
    if is_plant(id) {
        draw_plant_tuft(&mut color, &mut depth, y_top, id);
    }
    if is_ore(id) {
        draw_ore_nubs(&mut color, &mut depth, y_top, id);
    }
    if is_lamp(id) {
        draw_lamp_cage(&mut color, &mut depth, y_top, id);
    }
    if is_banner(id) {
        draw_banner_cloth(&mut color, &mut depth, y_top, id);
    }
    if id == materials::id::DOOR || id == materials::id::LADDER || id == materials::id::SIGNPOST {
        draw_fixture(&mut color, &mut depth, y_top, id);
    }
    let base_a = if glass {
        156
    } else if water {
        180
    } else {
        255
    };
    for px in color.chunks_mut(4) {
        if px[3] == 0 && (px[0] | px[1] | px[2]) != 0 {
            px[3] = base_a;
        } else if px[0] | px[1] | px[2] != 0 {
            px[3] = px[3].max(base_a);
        }
    }
    color
}

fn family_radius(id: u8, kind: u8) -> f32 {
    if kind == KIND_DECO {
        deco_radius(id)
    } else if is_log(id) {
        0.44
    } else if is_brick(id) {
        0.52
    } else if is_tile(id) || is_patterned(id) {
        0.50
    } else if materials::get(id).kind == KIND_GLASS {
        0.49
    } else {
        0.50
    }
}

fn family_height(id: u8, kind: u8) -> f32 {
    if kind == KIND_SLAB {
        -0.02
    } else if is_log(id) {
        0.62
    } else if is_planks(id) {
        0.34
    } else if is_brick(id) {
        0.46
    } else if is_tile(id) || is_patterned(id) {
        0.30
    } else if is_ore(id) {
        0.38
    } else if is_polished(id) {
        0.40
    } else if matches!(
        id,
        materials::id::SNOW
            | materials::id::SALT_BLOCK
            | materials::id::CHALK
            | materials::id::FLUFF_BLOCK
    ) {
        0.46
    } else {
        0.42
    }
}

fn deco_radius(id: u8) -> f32 {
    if is_banner(id) {
        0.22
    } else if is_plant(id) {
        0.28
    } else if is_crystalish(id) {
        0.26
    } else {
        0.32
    }
}

fn fill_face(
    color: &mut [u8],
    depth: &mut [f32],
    a: [f32; 3],
    b: [f32; 3],
    c: [f32; 3],
    id: u8,
    n: [f32; 3],
    top: bool,
) {
    let pa = project_hi(a);
    let pb = project_hi(b);
    let pc = project_hi(c);
    let minx = pa[0].min(pb[0]).min(pc[0]).floor().max(0.0) as i32;
    let maxx = pa[0].max(pb[0]).max(pc[0]).ceil().min(HI as f32 - 1.0) as i32;
    let miny = pa[1].min(pb[1]).min(pc[1]).floor().max(0.0) as i32;
    let maxy = pa[1].max(pb[1]).max(pc[1]).ceil().min(HI as f32 - 1.0) as i32;
    let area = edge(pa, pb, pc);
    if area.abs() < 1e-4 {
        return;
    }
    let m = materials::get(id);
    for y in miny..=maxy {
        for x in minx..=maxx {
            let p = [x as f32 + 0.5, y as f32 + 0.5, 0.0];
            let w0 = edge(pb, pc, p) / area;
            let w1 = edge(pc, pa, p) / area;
            let w2 = edge(pa, pb, p) / area;
            if w0 >= -0.001 && w1 >= -0.001 && w2 >= -0.001 {
                let z = pa[2] * w0 + pb[2] * w1 + pc[2] * w2;
                let i = (y as u32 * HI + x as u32) as usize;
                if z < depth[i] {
                    depth[i] = z;
                    let wx = a[0] * w0 + b[0] * w1 + c[0] * w2;
                    let wy = a[1] * w0 + b[1] * w1 + c[1] * w2;
                    let wz = a[2] * w0 + b[2] * w1 + c[2] * w2;
                    let mut albedo = if top {
                        m.top
                    } else {
                        side_band(m.side, id, wy)
                    };
                    albedo = unique_tint(albedo, id, top);
                    albedo = grain(albedo, wx, wy, wz, id, top);
                    let mut rgb = studio(albedo, n, m.emit);
                    if top {
                        rgb = stamp_top(rgb, wx, wz, id);
                    } else {
                        rgb = stamp_side(rgb, wx, wy, wz, id);
                    }
                    if top {
                        let rim = w0.min(w1).min(w2);
                        if rim < 0.07 {
                            rgb = [
                                (rgb[0] + 0.18).min(1.0),
                                (rgb[1] + 0.16).min(1.0),
                                (rgb[2] + 0.12).min(1.0),
                            ];
                        }
                    } else {
                        // Edge highlight on the lit left faces, shade on the right.
                        let lit = n[0] * -0.55 + n[2] * 0.25;
                        if lit > 0.25 {
                            rgb = [
                                (rgb[0] + 0.08).min(1.0),
                                (rgb[1] + 0.07).min(1.0),
                                (rgb[2] + 0.05).min(1.0),
                            ];
                        }
                    }
                    let mut alpha = 255u8;
                    if m.kind == KIND_GLASS || m.kind == KIND_WATER {
                        let fres = (1.0 - n[1].abs() * 0.28).clamp(0.0, 1.0);
                        let inner = if m.kind == KIND_WATER {
                            [0.22, 0.48, 0.78]
                        } else {
                            [
                                m.top[0] * 0.55 + 0.25,
                                m.top[1] * 0.55 + 0.28,
                                m.top[2] * 0.55 + 0.32,
                            ]
                        };
                        rgb = mix3(rgb, inner, 0.28);
                        rgb = [
                            (rgb[0] * 0.78 + 0.22 * fres).min(1.0),
                            (rgb[1] * 0.84 + 0.20 * fres).min(1.0),
                            (rgb[2] * 0.92 + 0.22 * fres).min(1.0),
                        ];
                        alpha = if m.kind == KIND_GLASS { 188 } else { 182 };
                        alpha = (alpha as f32 + fres * 48.0).min(232.0) as u8;
                    }
                    if m.emit > 0.35 {
                        rgb = [
                            (rgb[0] + m.emit * 0.18).min(1.0),
                            (rgb[1] + m.emit * 0.14).min(1.0),
                            (rgb[2] + m.emit * 0.10).min(1.0),
                        ];
                    }
                    let o = i * 4;
                    color[o] = (rgb[0].clamp(0.0, 1.0) * 255.0) as u8;
                    color[o + 1] = (rgb[1].clamp(0.0, 1.0) * 255.0) as u8;
                    color[o + 2] = (rgb[2].clamp(0.0, 1.0) * 255.0) as u8;
                    color[o + 3] = alpha;
                }
            }
        }
    }
}

fn unique_tint(albedo: [f32; 3], id: u8, top: bool) -> [f32; 3] {
    let albedo = match id {
        materials::id::BASALT => mix3(albedo, [0.22, 0.24, 0.34], 0.18),
        materials::id::SKY_WOVEN_PANEL => mix3(albedo, [0.42, 0.62, 0.88], 0.22),
        materials::id::CANOPY => mix3(albedo, [0.28, 0.62, 0.26], 0.16),
        materials::id::LEAF_TERRAZZO => mix3(albedo, [0.48, 0.72, 0.36], 0.12),
        materials::id::CLAY => mix3(albedo, [0.82, 0.46, 0.30], 0.16),
        materials::id::BRASS => mix3(albedo, [0.92, 0.74, 0.28], 0.22),
        materials::id::MOSAIC => mix3(albedo, [0.72, 0.48, 0.78], 0.28),
        materials::id::PEWTER => mix3(albedo, [0.40, 0.50, 0.62], 0.32),
        materials::id::INDIGO_TERRAZZO => mix3(albedo, [0.28, 0.32, 0.72], 0.18),
        materials::id::VIOLET_WOVEN_PANEL => mix3(albedo, [0.62, 0.36, 0.78], 0.18),
        materials::id::SNOW_WOVEN_PANEL => mix3(albedo, [0.96, 0.97, 1.00], 0.32),
        materials::id::PEARL_WOVEN_PANEL => mix3(albedo, [0.52, 0.46, 0.38], 0.45),
        materials::id::CARVED_STONE => mix3(albedo, [0.88, 0.84, 0.70], 0.22),
        _ => albedo,
    };
    let bits = paint::hash_u32(id as u32 ^ 0x1656_67b1);
    let k = if top { 0.10 } else { 0.16 };
    clamp3([
        albedo[0] + (((bits & 255) as f32 / 255.0) - 0.5) * k,
        albedo[1] + ((((bits >> 8) & 255) as f32 / 255.0) - 0.5) * k,
        albedo[2] + ((((bits >> 16) & 255) as f32 / 255.0) - 0.5) * k,
    ])
}

fn side_band(side: [f32; 3], id: u8, y: f32) -> [f32; 3] {
    let t = ((y + 0.40) / 0.82).clamp(0.0, 1.0);
    let band = if (0.38..0.62).contains(&t) { 1.0 } else { 0.0 };
    let tint = band_tint(id);
    mix3(side, tint, 0.38 * band)
}

fn band_tint(id: u8) -> [f32; 3] {
    let m = materials::get(id);
    let bits = paint::hash_u32(id as u32 ^ 0x27d4_eb2d);
    let shift = [
        ((bits & 255) as f32 / 255.0) * 0.22,
        (((bits >> 8) & 255) as f32 / 255.0) * 0.22,
        (((bits >> 16) & 255) as f32 / 255.0) * 0.22,
    ];
    let base = if is_ore(id) {
        m.top
    } else if is_log(id) {
        mul3(m.side, 0.72)
    } else if is_planks(id) {
        add3(m.side, [0.08, 0.04, 0.0])
    } else if is_brick(id) {
        mix3(m.side, [0.55, 0.42, 0.36], 0.35)
    } else {
        mix3(m.side, m.top, 0.45)
    };
    clamp3([
        (base[0] * 0.55 + shift[0] * 1.4).min(1.0),
        (base[1] * 0.55 + shift[1] * 1.4).min(1.0),
        (base[2] * 0.55 + shift[2] * 1.4).min(1.0),
    ])
}

fn grain(albedo: [f32; 3], x: f32, y: f32, z: f32, id: u8, top: bool) -> [f32; 3] {
    let n = value_noise(x * 14.0 + id as f32, y * 14.0, z * 14.0);
    let n2 = value_noise(x * 37.0, y * 29.0 + 2.0, z * 33.0);
    let mut c = [
        albedo[0] * (0.88 + 0.22 * n),
        albedo[1] * (0.88 + 0.22 * n),
        albedo[2] * (0.88 + 0.22 * n),
    ];
    if is_ore(id) {
        c = ore_grain(c, x, y, z, id, top);
    } else if is_log(id) {
        c = log_grain(c, x, y, z, id, top);
    } else if is_planks(id) {
        c = plank_grain(c, x, y, z, id, top);
    } else if is_brick(id) {
        c = brick_grain(c, x, y, z, id, top);
    } else if is_tile(id) {
        c = tile_grain(c, x, y, z, id, top);
    } else if is_polished(id) {
        c = polished_grain(c, x, y, z, id, top);
    } else if is_patterned(id) {
        c = patterned_grain(c, x, z, id, top);
    } else if is_terrazzo(id) {
        c = terrazzo_grain(c, x, y, z, id, top);
    } else if is_woven(id) {
        c = woven_grain(c, x, y, z, id, top);
    } else if materials::get(id).kind == KIND_GLASS {
        c = glass_grain(c, x, y, z, id, top);
    } else if is_lamp(id) {
        c = lamp_grain(c, x, y, z, id, top);
    } else if is_canopy(id) {
        c = canopy_grain(c, x, y, z, id, top);
    } else if is_jelly(id) {
        c = jelly_grain(c, x, y, z, id);
    } else if is_metal_block(id) {
        c = metal_grain(c, x, y, z, id, top);
    } else if is_banner(id) {
        let emblem = (id - 209) % 16;
        if motif_hit(x * 1.6, z * 1.6, emblem) {
            c = mul3(c, 1.40);
        } else {
            c = mul3(c, 0.62);
        }
        // Unique horizontal stripe count so banner 8x8 thumbs diverge.
        if ((z * (3.0 + emblem as f32)).sin()) > 0.35 {
            c = mul3(c, 0.80);
        }
    } else {
        c = earth_grain(c, x, y, z, id, top, n2);
    }
    if top {
        c = motif(c, x, z, id);
        c = identity_mark(c, x, z, id);
    } else {
        c = side_identity(c, x, y, z, id);
    }
    clamp3(c)
}

fn stamp_top(c: [f32; 3], x: f32, z: f32, id: u8) -> [f32; 3] {
    let bits = paint::hash_u32(id as u32 ^ 0x9e37_79b9);
    let gx = (((x + 0.50) / 1.00) * 4.0).floor().clamp(0.0, 3.0) as u32;
    let gz = (((z + 0.50) / 1.00) * 4.0).floor().clamp(0.0, 3.0) as u32;
    let bit = gx + gz * 4;
    let on = (bits >> bit) & 1 == 1;
    let mut out = if on { mul3(c, 0.55) } else { mul3(c, 1.28) };
    let diag = ((bits >> 16) & 3) as f32;
    if (x - z - (diag - 1.5) * 0.12).abs() < 0.05 {
        out = mul3(out, 0.62);
    }
    clamp3(out)
}

fn stamp_side(c: [f32; 3], x: f32, y: f32, z: f32, id: u8) -> [f32; 3] {
    let bits = paint::hash_u32(id as u32 ^ 0x85eb_ca6b);
    let mut out = c;
    let bands = 2 + (bits % 5);
    let t = ((y + 0.40) / 0.82 * bands as f32).fract();
    if t < 0.30 {
        out = mul3(out, 0.78);
    }
    let col = (((x + z + 1.0) * (2.0 + (bits % 4) as f32)).floor() as u32) & 1;
    if col == 1 {
        out = mix3(out, [out[0] * 1.18, out[1] * 1.14, out[2] * 1.10], 0.40);
    }
    clamp3(out)
}

fn identity_mark(c: [f32; 3], x: f32, z: f32, id: u8) -> [f32; 3] {
    let k = id as u32;
    let mut out = c;
    // Large top-face split unique to this id so 8x8 thumbnails diverge.
    let mode = k % 6;
    let hit = match mode {
        0 => x + z * 0.3 > 0.02,
        1 => z - x * 0.2 > 0.00,
        2 => (x * x + z * z).sqrt() < 0.20,
        3 => x.abs() < 0.10 || z.abs() < 0.10,
        4 => (x - z).abs() < 0.12,
        _ => x > 0.0 && z > -0.05,
    };
    if hit {
        out = if (k / 6) & 1 == 0 {
            mul3(out, 0.62)
        } else {
            mix3(out, [1.0, 0.97, 0.90], 0.38)
        };
    }
    let px = ((k.wrapping_mul(13) % 5) as f32 / 4.0) * 0.50 - 0.25;
    let pz = ((k.wrapping_mul(29) % 5) as f32 / 4.0) * 0.50 - 0.25;
    if (x - px).abs() < 0.11 && (z - pz).abs() < 0.11 {
        out = mix3(out, [0.10, 0.08, 0.08], 0.45);
    }
    out
}

fn side_identity(c: [f32; 3], x: f32, y: f32, z: f32, id: u8) -> [f32; 3] {
    let stripe = (((x + z) * (6.0 + (id % 5) as f32) + y * 3.0).sin() * 0.5 + 0.5) * 0.16;
    let mut out = mul3(c, 0.90 + stripe);
    if ((y * (5.0 + (id % 3) as f32)).fract() - 0.5).abs() > 0.42 {
        out = mul3(out, 0.78);
    }
    out
}

fn earth_grain(mut c: [f32; 3], x: f32, y: f32, z: f32, id: u8, top: bool, n2: f32) -> [f32; 3] {
    match id {
        materials::id::STONE | materials::id::COBBLE => {
            let crack = ((x * 19.0 + z * 13.0).sin() * (z * 17.0).cos()).abs();
            if crack > 0.70 {
                c = mul3(c, 0.52);
            }
            if id == materials::id::COBBLE {
                let cell = ((x * 8.0).floor() + (z * 8.0).floor()) as i32;
                c = mul3(c, 0.86 + 0.18 * hash3(cell as f32, 1.0, 2.0));
            }
        }
        materials::id::LOAM
        | materials::id::PACKED_EARTH
        | materials::id::FARMLAND
        | materials::id::CLAY => {
            c[0] *= 0.92 + 0.12 * n2;
            if id == materials::id::FARMLAND && top {
                let furrow = ((z * 10.0).sin() * 0.5 + 0.5) * 0.42;
                c = mul3(c, 0.55 - furrow * 0.2);
                c = mix3(c, [0.32, 0.22, 0.14], 0.28);
            }
            if id == materials::id::CLAY {
                let swirl = value_noise(x * 7.0, y * 4.0, z * 7.0);
                c = mul3(c, 0.78 + 0.40 * swirl);
            }
            if id == materials::id::LOAM {
                c = mul3(c, 0.86 + 0.22 * n2);
            }
            if id == materials::id::PACKED_EARTH {
                let grit = hash3(x * 24.0, y * 8.0, z * 24.0);
                c = mul3(c, 0.80 + 0.28 * grit);
            }
        }
        materials::id::TURF | materials::id::HEATHER => {
            if top {
                c[1] = (c[1] + 0.06 * n2).min(1.0);
                let blade = hash3(x * 40.0, 0.2, z * 40.0);
                if blade > 0.78 {
                    c = mix3(c, [0.32, 0.62, 0.22], 0.45);
                }
                if id == materials::id::HEATHER && hash3(x * 28.0, 1.0, z * 28.0) > 0.82 {
                    c = mix3(c, [0.72, 0.42, 0.78], 0.55);
                }
            } else {
                c = mix3(c, [0.42, 0.30, 0.20], 0.25);
            }
        }
        materials::id::SAND | materials::id::SANDSTONE => {
            let ripple = ((x * 16.0 + z * 4.0).sin() * 0.5 + 0.5) * 0.10;
            c = mul3(c, 0.94 + ripple);
        }
        materials::id::SNOW => {
            let spark = hash3(x * 40.0, y * 16.0, z * 40.0);
            if spark > 0.88 {
                c = mul3(c, 1.16);
            }
            c = mix3(c, [0.82, 0.90, 1.0], 0.12);
        }
        materials::id::SALT_BLOCK | materials::id::CLOUDSTUFF | materials::id::SHIMMER_CLOUD => {
            let spark = hash3(x * 50.0, y * 20.0, z * 50.0);
            if spark > 0.90 {
                c = mul3(c, 1.18);
            }
            if id == materials::id::SALT_BLOCK {
                let crystal = ((x * 8.0).sin() * (z * 8.0).cos()).abs();
                c = mul3(c, 0.70 + 0.40 * crystal);
                c = mix3(c, [0.92, 0.92, 0.86], 0.15);
            }
            if id == materials::id::SHIMMER_CLOUD {
                c = mix3(c, [0.70, 0.82, 1.0], 0.22);
            }
            if id == materials::id::CLOUDSTUFF || id == materials::id::SHIMMER_CLOUD {
                c = mix3(c, [0.86, 0.90, 1.0], 0.18 + 0.12 * n2);
            }
        }
        materials::id::CHALK | materials::id::PALE_STONE | materials::id::IVORY_PLASTER => {
            if id == materials::id::CHALK {
                c = mul3(c, 0.88 + 0.20 * n2);
            }
            if id == materials::id::PALE_STONE {
                let crack = ((x * 15.0 + z * 9.0).sin()).abs();
                if crack > 0.82 {
                    c = mul3(c, 0.70);
                }
            }
            if id == materials::id::IVORY_PLASTER {
                c = mul3(c, 0.94 + 0.08 * n2);
            }
        }
        materials::id::ICE => {
            let crack = ((x * 11.0).sin() + (z * 13.0).cos()).abs();
            if crack > 0.92 {
                c = mix3(c, [0.92, 0.98, 1.0], 0.6);
            }
        }
        materials::id::BASALT | materials::id::CINDER | materials::id::SLATE => {
            let col = ((x * 10.0 + z * 3.0).sin() * 0.5 + 0.5) * 0.12;
            c = mul3(c, 0.90 + col);
        }
        materials::id::MOSSROCK => {
            if hash3(x * 18.0, y * 8.0, z * 18.0) > 0.62 {
                c = mix3(c, [0.34, 0.58, 0.28], 0.55);
            }
        }
        materials::id::STARSTONE | materials::id::COSMIC_STAR => {
            if hash3(x * 30.0, y * 10.0, z * 30.0) > 0.90 {
                c = mix3(c, [0.92, 0.86, 1.0], 0.7);
            }
        }
        materials::id::THATCH => {
            let straw = ((x * 28.0 + z * 6.0).sin() * 0.5 + 0.5) * 0.18;
            c = mul3(c, 0.88 + straw);
        }
        materials::id::SHINGLES => {
            let row = (y * 10.0 + z * 8.0).floor();
            c = mul3(c, 0.86 + 0.14 * ((row as i32 & 1) as f32));
        }
        materials::id::CARVED_STONE => {
            let groove = (x * 8.0).sin().abs() * (z * 8.0).cos().abs();
            if groove > 0.55 {
                c = mul3(c, 0.55);
            }
            c = mix3(c, [0.70, 0.64, 0.52], 0.12);
        }
        materials::id::MOSAIC => {
            let tile = hash_i_col(x, z, id);
            c = mix3(c, tile, 0.45);
        }
        materials::id::WATTLE => {
            let weave = ((x * 18.0).sin() * (z * 18.0).cos()).abs();
            c = mul3(c, 0.84 + 0.2 * weave);
        }
        materials::id::LINEN | materials::id::CRIMSON_CLOTH | materials::id::DUSK_CLOTH => {
            let thread = ((x * 36.0).sin().abs() + (z * 36.0).cos().abs()) * 0.06;
            c = mul3(c, 0.94 + thread);
        }
        materials::id::INK_CHECKER | materials::id::ROSE_CHECKER => {
            let chk = (((x * 8.0).floor() as i32 + (z * 8.0).floor() as i32) & 1) == 0;
            if chk {
                c = mix3(c, [0.94, 0.92, 0.88], 0.55);
            }
        }
        materials::id::ROSE_STRIPE | materials::id::SKY_STRIPE => {
            if ((x * 6.0).floor() as i32) & 1 == 0 {
                c = mul3(c, 1.18);
            } else {
                c = mul3(c, 0.72);
            }
        }
        materials::id::FLUFF_BLOCK => {
            c = mix3(c, [1.0, 0.96, 0.92], 0.2 + 0.2 * n2);
        }
        materials::id::WAYSTONE
        | materials::id::TIDEWELL
        | materials::id::PLINTH
        | materials::id::DORMANT_SPIRE
        | materials::id::AWAKE_SPIRE => {
            let ring = ((x * x + z * z).sqrt() * 18.0).sin().abs();
            if ring > 0.8 {
                c = mix3(c, materials::get(id).top, 0.4);
            }
        }
        materials::id::TINKER_BENCH | materials::id::KILN | materials::id::CHEST => {
            if !top {
                let panel = (x * 8.0).sin().abs();
                c = mul3(c, 0.82 + 0.18 * panel);
            } else if id == materials::id::KILN {
                let mouth = (x * x + z * z).sqrt();
                if mouth < 0.16 {
                    c = [0.18, 0.10, 0.08];
                }
            }
        }
        materials::id::UPDRAFT_BEACON => {
            if !top {
                let flute = ((x * 22.0 + z * 18.0).sin() * 0.5 + 0.5) * 0.16;
                c = mul3(c, 0.78 - flute);
            } else {
                let swirl = ((x * 11.0 + z * 7.0).sin() * 0.5 + 0.5) * 0.12;
                c = add3(c, [0.06 + swirl, 0.10 + swirl, 0.14]);
            }
        }
        _ => {}
    }
    c
}

fn ore_grain(mut c: [f32; 3], x: f32, y: f32, z: f32, id: u8, top: bool) -> [f32; 3] {
    let ore = materials::get(id).top;
    let host = [0.42, 0.40, 0.44];
    c = mix3(host, c, 0.55);
    let fleck = match id {
        materials::id::EMBERITE_ORE => {
            let vein = ((x * 11.0 + z * 7.0).sin() * (y * 9.0 + 0.4).cos()).abs();
            vein > 0.48 || hash3(x * 16.0, y * 12.0, z * 16.0) > 0.78
        }
        materials::id::VERDIGRIS_ORE => {
            hash3((x * 7.0).floor(), (y * 5.0).floor(), (z * 7.0).floor()) > 0.58
        }
        materials::id::SILVERINE_ORE => {
            let spark = hash3(x * 26.0, y * 20.0, z * 26.0);
            spark > 0.74
        }
        _ => {
            let cluster = value_noise(x * 8.0, y * 8.0, z * 8.0);
            cluster > 0.52
        }
    };
    if fleck {
        c = mix3(c, ore, if top { 0.82 } else { 0.70 });
        if id == materials::id::EMBERITE_ORE {
            c = mix3(c, [1.0, 0.86, 0.28], 0.28);
        }
        if id == materials::id::AETHERITE_ORE {
            c = mix3(c, [0.98, 0.62, 0.88], 0.22);
        }
        if id == materials::id::SILVERINE_ORE {
            c = mix3(c, [1.0, 1.0, 1.0], 0.25);
        }
        if id == materials::id::VERDIGRIS_ORE {
            c = mix3(c, [0.72, 0.50, 0.26], 0.18);
        }
    }
    c
}

fn log_grain(mut c: [f32; 3], x: f32, y: f32, z: f32, id: u8, top: bool) -> [f32; 3] {
    if top {
        let r = (x * x + z * z).sqrt();
        let rings = ((r * (10.0 + (id % 5) as f32 * 2.0)).sin() * 0.5 + 0.5) * 0.38;
        c = mul3(c, 0.70 + rings);
        let pith = if r < 0.05 { 0.18 } else { 0.0 };
        c = mul3(c, 1.0 - pith);
    } else {
        let bark = ((x * 18.0 + z * 7.0 + id as f32).sin() * 0.5 + 0.5) * 0.32;
        let ridge = ((y * 10.0).sin() * 0.5 + 0.5) * 0.12;
        c = mul3(c, 0.64 + bark + ridge);
        c = mix3(c, mul3(materials::get(id).side, 0.7), 0.2);
    }
    c
}

fn plank_grain(mut c: [f32; 3], x: f32, y: f32, z: f32, id: u8, top: bool) -> [f32; 3] {
    let boards = if top { z } else { y };
    let seam = ((boards * (3.0 + (id % 4) as f32)).fract() - 0.5).abs();
    if seam > 0.40 {
        c = mul3(c, 0.42);
    }
    if id == materials::id::CEDAR_PLANKS || id == materials::id::CEDAR_PLANKS_SLAB {
        c = mix3(c, [0.72, 0.34, 0.16], 0.35);
    }
    if id == materials::id::DARK_PLANKS || id == materials::id::DARK_PLANKS_SLAB {
        c = mul3(c, 0.58);
        c = mix3(c, [0.22, 0.14, 0.10], 0.25);
    }
    if id == materials::id::PALE_PLANKS || id == materials::id::PALE_PLANKS_SLAB {
        c = mul3(c, 1.12);
    }
    let grain = ((x * 14.0 + id as f32).sin() * 0.5 + 0.5) * 0.16;
    c = mul3(c, 0.86 + grain);
    c
}

fn brick_grain(mut c: [f32; 3], x: f32, y: f32, z: f32, id: u8, top: bool) -> [f32; 3] {
    let (u, v) = if top { (x, z) } else { (x + z, y) };
    let row = (v * 4.5).floor();
    let shift = if (row as i32) & 1 == 0 { 0.0 } else { 0.5 };
    let bx = (u * 4.5 + shift).fract();
    let by = (v * 4.5).fract();
    if bx < 0.12 || by < 0.14 {
        c = mul3(c, 0.55);
    } else {
        c = mul3(c, 0.88 + 0.18 * hash3(row, bx, id as f32));
    }
    if id == materials::id::MOSSY_BRICKS && hash3(x * 16.0, y, z * 16.0) > 0.72 {
        c = mix3(c, [0.36, 0.58, 0.28], 0.5);
    }
    c
}

fn tile_grain(mut c: [f32; 3], x: f32, y: f32, z: f32, id: u8, top: bool) -> [f32; 3] {
    let (u, v) = if top { (x, z) } else { (x + z, y) };
    let gx = (u * 3.5).fract();
    let gy = (v * 3.5).fract();
    if gx < 0.10 || gy < 0.10 {
        c = mul3(c, 0.52);
    }
    let _ = id;
    c
}

fn polished_grain(mut c: [f32; 3], x: f32, y: f32, z: f32, id: u8, top: bool) -> [f32; 3] {
    let sheen = ((x + z) * 6.0 + y * 2.0).sin() * 0.5 + 0.5;
    c = mix3(c, [1.0, 1.0, 1.0], 0.08 + 0.10 * sheen);
    if top {
        let vein = ((x * 5.0 + z * 3.0 + id as f32 * 0.1).sin()).abs();
        if vein > 0.92 {
            c = mul3(c, 0.88);
        }
    }
    c
}

fn patterned_grain(mut c: [f32; 3], x: f32, z: f32, id: u8, top: bool) -> [f32; 3] {
    if !top {
        return c;
    }
    let motif_id = (id.saturating_sub(129)) % 16;
    if motif_hit(x, z, motif_id) {
        c = mul3(c, 1.22);
    } else {
        c = mul3(c, 0.78);
    }
    c
}

fn terrazzo_grain(mut c: [f32; 3], x: f32, y: f32, z: f32, id: u8, _top: bool) -> [f32; 3] {
    let chip = hash3(
        (x * 14.0).floor() + id as f32,
        (y * 6.0).floor(),
        (z * 14.0).floor(),
    );
    if chip > 0.78 {
        c = mul3(c, 1.18);
    } else if chip < 0.18 {
        c = mul3(c, 0.72);
    }
    c
}

fn woven_grain(mut c: [f32; 3], x: f32, y: f32, z: f32, id: u8, top: bool) -> [f32; 3] {
    let dir = (id % 3) as f32;
    let weave = if top {
        ((x * (16.0 + dir * 4.0)).sin() * (z * (16.0 + dir * 3.0)).cos()).abs()
    } else {
        ((x * 14.0).sin() * (y * 18.0).cos()).abs()
    };
    c = mul3(c, 0.82 + 0.22 * weave);
    c
}

fn glass_grain(mut c: [f32; 3], x: f32, y: f32, z: f32, id: u8, top: bool) -> [f32; 3] {
    let freq = 3.0 + (id % 4) as f32;
    let lead = if top {
        (x * freq).fract().abs() < 0.10 || (z * freq).fract().abs() < 0.10
    } else {
        (y * freq).fract().abs() < 0.10
    };
    if lead {
        c = mul3(c, 0.42);
    }
    let motif_id = if id >= 177 { (id - 177) % 16 } else { id % 4 };
    if top && motif_hit(x * 1.4, z * 1.4, motif_id) {
        c = mul3(c, 1.28);
    } else if top {
        c = mul3(c, 0.82);
    }
    c
}

fn lamp_grain(mut c: [f32; 3], x: f32, y: f32, z: f32, id: u8, top: bool) -> [f32; 3] {
    let core = (x * x + z * z).sqrt();
    if top && core < 0.18 {
        c = mix3(c, [1.0, 0.96, 0.82], 0.55);
    }
    if id == materials::id::LUMEN_LAMP {
        c = mix3(c, [1.0, 0.86, 0.42], 0.28);
    }
    let facets = ((x * 10.0 + id as f32).sin() * (z * 10.0).cos()).abs();
    c = mul3(c, 0.88 + 0.16 * facets);
    let _ = y;
    c
}

fn canopy_grain(mut c: [f32; 3], x: f32, y: f32, z: f32, id: u8, top: bool) -> [f32; 3] {
    let leaf = hash3(
        x * (12.0 + (id % 5) as f32),
        y * 8.0,
        z * (12.0 + (id % 7) as f32),
    );
    if leaf > 0.50 {
        c = mul3(c, 1.16);
    } else {
        c = mul3(c, 0.74);
    }
    if top && leaf > 0.86 {
        c = mul3(c, 1.22);
    }
    c
}

fn jelly_grain(mut c: [f32; 3], x: f32, y: f32, z: f32, id: u8) -> [f32; 3] {
    let bubble = hash3(
        (x * 10.0).floor(),
        (y * 8.0).floor(),
        (z * 10.0).floor() + id as f32,
    );
    if bubble > 0.82 {
        c = mix3(c, [1.0, 1.0, 1.0], 0.45);
    }
    c
}

fn metal_grain(mut c: [f32; 3], x: f32, y: f32, z: f32, id: u8, top: bool) -> [f32; 3] {
    let brush = ((if top { x } else { y } * 30.0).sin() * 0.5 + 0.5) * 0.12;
    c = mul3(c, 0.90 + brush);
    if id == materials::id::COPPER {
        c = mix3(c, [0.32, 0.62, 0.52], 0.12 * hash3(x * 8.0, y, z * 8.0));
    }
    if id == materials::id::BRASS {
        c = mix3(c, [1.0, 0.86, 0.40], 0.12);
    }
    c
}

fn motif(c: [f32; 3], x: f32, z: f32, id: u8) -> [f32; 3] {
    // Unique top-face stamp so colour families still differ in 8x8 detail.
    let stamp = (id as u32).wrapping_mul(17) % 11;
    let hit = match stamp {
        0 => (x * x + z * z).sqrt() < 0.08,
        1 => x.abs() < 0.04 && z.abs() < 0.18,
        2 => z.abs() < 0.04 && x.abs() < 0.18,
        3 => (x.abs() + z.abs()) < 0.12,
        4 => (x - 0.12).abs() < 0.05 && (z + 0.10).abs() < 0.05,
        5 => ((x * 9.0).sin() * (z * 9.0).cos()).abs() > 0.92,
        6 => x > 0.10 && z > 0.10,
        7 => x < -0.10 && z < -0.08,
        8 => (x * x + (z - 0.12) * (z - 0.12)).sqrt() < 0.07,
        9 => ((x + z) * 7.0).sin().abs() > 0.9 && x.abs() < 0.2,
        _ => (x * 6.0).floor() as i32 == (z * 6.0).floor() as i32 && x.abs() < 0.16,
    };
    if hit {
        mix3(c, [c[0] * 1.12, c[1] * 1.08, c[2] * 1.04], 0.45)
    } else {
        c
    }
}

fn motif_hit(x: f32, z: f32, motif_id: u8) -> bool {
    match motif_id {
        0 => ((x * 10.0).sin().abs() + (z * 10.0).cos().abs()) > 1.55,
        1 => (x * x + z * z).sqrt() < 0.12,
        2 => (z * 8.0).fract().abs() < 0.18,
        3 => (x.abs() + z.abs()) < 0.14,
        4 => ((x * 7.0).sin() * (z * 7.0).cos()) > 0.55,
        5 => x.abs() < 0.05 || z.abs() < 0.05,
        6 => ((x * x + z * z).sqrt() * 14.0).sin().abs() > 0.7,
        7 => hash3(x * 12.0, 0.0, z * 12.0) > 0.8,
        8 => ((x * 6.0).floor() as i32 + (z * 6.0).floor() as i32) & 1 == 0,
        9 => (z * 9.0 + (x * 4.0).sin()).sin().abs() > 0.65,
        10 => (x * 5.0).sin().abs() > 0.7 && z.abs() < 0.22,
        11 => (x + z).abs() < 0.06 || (x - z).abs() < 0.06,
        12 => {
            let a = (x.atan2(z) * 5.0).sin().abs();
            a > 0.7 && (x * x + z * z).sqrt() < 0.2
        }
        13 => (x * x + z * z).sqrt() > 0.10 && (x * x + z * z).sqrt() < 0.16,
        14 => x.abs() < 0.16 && z.abs() < 0.08 && (x * z) > 0.0,
        _ => hash3((x * 7.0).floor(), 3.0, (z * 7.0).floor()) > 0.7,
    }
}

fn hash_i_col(x: f32, z: f32, id: u8) -> [f32; 3] {
    let h = hash3((x * 8.0).floor(), id as f32, (z * 8.0).floor());
    [0.4 + 0.5 * h, 0.35 + 0.4 * (1.0 - h), 0.45 + 0.4 * h]
}

fn draw_ore_nubs(color: &mut [u8], depth: &mut [f32], y_top: f32, id: u8) {
    let n = 2 + (id % 3) as i32;
    for k in 0..n {
        let ox = -0.16 + k as f32 * 0.14;
        let oz = if k & 1 == 0 { -0.08 } else { 0.10 };
        let tip = [ox, y_top + 0.16 + (k as f32) * 0.03, oz];
        let a = [ox - 0.06, y_top + 0.01, oz - 0.04];
        let b = [ox + 0.06, y_top + 0.01, oz + 0.04];
        fill_face(color, depth, tip, a, b, id, [0.1, 0.7, 0.3], true);
    }
}

fn draw_crystal_cluster(color: &mut [u8], depth: &mut [f32], y_top: f32, id: u8) {
    let tip = [0.0, y_top + 0.36, 0.0];
    let waist_y = y_top + 0.10;
    let rad = 0.15f32;
    let mut waist = [[0.0f32; 3]; 6];
    let corners = hex::corners();
    for i in 0..6 {
        waist[i] = [
            corners[i].0 as f32 * rad,
            waist_y,
            corners[i].1 as f32 * rad,
        ];
    }
    let glow = if id == materials::id::LUMEN_SHARD {
        materials::id::LUMEN_SHARD
    } else {
        materials::id::CRYSTAL
    };
    for i in 0..6 {
        let n = side_n(waist[i], waist[(i + 1) % 6]);
        fill_face(
            color,
            depth,
            tip,
            waist[i],
            waist[(i + 1) % 6],
            glow,
            n,
            false,
        );
        fill_face(
            color,
            depth,
            [0.0, y_top + 0.01, 0.0],
            waist[(i + 1) % 6],
            waist[i],
            glow,
            [-n[0], -0.2, -n[2]],
            false,
        );
    }
}

fn draw_plant_tuft(color: &mut [u8], depth: &mut [f32], y_top: f32, id: u8) {
    let h = 0.28 + (id % 7) as f32 * 0.05;
    let lean = ((id % 5) as f32 - 2.0) * 0.04;
    let tip = [lean, y_top + h, -0.01];
    let a = [-0.12 - (id % 3) as f32 * 0.02, y_top + 0.02, 0.04];
    let b = [0.12 + (id % 4) as f32 * 0.02, y_top + 0.02, 0.06];
    fill_face(color, depth, tip, a, b, id, [0.1, 0.6, 0.4], true);
    let tip2 = [-0.06 + lean, y_top + h * 0.72, 0.10];
    fill_face(
        color,
        depth,
        tip2,
        [-0.14, y_top + 0.02, -0.04],
        [0.08, y_top + 0.02, -0.12],
        id,
        [-0.2, 0.5, 0.3],
        true,
    );
    if id == materials::id::BERRY_BUSH || id == materials::id::BERRY_CROP {
        let berry = [0.10, y_top + h * 0.45, 0.02];
        fill_face(
            color,
            depth,
            berry,
            [0.04, y_top + h * 0.30, 0.06],
            [0.16, y_top + h * 0.30, -0.02],
            materials::id::BLOOM,
            [0.2, 0.5, 0.4],
            true,
        );
    }
    if id == materials::id::REEDS || id == materials::id::SKYWHEAT {
        let tip3 = [0.08, y_top + h * 1.05, 0.04];
        fill_face(
            color,
            depth,
            tip3,
            [0.02, y_top + 0.02, 0.08],
            [0.14, y_top + 0.02, -0.02],
            id,
            [0.3, 0.5, 0.2],
            true,
        );
    }
}

fn draw_lamp_cage(color: &mut [u8], depth: &mut [f32], y_top: f32, id: u8) {
    let tip = [0.0, y_top + 0.20, 0.0];
    let r = 0.12;
    let corners = hex::corners();
    for i in 0..6 {
        let a = [
            corners[i].0 as f32 * r,
            y_top + 0.04,
            corners[i].1 as f32 * r,
        ];
        let b = [
            corners[(i + 1) % 6].0 as f32 * r,
            y_top + 0.04,
            corners[(i + 1) % 6].1 as f32 * r,
        ];
        fill_face(color, depth, tip, a, b, id, side_n(a, b), false);
    }
}

fn draw_banner_cloth(color: &mut [u8], depth: &mut [f32], y_top: f32, id: u8) {
    let cut = (id % 4) as f32;
    let width = 0.28 + (id % 3) as f32 * 0.05;
    let top_l = [-width, y_top + 0.52, 0.10];
    let top_r = [width, y_top + 0.52, 0.10];
    let bot_l = [-width + 0.02, y_top - 0.18 - cut * 0.06, 0.12];
    let bot_r = [width - 0.02, y_top - 0.30 + cut * 0.05, 0.12];
    fill_face(
        color,
        depth,
        top_l,
        top_r,
        bot_r,
        id,
        [0.0, 0.15, 0.95],
        false,
    );
    fill_face(
        color,
        depth,
        top_l,
        bot_r,
        bot_l,
        id,
        [0.0, 0.15, 0.95],
        false,
    );
    let pole_a = [-0.02, y_top - 0.30, 0.0];
    let pole_b = [0.02, y_top + 0.48, 0.0];
    fill_face(
        color,
        depth,
        pole_a,
        pole_b,
        [0.02, y_top - 0.30, 0.0],
        materials::id::PLANKS,
        [0.9, 0.1, 0.2],
        false,
    );
}

fn draw_fixture(color: &mut [u8], depth: &mut [f32], y_top: f32, id: u8) {
    if id == materials::id::DOOR {
        fill_face(
            color,
            depth,
            [-0.16, y_top - 0.28, 0.08],
            [0.16, y_top - 0.28, 0.08],
            [0.16, y_top + 0.36, 0.08],
            id,
            [0.0, 0.1, 1.0],
            false,
        );
        fill_face(
            color,
            depth,
            [-0.16, y_top - 0.28, 0.08],
            [0.16, y_top + 0.36, 0.08],
            [-0.16, y_top + 0.36, 0.08],
            id,
            [0.0, 0.1, 1.0],
            false,
        );
    } else if id == materials::id::LADDER {
        fill_face(
            color,
            depth,
            [-0.14, y_top - 0.30, 0.06],
            [-0.08, y_top - 0.30, 0.06],
            [-0.08, y_top + 0.38, 0.06],
            id,
            [0.0, 0.1, 1.0],
            false,
        );
        fill_face(
            color,
            depth,
            [0.08, y_top - 0.30, 0.06],
            [0.14, y_top - 0.30, 0.06],
            [0.14, y_top + 0.38, 0.06],
            id,
            [0.0, 0.1, 1.0],
            false,
        );
        for k in 0..4 {
            let yy = y_top - 0.18 + k as f32 * 0.14;
            fill_face(
                color,
                depth,
                [-0.12, yy, 0.07],
                [0.12, yy, 0.07],
                [0.12, yy + 0.04, 0.07],
                id,
                [0.0, 0.1, 1.0],
                false,
            );
        }
    } else {
        fill_face(
            color,
            depth,
            [-0.03, y_top - 0.28, 0.04],
            [0.03, y_top - 0.28, 0.04],
            [0.03, y_top + 0.40, 0.04],
            id,
            [0.0, 0.1, 1.0],
            false,
        );
        fill_face(
            color,
            depth,
            [-0.18, y_top + 0.22, 0.05],
            [0.18, y_top + 0.22, 0.05],
            [0.18, y_top + 0.36, 0.05],
            id,
            [0.0, 0.1, 1.0],
            false,
        );
    }
}

fn edge(a: [f32; 3], b: [f32; 3], c: [f32; 3]) -> f32 {
    (c[0] - a[0]) * (b[1] - a[1]) - (c[1] - a[1]) * (b[0] - a[0])
}

fn project_hi(p: [f32; 3]) -> [f32; 3] {
    let yaw = 0.52f32;
    let x1 = p[0] * yaw.cos() + p[2] * yaw.sin();
    let z1 = -p[0] * yaw.sin() + p[2] * yaw.cos();
    let pitch = -0.62f32;
    let y2 = p[1] * pitch.cos() - z1 * pitch.sin();
    let z2 = p[1] * pitch.sin() + z1 * pitch.cos();
    let s = HI as f32 / 64.0;
    [32.0 * s + x1 * 40.0 * s, 34.0 * s - y2 * 38.0 * s, z2]
}

fn side_n(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    let ex = b[0] - a[0];
    let ez = b[2] - a[2];
    let len = (ex * ex + ez * ez).sqrt().max(1e-5);
    let n = [ez / len, 0.0, -ex / len];
    if n[0] * a[0] + n[2] * a[2] < 0.0 {
        [-n[0], 0.0, -n[2]]
    } else {
        n
    }
}

fn is_ore(id: u8) -> bool {
    matches!(
        id,
        materials::id::EMBERITE_ORE
            | materials::id::VERDIGRIS_ORE
            | materials::id::SILVERINE_ORE
            | materials::id::AETHERITE_ORE
    )
}

fn is_log(id: u8) -> bool {
    matches!(
        id,
        materials::id::HEARTWOOD
            | materials::id::CEDAR_HEARTWOOD
            | materials::id::PALE_HEARTWOOD
            | materials::id::DARK_HEARTWOOD
    )
}

fn is_planks(id: u8) -> bool {
    matches!(
        id,
        materials::id::PLANKS
            | materials::id::CEDAR_PLANKS
            | materials::id::PALE_PLANKS
            | materials::id::DARK_PLANKS
            | materials::id::PLANKS_SLAB
            | materials::id::CEDAR_PLANKS_SLAB
            | materials::id::PALE_PLANKS_SLAB
            | materials::id::DARK_PLANKS_SLAB
    )
}

fn is_brick(id: u8) -> bool {
    let n = materials::get(id).name;
    n.contains("Brick")
}

fn is_tile(id: u8) -> bool {
    let n = materials::get(id).name;
    n.contains("Tile") && !n.contains("Patterned")
}

fn is_polished(id: u8) -> bool {
    materials::get(id).name.starts_with("Polished")
}

fn is_patterned(id: u8) -> bool {
    (129..=144).contains(&id)
}

fn is_terrazzo(id: u8) -> bool {
    (145..=160).contains(&id)
}

fn is_woven(id: u8) -> bool {
    (161..=176).contains(&id)
}

fn is_lamp(id: u8) -> bool {
    matches!(
        id,
        materials::id::LANTERN
            | materials::id::LUMEN_LAMP
            | materials::id::EMBER_LAMP
            | materials::id::AETHER_LAMP
            | materials::id::VERDIGRIS_LAMP
            | materials::id::GLOWSTICK
    ) || (193..=208).contains(&id)
}

fn is_canopy(id: u8) -> bool {
    matches!(
        id,
        materials::id::CANOPY
            | materials::id::BLOSSOM_CANOPY
            | materials::id::AUTUMN_CANOPY
            | materials::id::FROST_CANOPY
            | materials::id::VIOLET_CANOPY
            | materials::id::GOLDEN_CANOPY
    )
}

fn is_jelly(id: u8) -> bool {
    (237..=240).contains(&id)
}

fn is_metal_block(id: u8) -> bool {
    matches!(
        id,
        materials::id::PEWTER
            | materials::id::BRASS
            | materials::id::COPPER
            | materials::id::WROUGHT_IRON
    )
}

fn is_crystalish(id: u8) -> bool {
    matches!(
        id,
        materials::id::CRYSTAL | materials::id::LUMEN_SHARD | materials::id::UPDRAFT_BEACON
    )
}

fn is_plant(id: u8) -> bool {
    matches!(
        id,
        materials::id::VINE
            | materials::id::BLOOM
            | materials::id::SPROUT
            | materials::id::GLOWCAP
            | materials::id::PETALS
            | materials::id::BERRY_BUSH
            | materials::id::SKYWHEAT
            | materials::id::SWEETROOT_CROP
            | materials::id::BERRY_CROP
            | materials::id::GRASS
            | materials::id::WILDFLOWER
            | materials::id::MUSHROOM
            | materials::id::SHRUB
            | materials::id::REEDS
    )
}

fn is_cloth(id: u8) -> bool {
    is_banner(id)
        || matches!(
            id,
            materials::id::LINEN
                | materials::id::CRIMSON_CLOTH
                | materials::id::DUSK_CLOTH
                | materials::id::BEDROLL
        )
}

fn is_banner(id: u8) -> bool {
    (209..=224).contains(&id)
}
