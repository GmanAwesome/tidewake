//! Isometric block and item icons for every inventory surface.
//!
//! Each cell is 128×128, rasterised at 2× SSAA, then boxed down. Block cells
//! are hexagonal prisms with procedural terrain grain; item cells are layered
//! drawings. The atlas uploads with mipmaps and linear filtering.

use tidewake_core::hex;
use tidewake_core::materials::{self, KIND_DECO, KIND_GLASS, KIND_WATER};

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub struct IconVert {
    pub pos: [f32; 2],
    pub uv: [f32; 2],
}

pub fn pipeline(device: &wgpu::Device, queue: &wgpu::Queue, format: wgpu::TextureFormat) -> (wgpu::RenderPipeline, wgpu::BindGroup, wgpu::Texture) {
    let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("icons"),
        source: wgpu::ShaderSource::Wgsl(ICON_SHADER.into()),
    });
    let pixels = rgba();
    let mips = mip_count(ATLAS_W, ATLAS_H);
    let tex = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("icon-atlas"),
        size: wgpu::Extent3d { width: ATLAS_W, height: ATLAS_H, depth_or_array_layers: 1 },
        mip_level_count: mips,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8Unorm,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    let mut level = pixels;
    let mut w = ATLAS_W;
    let mut h = ATLAS_H;
    for mip in 0..mips {
        queue.write_texture(
            wgpu::ImageCopyTexture { texture: &tex, mip_level: mip, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
            &level,
            wgpu::ImageDataLayout { offset: 0, bytes_per_row: Some(w * 4), rows_per_image: Some(h) },
            wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
        );
        if mip + 1 == mips {
            break;
        }
        level = downsample_rgba(&level, w, h);
        w = (w / 2).max(1);
        h = (h / 2).max(1);
    }
    let view = tex.create_view(&Default::default());
    let samp = device.create_sampler(&wgpu::SamplerDescriptor {
        label: Some("icon-atlas"),
        mag_filter: wgpu::FilterMode::Linear,
        min_filter: wgpu::FilterMode::Linear,
        mipmap_filter: wgpu::FilterMode::Linear,
        address_mode_u: wgpu::AddressMode::ClampToEdge,
        address_mode_v: wgpu::AddressMode::ClampToEdge,
        ..Default::default()
    });
    let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("icons"),
        entries: &[
            wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Float { filterable: true },
                    view_dimension: wgpu::TextureViewDimension::D2,
                    multisampled: false,
                },
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 1,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                count: None,
            },
        ],
    });
    let bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("icons"),
        layout: &layout,
        entries: &[
            wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&view) },
            wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(&samp) },
        ],
    });
    let pipe_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("icons"),
        bind_group_layouts: &[&layout],
        push_constant_ranges: &[],
    });
    let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("icons"),
        layout: Some(&pipe_layout),
        vertex: wgpu::VertexState {
            module: &shader,
            entry_point: Some("vs"),
            buffers: &[wgpu::VertexBufferLayout {
                array_stride: std::mem::size_of::<IconVert>() as u64,
                step_mode: wgpu::VertexStepMode::Vertex,
                attributes: &wgpu::vertex_attr_array![0 => Float32x2, 1 => Float32x2],
            }],
            compilation_options: Default::default(),
        },
        fragment: Some(wgpu::FragmentState {
            module: &shader,
            entry_point: Some("fs"),
            targets: &[Some(wgpu::ColorTargetState {
                format,
                blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                write_mask: wgpu::ColorWrites::ALL,
            })],
            compilation_options: Default::default(),
        }),
        primitive: wgpu::PrimitiveState { topology: wgpu::PrimitiveTopology::TriangleList, cull_mode: None, ..Default::default() },
        depth_stencil: None,
        multisample: Default::default(),
        multiview: None,
        cache: None,
    });
    let _ = (view, samp);
    (pipeline, bind, tex)
}

const ICON_SHADER: &str = r#"
@group(0) @binding(0) var icon_tex: texture_2d<f32>;
@group(0) @binding(1) var icon_samp: sampler;

struct Vin { @location(0) pos: vec2<f32>, @location(1) uv: vec2<f32> }
struct Vout { @builtin(position) clip: vec4<f32>, @location(0) uv: vec2<f32> }

@vertex
fn vs(i: Vin) -> Vout {
    var o: Vout;
    o.clip = vec4<f32>(i.pos, 0.0, 1.0);
    o.uv = i.uv;
    return o;
}

@fragment
fn fs(i: Vout) -> @location(0) vec4<f32> {
    return textureSample(icon_tex, icon_samp, i.uv);
}
"#;

pub const COLS: u32 = 16;
/// Wide enough for one row of cells. Item ids continue down the atlas, so it is taller than it is wide.
pub const ATLAS_W: u32 = COLS * CELL;
/// 22 rows: block ids and items through `craft::item_hi` (row 20) with one spare.
pub const ATLAS_H: u32 = 22 * CELL;
pub const CELL: u32 = 128;
const SSAA: u32 = 2;
const HI: u32 = CELL * SSAA;

