//! Packed-terrain pipelines. One shader, three passes: solid, alpha-tested
//! foliage, and blended water or glass.

use wgpu::util::DeviceExt;

pub struct PackPipes {
    pub layout: wgpu::BindGroupLayout,
    pub opaque: wgpu::RenderPipeline,
    pub cutout: wgpu::RenderPipeline,
    pub trans: wgpu::RenderPipeline,
    pub lut_view: wgpu::TextureView,
    pub tint_view: wgpu::TextureView,
    _lut: wgpu::Texture,
    _tint: wgpu::Texture,
}

pub fn make(device: &wgpu::Device, queue: &wgpu::Queue, format: wgpu::TextureFormat) -> PackPipes {
    let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("packed-terrain"),
        source: wgpu::ShaderSource::Wgsl(source().into()),
    });
    let (lut, lut_view) = rgba_tex(device, queue, "mat-lut", 256, 2, &tidewake_mesh::material_lut());
    let (tint, tint_view) = rgba_tex(device, queue, "realm-tint", 64, 1, &tidewake_mesh::realm_tints());
    let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("packed"),
        entries: &[
            buf(0, wgpu::ShaderStages::VERTEX | wgpu::ShaderStages::FRAGMENT),
            tex(1, wgpu::ShaderStages::FRAGMENT, true),
            samp(2, wgpu::ShaderStages::FRAGMENT),
            tex(3, wgpu::ShaderStages::FRAGMENT, true),
            samp(4, wgpu::ShaderStages::FRAGMENT),
            tex(5, wgpu::ShaderStages::FRAGMENT, false),
            tex(6, wgpu::ShaderStages::FRAGMENT, false),
            wgpu::BindGroupLayoutEntry {
                binding: 7,
                visibility: wgpu::ShaderStages::VERTEX | wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: true,
                    min_binding_size: std::num::NonZeroU64::new(std::mem::size_of::<crate::SectionUni>() as u64),
                },
                count: None,
            },
        ],
    });
    let pipe_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("packed"),
        bind_group_layouts: &[&layout],
        push_constant_ranges: &[],
    });
    const ATTRS: [wgpu::VertexAttribute; 4] =
        wgpu::vertex_attr_array![0 => Sint16x2, 1 => Sint16x2, 2 => Uint8x4, 3 => Uint16x2];
    let buffers = [wgpu::VertexBufferLayout {
        array_stride: 16,
        step_mode: wgpu::VertexStepMode::Vertex,
        attributes: &ATTRS,
    }];
    let opaque = pipe(device, &shader, &pipe_layout, format, &buffers, false, true, Some(wgpu::Face::Back));
    let cutout = pipe(device, &shader, &pipe_layout, format, &buffers, false, true, None);
    let trans = pipe(device, &shader, &pipe_layout, format, &buffers, true, false, None);
    PackPipes { layout, opaque, cutout, trans, lut_view, tint_view, _lut: lut, _tint: tint }
}

fn buf(binding: u32, visibility: wgpu::ShaderStages) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility,
        ty: wgpu::BindingType::Buffer {
            ty: wgpu::BufferBindingType::Uniform,
            has_dynamic_offset: false,
            min_binding_size: None,
        },
        count: None,
    }
}

fn tex(binding: u32, visibility: wgpu::ShaderStages, filterable: bool) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility,
        ty: wgpu::BindingType::Texture {
            sample_type: wgpu::TextureSampleType::Float { filterable },
            view_dimension: wgpu::TextureViewDimension::D2,
            multisampled: false,
        },
        count: None,
    }
}

fn samp(binding: u32, visibility: wgpu::ShaderStages) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility,
        ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
        count: None,
    }
}

