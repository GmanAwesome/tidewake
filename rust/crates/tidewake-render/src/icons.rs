//! Isometric block icons for the hotbar hook. Style-only: each cell is a shaded
//! hex prism in that material's own colours, not a copied texture.

use tidewake_core::hex;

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
    let tex = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("icon-atlas"),
        size: wgpu::Extent3d { width: ATLAS_W, height: ATLAS_H, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8Unorm,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    queue.write_texture(
        wgpu::ImageCopyTexture { texture: &tex, mip_level: 0, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
        &pixels,
        wgpu::ImageDataLayout { offset: 0, bytes_per_row: Some(ATLAS_W * 4), rows_per_image: Some(ATLAS_H) },
        wgpu::Extent3d { width: ATLAS_W, height: ATLAS_H, depth_or_array_layers: 1 },
    );
    let view = tex.create_view(&Default::default());
    let samp = device.create_sampler(&wgpu::SamplerDescriptor {
        label: Some("icon-atlas"),
        mag_filter: wgpu::FilterMode::Linear,
        min_filter: wgpu::FilterMode::Linear,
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
use tidewake_core::materials::{self, KIND_DECO, KIND_GLASS, KIND_WATER};

pub const COLS: u32 = 16;
/// Wide enough for one row of cells. Item ids continue down the atlas, so it is taller than it is wide.
pub const ATLAS_W: u32 = COLS * CELL;
/// 22 rows: block ids and items through `craft::item_hi` (row 20) with one spare.
pub const ATLAS_H: u32 = 22 * CELL;
pub const CELL: u32 = 64;
/// Non-block items from `craft::ITEM_LO`, each a 64×64 RGBA cell, in id order.
const ITEM_ICONS: &[u8] = include_bytes!("item_icons.bin");

pub fn rgba() -> Vec<u8> {
    let mut img = vec![0u8; (ATLAS_W * ATLAS_H * 4) as usize];
    let n = materials::N.min(256);
    for id in 1..n {
        let cell = raster(id as u8);
        blit(&mut img, id as u32, &cell);
    }
    let lo = tidewake_core::craft::ITEM_LO as u32;
    let hi = tidewake_core::craft::item_hi() as u32;
    let stride = (CELL * CELL * 4) as usize;
    for id in lo..=hi {
        let start = (id as usize - lo as usize) * stride;
        if start + stride <= ITEM_ICONS.len() {
            blit(&mut img, id, &ITEM_ICONS[start..start + stride]);
        }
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

fn raster(id: u8) -> Vec<u8> {
    let m = materials::get(id);
    let mut color = vec![0u8; (CELL * CELL * 4) as usize];
    let mut depth = vec![1.0e6f32; (CELL * CELL) as usize];
    let corners = hex::corners();
    let rad = if m.kind == KIND_DECO { 0.30 } else { 0.50 };
    let y0 = -0.40f32;
    let y1 = 0.42f32;
    let sun = norm([0.40, 0.82, 0.28]);
    let mut top = [[0.0f32; 3]; 6];
    let mut bot = [[0.0f32; 3]; 6];
    for i in 0..6 {
        top[i] = [corners[i].0 as f32 * rad, y1, corners[i].1 as f32 * rad];
        bot[i] = [corners[i].0 as f32 * rad, y0, corners[i].1 as f32 * rad];
    }
    let crown = [0.0, y1, 0.0];
    let top_c = lit(m.top, [0.0, 1.0, 0.0], sun);
    for i in 0..6 {
        fill(&mut color, &mut depth, crown, top[i], top[(i + 1) % 6], top_c);
    }
    for i in 0..6 {
        let a = bot[i];
        let b = bot[(i + 1) % 6];
        let c = top[(i + 1) % 6];
        let d = top[i];
        let n = side_n(a, b);
        let col = lit(m.side, n, sun);
        fill(&mut color, &mut depth, a, d, c, col);
        fill(&mut color, &mut depth, a, c, b, col);
    }
    let alpha = if m.kind == KIND_GLASS || m.kind == KIND_WATER { 170 } else { 255 };
    for px in color.chunks_mut(4) {
        if px[0] | px[1] | px[2] != 0 {
            px[3] = alpha;
        }
    }
    color
}

fn fill(color: &mut [u8], depth: &mut [f32], a: [f32; 3], b: [f32; 3], c: [f32; 3], rgb: [f32; 3]) {
    let pa = project(a);
    let pb = project(b);
    let pc = project(c);
    let minx = pa[0].min(pb[0]).min(pc[0]).floor().max(0.0) as i32;
    let maxx = pa[0].max(pb[0]).max(pc[0]).ceil().min(CELL as f32 - 1.0) as i32;
    let miny = pa[1].min(pb[1]).min(pc[1]).floor().max(0.0) as i32;
    let maxy = pa[1].max(pb[1]).max(pc[1]).ceil().min(CELL as f32 - 1.0) as i32;
    let area = edge(pa, pb, pc);
    if area.abs() < 1e-4 {
        return;
    }
    for y in miny..=maxy {
        for x in minx..=maxx {
            let p = [x as f32 + 0.5, y as f32 + 0.5, 0.0];
            let w0 = edge(pb, pc, p) / area;
            let w1 = edge(pc, pa, p) / area;
            let w2 = edge(pa, pb, p) / area;
            if w0 >= 0.0 && w1 >= 0.0 && w2 >= 0.0 {
                let z = pa[2] * w0 + pb[2] * w1 + pc[2] * w2;
                let i = (y as u32 * CELL + x as u32) as usize;
                if z < depth[i] {
                    depth[i] = z;
                    let o = i * 4;
                    color[o] = (rgb[0].clamp(0.0, 1.0) * 255.0) as u8;
                    color[o + 1] = (rgb[1].clamp(0.0, 1.0) * 255.0) as u8;
                    color[o + 2] = (rgb[2].clamp(0.0, 1.0) * 255.0) as u8;
                }
            }
        }
    }
}

fn edge(a: [f32; 3], b: [f32; 3], c: [f32; 3]) -> f32 {
    (c[0] - a[0]) * (b[1] - a[1]) - (c[1] - a[1]) * (b[0] - a[0])
}

fn project(p: [f32; 3]) -> [f32; 3] {
    let yaw = 0.52f32;
    let x1 = p[0] * yaw.cos() + p[2] * yaw.sin();
    let z1 = -p[0] * yaw.sin() + p[2] * yaw.cos();
    let pitch = -0.62f32;
    let y2 = p[1] * pitch.cos() - z1 * pitch.sin();
    let z2 = p[1] * pitch.sin() + z1 * pitch.cos();
    [32.0 + x1 * 26.0, 36.0 - y2 * 26.0, z2]
}

fn side_n(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    let ex = b[0] - a[0];
    let ez = b[2] - a[2];
    let len = (ex * ex + ez * ez).sqrt().max(1e-5);
    let n = [ez / len, 0.0, -ex / len];
    if n[0] * a[0] + n[2] * a[2] < 0.0 { [-n[0], 0.0, -n[2]] } else { n }
}

fn lit(albedo: [f32; 3], n: [f32; 3], sun: [f32; 3]) -> [f32; 3] {
    let nd = (n[0] * sun[0] + n[1] * sun[1] + n[2] * sun[2]).max(0.0);
    let k = 0.42 + 0.70 * nd;
    [albedo[0] * k, albedo[1] * k, albedo[2] * k]
}

fn norm(v: [f32; 3]) -> [f32; 3] {
    let l = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt().max(1e-5);
    [v[0] / l, v[1] / l, v[2] / l]
}

#[cfg(test)]
mod tests {
    use super::*;
    use tidewake_core::materials::id;

    #[test]
    fn turf_icon_is_green_and_glass_is_translucent() {
        let img = rgba();
        let turf = sample(&img, id::TURF as u32);
        assert!(turf.1 > turf.0 && turf.1 > turf.2, "turf icon {turf:?}");
        let glass = cell_alpha(&img, id::GLASS as u32);
        assert!(glass.iter().any(|a| *a > 0 && *a < 255), "glass should be translucent, alphas {glass:?}");
        assert_eq!(uv_rect(3)[0], 3.0 * 64.0 / ATLAS_W as f32);
        assert!((uv_rect(tidewake_core::craft::item_hi() as u32)[1]) < 1.0);
        assert!(cell_has_ink(&img, 316), "Skywheat Loaf should have a pixel icon");
        assert!(cell_has_ink(&img, 274), "a wooden pick should have a pixel icon");
        let module = naga::front::wgsl::parse_str(ICON_SHADER).expect("icon shader");
        naga::valid::Validator::new(naga::valid::ValidationFlags::all(), naga::valid::Capabilities::default())
            .validate(&module)
            .expect("icon shader valid");
    }

    fn cell_has_ink(img: &[u8], id: u32) -> bool {
        let col0 = (id % 16) * CELL;
        let row0 = (id / 16) * CELL;
        for y in 0..CELL {
            for x in 0..CELL {
                let i = (((row0 + y) * ATLAS_W + col0 + x) * 4) as usize;
                if img.get(i + 3).copied().unwrap_or(0) > 10 {
                    return true;
                }
            }
        }
        false
    }

    fn sample(img: &[u8], id: u32) -> (u8, u8, u8) {
        let col = (id % 16) * CELL + CELL / 2;
        let row = (id / 16) * CELL + CELL / 2;
        let i = ((row * ATLAS_W + col) * 4) as usize;
        (img[i], img[i + 1], img[i + 2])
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