pub fn rgba() -> Vec<u8> {
    let mut img = vec![0u8; (ATLAS_W * ATLAS_H * 4) as usize];
    let n = materials::N.min(256);
    for id in 1..n {
        let cell = raster_block(id as u8);
        blit(&mut img, id as u32, &cell);
    }
    let lo = tidewake_core::craft::ITEM_LO as u32;
    let hi = tidewake_core::craft::item_hi() as u32;
    for id in lo..=hi {
        let cell = raster_item(id as u16);
        blit(&mut img, id, &cell);
    }
    img
}

pub fn uv_rect(slot: u32) -> [f32; 4] {
    let id = slot.min(COLS * (ATLAS_H / CELL) - 1);
    let col = (id % COLS) as f32;
    let row = (id / COLS) as f32;
    let su = CELL as f32 / ATLAS_W as f32;
    let sv = CELL as f32 / ATLAS_H as f32;
    [col * su, row * sv, (col + 1.0) * su, (row + 1.0) * sv]
}

fn blit(img: &mut [u8], id: u32, cell: &[u8]) {
    let col = (id % COLS) * CELL;
    let row = (id / COLS) * CELL;
    for y in 0..CELL {
        for x in 0..CELL {
            let s = ((y * CELL + x) * 4) as usize;
            let d = (((row + y) * ATLAS_W + col + x) * 4) as usize;
            img[d..d + 4].copy_from_slice(&cell[s..s + 4]);
        }
    }
}

fn mip_count(w: u32, h: u32) -> u32 {
    32 - w.max(h).leading_zeros()
}

fn downsample_rgba(src: &[u8], w: u32, h: u32) -> Vec<u8> {
    let nw = (w / 2).max(1);
    let nh = (h / 2).max(1);
    let mut dst = vec![0u8; (nw * nh * 4) as usize];
    for y in 0..nh {
        for x in 0..nw {
            let mut acc = [0u32; 4];
            let mut n = 0u32;
            for dy in 0..2 {
                for dx in 0..2 {
                    let sx = (x * 2 + dx).min(w - 1);
                    let sy = (y * 2 + dy).min(h - 1);
                    let i = ((sy * w + sx) * 4) as usize;
                    for c in 0..4 {
                        acc[c] += src[i + c] as u32;
                    }
                    n += 1;
                }
            }
            let o = ((y * nw + x) * 4) as usize;
            for c in 0..4 {
                dst[o + c] = (acc[c] / n) as u8;
            }
        }
    }
    dst
}

fn raster_block(id: u8) -> Vec<u8> {
    let hi = raster_block_hi(id);
    let mut cell = downsample_ssaa(&hi);
    finish_icon(&mut cell);
    cell
}

fn raster_item(id: u16) -> Vec<u8> {
    let hi = raster_item_hi(id);
    let mut cell = downsample_ssaa(&hi);
    finish_icon(&mut cell);
    cell
}

fn downsample_ssaa(hi: &[u8]) -> Vec<u8> {
    let mut dst = vec![0u8; (CELL * CELL * 4) as usize];
    for y in 0..CELL {
        for x in 0..CELL {
            let mut acc = [0u32; 4];
            for dy in 0..SSAA {
                for dx in 0..SSAA {
                    let i = (((y * SSAA + dy) * HI + (x * SSAA + dx)) * 4) as usize;
                    for c in 0..4 {
                        acc[c] += hi[i + c] as u32;
                    }
                }
            }
            let o = ((y * CELL + x) * 4) as usize;
            let n = SSAA * SSAA;
            for c in 0..4 {
                dst[o + c] = (acc[c] / n) as u8;
            }
        }
    }
    dst
}

fn finish_icon(cell: &mut [u8]) {
    let src = cell.to_vec();
    // Soft drop-shadow, then a 1 px warm dark outline so pale items read on frosted slots.
    for y in 0..CELL as i32 {
        for x in 0..CELL as i32 {
            let i = ((y as u32 * CELL + x as u32) * 4) as usize;
            if src[i + 3] > 12 {
                continue;
            }
            let mut shade = 0u8;
            for (dx, dy, w) in [(1, 2, 70u8), (2, 2, 40), (1, 1, 50), (0, 2, 36)] {
                let sx = x - dx;
                let sy = y - dy;
                if sx >= 0 && sy >= 0 && sx < CELL as i32 && sy < CELL as i32 {
                    let s = ((sy as u32 * CELL + sx as u32) * 4) as usize;
                    if src[s + 3] > 40 {
                        shade = shade.max(w);
                    }
                }
            }
            if shade > 0 {
                cell[i] = 28;
                cell[i + 1] = 18;
                cell[i + 2] = 16;
                cell[i + 3] = shade;
            }
        }
    }
    let shaded = cell.to_vec();
    for y in 0..CELL as i32 {
        for x in 0..CELL as i32 {
            let i = ((y as u32 * CELL + x as u32) * 4) as usize;
            if shaded[i + 3] > 80 {
                continue;
            }
            let mut edge = false;
            for (dx, dy) in [(-1, 0), (1, 0), (0, -1), (0, 1), (-1, -1), (1, -1), (-1, 1), (1, 1)] {
                let sx = x + dx;
                let sy = y + dy;
                if sx >= 0 && sy >= 0 && sx < CELL as i32 && sy < CELL as i32 {
                    let s = ((sy as u32 * CELL + sx as u32) * 4) as usize;
                    if src[s + 3] > 90 {
                        edge = true;
                        break;
                    }
                }
            }
            if edge {
                cell[i] = 42;
                cell[i + 1] = 28;
                cell[i + 2] = 22;
                cell[i + 3] = cell[i + 3].max(210);
            }
        }
    }
}