fn pipe(
    device: &wgpu::Device,
    shader: &wgpu::ShaderModule,
    layout: &wgpu::PipelineLayout,
    format: wgpu::TextureFormat,
    buffers: &[wgpu::VertexBufferLayout<'_>],
    blend: bool,
    depth_write: bool,
    cull: Option<wgpu::Face>,
) -> wgpu::RenderPipeline {
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("packed"),
        layout: Some(layout),
        vertex: wgpu::VertexState {
            module: shader,
            entry_point: Some("vs"),
            buffers,
            compilation_options: Default::default(),
        },
        fragment: Some(wgpu::FragmentState {
            module: shader,
            entry_point: Some("fs"),
            targets: &[Some(wgpu::ColorTargetState {
                format,
                blend: blend.then_some(wgpu::BlendState::ALPHA_BLENDING),
                write_mask: wgpu::ColorWrites::ALL,
            })],
            compilation_options: Default::default(),
        }),
        primitive: wgpu::PrimitiveState {
            topology: wgpu::PrimitiveTopology::TriangleList,
            cull_mode: cull,
            front_face: wgpu::FrontFace::Ccw,
            ..Default::default()
        },
        depth_stencil: Some(wgpu::DepthStencilState {
            format: wgpu::TextureFormat::Depth32Float,
            depth_write_enabled: depth_write,
            depth_compare: crate::DEPTH_COMPARE,
            stencil: Default::default(),
            bias: Default::default(),
        }),
        multisample: Default::default(),
        multiview: None,
        cache: None,
    })
}

fn rgba_tex(device: &wgpu::Device, queue: &wgpu::Queue, label: &str, w: u32, h: u32, px: &[u8]) -> (wgpu::Texture, wgpu::TextureView) {
    let tex = device.create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
        size: wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8Unorm,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    queue.write_texture(
        wgpu::ImageCopyTexture { texture: &tex, mip_level: 0, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
        px,
        wgpu::ImageDataLayout { offset: 0, bytes_per_row: Some(w * 4), rows_per_image: Some(h) },
        wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
    );
    let view = tex.create_view(&Default::default());
    (tex, view)
}

/// Vertex and index buffers only. The frame uniform is shared; the section uniform is a dynamic offset.
pub fn geometry(device: &wgpu::Device, verts: &[u8], idx: &[u8]) -> (wgpu::Buffer, wgpu::Buffer) {
    let vbuf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("pack-v"),
        contents: verts,
        usage: wgpu::BufferUsages::VERTEX,
    });
    let ibuf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("pack-i"),
        contents: idx,
        usage: wgpu::BufferUsages::INDEX,
    });
    (vbuf, ibuf)
}

pub fn bind_group(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    frame: &wgpu::Buffer,
    section: &wgpu::Buffer,
    atlas: &wgpu::TextureView,
    atlas_samp: &wgpu::Sampler,
    noise: &wgpu::TextureView,
    noise_samp: &wgpu::Sampler,
    lut: &wgpu::TextureView,
    tint: &wgpu::TextureView,
) -> wgpu::BindGroup {
    let sect_size = std::num::NonZeroU64::new(std::mem::size_of::<crate::SectionUni>() as u64);
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("pack-bind"),
        layout,
        entries: &[
            wgpu::BindGroupEntry { binding: 0, resource: frame.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(atlas) },
            wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::Sampler(atlas_samp) },
            wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::TextureView(noise) },
            wgpu::BindGroupEntry { binding: 4, resource: wgpu::BindingResource::Sampler(noise_samp) },
            wgpu::BindGroupEntry { binding: 5, resource: wgpu::BindingResource::TextureView(lut) },
            wgpu::BindGroupEntry { binding: 6, resource: wgpu::BindingResource::TextureView(tint) },
            wgpu::BindGroupEntry {
                binding: 7,
                resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                    buffer: section,
                    offset: 0,
                    size: sect_size,
                }),
            },
        ],
    })
}

#[cfg(test)]
mod shader_ok {
    #[test]
    fn packed_wgsl_validates() {
        let module = naga::front::wgsl::parse_str(&super::source()).expect("parse");
        let mut validator = naga::valid::Validator::new(
            naga::valid::ValidationFlags::all(),
            naga::valid::Capabilities::default(),
        );
        if let Err(err) = validator.validate(&module) {
            panic!("{err:?}");
        }
    }

