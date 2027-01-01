//! Isometric block and item icons for every inventory surface.
//!
//! Each cell is 128×128, rasterised at 2× SSAA, then boxed down with
//! premultiplied averaging. Block cells are hexagonal prisms with procedural
//! terrain grain; item cells are layered drawings. Cells sit in 8 px gutters
//! so atlas mips do not bleed, and mip generation is capped at four levels.

mod blocks;
mod items;
mod paint;

use tidewake_core::materials::{self};

pub use paint::CELL;

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub struct IconVert {
    pub pos: [f32; 2],
    pub uv: [f32; 2],
}

pub fn pipeline(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    format: wgpu::TextureFormat,
) -> (wgpu::RenderPipeline, wgpu::BindGroup, wgpu::Texture) {
    let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("icons"),
        source: wgpu::ShaderSource::Wgsl(ICON_SHADER.into()),
    });
    let pixels = rgba();
    let mips = mip_count(ATLAS_W, ATLAS_H);
    let tex = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("icon-atlas"),
        size: wgpu::Extent3d {
            width: ATLAS_W,
            height: ATLAS_H,
            depth_or_array_layers: 1,
        },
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
            wgpu::ImageCopyTexture {
                texture: &tex,
                mip_level: mip,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            &level,
            wgpu::ImageDataLayout {
                offset: 0,
                bytes_per_row: Some(w * 4),
                rows_per_image: Some(h),
            },
            wgpu::Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
        );
        if mip + 1 == mips {
            break;
        }
        level = paint::downsample_rgba(&level, w, h);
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
            wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(&view),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::Sampler(&samp),
            },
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
        primitive: wgpu::PrimitiveState {
            topology: wgpu::PrimitiveTopology::TriangleList,
            cull_mode: None,
            ..Default::default()
        },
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
pub const GUTTER: u32 = 8;
pub const STRIDE: u32 = CELL + GUTTER;
/// 24 rows so ids past 351 still have their own cell. Item ids currently end at 334.
pub const ROWS: u32 = 24;
pub const ATLAS_W: u32 = COLS * STRIDE;
pub const ATLAS_H: u32 = ROWS * STRIDE;
const MIP_CAP: u32 = 4;

pub fn rgba() -> Vec<u8> {
    let mut img = vec![0u8; (ATLAS_W * ATLAS_H * 4) as usize];
    let n = materials::N.min(256);
    for id in 1..n {
        let cell = blocks::raster_block(id as u8);
        blit(&mut img, id as u32, &cell);
    }
    let lo = tidewake_core::craft::ITEM_LO as u32;
    let hi = tidewake_core::craft::item_hi() as u32;
    for id in lo..=hi {
        let cell = items::raster_item(id as u16);
        blit(&mut img, id, &cell);
    }
    img
}

pub fn uv_rect(slot: u32) -> [f32; 4] {
    let max_slot = COLS * ROWS - 1;
    let id = slot.min(max_slot);
    let col = id % COLS;
    let row = id / COLS;
    let x0 = col * STRIDE + GUTTER / 2;
    let y0 = row * STRIDE + GUTTER / 2;
    // Inset by half a texel so linear filtering stays inside the cell.
    let u0 = (x0 as f32 + 0.5) / ATLAS_W as f32;
    let v0 = (y0 as f32 + 0.5) / ATLAS_H as f32;
    let u1 = (x0 as f32 + CELL as f32 - 0.5) / ATLAS_W as f32;
    let v1 = (y0 as f32 + CELL as f32 - 0.5) / ATLAS_H as f32;
    [u0, v0, u1, v1]
}

fn blit(img: &mut [u8], id: u32, cell: &[u8]) {
    let col = (id % COLS) * STRIDE + GUTTER / 2;
    let row = (id / COLS) * STRIDE + GUTTER / 2;
    for y in 0..CELL {
        for x in 0..CELL {
            let s = ((y * CELL + x) * 4) as usize;
            let d = (((row + y) * ATLAS_W + col + x) * 4) as usize;
            img[d..d + 4].copy_from_slice(&cell[s..s + 4]);
        }
    }
}

fn mip_count(w: u32, h: u32) -> u32 {
    let full = 32 - w.max(h).leading_zeros();
    full.min(MIP_CAP).max(1)
}

#[cfg(test)]
pub fn icon_ids() -> Vec<u32> {
    let mut ids = Vec::new();
    let n = materials::N.min(256);
    for id in 1..n {
        ids.push(id as u32);
    }
    let lo = tidewake_core::craft::ITEM_LO as u32;
    let hi = tidewake_core::craft::item_hi() as u32;
    for id in lo..=hi {
        ids.push(id);
    }
    ids
}