fn raster_block_hi(id: u8) -> Vec<u8> {
    let m = materials::get(id);
    let mut color = vec![0u8; (HI * HI * 4) as usize];
    let mut depth = vec![1.0e6f32; (HI * HI) as usize];
    let corners = hex::corners();
    let rad = if m.kind == KIND_DECO { 0.30 } else { 0.50 };
    let y0 = -0.40f32;
    let y1 = if m.kind == materials::KIND_SLAB { 0.08 } else { 0.42 };
    let water = m.kind == KIND_WATER;
    let glass = m.kind == KIND_GLASS;
    let y_top = if water { y0 + (y1 - y0) * 0.82 } else { y1 };
    let mut top = [[0.0f32; 3]; 6];
    let mut bot = [[0.0f32; 3]; 6];
    for i in 0..6 {
        top[i] = [corners[i].0 as f32 * rad, y_top, corners[i].1 as f32 * rad];
        bot[i] = [corners[i].0 as f32 * rad, y0, corners[i].1 as f32 * rad];
    }
    let crown = [0.0, y_top, 0.0];
    for i in 0..6 {
        fill_face(&mut color, &mut depth, crown, top[i], top[(i + 1) % 6], id, [0.0, 1.0, 0.0], true);
    }
    if id == materials::id::UPDRAFT_BEACON {
        draw_beacon_crystal(&mut color, &mut depth, y_top);
    }
    if id == materials::id::TURF || id == materials::id::HEATHER {
        // Turf cap overhang: a slightly wider, thinner lip under the top.
        let lip = rad * 1.08;
        let mut over = [[0.0f32; 3]; 6];
        for i in 0..6 {
            over[i] = [corners[i].0 as f32 * lip, y_top - 0.045, corners[i].1 as f32 * lip];
        }
        for i in 0..6 {
            fill_face(&mut color, &mut depth, [0.0, y_top - 0.045, 0.0], over[i], over[(i + 1) % 6], id, [0.0, 1.0, 0.0], true);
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
    let base_a = if glass { 150 } else if water { 176 } else { 255 };
    for px in color.chunks_mut(4) {
        if px[3] == 0 && (px[0] | px[1] | px[2]) != 0 {
            px[3] = base_a;
        } else if px[0] | px[1] | px[2] != 0 {
            px[3] = px[3].max(base_a);
        }
    }
    color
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
                    let mut albedo = if top { m.top } else { m.side };
                    albedo = grain(albedo, wx, wy, wz, id, top);
                    let mut rgb = studio(albedo, n, m.emit);
                    if top {
                        let rim = w0.min(w1).min(w2);
                        if rim < 0.08 {
                            rgb = [
                                (rgb[0] + 0.16).min(1.0),
                                (rgb[1] + 0.14).min(1.0),
                                (rgb[2] + 0.10).min(1.0),
                            ];
                        }
                    }
                    let mut alpha = 255u8;
                    if m.kind == KIND_GLASS || m.kind == KIND_WATER {
                        let fres = (1.0 - n[1].abs() * 0.35).clamp(0.0, 1.0);
                        rgb = [
                            (rgb[0] * 0.82 + 0.18 * fres).min(1.0),
                            (rgb[1] * 0.88 + 0.16 * fres).min(1.0),
                            (rgb[2] * 0.95 + 0.20 * fres).min(1.0),
                        ];
                        alpha = if m.kind == KIND_GLASS { 148 } else { 178 };
                        alpha = (alpha as f32 + fres * 40.0).min(230.0) as u8;
                    }
                    if m.emit > 0.35 {
                        rgb = [
                            (rgb[0] + m.emit * 0.22).min(1.0),
                            (rgb[1] + m.emit * 0.16).min(1.0),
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

fn grain(albedo: [f32; 3], x: f32, y: f32, z: f32, id: u8, top: bool) -> [f32; 3] {
    let n = hash3(x * 18.0, y * 18.0, z * 18.0);
    let n2 = hash3(x * 41.0 + 3.1, y * 37.0, z * 29.0);
    let mut c = [
        albedo[0] * (0.90 + 0.18 * n),
        albedo[1] * (0.90 + 0.18 * n),
        albedo[2] * (0.90 + 0.18 * n),
    ];
    if is_ore(id) {
        let vein = ((x * 9.0 + z * 7.0).sin() * (y * 11.0).cos()).abs();
        if vein > 0.72 {
            let ore = materials::get(id).top;
            c = [
                c[0] * 0.45 + ore[0] * 0.70,
                c[1] * 0.45 + ore[1] * 0.70,
                c[2] * 0.45 + ore[2] * 0.70,
            ];
        }
    }
    if top && (id == materials::id::TURF || id == materials::id::HEATHER) {
        c[1] = (c[1] + 0.04 * n2).min(1.0);
    }
    if is_wood_block(id) {
        let rings = ((x * 14.0).sin() * 0.5 + 0.5) * 0.12;
        c[0] = (c[0] - rings * 0.4).max(0.0);
        c[1] = (c[1] - rings * 0.3).max(0.0);
    }
    if id == materials::id::UPDRAFT_BEACON && !top {
        // Carved stone: vertical flutes and a darker mortar band.
        let flute = ((x * 22.0 + z * 18.0).sin() * 0.5 + 0.5) * 0.16;
        let band = if (y * 9.0).sin().abs() > 0.82 { 0.10 } else { 0.0 };
        c[0] = (c[0] * 0.72 - flute - band).max(0.08);
        c[1] = (c[1] * 0.74 - flute * 0.8 - band).max(0.10);
        c[2] = (c[2] * 0.78 - flute * 0.5 - band * 0.6).max(0.14);
    }
    if id == materials::id::UPDRAFT_BEACON && top {
        let swirl = ((x * 11.0 + z * 7.0 + y * 5.0).sin() * 0.5 + 0.5) * 0.12;
        c[0] = (c[0] + 0.08 + swirl).min(1.0);
        c[1] = (c[1] + 0.12 + swirl).min(1.0);
        c[2] = (c[2] + 0.16).min(1.0);
    }
    c
}

fn draw_beacon_crystal(color: &mut [u8], depth: &mut [f32], y_top: f32) {
    let tip = [0.0, y_top + 0.34, 0.0];
    let waist_y = y_top + 0.10;
    let rad = 0.16f32;
    let mut waist = [[0.0f32; 3]; 6];
    let corners = hex::corners();
    for i in 0..6 {
        waist[i] = [corners[i].0 as f32 * rad, waist_y, corners[i].1 as f32 * rad];
    }
    let glow = materials::id::CRYSTAL;
    for i in 0..6 {
        let n = side_n(waist[i], waist[(i + 1) % 6]);
        fill_face(color, depth, tip, waist[i], waist[(i + 1) % 6], glow, n, false);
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

fn studio(albedo: [f32; 3], n: [f32; 3], emit: f32) -> [f32; 3] {
    let key = norm([0.42, 0.84, 0.28]);
    let fill = norm([-0.55, 0.25, 0.40]);
    let rim = norm([-0.15, 0.35, -0.82]);
    let ndk = (n[0] * key[0] + n[1] * key[1] + n[2] * key[2]).max(0.0);
    let ndf = (n[0] * fill[0] + n[1] * fill[1] + n[2] * fill[2]).max(0.0);
    let ndr = (n[0] * rim[0] + n[1] * rim[1] + n[2] * rim[2]).max(0.0);
    let k = 0.34 + 0.58 * ndk + 0.18 * ndf + 0.22 * ndr + emit * 0.35;
    [albedo[0] * k, albedo[1] * k, albedo[2] * k]
}

fn raster_item_hi(id: u16) -> Vec<u8> {
    let mut img = vec![0u8; (HI * HI * 4) as usize];
    let name = tidewake_core::craft::name_of(id).to_ascii_lowercase();
    let kind = tidewake_core::craft::kind_of(id);
    if kind == "tool" || kind == "hoe" || kind == "rod" {
        draw_tool(&mut img, id, &name);
    } else if kind == "food" {
        draw_food(&mut img, id, &name);
    } else if kind == "seed" {
        draw_seeds(&mut img, id);
    } else if name.ends_with("dye") {
        draw_dye(&mut img, id, &name);
    } else if name.contains("ingot") || name == "emberite" || name == "aetherite" || name == "brick" {
        draw_ingot(&mut img, id, &name);
    } else if name.contains("pail") {
        draw_pail(&mut img, name.contains("water"));
    } else if name == "glimmer" || name.contains("lumen") || name.contains("glow") {
        draw_glow_item(&mut img, id, &name);
    } else {
        draw_material_item(&mut img, id, &name);
    }
    img
}

fn draw_tool(img: &mut [u8], id: u16, name: &str) {
    let metal = tool_metal(name);
    // Wood handle with grain, from lower-left to upper-right.
    stroke(img, 78.0, 196.0, 168.0, 78.0, 16.0, [0.46, 0.30, 0.18, 1.0], true);
    stroke(img, 82.0, 190.0, 164.0, 84.0, 6.0, [0.62, 0.44, 0.26, 1.0], true);
    if name.contains("pick") || name.contains("hoe") {
        fill_poly(img, &[[150.0, 52.0], [214.0, 78.0], [198.0, 108.0], [132.0, 82.0]], metal, true);
        spec_band(img, 150.0, 70.0, 50.0, 10.0);
    } else if name.contains("hatchet") {
        fill_poly(img, &[[148.0, 48.0], [214.0, 70.0], [206.0, 118.0], [142.0, 96.0]], metal, true);
        spec_band(img, 156.0, 68.0, 42.0, 12.0);
    } else if name.contains("spade") {
        fill_poly(img, &[[156.0, 42.0], [206.0, 62.0], [188.0, 118.0], [138.0, 96.0]], metal, true);
        spec_band(img, 154.0, 64.0, 36.0, 14.0);
    } else if name.contains("blade") {
        fill_poly(img, &[[168.0, 36.0], [196.0, 58.0], [150.0, 128.0], [128.0, 108.0]], metal, true);
        spec_band(img, 150.0, 70.0, 28.0, 18.0);
    } else if name.contains("rod") {
        stroke(img, 70.0, 200.0, 190.0, 50.0, 8.0, [0.55, 0.38, 0.22, 1.0], true);
        disc(img, 196.0, 46.0, 8.0, [0.85, 0.85, 0.90, 1.0]);
    } else {
        fill_poly(img, &[[150.0, 56.0], [206.0, 80.0], [188.0, 112.0], [136.0, 88.0]], metal, true);
    }
    let _ = id;
}

fn draw_food(img: &mut [u8], id: u16, name: &str) {
    if name.contains("berr") {
        disc(img, 96.0, 128.0, 28.0, [0.62, 0.18, 0.38, 1.0]);
        disc(img, 132.0, 118.0, 30.0, [0.72, 0.22, 0.42, 1.0]);
        disc(img, 118.0, 150.0, 26.0, [0.54, 0.14, 0.34, 1.0]);
        disc(img, 124.0, 108.0, 8.0, [0.95, 0.70, 0.78, 0.7]);
        disc(img, 128.0, 86.0, 10.0, [0.32, 0.58, 0.28, 1.0]);
    } else if name.contains("loaf") || name.contains("pie") {
        fill_poly(img, &[[64.0, 150.0], [192.0, 150.0], [176.0, 96.0], [80.0, 96.0]], [0.86, 0.64, 0.32, 1.0], false);
        disc(img, 128.0, 108.0, 46.0, [0.92, 0.74, 0.40, 1.0]);
        disc(img, 112.0, 100.0, 10.0, [0.98, 0.90, 0.70, 0.55]);
    } else if name.contains("egg") {
        disc(img, 128.0, 132.0, 40.0, [0.94, 0.90, 0.82, 1.0]);
        disc(img, 118.0, 118.0, 12.0, [1.0, 0.98, 0.94, 0.6]);
    } else if name.contains("stew") {
        disc(img, 128.0, 150.0, 52.0, [0.42, 0.28, 0.20, 1.0]);
        disc(img, 128.0, 138.0, 40.0, [0.38, 0.62, 0.48, 1.0]);
        disc(img, 118.0, 128.0, 8.0, [0.70, 0.95, 0.80, 0.8]);
    } else if name.contains("fish") || name.contains("minnow") || name.contains("fin") || name.contains("perch") || name.contains("eel") || name.contains("koi") || name.contains("skipper") {
        fill_poly(img, &[[58.0, 128.0], [150.0, 96.0], [198.0, 128.0], [150.0, 160.0]], fish_col(name), false);
        fill_poly(img, &[[58.0, 128.0], [36.0, 108.0], [36.0, 148.0]], fish_col(name), false);
        disc(img, 168.0, 120.0, 5.0, [0.12, 0.10, 0.14, 1.0]);
    } else if name.contains("root") {
        fill_poly(img, &[[108.0, 70.0], [150.0, 78.0], [142.0, 196.0], [112.0, 196.0]], [0.86, 0.62, 0.38, 1.0], false);
        disc(img, 128.0, 68.0, 16.0, [0.40, 0.62, 0.28, 1.0]);
    } else {
        disc(img, 128.0, 132.0, 44.0, [0.78, 0.42, 0.32, 1.0]);
        disc(img, 114.0, 118.0, 12.0, [0.95, 0.70, 0.58, 0.5]);
    }
    let _ = id;
}

fn draw_seeds(img: &mut [u8], id: u16) {
    let col = match id {
        313 => [0.78, 0.62, 0.32, 1.0],
        314 => [0.62, 0.22, 0.40, 1.0],
        _ => [0.86, 0.76, 0.38, 1.0],
    };
    for (x, y, r) in [(96.0, 118.0, 10.0), (128.0, 108.0, 11.0), (156.0, 124.0, 9.0), (112.0, 146.0, 10.0), (144.0, 150.0, 9.0)] {
        disc(img, x, y, r, col);
        disc(img, x - 2.0, y - 2.0, r * 0.35, [1.0, 0.95, 0.80, 0.45]);
    }
}

fn draw_dye(img: &mut [u8], id: u16, name: &str) {
    let c = dye_color(id, name);
    disc(img, 128.0, 150.0, 46.0, [c[0] * 0.7, c[1] * 0.7, c[2] * 0.7, 1.0]);
    disc(img, 128.0, 128.0, 50.0, c);
    disc(img, 110.0, 112.0, 14.0, [1.0, 1.0, 1.0, 0.35]);
}

fn draw_ingot(img: &mut [u8], id: u16, name: &str) {
    let c = tool_metal(name);
    fill_poly(img, &[[70.0, 150.0], [186.0, 150.0], [170.0, 108.0], [86.0, 108.0]], c, true);
    fill_poly(img, &[[86.0, 108.0], [170.0, 108.0], [158.0, 86.0], [98.0, 86.0]], [c[0] * 1.1, c[1] * 1.1, c[2] * 1.1, 1.0], true);
    spec_band(img, 96.0, 118.0, 60.0, 8.0);
    let _ = id;
}

fn draw_pail(img: &mut [u8], water: bool) {
    fill_poly(img, &[[84.0, 96.0], [172.0, 96.0], [160.0, 188.0], [96.0, 188.0]], [0.55, 0.58, 0.62, 1.0], true);
    stroke(img, 92.0, 96.0, 164.0, 96.0, 6.0, [0.72, 0.74, 0.78, 1.0], true);
    if water {
        fill_poly(img, &[[96.0, 118.0], [160.0, 118.0], [154.0, 150.0], [102.0, 150.0]], [0.32, 0.58, 0.82, 0.85], false);
    }
}

fn draw_glow_item(img: &mut [u8], id: u16, name: &str) {
    let c = if name.contains("gloom") {
        [0.42, 0.28, 0.55, 1.0]
    } else if name.contains("glimmer") {
        [0.95, 0.86, 0.40, 1.0]
    } else {
        [0.78, 0.62, 1.0, 1.0]
    };
    disc(img, 128.0, 128.0, 70.0, [c[0], c[1], c[2], 0.18]);
    disc(img, 128.0, 128.0, 48.0, [c[0], c[1], c[2], 0.32]);
    fill_poly(img, &[[128.0, 62.0], [168.0, 128.0], [128.0, 194.0], [88.0, 128.0]], c, false);
    disc(img, 118.0, 112.0, 10.0, [1.0, 1.0, 1.0, 0.55]);
    let _ = id;
}

fn draw_material_item(img: &mut [u8], id: u16, name: &str) {
    if name.contains("stick") {
        stroke(img, 86.0, 196.0, 170.0, 60.0, 14.0, [0.62, 0.44, 0.26, 1.0], true);
    } else if name.contains("fluff") || name.contains("plume") {
        disc(img, 128.0, 128.0, 48.0, [0.95, 0.93, 0.90, 1.0]);
        disc(img, 108.0, 118.0, 28.0, [0.98, 0.96, 0.94, 1.0]);
        disc(img, 150.0, 122.0, 26.0, [0.92, 0.90, 0.88, 1.0]);
    } else if name.contains("wheat") {
        stroke(img, 128.0, 200.0, 128.0, 70.0, 8.0, [0.72, 0.62, 0.28, 1.0], true);
        for i in 0..5 {
            let y = 78.0 + i as f32 * 16.0;
            disc(img, 112.0, y, 10.0, [0.90, 0.78, 0.32, 1.0]);
            disc(img, 144.0, y + 6.0, 10.0, [0.86, 0.74, 0.28, 1.0]);
        }
    } else {
        let c = dye_color(id, name);
        disc(img, 128.0, 132.0, 42.0, c);
        disc(img, 114.0, 118.0, 12.0, [1.0, 1.0, 1.0, 0.3]);
    }
}

fn tool_metal(name: &str) -> [f32; 4] {
    if name.contains("aether") {
        [0.78, 0.58, 0.98, 1.0]
    } else if name.contains("silver") {
        [0.86, 0.90, 0.96, 1.0]
    } else if name.contains("verdigris") {
        [0.38, 0.78, 0.68, 1.0]
    } else if name.contains("stone") {
        [0.62, 0.60, 0.56, 1.0]
    } else if name.contains("wood") {
        [0.70, 0.52, 0.32, 1.0]
    } else if name.contains("ember") {
        [0.92, 0.48, 0.28, 1.0]
    } else {
        [0.74, 0.76, 0.80, 1.0]
    }
}

fn dye_color(id: u16, name: &str) -> [f32; 4] {
    const DYES: [[f32; 4]; 16] = [
        [0.95, 0.96, 0.98, 1.0],
        [0.92, 0.90, 0.86, 1.0],
        [0.55, 0.54, 0.52, 1.0],
        [0.18, 0.16, 0.22, 1.0],
        [0.86, 0.42, 0.48, 1.0],
        [0.92, 0.46, 0.22, 1.0],
        [0.92, 0.74, 0.28, 1.0],
        [0.42, 0.70, 0.32, 1.0],
        [0.32, 0.58, 0.36, 1.0],
        [0.28, 0.62, 0.72, 1.0],
        [0.42, 0.70, 0.92, 1.0],
        [0.32, 0.34, 0.72, 1.0],
        [0.58, 0.36, 0.82, 1.0],
        [0.78, 0.42, 0.78, 1.0],
        [0.92, 0.62, 0.70, 1.0],
        [0.52, 0.34, 0.24, 1.0],
    ];
    if (319..=334).contains(&id) {
        DYES[(id - 319) as usize]
    } else if name.contains("snow") {
        DYES[0]
    } else {
        [0.70, 0.62, 0.52, 1.0]
    }
}

fn fish_col(name: &str) -> [f32; 4] {
    if name.contains("roast") {
        [0.78, 0.48, 0.26, 1.0]
    } else if name.contains("glimmer") {
        [0.70, 0.82, 0.95, 1.0]
    } else {
        [0.42, 0.62, 0.78, 1.0]
    }
}

fn disc(img: &mut [u8], cx: f32, cy: f32, r: f32, col: [f32; 4]) {
    let minx = (cx - r - 1.0).floor().max(0.0) as i32;
    let maxx = (cx + r + 1.0).ceil().min(HI as f32 - 1.0) as i32;
    let miny = (cy - r - 1.0).floor().max(0.0) as i32;
    let maxy = (cy + r + 1.0).ceil().min(HI as f32 - 1.0) as i32;
    for y in miny..=maxy {
        for x in minx..=maxx {
            let dx = x as f32 + 0.5 - cx;
            let dy = y as f32 + 0.5 - cy;
            let d = (dx * dx + dy * dy).sqrt();
            if d <= r {
                let edge = ((r - d) / 1.4).clamp(0.0, 1.0);
                put(img, x, y, col, col[3] * edge);
            }
        }
    }
}

fn stroke(img: &mut [u8], x0: f32, y0: f32, x1: f32, y1: f32, w: f32, col: [f32; 4], grainy: bool) {
    let dx = x1 - x0;
    let dy = y1 - y0;
    let len = (dx * dx + dy * dy).sqrt().max(1.0);
    let steps = (len * 1.4) as i32;
    for i in 0..=steps {
        let t = i as f32 / steps as f32;
        let x = x0 + dx * t;
        let y = y0 + dy * t;
        let mut c = col;
        if grainy {
            let n = hash3(x * 0.2, y * 0.2, t * 8.0);
            c[0] *= 0.88 + 0.18 * n;
            c[1] *= 0.88 + 0.18 * n;
            c[2] *= 0.88 + 0.18 * n;
        }
        disc(img, x, y, w * 0.5, c);
    }
}

fn fill_poly(img: &mut [u8], pts: &[[f32; 2]], col: [f32; 4], metal: bool) {
    let mut minx = HI as f32;
    let mut miny = HI as f32;
    let mut maxx = 0.0f32;
    let mut maxy = 0.0f32;
    for p in pts {
        minx = minx.min(p[0]);
        miny = miny.min(p[1]);
        maxx = maxx.max(p[0]);
        maxy = maxy.max(p[1]);
    }
    let x0 = minx.floor().max(0.0) as i32;
    let y0 = miny.floor().max(0.0) as i32;
    let x1 = maxx.ceil().min(HI as f32 - 1.0) as i32;
    let y1 = maxy.ceil().min(HI as f32 - 1.0) as i32;
    for y in y0..=y1 {
        for x in x0..=x1 {
            if inside(pts, x as f32 + 0.5, y as f32 + 0.5) {
                let mut c = col;
                if metal {
                    let spec = ((x as f32 - minx) / (maxx - minx + 1.0) * 0.6 + (1.0 - (y as f32 - miny) / (maxy - miny + 1.0)) * 0.4).clamp(0.0, 1.0);
                    c[0] = (c[0] * (0.72 + 0.40 * spec)).min(1.0);
                    c[1] = (c[1] * (0.72 + 0.40 * spec)).min(1.0);
                    c[2] = (c[2] * (0.72 + 0.40 * spec)).min(1.0);
                }
                put(img, x, y, c, c[3]);
            }
        }
    }
}

fn spec_band(img: &mut [u8], x: f32, y: f32, w: f32, h: f32) {
    for yy in 0..h as i32 {
        for xx in 0..w as i32 {
            let px = (x + xx as f32) as i32;
            let py = (y + yy as f32) as i32;
            if px >= 0 && py >= 0 && px < HI as i32 && py < HI as i32 {
                put(img, px, py, [1.0, 1.0, 1.0, 1.0], 0.28);
            }
        }
    }
}

fn inside(pts: &[[f32; 2]], x: f32, y: f32) -> bool {
    let mut c = false;
    let mut j = pts.len() - 1;
    for i in 0..pts.len() {
        let pi = pts[i];
        let pj = pts[j];
        if ((pi[1] > y) != (pj[1] > y)) && (x < (pj[0] - pi[0]) * (y - pi[1]) / (pj[1] - pi[1] + 1e-6) + pi[0]) {
            c = !c;
        }
        j = i;
    }
    c
}

fn put(img: &mut [u8], x: i32, y: i32, col: [f32; 4], alpha: f32) {
    if x < 0 || y < 0 || x >= HI as i32 || y >= HI as i32 {
        return;
    }
    let i = ((y as u32 * HI + x as u32) * 4) as usize;
    let a = alpha.clamp(0.0, 1.0);
    let da = img[i + 3] as f32 / 255.0;
    let out_a = a + da * (1.0 - a);
    if out_a <= 0.0 {
        return;
    }
    for c in 0..3 {
        let src = col[c].clamp(0.0, 1.0);
        let dst = img[i + c] as f32 / 255.0;
        img[i + c] = (((src * a + dst * da * (1.0 - a)) / out_a) * 255.0) as u8;
    }
    img[i + 3] = (out_a * 255.0) as u8;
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
    [32.0 * s + x1 * 26.0 * s, 36.0 * s - y2 * 26.0 * s, z2]
}

fn side_n(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    let ex = b[0] - a[0];
    let ez = b[2] - a[2];
    let len = (ex * ex + ez * ez).sqrt().max(1e-5);
    let n = [ez / len, 0.0, -ex / len];
    if n[0] * a[0] + n[2] * a[2] < 0.0 { [-n[0], 0.0, -n[2]] } else { n }
}

fn norm(v: [f32; 3]) -> [f32; 3] {
    let l = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt().max(1e-5);
    [v[0] / l, v[1] / l, v[2] / l]
}

fn hash3(x: f32, y: f32, z: f32) -> f32 {
    let n = (x * 127.1 + y * 311.7 + z * 74.7).sin() * 43758.5453;
    n.fract().abs()
}

fn is_ore(id: u8) -> bool {
    matches!(id, materials::id::EMBERITE_ORE | materials::id::VERDIGRIS_ORE | materials::id::SILVERINE_ORE | materials::id::AETHERITE_ORE)
}

fn is_wood_block(id: u8) -> bool {
    matches!(
        id,
        materials::id::HEARTWOOD
            | materials::id::CEDAR_HEARTWOOD
            | materials::id::PALE_HEARTWOOD
            | materials::id::DARK_HEARTWOOD
            | materials::id::PLANKS
            | materials::id::CEDAR_PLANKS
            | materials::id::PALE_PLANKS
            | materials::id::DARK_PLANKS
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use tidewake_core::materials::id;

    #[test]
    fn turf_icon_is_green_and_glass_is_translucent() {
        let img = rgba();
        assert_eq!(CELL, 128);
        assert_eq!(ATLAS_W, 16 * 128);
        assert_eq!(img.len(), (ATLAS_W * ATLAS_H * 4) as usize);
        let turf = sample(&img, id::TURF as u32);
        assert!(turf.1 > turf.0 && turf.1 > turf.2, "turf icon {turf:?}");
        let glass = cell_alpha(&img, id::GLASS as u32);
        assert!(glass.iter().any(|a| *a > 0 && *a < 255), "glass should be translucent, alphas {glass:?}");
        assert_eq!(uv_rect(3)[0], 3.0 * 128.0 / ATLAS_W as f32);
        assert!((uv_rect(tidewake_core::craft::item_hi() as u32)[1]) < 1.0);
        assert!(cell_has_ink(&img, 316), "Skywheat Loaf should have a pixel icon");
        assert!(cell_has_ink(&img, 274), "a wooden pick should have a pixel icon");
        assert!(cell_coverage(&img, id::SNOW as u32) > 800, "snow icon needs visible coverage");
        assert!(cell_coverage(&img, id::SAND as u32) > 800, "sand icon needs visible coverage");
        assert!(cell_coverage(&img, 266) > 400, "duskberries need visible coverage");
        assert!(
            cell_coverage(&img, id::UPDRAFT_BEACON as u32) > 800,
            "Updraft Beacon needs a filled 128×128 icon"
        );
        assert!(
            cell_cool_pixels(&img, id::UPDRAFT_BEACON as u32) > 80,
            "beacon crystal should show cyan wind-crystal pixels"
        );
        let module = naga::front::wgsl::parse_str(ICON_SHADER).expect("icon shader");
        naga::valid::Validator::new(naga::valid::ValidationFlags::all(), naga::valid::Capabilities::default())
            .validate(&module)
            .expect("icon shader valid");
    }

    fn cell_has_ink(img: &[u8], id: u32) -> bool {
        cell_coverage(img, id) > 10
    }

    fn cell_coverage(img: &[u8], id: u32) -> usize {
        let col0 = (id % 16) * CELL;
        let row0 = (id / 16) * CELL;
        let mut n = 0;
        for y in 0..CELL {
            for x in 0..CELL {
                let i = (((row0 + y) * ATLAS_W + col0 + x) * 4) as usize;
                if img.get(i + 3).copied().unwrap_or(0) > 10 {
                    n += 1;
                }
            }
        }
        n
    }

    fn sample(img: &[u8], id: u32) -> (u8, u8, u8) {
        let col = (id % 16) * CELL + CELL / 2;
        let row = (id / 16) * CELL + CELL / 2;
        let i = ((row * ATLAS_W + col) * 4) as usize;
        (img[i], img[i + 1], img[i + 2])
    }

    fn cell_cool_pixels(img: &[u8], id: u32) -> usize {
        let col0 = (id % 16) * CELL;
        let row0 = (id / 16) * CELL;
        let mut n = 0;
        for y in 0..CELL {
            for x in 0..CELL {
                let i = (((row0 + y) * ATLAS_W + col0 + x) * 4) as usize;
                if img[i + 3] > 40 && img[i + 2] as u16 > img[i] as u16 + 8 && img[i + 2] > 140 {
                    n += 1;
                }
            }
        }
        n
    }

    fn cell_alpha(img: &[u8], id: u32) -> Vec<u8> {
        let col0 = (id % 16) * CELL;
        let row0 = (id / 16) * CELL;
        let mut out = Vec::new();
        for y in 0..CELL {
            for x in 0..CELL {
                let i = (((row0 + y) * ATLAS_W + col0 + x) * 4) as usize;
                if img[i + 3] > 0 {
                    out.push(img[i + 3]);
                }
            }
        }
        out
    }
}