    #[test]
    fn cap_uv_reads_the_corner_table_and_water_keeps_world_uv() {
        let src = super::source();
        assert!(src.contains("fn hex_cap_uv(c: u32)"), "caps index the hex UV table");
        assert!(src.contains("uv = hex_cap_uv(i.light.z)"), "cap UV comes from uv_corner");
        assert!(src.contains("let shadows_on = u.stage.x > 0.5;"), "shadows toggle reads the frame flag");
        assert!(src.contains("let sky = select(1.0, f32(i.sky) / 15.0, shadows_on);"), "shadows off lights faces as open sky");
        assert!(!src.contains("hex_uv(world.xz)"), "caps must not cube-round the vertex");
        assert!(
            src.contains("uv = fract(i.world.xz * 0.18 + vec2<f32>(u.sun.w * 0.05, u.sun.w * 0.031))"),
            "water keeps the continuous world-space UV path"
        );
        let corners = tidewake_core::hex::corners();
        for (i, (x, z)) in corners.iter().enumerate() {
            let u = 0.5 + *x as f32 / 1.7320508;
            let v = 0.5 + *z as f32 * 0.5;
            let needle = match i {
                0 => "vec2<f32>(1.0, 0.75)",
                1 => "vec2<f32>(0.5, 1.0)",
                2 => "vec2<f32>(0.0, 0.75)",
                3 => "vec2<f32>(0.0, 0.25)",
                4 => "vec2<f32>(0.5, 0.0)",
                _ => "vec2<f32>(1.0, 0.25)",
            };
            assert!(src.contains(needle), "corner {i} UV {u},{v} missing from shader");
            assert!((u - [1.0, 0.5, 0.0, 0.0, 0.5, 1.0][i]).abs() < 1e-5, "u {u}");
            assert!((v - [0.75, 1.0, 0.75, 0.25, 0.0, 0.25][i]).abs() < 1e-5, "v {v}");
        }
    }
}

pub fn source() -> String {
    SHADER.replace("CANOPY_ID", &format!("{}u", tidewake_core::materials::id::CANOPY))
}

const SHADER: &str = r#"
struct Light { pos_rad: vec4<f32>, color: vec4<f32> }
struct Frame {
    vp: mat4x4<f32>,
    fog: vec4<f32>,
    sun: vec4<f32>,
    cloud: vec4<f32>,
    sun_dir: vec4<f32>,
    amb_top: vec4<f32>,
    amb_bot: vec4<f32>,
    cam: vec4<f32>,
    stage: vec4<f32>,
    lights: array<Light, 32>,
}
struct Sect {
    offset: vec4<f32>,
    draw: vec4<f32>,
}
@group(0) @binding(0) var<uniform> u: Frame;
@group(0) @binding(7) var<uniform> sect: Sect;
@group(0) @binding(1) var atlas: texture_2d<f32>;
@group(0) @binding(2) var atlas_samp: sampler;
@group(0) @binding(3) var noise_tex: texture_2d<f32>;
@group(0) @binding(4) var noise_samp: sampler;
@group(0) @binding(5) var lut: texture_2d<f32>;
@group(0) @binding(6) var tints: texture_2d<f32>;

struct Vin {
    @location(0) pos_xy: vec2<i32>,
    @location(1) pos_z_na: vec2<i32>,
    @location(2) light: vec4<u32>,
    @location(3) mat: vec2<u32>,
}
struct Vout {
    @builtin(position) clip: vec4<f32>,
    @location(0) rel: vec3<f32>,
    @location(1) n: vec3<f32>,
    @location(2) uv: vec2<f32>,
    @location(3) world: vec3<f32>,
    @location(4) @interpolate(flat) mat: u32,
    @location(5) @interpolate(flat) ao: u32,
    @location(6) @interpolate(flat) sky: u32,
    @location(7) @interpolate(flat) emit: u32,
    @location(8) @interpolate(flat) realm: u32,
    @location(9) @interpolate(flat) core: u32,
}

fn face_n(i: u32) -> vec3<f32> {
    switch i {
        case 0u: { return vec3<f32>(1.0, 0.0, 0.0); }
        case 1u: { return vec3<f32>(0.5, 0.0, 0.8660254); }
        case 2u: { return vec3<f32>(-0.5, 0.0, 0.8660254); }
        case 3u: { return vec3<f32>(-1.0, 0.0, 0.0); }
        case 4u: { return vec3<f32>(-0.5, 0.0, -0.8660254); }
        case 5u: { return vec3<f32>(0.5, 0.0, -0.8660254); }
        case 6u: { return vec3<f32>(0.0, 1.0, 0.0); }
        default: { return vec3<f32>(0.0, -1.0, 0.0); }
    }
}

fn corner_uv(c: u32) -> vec2<f32> {
    let uu = select(0.0, 1.0, c == 2u || c == 3u);
    let vv = select(0.0, 1.0, c == 1u || c == 2u);
    return vec2<f32>(uu, vv);
}