#[cfg(test)]
pub fn icon_name(id: u32) -> String {
    if id < materials::N as u32 {
        materials::get(id as u8).name.to_string()
    } else {
        tidewake_core::craft::name_of(id as u16)
    }
}

#[cfg(test)]
pub fn cell_rgba(atlas: &[u8], id: u32) -> Vec<u8> {
    let col = (id % COLS) * STRIDE + GUTTER / 2;
    let row = (id / COLS) * STRIDE + GUTTER / 2;
    let mut cell = vec![0u8; (CELL * CELL * 4) as usize];
    for y in 0..CELL {
        for x in 0..CELL {
            let s = (((row + y) * ATLAS_W + col + x) * 4) as usize;
            let d = ((y * CELL + x) * 4) as usize;
            cell[d..d + 4].copy_from_slice(&atlas[s..s + 4]);
        }
    }
    cell
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::icons::paint::{chroma, hue, luma};
    use tidewake_core::materials::id;

    #[test]
    fn turf_icon_is_green_and_glass_is_translucent() {
        let img = rgba();
        assert_eq!(CELL, 128);
        assert_eq!(GUTTER, 8);
        assert_eq!(ATLAS_W, 16 * STRIDE);
        assert_eq!(img.len(), (ATLAS_W * ATLAS_H * 4) as usize);
        let turf = sample(&img, id::TURF as u32);
        assert!(turf.1 > turf.0 && turf.1 > turf.2, "turf icon {turf:?}");
        let glass = cell_alpha(&img, id::GLASS as u32);
        assert!(
            glass.iter().any(|a| *a > 0 && *a < 255),
            "glass should be translucent, alphas {glass:?}"
        );
        assert!(
            cell_has_ink(&img, 316),
            "Skywheat Loaf should have a pixel icon"
        );
        assert!(
            cell_has_ink(&img, 274),
            "a wooden pick should have a pixel icon"
        );
        assert!(
            cell_coverage(&img, id::SNOW as u32) > 800,
            "snow icon needs visible coverage"
        );
        assert!(
            cell_coverage(&img, id::SAND as u32) > 800,
            "sand icon needs visible coverage"
        );
        assert!(
            cell_coverage(&img, 266) > 400,
            "duskberries need visible coverage"
        );
        assert!(
            cell_coverage(&img, id::UPDRAFT_BEACON as u32) > 800,
            "Updraft Beacon needs a filled 128×128 icon"
        );
        assert!(
            cell_cool_pixels(&img, id::UPDRAFT_BEACON as u32) > 80,
            "beacon crystal should show cyan wind-crystal pixels"
        );
        let module = naga::front::wgsl::parse_str(ICON_SHADER).expect("icon shader");
        naga::valid::Validator::new(
            naga::valid::ValidationFlags::all(),
            naga::valid::Capabilities::default(),
        )
        .validate(&module)
        .expect("icon shader valid");
    }

    #[test]
    fn uv_rect_does_not_clamp_ids_past_351() {
        assert_eq!(ROWS, 24);
        assert!(COLS * ROWS > 352);
        let a = uv_rect(351);
        let b = uv_rect(352);
        let c = uv_rect(383);
        assert_ne!(a, b, "id 352 must not clamp onto 351");
        assert_ne!(b, c, "id 383 must have its own cell");
        assert!(b[0] >= 0.0 && b[2] <= 1.0 && b[1] >= 0.0 && b[3] <= 1.0);
        assert!(c[2] <= 1.0 && c[3] <= 1.0);
        let hi = tidewake_core::craft::item_hi() as u32;
        assert!(hi < COLS * ROWS, "atlas rows must cover item_hi {hi}");
        let uv = uv_rect(hi);
        assert!(uv[1] < 1.0 && uv[3] <= 1.0);
    }

    #[test]
    fn every_item_has_a_bespoke_branch() {
        let lo = tidewake_core::craft::ITEM_LO;
        let hi = tidewake_core::craft::item_hi();
        for id in lo..=hi {
            assert!(
                items::has_bespoke(id),
                "item {id} {} is missing a bespoke icon branch",
                tidewake_core::craft::name_of(id)
            );
        }
        assert!(!items::has_bespoke(255));
        assert!(!items::has_bespoke(335));
    }

    #[test]
    fn no_icon_cell_is_empty() {
        let img = rgba();
        for id in icon_ids() {
            let cov = cell_coverage(&img, id);
            assert!(
                cov > 180,
                "icon {id} {} is empty or nearly empty ({cov} px)",
                icon_name(id)
            );
        }
    }

    #[test]
    fn downsample_uses_premultiplied_alpha() {
        // Opaque red next to transparent black must stay red, not fringe dark.
        let mut src = vec![0u8; 2 * 2 * 4];
        src[0] = 255;
        src[3] = 255;
        let dst = paint::downsample_rgba(&src, 2, 2);
        assert_eq!(dst.len(), 4);
        assert!(
            dst[0] > 240,
            "premultiplied downsample kept red, got {dst:?}"
        );
        assert!(
            dst[3] > 50 && dst[3] < 80,
            "alpha averages coverage, got {dst:?}"
        );
    }

    #[test]
    fn every_icon_pair_differs_in_two_channels() {
        let img = rgba();
        let ids = icon_ids();
        let feats: Vec<Feat> = ids.iter().map(|&id| feat(&cell_rgba(&img, id))).collect();
        let mut failures = Vec::new();
        for i in 0..ids.len() {
            for j in (i + 1)..ids.len() {
                let sil = silhouette_differs(&feats[i], &feats[j]);
                let col = colour_family_differs(&feats[i], &feats[j]);
                let det = brightness_detail_differs(&feats[i], &feats[j]);
                let n = sil as u8 + col as u8 + det as u8;
                if n < 2 {
                    failures.push(format!(
                        "{} ({}) vs {} ({}): sil={} col={} det={} iou={:.3} dcol={:.3} dmse={:.4}",
                        ids[i],
                        icon_name(ids[i]),
                        ids[j],
                        icon_name(ids[j]),
                        sil,
                        col,
                        det,
                        silhouette_iou(&feats[i], &feats[j]),
                        colour_delta(&feats[i], &feats[j]),
                        thumb_mse(&feats[i], &feats[j]),
                    ));
                }
            }
        }
        if !failures.is_empty() {
            let shown: Vec<_> = failures.iter().take(40).cloned().collect();
            panic!(
                "{} icon pairs are too similar:\n{}",
                failures.len(),
                shown.join("\n")
            );
        }
    }

    #[test]
    fn dump_atlas_rgba_when_asked() {
        let Some(path) = std::env::var_os("TIDEWAKE_DUMP_ICONS") else {
            return;
        };
        let img = rgba();
        std::fs::write(&path, &img).expect("write icon atlas dump");
        let mut names = String::new();
        for id in icon_ids() {
            names.push_str(&format!("{id}\t{}\n", icon_name(id)));
        }
        let names_path = std::path::Path::new(&path).with_extension("txt");
        std::fs::write(names_path, names).expect("write icon names");
        let meta = format!("{},{},{},{},{}\n", ATLAS_W, ATLAS_H, CELL, STRIDE, GUTTER);
        std::fs::write(std::path::Path::new(&path).with_extension("meta"), meta).ok();
    }

    struct Feat {
        sil: Vec<bool>,
        mean: [f32; 3],
        thumb: Vec<f32>,
        gray16: Vec<f32>,
        luma: f32,
    }

    fn feat(cell: &[u8]) -> Feat {
        let c32 = downsample_cell(cell, 32);
        let mut sil = vec![false; 32 * 32];
        let mut acc = [0.0f32; 3];
        let mut n = 0.0f32;
        for i in 0..32 * 32 {
            let a = c32[i * 4 + 3] as f32 / 255.0;
            sil[i] = a > 0.18;
            // Solid interiors are fully opaque. Translucent glass/water sit lower.
            if a > 0.70 {
                acc[0] += c32[i * 4] as f32 / 255.0;
                acc[1] += c32[i * 4 + 1] as f32 / 255.0;
                acc[2] += c32[i * 4 + 2] as f32 / 255.0;
                n += 1.0;
            }
        }
        if n < 8.0 {
            acc = [0.0; 3];
            n = 0.0;
            for i in 0..32 * 32 {
                let a = c32[i * 4 + 3] as f32 / 255.0;
                if a > 0.40 {
                    acc[0] += c32[i * 4] as f32 / 255.0;
                    acc[1] += c32[i * 4 + 1] as f32 / 255.0;
                    acc[2] += c32[i * 4 + 2] as f32 / 255.0;
                    n += 1.0;
                }
            }
        }
        let mean = if n > 0.0 {
            [acc[0] / n, acc[1] / n, acc[2] / n]
        } else {
            [0.0; 3]
        };
        let g16 = downsample_cell(cell, 16);
        let mut gray16 = vec![0.0f32; 16 * 16];
        for i in 0..16 * 16 {
            let a = g16[i * 4 + 3] as f32 / 255.0;
            let l = luma([
                g16[i * 4] as f32 / 255.0,
                g16[i * 4 + 1] as f32 / 255.0,
                g16[i * 4 + 2] as f32 / 255.0,
            ]);
            gray16[i] = l * a;
        }
        let mut thumb = vec![0.0f32; 8 * 8];
        for y in 0..8 {
            for x in 0..8 {
                let mut s = 0.0;
                for dy in 0..2 {
                    for dx in 0..2 {
                        s += gray16[(y * 2 + dy) * 16 + (x * 2 + dx)];
                    }
                }
                thumb[y * 8 + x] = s / 4.0;
            }
        }
        Feat {
            sil,
            mean,
            thumb,
            gray16,
            luma: luma(mean),
        }
    }

    fn downsample_cell(cell: &[u8], size: u32) -> Vec<u8> {
        let factor = CELL / size;
        paint::downsample_premul(cell, CELL, CELL, factor)
    }

    fn silhouette_iou(a: &Feat, b: &Feat) -> f32 {
        let mut inter = 0u32;
        let mut uni = 0u32;
        for i in 0..a.sil.len() {
            let x = a.sil[i];
            let y = b.sil[i];
            if x || y {
                uni += 1;
            }
            if x && y {
                inter += 1;
            }
        }
        if uni == 0 {
            1.0
        } else {
            inter as f32 / uni as f32
        }
    }

    fn silhouette_differs(a: &Feat, b: &Feat) -> bool {
        silhouette_iou(a, b) < 0.98
    }

    fn colour_family(mean: [f32; 3]) -> i32 {
        if chroma(mean) < 0.07 {
            100 + (luma(mean) * 8.0) as i32
        } else {
            (hue(mean) * 16.0).floor() as i32
        }
    }

    fn colour_delta(a: &Feat, b: &Feat) -> f32 {
        let dr = a.mean[0] - b.mean[0];
        let dg = a.mean[1] - b.mean[1];
        let db = a.mean[2] - b.mean[2];
        (dr * dr + dg * dg + db * db).sqrt()
    }

    fn colour_family_differs(a: &Feat, b: &Feat) -> bool {
        colour_family(a.mean) != colour_family(b.mean) || colour_delta(a, b) > 0.028
    }

    fn thumb_mse(a: &Feat, b: &Feat) -> f32 {
        let mut s = 0.0;
        let mut n = 0.0;
        for i in 0..a.thumb.len() {
            if a.thumb[i] < 0.02 && b.thumb[i] < 0.02 {
                continue;
            }
            let d = a.thumb[i] - b.thumb[i];
            s += d * d;
            n += 1.0;
        }
        if n == 0.0 {
            0.0
        } else {
            s / n
        }
    }

    fn gray_mse(a: &Feat, b: &Feat) -> f32 {
        let mut s = 0.0;
        let mut n = 0.0;
        for i in 0..a.gray16.len() {
            if a.gray16[i] < 0.02 && b.gray16[i] < 0.02 {
                continue;
            }
            let d = a.gray16[i] - b.gray16[i];
            s += d * d;
            n += 1.0;
        }
        if n == 0.0 {
            0.0
        } else {
            s / n
        }
    }

    fn brightness_detail_differs(a: &Feat, b: &Feat) -> bool {
        (a.luma - b.luma).abs() > 0.035 || thumb_mse(a, b) > 0.0012 || gray_mse(a, b) > 0.0010
    }

    fn cell_has_ink(img: &[u8], id: u32) -> bool {
        cell_coverage(img, id) > 10
    }

    fn cell_coverage(img: &[u8], id: u32) -> usize {
        cell_rgba(img, id).chunks(4).filter(|p| p[3] > 10).count()
    }

    fn sample(img: &[u8], id: u32) -> (u8, u8, u8) {
        let cell = cell_rgba(img, id);
        let i = (((CELL / 2) * CELL + CELL / 2) * 4) as usize;
        (cell[i], cell[i + 1], cell[i + 2])
    }

    fn cell_cool_pixels(img: &[u8], id: u32) -> usize {
        cell_rgba(img, id)
            .chunks(4)
            .filter(|p| p[3] > 40 && p[2] as u16 > p[0] as u16 + 8 && p[2] > 140)
            .count()
    }

    fn cell_alpha(img: &[u8], id: u32) -> Vec<u8> {
        cell_rgba(img, id)
            .chunks(4)
            .filter(|p| p[3] > 0)
            .map(|p| p[3])
            .collect()
    }
}