// Cap UVs come from the packed corner index, not from cube-rounding the
// vertex. Every hex corner sits where three cells meet, so 1/256 packing
// plus the camera-relative rebuild would otherwise pick a neighbour.
// Table matches tidewake_core::hex::corners() as u = 0.5 + x/√3, v = 0.5 + z/2.
fn hex_cap_uv(c: u32) -> vec2<f32> {
    switch c {
        case 0u: { return vec2<f32>(1.0, 0.75); }
        case 1u: { return vec2<f32>(0.5, 1.0); }
        case 2u: { return vec2<f32>(0.0, 0.75); }
        case 3u: { return vec2<f32>(0.0, 0.25); }
        case 4u: { return vec2<f32>(0.5, 0.0); }
        default: { return vec2<f32>(1.0, 0.25); }
    }
}

fn hash3(p: vec3<f32>) -> f32 {
    return fract(sin(dot(p, vec3<f32>(12.9898, 78.233, 37.719))) * 43758.5453);
}

@vertex
fn vs(i: Vin) -> Vout {
    let local = vec3<f32>(f32(i.pos_xy.x), f32(i.pos_xy.y), f32(i.pos_z_na.x)) / 256.0;
    var p = local + sect.offset.xyz;
    let world = p + u.cam.xyz;
    let mat = i.mat.x & 0xffu;
    let sway = f32(i.light.w) / 255.0;
    if (sway > 0.0) {
        let leaf = mat == 10u || mat >= 247u;
        let h = select(fract(world.y / 0.7 + 0.01), 1.0, leaf);
        let ph = u.sun.w * 1.3 + world.x * 0.35 + world.z * 0.27;
        p.x = p.x + sin(ph) * sway * 0.08 * h;
        p.z = p.z + cos(ph * 0.8) * sway * 0.08 * h;
    }
    let nidx = u32(i.pos_z_na.y) & 0xffu;
    let n = face_n(nidx);
    var uv = corner_uv(i.light.z);
    if (abs(n.y) > 0.5) { uv = hex_cap_uv(i.light.z); }
    var o: Vout;
    o.clip = u.vp * vec4<f32>(p, 1.0);
    o.rel = p;
    o.n = n;
    o.uv = uv;
    o.world = world;
    o.mat = mat;
    o.ao = (u32(i.pos_z_na.y) >> 8u) & 0xffu;
    o.sky = i.light.x;
    o.emit = i.light.y;
    o.realm = i.mat.x >> 8u;
    o.core = i.mat.y;
    return o;
}

fn tone(c: vec3<f32>) -> vec3<f32> {
    return c / (vec3<f32>(1.0) + max(c - vec3<f32>(0.8), vec3<f32>(0.0)) * 0.9);
}

fn fogged(c: vec3<f32>, pos: vec3<f32>) -> vec3<f32> {
    // Radial fog stays tuned for render distance 45. Height haze only thickens
    // when looking down from altitude, so a high horizontal vista stays crisp.
    let dist = length(pos);
    let high = smoothstep(24.0, 72.0, -u.cloud.w);
    let start = mix(sect.offset.w, u.fog.w * 0.58, high);
    let radial = smoothstep(start, u.fog.w, dist);
    let look_down = clamp(-pos.y / max(dist, 0.001), 0.0, 1.0);
    let alt = smoothstep(90.0, 620.0, u.cam.y);
    let drop = max(-pos.y, 0.0);
    let haze = alt * look_down * (1.0 - exp(-drop * 0.0042));
    let f = max(radial, haze * 0.42);
    let h = smoothstep(u.cloud.w + 9.0, u.cloud.w - 1.0, pos.y);
    return mix(mix(c, u.cloud.rgb, h * 0.85), u.fog.rgb, f);
}

fn shade(albedo: vec3<f32>, n: vec3<f32>, pos: vec3<f32>, emit: f32, sky: f32) -> vec3<f32> {
    let sun = normalize(u.sun_dir.xyz);
    let diff = max(dot(n, sun), 0.0);
    let wrap = max(dot(n, sun) * 0.5 + 0.5, 0.0);
    let sun_k = smoothstep(0.5, 1.0, sky);
    var light = mix(u.amb_bot.rgb, u.amb_top.rgb, n.y * 0.5 + 0.5) * 0.9 * (0.18 + 0.82 * sky)
        + u.sun.rgb * (diff * 0.55 * sun_k + wrap * 0.12 * sky);
    let nl = u32(u.stage.y);
    for (var i = 0u; i < 32u; i = i + 1u) {
        if (i >= nl) { break; }
        let lp = u.lights[i].pos_rad;
        let L = lp.xyz - pos;
        let d = length(L);
        let att = clamp(1.0 - d / max(lp.w, 0.001), 0.0, 1.0);
        let nd = max(dot(n, L / max(d, 0.001)), 0.0);
        light = light + u.lights[i].color.rgb * att * att * (0.35 + 0.65 * nd);
    }
    let pulse = 0.85 + 0.15 * sin(u.sun.w * 1.7 + pos.x * 0.3 + pos.z * 0.2);
    return albedo * light + albedo * emit * u.amb_bot.w * pulse;
}

@fragment
fn fs(i: Vout) -> @location(0) vec4<f32> {
    let mat = i.mat;
    let top = textureLoad(lut, vec2<i32>(i32(mat), 0), 0);
    let side = textureLoad(lut, vec2<i32>(i32(mat), 1), 0);
    let flag = u32(side.a * 255.0 + 0.5);
    let realm = min(i.realm, 19u);
    var albedo = select(side.rgb, top.rgb, i.n.y > 0.5);
    if (i.n.y < -0.5) { albedo = side.rgb * 0.75; }
    if (mat == 3u) {
        let turf = textureLoad(tints, vec2<i32>(i32(realm), 0), 0).rgb;
        if (i.n.y > 0.5) { albedo = turf; }
        else if (abs(i.n.y) < 0.5) { albedo = mix(side.rgb, turf * 0.92, i.uv.y); }
    } else if (mat == CANOPY_ID) {
        // Only the base canopy block takes the realm tint. Coloured canopies keep their own palette.
        let canopy = textureLoad(tints, vec2<i32>(20 + i32(realm), 0), 0).rgb;
        albedo = select(canopy * 0.9, canopy, i.n.y > 0.5);
    } else if (mat == 8u) {
        let band = u32(abs(floor(i.world.y / 1.7))) % 5u;
        albedo = textureLoad(tints, vec2<i32>(40 + i32(band), 0), 0).rgb;
    } else if (mat == 25u && i.core == 0u && i.n.y > -0.5) {
        // mesher.py: PETAL_COLORS[(q * 7 + r * 13) % 4] on petal tops and sides.
        // Signed cube-rounded q,r so snow-island cells keep the warm gold pick.
        let rf = i.world.z / 1.5;
        let qf = i.world.x * 0.57735026919 - rf * 0.5;
        var q = round(qf);
        var r = round(rf);
        let s = round(-qf - rf);
        let dq = abs(q - qf);
        let dr = abs(r - rf);
        let ds = abs(s - (-qf - rf));
        if (dq > dr && dq > ds) { q = -r - s; }
        else if (dr > ds) { r = -q - s; }
        var pick_i = (i32(q) * 7 + i32(r) * 13) % 4;
        if (pick_i < 0) { pick_i = pick_i + 4; }
        let pick = u32(pick_i);
        if (pick == 0u) { albedo = vec3<f32>(1.0, 0.96, 0.80); }
        else if (pick == 1u) { albedo = vec3<f32>(1.0, 0.84, 0.40); }
        else if (pick == 2u) { albedo = vec3<f32>(0.70, 0.78, 1.0); }
        else { albedo = vec3<f32>(1.0, 0.70, 0.82); }
    } else if (mat == 123u && i.core == 0u && i.n.y > 0.15) {
        // Snow-island wildflowers keep Python's warm petal read: mix the rose top
        // toward the gold core so outer petals are not a cool pale wash.
        albedo = mix(top.rgb, vec3<f32>(1.0, 0.84, 0.40), 0.42);
    }
    if (i.core == 1u) {
        albedo = vec3<f32>(1.0, 0.90, 0.55);
    }
    if (abs(i.n.y) < 0.5 && mat != 3u) {
        let bot = select(0.80, 0.95, mat == 11u);
        albedo = albedo * mix(bot, 1.0, i.uv.y);
    }
    albedo = albedo * (1.0 - 0.17 * f32(i.ao));
    // Water keeps a continuous world-space surface. Per-cell hash and hex-local
    // atlas UV jumps read as a pale seam where two chunks meet.
    if (mat != 11u) {
        albedo = albedo * (0.94 + 0.10 * hash3(floor(i.world)));
    }
    let drift = textureSample(noise_tex, noise_samp, i.world.xz / 53.0).r;
    let big = select(0.06, 0.16, mat == 3u || flag == 3u);
    albedo = albedo * (1.0 - big * 0.5 + big * drift);
    var uv = i.uv;
    if (mat == 11u) {
        // Animate water in world XZ so neighbouring chunks share the same UV field.
        uv = fract(i.world.xz * 0.18 + vec2<f32>(u.sun.w * 0.05, u.sun.w * 0.031));
    }
    let dist = length(i.rel);
    let fade = (1.0 - smoothstep(40.0, 120.0, dist)) * u.stage.z;
    var emit = f32(i.emit) / 15.0;
    if (fade > 0.0) {
        let sidef = 1.0 - step(0.5, abs(i.n.y));
        let k = f32(mat) * 2.0 + sidef;
        let tile = vec2<f32>(k % 16.0, floor(k / 16.0));
        let uv_t = clamp(uv, vec2<f32>(0.0), vec2<f32>(1.0));
        let sz = vec2<f32>(16.0, 48.0);
        let g = vec2<f32>(62.0 / 64.0) / sz;
        let auv = (tile + (uv_t * 62.0 + 1.0) / 64.0) / sz;
        let tg = textureSampleGrad(atlas, atlas_samp, auv, dpdx(uv_t) * g, dpdy(uv_t) * g);
        albedo = albedo * mix(1.0, tg.r * 2.0, fade);
        emit = emit * mix(1.0, tg.g * 2.0, fade);
    }
    let stage = sect.draw.x;
    if (stage > 0.5 && stage < 1.5) {
        if (flag == 4u) {
            let blade = 1.0 - smoothstep(0.15, 0.55, abs(uv.x - 0.5) * 2.0);
            if (blade * smoothstep(0.0, 0.12, uv.y) < 0.35) { discard; }
        }
    }
    let n = normalize(i.n);
    // Sky-span values stay in the mesh so Shadows can come back without a remesh.
    // Off treats every face as open sky: ambient, sun wrap, and N·L stay, overhead darkening goes.
    let shadows_on = u.stage.x > 0.5;
    let sky = select(1.0, f32(i.sky) / 15.0, shadows_on);
    var emit_k = emit;
    if (mat >= 36u && mat <= 39u) {
        emit_k = max(emit, 0.22);
    }
    var c = shade(albedo, n, i.rel, emit_k, sky);
    // Foreground canopy / overhead shade on turf sits deeper than open-sky lighting.
    // Azure Fields (realm 18) shadowed shelves were still ~10-15% brighter than 1.4.6.
    if (shadows_on && mat == 3u && sky < 0.86) {
        let shade_k = select(0.86, 0.76, realm == 18u);
        c = c * mix(shade_k, 1.0, smoothstep(0.18, 0.86, sky));
    }
    var alpha = 1.0;
    if (stage > 1.5) {
        let v = normalize(-i.rel);
        let r = reflect(-v, n);
        let sun = normalize(u.sun_dir.xyz);
        if (flag == 1u) {
            let spec = pow(max(dot(r, sun), 0.0), 60.0);
            c = c + u.sun.rgb * spec * 0.18;
            let fres = pow(1.0 - max(dot(v, n), 0.0), 4.0);
            alpha = mix(0.18, 0.40, fres);
            c = mix(c, u.fog.rgb, fres * 0.12);
        } else {
            let wp = i.world.xz;
            let wave = sin(wp.x * 0.9 + u.sun.w * 1.3) * sin(wp.y * 0.8 - u.sun.w * 1.1);
            let spec = pow(max(dot(r, sun), 0.0), 40.0);
            c = c + u.sun.rgb * spec * 0.6 + vec3<f32>(0.04, 0.06, 0.08) * wave * n.y;
            let fres = pow(1.0 - max(dot(v, n), 0.0), 3.0);
            c = mix(c, u.fog.rgb, fres * 0.35);
            alpha = mix(0.72, 0.95, fres);
        }
    }
    return vec4<f32>(fogged(tone(c), i.rel), alpha);
}
"#;
