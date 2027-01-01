//! wgpu device, Lighttide clear, and the fogged hex terrain pipeline.
//!
//! `Gpu` is the `RenderWorld`: `upload` upserts a section mesh, `write_sky`
//! sets the atmosphere, and `render` draws one frame.

mod atmo;
mod icons;
mod packed;
mod world;
pub use world::{prepare_cpu, Atmosphere, PrepareSection, PreparedDraw, RenderWorld, SectionKey};

/// Finite reversed-Z perspective for wgpu clip space `[0, 1]`.
/// Near maps to `1.0`, far maps to `0.0`.
pub fn reversed_z_perspective(fov: f32, aspect: f32, near: f32, far: f32) -> glam::Mat4 {
    let f = 1.0 / (fov * 0.5).tan();
    let a = near / (far - near);
    let b = near * far / (far - near);
    glam::Mat4::from_cols(
        glam::Vec4::new(f / aspect, 0.0, 0.0, 0.0),
        glam::Vec4::new(0.0, f, 0.0, 0.0),
        glam::Vec4::new(0.0, 0.0, a, -1.0),
        glam::Vec4::new(0.0, 0.0, b, 0.0),
    )
}

pub const DEPTH_CLEAR: f32 = 0.0;
pub const DEPTH_COMPARE: wgpu::CompareFunction = wgpu::CompareFunction::Greater;

use std::sync::Arc;

use winit::window::Window;

use tidewake_mesh::Vert;
use tidewake_ui::{UiVert, ATLAS};

/// Warm Lighttide clear: horizon pulled a little toward the zenith, as `renderer.py` does.
pub const SKY_CLEAR: wgpu::Color = wgpu::Color {
    r: 0.91,
    g: 0.87,
    b: 0.87,
    a: 1.0,
};

pub const FOG: [f32; 3] = [0.91, 0.87, 0.87];

/// Lighttide through Dusktide. Colours are the `tide.py` keys, not a flat blue.
pub fn tide_colors(time: f32) -> ([f32; 3], [f32; 3], [f32; 3]) {
    let d = atmo::dusk_amount(time);
    let lit = atmo::light(time);
    let zenith = if d < 0.5 {
        mix3([0.46, 0.66, 0.94], [0.36, 0.40, 0.70], d / 0.5)
    } else {
        mix3([0.36, 0.40, 0.70], [0.07, 0.08, 0.22], (d - 0.5) / 0.5)
    };
    let horizon = if d < 0.5 {
        mix3([0.96, 0.89, 0.86], [1.00, 0.66, 0.52], d / 0.5)
    } else {
        mix3([1.00, 0.66, 0.52], [0.38, 0.28, 0.50], (d - 0.5) / 0.5)
    };
    let _ = lit;
    (zenith, horizon, lit.sun_col)
}

fn mix3(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t]
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct SkyUni {
    inv_vp: [[f32; 4]; 4],
    zenith: [f32; 4],
    horizon: [f32; 4],
    sun_dir: [f32; 4],
    sun_col: [f32; 4],
    moon_dir: [f32; 4],
    /// x = time, y = dusk, z = camera altitude in metres.
    misc: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct CloudUni {
    vp: [[f32; 4]; 4],
    /// xy = snap, z = time, w = camera-relative sea height.
    snap: [f32; 4],
    /// xy = camera modulo the noise period, z = fog end, w = dusk.
    cam_mod: [f32; 4],
    sun_col: [f32; 4],
    cloud_col: [f32; 4],
    deep_col: [f32; 4],
    fog_col: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub struct GpuLight {
    pub pos_rad: [f32; 4],
    pub color: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub struct FrameUni {
    pub vp: [[f32; 4]; 4],
    /// xyz = chunk origin minus camera. w = fog start.
    pub offset: [f32; 4],
    /// rgb = fog colour. w = fog end.
    pub fog: [f32; 4],
    /// rgb = sun colour. w unused.
    pub sun: [f32; 4],
    /// rgb = cloud colour used by height fog. w = camera-relative cloud height.
    pub cloud: [f32; 4],
    /// xyz = light direction. w = dusk.
    pub sun_dir: [f32; 4],
    pub amb_top: [f32; 4],
    /// rgb = ambient from below. w = glow.
    pub amb_bot: [f32; 4],
    /// xyz = camera in the world. w unused.
    pub cam: [f32; 4],
    /// x = pass (0 solid, 1 cutout, 2 blended). y = light count. z = detail.
    pub pass: [f32; 4],
    pub lights: [GpuLight; 32],
}

/// Shared packed-terrain uniform. One write per frame, not one per section.
#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub struct PackedFrame {
    pub vp: [[f32; 4]; 4],
    pub fog: [f32; 4],
    pub sun: [f32; 4],
    pub cloud: [f32; 4],
    pub sun_dir: [f32; 4],
    pub amb_top: [f32; 4],
    pub amb_bot: [f32; 4],
    pub cam: [f32; 4],
    /// x = shadows (1 on, 0 off). y = light count, z = texture detail. The pass id lives on `SectionUni`.
    pub stage: [f32; 4],
    pub lights: [GpuLight; 32],
}

/// Per draw. Stored at a dynamic uniform offset (GPU alignment, usually 256).
#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub struct SectionUni {
    /// xyz = section origin minus camera. w = fog start.
    pub offset: [f32; 4],
    /// x = pass (0 solid, 1 cutout, 2 blended).
    pub pass: [f32; 4],
}

pub struct GpuMesh {
    pub vbuf: wgpu::Buffer,
    pub ibuf: wgpu::Buffer,
    pub uni: wgpu::Buffer,
    pub bind: wgpu::BindGroup,
    pub n_idx: u32,
}

/// A packed section pass. No uniform of its own.
pub struct PackedBufs {
    pub vbuf: wgpu::Buffer,
    pub ibuf: wgpu::Buffer,
    pub n_idx: u32,
}

pub struct Gpu {
    surface: wgpu::Surface<'static>,
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
    config: wgpu::SurfaceConfiguration,
    adapter_name: String,
    adapter_backend: String,
    pipeline: wgpu::RenderPipeline,
    layout: wgpu::BindGroupLayout,
    depth: wgpu::TextureView,
    ui_pipeline: wgpu::RenderPipeline,
    ui_bind: wgpu::BindGroup,
    ui_tex: wgpu::Texture,
    sky_pipeline: wgpu::RenderPipeline,
    sky_bind: wgpu::BindGroup,
    sky_buf: wgpu::Buffer,
    cloud_pipeline: wgpu::RenderPipeline,
    cloud_bind: wgpu::BindGroup,
    cloud_buf: wgpu::Buffer,
    cloud_vbuf: wgpu::Buffer,
    cloud_ibuf: wgpu::Buffer,
    cloud_n: u32,
    _noise_view: wgpu::TextureView,
    _noise_sampler: wgpu::Sampler,
    _noise: wgpu::Texture,
    pack: packed::PackPipes,
    pack_bind: wgpu::BindGroup,
    pack_frame: wgpu::Buffer,
    pack_sect: wgpu::Buffer,
    sect_align: u32,
    sect_slots: u32,
    icon_pipeline: wgpu::RenderPipeline,
    icon_bind: wgpu::BindGroup,
    _icon_tex: wgpu::Texture,
    icon_verts: Vec<icons::IconVert>,
    atlas_view: wgpu::TextureView,
    atlas_sampler: wgpu::Sampler,
    _atlas: wgpu::Texture,
    blit_pipeline: wgpu::RenderPipeline,
    blit_layout: wgpu::BindGroupLayout,
    blit_sampler: wgpu::Sampler,
    fx_pipeline: wgpu::RenderPipeline,
}

impl Gpu {
    pub fn new(window: Arc<Window>) -> Result<Self, String> {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
            backends: wgpu::Backends::all(),
            ..Default::default()
        });
        let surface = instance
            .create_surface(window.clone())
            .map_err(|e| format!("create surface: {e}"))?;
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            compatible_surface: Some(&surface),
            force_fallback_adapter: false,
        }))
        .ok_or_else(|| "no graphics adapter".to_string())?;
        let info = adapter.get_info();
        let adapter_name = info.name;
        let adapter_backend = format!("{:?}", info.backend);
        println!("Tidewake GPU adapter: {adapter_name} ({adapter_backend})");
        log::info!("Tidewake GPU adapter: {adapter_name} ({adapter_backend})");
        let (device, queue) = pollster::block_on(adapter.request_device(
            &wgpu::DeviceDescriptor {
                label: Some("tidewake"),
                required_features: wgpu::Features::empty(),
                required_limits: wgpu::Limits::default(),
                memory_hints: wgpu::MemoryHints::Performance,
            },
            None,
        ))
        .map_err(|e| format!("request device: {e}"))?;

        let caps = surface.get_capabilities(&adapter);
        // Python's framebuffer is not sRGB. An *Srgb target would gamma-encode
        // the shader's already-display colors a second time and bleach the world.
        let format = caps
            .formats
            .iter()
            .copied()
            .find(|f| {
                !f.is_srgb()
                    && matches!(
                        f,
                        wgpu::TextureFormat::Bgra8Unorm | wgpu::TextureFormat::Rgba8Unorm
                    )
            })
            .or_else(|| caps.formats.iter().copied().find(|f| !f.is_srgb()))
            .unwrap_or(caps.formats[0]);
        let size = window.inner_size();
        let config = wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            format,
            width: size.width.max(1),
            height: size.height.max(1),
            present_mode: wgpu::PresentMode::AutoVsync,
            alpha_mode: caps.alpha_modes[0],
            view_formats: vec![],
            desired_maximum_frame_latency: 2,
        };
        surface.configure(&device, &config);

        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("terrain"),
            source: wgpu::ShaderSource::Wgsl(SHADER.into()),
        });
        let (atlas, atlas_view, atlas_sampler) = load_atlas(&device, &queue);
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("frame"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX | wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });
        let pipe_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("terrain"),
            bind_group_layouts: &[&layout],
            push_constant_ranges: &[],
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("terrain"),
            layout: Some(&pipe_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs"),
                buffers: &[wgpu::VertexBufferLayout {
                    array_stride: std::mem::size_of::<Vert>() as u64,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3, 2 => Float32x3, 3 => Float32x2, 4 => Float32x2],
                }],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs"),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: None,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: Default::default(),
            }),
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                cull_mode: Some(wgpu::Face::Back),
                front_face: wgpu::FrontFace::Ccw,
                ..Default::default()
            },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: wgpu::TextureFormat::Depth32Float,
                depth_write_enabled: true,
                depth_compare: DEPTH_COMPARE,
                stencil: Default::default(),
                bias: Default::default(),
            }),
            multisample: Default::default(),
            multiview: None,
            cache: None,
        });
        let depth = depth_view(&device, config.width, config.height);
        let (ui_pipeline, ui_bind, ui_tex) = ui_pipeline(&device, format);
        let (sky_pipeline, sky_bind, sky_buf) = sky_pipeline(&device, format);
        let (cloud_pipeline, cloud_bind, cloud_buf, cloud_vbuf, cloud_ibuf, cloud_n, noise) =
            cloud_pipeline(&device, &queue, format);
        let noise_view = noise.create_view(&Default::default());
        let noise_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("noise"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            address_mode_u: wgpu::AddressMode::Repeat,
            address_mode_v: wgpu::AddressMode::Repeat,
            ..Default::default()
        });
        let pack = packed::make(&device, &queue, format);
        let sect_align = device.limits().min_uniform_buffer_offset_alignment.max(256);
        let sect_slots = tidewake_core::stream::section_slot_budget(
            tidewake_core::config::VIEW_DISTANCE_MAX,
            tidewake_core::config::FAR_DISTANCE_MAX,
        );
        let pack_frame = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("pack-frame"),
            size: std::mem::size_of::<PackedFrame>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let pack_sect = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("pack-section"),
            size: sect_align as u64 * sect_slots as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let pack_bind = packed::bind_group(
            &device,
            &pack.layout,
            &pack_frame,
            &pack_sect,
            &atlas_view,
            &atlas_sampler,
            &noise_view,
            &noise_sampler,
            &pack.lut_view,
            &pack.tint_view,
        );
        let (icon_pipeline, icon_bind, icon_tex) = icons::pipeline(&device, &queue, format);
        let (blit_pipeline, blit_layout, blit_sampler) = blit_pipeline(&device, format);
        let fx_pipeline = fx_pipeline(&device, &layout, format);

        Ok(Self {
            surface,
            device,
            queue,
            config,
            adapter_name,
            adapter_backend,
            pipeline,
            layout,
            depth,
            ui_pipeline,
            ui_bind,
            ui_tex,
            sky_pipeline,
            sky_bind,
            sky_buf,
            cloud_pipeline,
            cloud_bind,
            cloud_buf,
            cloud_vbuf,
            cloud_ibuf,
            cloud_n,
            _noise_view: noise_view,
            _noise_sampler: noise_sampler,
            _noise: noise,
            pack,
            pack_bind,
            pack_frame,
            pack_sect,
            sect_align,
            sect_slots,
            icon_pipeline,
            icon_bind,
            _icon_tex: icon_tex,
            icon_verts: Vec::new(),
            atlas_view,
            atlas_sampler,
            _atlas: atlas,
            blit_pipeline,
            blit_layout,
            blit_sampler,
            fx_pipeline,
        })
    }

    pub fn size(&self) -> (u32, u32) {
        (self.config.width, self.config.height)
    }

    pub fn write_sky(&self, zenith: [f32; 3], horizon: [f32; 3], sun: [f32; 3], time: f32) {
        let lit = atmo::light(time);
        self.write_sky_frame([[0.0; 4]; 4], zenith, horizon, sun, time, &lit, 0.0);
    }

    pub(crate) fn write_sky_frame(
        &self,
        inv_vp: [[f32; 4]; 4],
        zenith: [f32; 3],
        horizon: [f32; 3],
        sun: [f32; 3],
        time: f32,
        lit: &atmo::Light,
        cam_y: f32,
    ) {
        let uni = SkyUni {
            inv_vp,
            zenith: [zenith[0], zenith[1], zenith[2], 1.0],
            horizon: [horizon[0], horizon[1], horizon[2], 1.0],
            sun_dir: [lit.sun_dir[0], lit.sun_dir[1], lit.sun_dir[2], 0.0],
            sun_col: [sun[0], sun[1], sun[2], 1.0],
            moon_dir: [lit.moon_dir[0], lit.moon_dir[1], lit.moon_dir[2], 0.0],
            misc: [time, lit.dusk, cam_y, 0.0],
        };
        self.queue.write_buffer(&self.sky_buf, 0, bytemuck::bytes_of(&uni));
    }

    pub(crate) fn write_clouds(&self, vp: [[f32; 4]; 4], cam: [f32; 3], sky: &crate::Atmosphere, lit: &atmo::Light, fog_end: f32) {
        let step = 6.0f32;
        let snap_x = cam[0].rem_euclid(step);
        let snap_z = cam[2].rem_euclid(step);
        let period = 1024.0f32;
        let uni = CloudUni {
            vp,
            snap: [snap_x, snap_z, sky.time % 10000.0, atmo::CLOUD_WORLD_Y - cam[1]],
            cam_mod: [(cam[0] - snap_x).rem_euclid(period), (cam[2] - snap_z).rem_euclid(period), fog_end, lit.dusk],
            sun_col: [lit.sun_col[0], lit.sun_col[1], lit.sun_col[2], atmo::CLOUD_MID_Y - cam[1]],
            cloud_col: [sky.cloud_top[0], sky.cloud_top[1], sky.cloud_top[2], 1.0],
            deep_col: [sky.cloud_deep[0], sky.cloud_deep[1], sky.cloud_deep[2], atmo::CLOUD_HIGH_Y - cam[1]],
            fog_col: {
                let f = atmo::fog_color(sky.horizon, sky.zenith);
                [f[0], f[1], f[2], cam[1]]
            },
        };
        self.queue.write_buffer(&self.cloud_buf, 0, bytemuck::bytes_of(&uni));
    }

    pub fn upload_atlas(&self, pixels: &[u8]) {
        self.queue.write_texture(
            wgpu::ImageCopyTexture {
                texture: &self.ui_tex,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            pixels,
            wgpu::ImageDataLayout {
                offset: 0,
                bytes_per_row: Some(ATLAS),
                rows_per_image: Some(ATLAS),
            },
            wgpu::Extent3d { width: ATLAS, height: ATLAS, depth_or_array_layers: 1 },
        );
    }

    pub fn adapter_name(&self) -> &str {
        &self.adapter_name
    }

    pub fn adapter_backend(&self) -> &str {
        &self.adapter_backend
    }

    pub fn adapter_label(&self) -> String {
        format!("{} ({})", self.adapter_name, self.adapter_backend)
    }

    pub fn aspect(&self) -> f32 {
        self.config.width as f32 / self.config.height.max(1) as f32
    }

    pub fn set_vsync(&mut self, on: bool) {
        let mode = if on { wgpu::PresentMode::AutoVsync } else { wgpu::PresentMode::AutoNoVsync };
        if self.config.present_mode != mode {
            self.config.present_mode = mode;
            self.surface.configure(&self.device, &self.config);
        }
    }

    pub fn resize(&mut self, width: u32, height: u32) {
        if width == 0 || height == 0 {
            return;
        }
        self.config.width = width;
        self.config.height = height;
        self.surface.configure(&self.device, &self.config);
        self.depth = depth_view(&self.device, width, height);
    }

    pub fn upload(&self, verts: &[Vert], idx: &[u32]) -> GpuMesh {
        use wgpu::util::DeviceExt;
        let vbuf = self.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("chunk-v"),
            contents: bytemuck::cast_slice(verts),
            usage: wgpu::BufferUsages::VERTEX,
        });
        let ibuf = self.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("chunk-i"),
            contents: bytemuck::cast_slice(idx),
            usage: wgpu::BufferUsages::INDEX,
        });
        let uni = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("chunk-u"),
            size: std::mem::size_of::<FrameUni>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let bind = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("chunk-bind"),
            layout: &self.layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: uni.as_entire_binding() },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(&self.atlas_view),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::Sampler(&self.atlas_sampler),
                },
            ],
        });
        GpuMesh { vbuf, ibuf, uni, bind, n_idx: idx.len() as u32 }
    }

    /// `None` when the pass has no triangles, so an empty mesh allocates nothing.
    pub fn upload_packed(&self, verts: &[tidewake_mesh::PackVert], idx: &[u32]) -> Option<PackedBufs> {
        if verts.is_empty() || idx.is_empty() {
            return None;
        }
        let (vbuf, ibuf) = packed::geometry(&self.device, bytemuck::cast_slice(verts), bytemuck::cast_slice(idx));
        Some(PackedBufs { vbuf, ibuf, n_idx: idx.len() as u32 })
    }

    pub fn write_packed_frame(&self, frame: &PackedFrame) {
        self.queue.write_buffer(&self.pack_frame, 0, bytemuck::bytes_of(frame));
    }

    pub fn write_packed_section(&self, slot: u32, uni: &SectionUni) {
        let offset = slot as u64 * self.sect_align as u64;
        self.queue.write_buffer(&self.pack_sect, offset, bytemuck::bytes_of(uni));
    }

    /// One upload for every packed section slot written this frame.
    pub fn write_packed_sections(&self, unis: &[SectionUni]) {
        if unis.is_empty() {
            return;
        }
        let align = self.sect_align as usize;
        let mut bytes = vec![0u8; unis.len() * align];
        for (i, uni) in unis.iter().enumerate() {
            let src = bytemuck::bytes_of(uni);
            let at = i * align;
            bytes[at..at + src.len()].copy_from_slice(src);
        }
        self.queue.write_buffer(&self.pack_sect, 0, &bytes);
    }

    pub fn sect_align(&self) -> u32 {
        self.sect_align
    }

    pub fn sect_slots(&self) -> u32 {
        self.sect_slots
    }

    pub fn push_icon(&mut self, slot: u32, x: f32, y: f32, w: f32, h: f32) {
        let sw = self.config.width.max(1) as f32;
        let sh = self.config.height.max(1) as f32;
        let uv = icons::uv_rect(slot);
        let ndc = |px: f32, py: f32| [px / sw * 2.0 - 1.0, 1.0 - py / sh * 2.0];
        let p = [ndc(x, y), ndc(x + w, y), ndc(x + w, y + h), ndc(x, y + h)];
        let uvs = [[uv[0], uv[1]], [uv[2], uv[1]], [uv[2], uv[3]], [uv[0], uv[3]]];
        for i in [0usize, 1, 2, 0, 2, 3] {
            self.icon_verts.push(icons::IconVert { pos: p[i], uv: uvs[i] });
        }
    }

    pub fn write_uni(&self, mesh: &GpuMesh, uni: &FrameUni) {
        self.queue.write_buffer(&mesh.uni, 0, bytemuck::bytes_of(uni));
    }

    pub fn render<'a>(
        &mut self,
        clear: wgpu::Color,
        draws: impl IntoIterator<Item = &'a GpuMesh>,
        ui: &[UiVert],
        front: &[UiVert],
    ) -> Result<(), String> {
        let none: &[PackedDraw] = &[];
        self.render_inner(clear, draws, &[], &[], none, none, none, ui, front, false, false).map(|_| ())
    }

    /// Draw one frame and, when `readback` is set, return tightly packed RGBA8.
    pub fn render_rgba<'a>(
        &mut self,
        clear: wgpu::Color,
        draws: impl IntoIterator<Item = &'a GpuMesh>,
        ui: &[UiVert],
        front: &[UiVert],
    ) -> Result<Vec<u8>, String> {
        let none: &[PackedDraw] = &[];
        self.render_inner(clear, draws, &[], &[], none, none, none, ui, front, true, true)?.ok_or_else(|| "no pixels".into())
    }

    pub(crate) fn render_world<'a>(
        &mut self,
        clear: wgpu::Color,
        entities: impl IntoIterator<Item = &'a GpuMesh>,
        held: &[&'a GpuMesh],
        fx: &[&'a GpuMesh],
        opaque: &[PackedDraw<'a>],
        cutout: &[PackedDraw<'a>],
        trans: &[PackedDraw<'a>],
        ui: &[UiVert],
        front: &[UiVert],
        clouds: bool,
        readback: bool,
    ) -> Result<Option<Vec<u8>>, String> {
        self.render_inner(clear, entities, held, fx, opaque, cutout, trans, ui, front, readback, clouds)
    }

    fn render_inner<'a>(
        &mut self,
        clear: wgpu::Color,
        draws: impl IntoIterator<Item = &'a GpuMesh>,
        held: &[&'a GpuMesh],
        fx: &[&'a GpuMesh],
        opaque: &[PackedDraw<'a>],
        cutout: &[PackedDraw<'a>],
        trans: &[PackedDraw<'a>],
        ui: &[UiVert],
        front: &[UiVert],
        readback: bool,
        clouds: bool,
    ) -> Result<Option<Vec<u8>>, String> {
        let frame = match self.surface.get_current_texture() {
            Ok(frame) => frame,
            Err(wgpu::SurfaceError::Lost | wgpu::SurfaceError::Outdated) => {
                self.surface.configure(&self.device, &self.config);
                return Ok(None);
            }
            Err(wgpu::SurfaceError::Timeout) => return Ok(None),
            Err(wgpu::SurfaceError::OutOfMemory) => return Err("gpu out of memory".into()),
        };
        let shot = if readback {
            Some(self.device.create_texture(&wgpu::TextureDescriptor {
                label: Some("shot"),
                size: wgpu::Extent3d { width: self.config.width, height: self.config.height, depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: self.config.format,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                    | wgpu::TextureUsages::COPY_SRC
                    | wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            }))
        } else {
            None
        };
        let frame_view = frame.texture.create_view(&wgpu::TextureViewDescriptor::default());
        let shot_view = shot.as_ref().map(|t| t.create_view(&wgpu::TextureViewDescriptor::default()));
        let view = shot_view.as_ref().unwrap_or(&frame_view);
        let mut encoder = self.device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("frame"),
        });
        {
            let mut sky = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("sky-dome"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(clear),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
            });
            sky.set_pipeline(&self.sky_pipeline);
            sky.set_bind_group(0, &self.sky_bind, &[]);
            sky.draw(0..3, 0..1);
        }
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("terrain"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Load,
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &self.depth,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(DEPTH_CLEAR),
                        store: wgpu::StoreOp::Store,
                    }),
                    stencil_ops: None,
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
            });
            pass.set_pipeline(&self.pack.opaque);
            draw_packed(&mut pass, &self.pack_bind, self.sect_align, opaque);
            pass.set_pipeline(&self.pack.cutout);
            draw_packed(&mut pass, &self.pack_bind, self.sect_align, cutout);
            pass.set_pipeline(&self.pipeline);
            for mesh in draws {
                if mesh.n_idx == 0 {
                    continue;
                }
                pass.set_bind_group(0, &mesh.bind, &[]);
                pass.set_vertex_buffer(0, mesh.vbuf.slice(..));
                pass.set_index_buffer(mesh.ibuf.slice(..), wgpu::IndexFormat::Uint32);
                pass.draw_indexed(0..mesh.n_idx, 0, 0..1);
            }
        }
        if clouds && self.cloud_n > 0 {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("cloud-sea"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    resolve_target: None,
                    ops: wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &self.depth,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Load,
                        store: wgpu::StoreOp::Store,
                    }),
                    stencil_ops: None,
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
            });
            pass.set_pipeline(&self.cloud_pipeline);
            pass.set_bind_group(0, &self.cloud_bind, &[]);
            pass.set_vertex_buffer(0, self.cloud_vbuf.slice(..));
            pass.set_index_buffer(self.cloud_ibuf.slice(..), wgpu::IndexFormat::Uint32);
            pass.draw_indexed(0..self.cloud_n, 0, 0..1);
        }
        if trans.iter().any(|m| m.mesh.n_idx > 0) {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("translucent"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    resolve_target: None,
                    ops: wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &self.depth,
                    depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store }),
                    stencil_ops: None,
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
            });
            pass.set_pipeline(&self.pack.trans);
            draw_packed(&mut pass, &self.pack_bind, self.sect_align, trans);
        }
        if fx.iter().any(|m| m.n_idx > 0) {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("world-fx"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    resolve_target: None,
                    ops: wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &self.depth,
                    depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store }),
                    stencil_ops: None,
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
            });
            pass.set_pipeline(&self.fx_pipeline);
            for mesh in fx {
                if mesh.n_idx == 0 {
                    continue;
                }
                pass.set_bind_group(0, &mesh.bind, &[]);
                pass.set_vertex_buffer(0, mesh.vbuf.slice(..));
                pass.set_index_buffer(mesh.ibuf.slice(..), wgpu::IndexFormat::Uint32);
                pass.draw_indexed(0..mesh.n_idx, 0, 0..1);
            }
        }
        if held.iter().any(|m| m.n_idx > 0) {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("held-item"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    resolve_target: None,
                    ops: wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &self.depth,
                    depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store }),
                    stencil_ops: None,
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
            });
            pass.set_pipeline(&self.pipeline);
            for mesh in held {
                if mesh.n_idx == 0 {
                    continue;
                }
                pass.set_bind_group(0, &mesh.bind, &[]);
                pass.set_vertex_buffer(0, mesh.vbuf.slice(..));
                pass.set_index_buffer(mesh.ibuf.slice(..), wgpu::IndexFormat::Uint32);
                pass.draw_indexed(0..mesh.n_idx, 0, 0..1);
            }
        }
        if !ui.is_empty() {
            use wgpu::util::DeviceExt;
            let buf = self.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("ui"),
                contents: bytemuck::cast_slice(ui),
                usage: wgpu::BufferUsages::VERTEX,
            });
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("ui"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    resolve_target: None,
                    ops: wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
            });
            pass.set_pipeline(&self.ui_pipeline);
            pass.set_bind_group(0, &self.ui_bind, &[]);
            pass.set_vertex_buffer(0, buf.slice(..));
            pass.draw(0..ui.len() as u32, 0..1);
        }
        if !self.icon_verts.is_empty() {
            use wgpu::util::DeviceExt;
            let buf = self.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("icons"),
                contents: bytemuck::cast_slice(&self.icon_verts),
                usage: wgpu::BufferUsages::VERTEX,
            });
            let n = self.icon_verts.len() as u32;
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("icons"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    resolve_target: None,
                    ops: wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
            });
            pass.set_pipeline(&self.icon_pipeline);
            pass.set_bind_group(0, &self.icon_bind, &[]);
            pass.set_vertex_buffer(0, buf.slice(..));
            pass.draw(0..n, 0..1);
            drop(pass);
            self.icon_verts.clear();
        }
        if !front.is_empty() {
            use wgpu::util::DeviceExt;
            let buf = self.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("ui-front"),
                contents: bytemuck::cast_slice(&front),
                usage: wgpu::BufferUsages::VERTEX,
            });
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("ui-front"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    resolve_target: None,
                    ops: wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
            });
            pass.set_pipeline(&self.ui_pipeline);
            pass.set_bind_group(0, &self.ui_bind, &[]);
            pass.set_vertex_buffer(0, buf.slice(..));
            pass.draw(0..front.len() as u32, 0..1);
        }
        let read = if let Some(tex) = shot.as_ref() {
            Some(copy_color(&self.device, &mut encoder, tex, self.config.width, self.config.height))
        } else {
            None
        };
        // Readback draws into an offscreen target. Blit that picture onto the
        // swapchain so F2 does not flash a blank frame, including on Windows
        // where the surface itself is not copyable.
        if let Some(tex) = shot.as_ref() {
            let shot_view = tex.create_view(&wgpu::TextureViewDescriptor::default());
            let bind = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("shot-blit"),
                layout: &self.blit_layout,
                entries: &[
                    wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&shot_view) },
                    wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(&self.blit_sampler) },
                ],
            });
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("shot-blit"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &frame_view,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
            });
            pass.set_pipeline(&self.blit_pipeline);
            pass.set_bind_group(0, &bind, &[]);
            pass.draw(0..3, 0..1);
        }
        self.queue.submit(std::iter::once(encoder.finish()));
        frame.present();
        if let Some(buffer) = read {
            let pixels = map_rgba(&self.device, buffer, self.config.width, self.config.height, self.config.format)?;
            return Ok(Some(pixels));
        }
        Ok(None)
    }
}

pub struct PackedDraw<'a> {
    pub mesh: &'a PackedBufs,
    pub slot: u32,
}

fn draw_packed<'a>(pass: &mut wgpu::RenderPass<'a>, bind: &'a wgpu::BindGroup, align: u32, draws: &[PackedDraw<'a>]) {
    for draw in draws {
        if draw.mesh.n_idx == 0 {
            continue;
        }
        pass.set_bind_group(0, bind, &[draw.slot * align]);
        pass.set_vertex_buffer(0, draw.mesh.vbuf.slice(..));
        pass.set_index_buffer(draw.mesh.ibuf.slice(..), wgpu::IndexFormat::Uint32);
        pass.draw_indexed(0..draw.mesh.n_idx, 0, 0..1);
    }
}

fn copy_color(device: &wgpu::Device, encoder: &mut wgpu::CommandEncoder, tex: &wgpu::Texture, width: u32, height: u32) -> wgpu::Buffer {
    let align = 256u32;
    let unpadded = width * 4;
    let padded = unpadded.div_ceil(align) * align;
    let buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("shot-buf"),
        size: (padded * height) as u64,
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    encoder.copy_texture_to_buffer(
        tex.as_image_copy(),
        wgpu::ImageCopyBuffer {
            buffer: &buffer,
            layout: wgpu::ImageDataLayout {
                offset: 0,
                bytes_per_row: Some(padded),
                rows_per_image: Some(height),
            },
        },
        wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
    );
    buffer
}

fn map_rgba(device: &wgpu::Device, buffer: wgpu::Buffer, width: u32, height: u32, format: wgpu::TextureFormat) -> Result<Vec<u8>, String> {
    let slice = buffer.slice(..);
    let (tx, rx) = std::sync::mpsc::channel();
    slice.map_async(wgpu::MapMode::Read, move |r| { let _ = tx.send(r); });
    let _ = device.poll(wgpu::Maintain::Wait);
    rx.recv().map_err(|e| e.to_string())?.map_err(|e| e.to_string())?;
    let mapped = slice.get_mapped_range();
    let align = 256u32;
    let padded = (width * 4).div_ceil(align) * align;
    let bgra = matches!(format, wgpu::TextureFormat::Bgra8Unorm | wgpu::TextureFormat::Bgra8UnormSrgb);
    let mut out = vec![0u8; (width * height * 4) as usize];
    for y in 0..height {
        let src = (y * padded) as usize;
        let dst = (y * width * 4) as usize;
        for x in 0..width as usize {
            let s = src + x * 4;
            let d = dst + x * 4;
            if bgra {
                out[d] = mapped[s + 2];
                out[d + 1] = mapped[s + 1];
                out[d + 2] = mapped[s];
                out[d + 3] = 255;
            } else {
                out[d] = mapped[s];
                out[d + 1] = mapped[s + 1];
                out[d + 2] = mapped[s + 2];
                out[d + 3] = 255;
            }
        }
    }
    drop(mapped);
    buffer.unmap();
    Ok(out)
}

fn depth_view(device: &wgpu::Device, w: u32, h: u32) -> wgpu::TextureView {
    let tex = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("depth"),
        size: wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Depth32Float,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
        view_formats: &[],
    });
    tex.create_view(&Default::default())
}

fn load_atlas(device: &wgpu::Device, queue: &wgpu::Queue) -> (wgpu::Texture, wgpu::TextureView, wgpu::Sampler) {
    const W: u32 = 1024;
    const H: u32 = 3072;
    let bytes = include_bytes!("../assets/atlas.bin");
    let mips = mip_count(W, H);
    let tex = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("texpack"),
        size: wgpu::Extent3d { width: W, height: H, depth_or_array_layers: 1 },
        mip_level_count: mips,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rg8Unorm,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    let mut level = bytes.to_vec();
    let mut w = W;
    let mut h = H;
    for mip in 0..mips {
        queue.write_texture(
            wgpu::ImageCopyTexture {
                texture: &tex,
                mip_level: mip,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            &level,
            wgpu::ImageDataLayout { offset: 0, bytes_per_row: Some(w * 2), rows_per_image: Some(h) },
            wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
        );
        if mip + 1 == mips {
            break;
        }
        level = downsample_rg(&level, w, h);
        w = (w / 2).max(1);
        h = (h / 2).max(1);
    }
    let view = tex.create_view(&Default::default());
    let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
        label: Some("texpack"),
        mag_filter: wgpu::FilterMode::Linear,
        min_filter: wgpu::FilterMode::Linear,
        mipmap_filter: wgpu::FilterMode::Linear,
        address_mode_u: wgpu::AddressMode::ClampToEdge,
        address_mode_v: wgpu::AddressMode::ClampToEdge,
        ..Default::default()
    });
    (tex, view, sampler)
}

fn mip_count(w: u32, h: u32) -> u32 {
    32 - w.max(h).leading_zeros()
}

fn downsample_rg(src: &[u8], w: u32, h: u32) -> Vec<u8> {
    let nw = (w / 2).max(1);
    let nh = (h / 2).max(1);
    let mut dst = vec![0u8; (nw * nh * 2) as usize];
    for y in 0..nh {
        for x in 0..nw {
            let mut r = 0u32;
            let mut g = 0u32;
            let mut n = 0u32;
            for dy in 0..2 {
                for dx in 0..2 {
                    let sx = (x * 2 + dx).min(w - 1);
                    let sy = (y * 2 + dy).min(h - 1);
                    let i = ((sy * w + sx) * 2) as usize;
                    r += src[i] as u32;
                    g += src[i + 1] as u32;
                    n += 1;
                }
            }
            let o = ((y * nw + x) * 2) as usize;
            dst[o] = (r / n) as u8;
            dst[o + 1] = (g / n) as u8;
        }
    }
    dst
}

fn sky_pipeline(
    device: &wgpu::Device,
    format: wgpu::TextureFormat,
) -> (wgpu::RenderPipeline, wgpu::BindGroup, wgpu::Buffer) {
    let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("sky"),
        source: wgpu::ShaderSource::Wgsl(SKY_SHADER.into()),
    });
    let buf = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("sky-u"),
        size: std::mem::size_of::<SkyUni>() as u64,
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("sky"),
        entries: &[wgpu::BindGroupLayoutEntry {
            binding: 0,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Uniform,
                has_dynamic_offset: false,
                min_binding_size: None,
            },
            count: None,
        }],
    });
    let bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("sky"),
        layout: &layout,
        entries: &[wgpu::BindGroupEntry { binding: 0, resource: buf.as_entire_binding() }],
    });
    let pipe_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("sky"),
        bind_group_layouts: &[&layout],
        push_constant_ranges: &[],
    });
    let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("sky"),
        layout: Some(&pipe_layout),
        vertex: wgpu::VertexState {
            module: &shader,
            entry_point: Some("vs"),
            buffers: &[],
            compilation_options: Default::default(),
        },
        fragment: Some(wgpu::FragmentState {
            module: &shader,
            entry_point: Some("fs"),
            targets: &[Some(wgpu::ColorTargetState {
                format,
                blend: None,
                write_mask: wgpu::ColorWrites::ALL,
            })],
            compilation_options: Default::default(),
        }),
        primitive: Default::default(),
        depth_stencil: None,
        multisample: Default::default(),
        multiview: None,
        cache: None,
    });
    (pipeline, bind, buf)
}

fn cloud_pipeline(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    format: wgpu::TextureFormat,
) -> (wgpu::RenderPipeline, wgpu::BindGroup, wgpu::Buffer, wgpu::Buffer, wgpu::Buffer, u32, wgpu::Texture) {
    let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("clouds"),
        source: wgpu::ShaderSource::Wgsl(CLOUD_SHADER.into()),
    });
    let buf = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("cloud-u"),
        size: std::mem::size_of::<CloudUni>() as u64,
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let (noise, noise_view, noise_samp) = noise_texture(device, queue);
    let (vbuf, ibuf, n_idx) = cloud_grid(device);
    let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("clouds"),
        entries: &[
            wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX | wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 1,
                visibility: wgpu::ShaderStages::VERTEX,
                ty: wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Float { filterable: true },
                    view_dimension: wgpu::TextureViewDimension::D2,
                    multisampled: false,
                },
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 2,
                visibility: wgpu::ShaderStages::VERTEX,
                ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                count: None,
            },
        ],
    });
    let bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("clouds"),
        layout: &layout,
        entries: &[
            wgpu::BindGroupEntry { binding: 0, resource: buf.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&noise_view) },
            wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::Sampler(&noise_samp) },
        ],
    });
    let pipe_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("clouds"),
        bind_group_layouts: &[&layout],
        push_constant_ranges: &[],
    });
    let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("clouds"),
        layout: Some(&pipe_layout),
        vertex: wgpu::VertexState {
            module: &shader,
            entry_point: Some("vs"),
            buffers: &[wgpu::VertexBufferLayout {
                array_stride: 12,
                step_mode: wgpu::VertexStepMode::Vertex,
                attributes: &wgpu::vertex_attr_array![0 => Float32x3],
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
            front_face: wgpu::FrontFace::Ccw,
            ..Default::default()
        },
        depth_stencil: Some(wgpu::DepthStencilState {
            format: wgpu::TextureFormat::Depth32Float,
            depth_write_enabled: true,
            depth_compare: DEPTH_COMPARE,
            stencil: Default::default(),
            bias: Default::default(),
        }),
        multisample: Default::default(),
        multiview: None,
        cache: None,
    });
    // The view is held by the bind group. Keep the texture too.
    let _ = noise_view;
    let _ = noise_samp;
    (pipeline, bind, buf, vbuf, ibuf, n_idx, noise)
}

fn cloud_grid(device: &wgpu::Device) -> (wgpu::Buffer, wgpu::Buffer, u32) {
    use wgpu::util::DeviceExt;
    let n = 80i32;
    let step = 6.0f32;
    let mut verts = Vec::with_capacity(((n + 1) * (n + 1) * 3) as usize);
    for layer in 0..3 {
        for iz in 0..=n {
            for ix in 0..=n {
                let x = (ix as f32 - n as f32 * 0.5) * step;
                let z = (iz as f32 - n as f32 * 0.5) * step;
                verts.push([x, z, layer as f32]);
            }
        }
    }
    let mut idx = Vec::with_capacity((n * n * 6 * 3) as usize);
    let row = (n + 1) as u32;
    let layer_stride = row * row;
    for layer in 0..3u32 {
        let base = layer * layer_stride;
        for iz in 0..n as u32 {
            for ix in 0..n as u32 {
                let a = base + iz * row + ix;
                let b = a + 1;
                let c = a + row;
                let d = c + 1;
                idx.extend([a, c, b, b, c, d]);
            }
        }
    }
    let n_idx = idx.len() as u32;
    let vbuf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("cloud-v"),
        contents: bytemuck::cast_slice(&verts),
        usage: wgpu::BufferUsages::VERTEX,
    });
    let ibuf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("cloud-i"),
        contents: bytemuck::cast_slice(&idx),
        usage: wgpu::BufferUsages::INDEX,
    });
    (vbuf, ibuf, n_idx)
}

fn noise_texture(device: &wgpu::Device, queue: &wgpu::Queue) -> (wgpu::Texture, wgpu::TextureView, wgpu::Sampler) {
    const N: u32 = 256;
    let pixels = tile_noise(N);
    let tex = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("cloud-noise"),
        size: wgpu::Extent3d { width: N, height: N, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rg8Unorm,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    queue.write_texture(
        wgpu::ImageCopyTexture {
            texture: &tex,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        &pixels,
        wgpu::ImageDataLayout { offset: 0, bytes_per_row: Some(N * 2), rows_per_image: Some(N) },
        wgpu::Extent3d { width: N, height: N, depth_or_array_layers: 1 },
    );
    let view = tex.create_view(&Default::default());
    let samp = device.create_sampler(&wgpu::SamplerDescriptor {
        label: Some("cloud-noise"),
        mag_filter: wgpu::FilterMode::Linear,
        min_filter: wgpu::FilterMode::Linear,
        address_mode_u: wgpu::AddressMode::Repeat,
        address_mode_v: wgpu::AddressMode::Repeat,
        ..Default::default()
    });
    (tex, view, samp)
}

fn tile_noise(n: u32) -> Vec<u8> {
    let hash = |ix: i32, iy: i32, salt: i32| -> f32 {
        let mut x = (ix as u32).wrapping_mul(374761393) ^ (iy as u32).wrapping_mul(668265263) ^ (salt as u32).wrapping_mul(1440662683);
        x = (x ^ (x >> 13)).wrapping_mul(1274126177);
        (x & 0x00ff_ffff) as f32 / 16_777_215.0
    };
    let sample = |u: f32, v: f32, salt: i32| -> f32 {
        let x0 = u.floor() as i32;
        let y0 = v.floor() as i32;
        let fx = u - x0 as f32;
        let fy = v - y0 as f32;
        let ux = fx * fx * (3.0 - 2.0 * fx);
        let uy = fy * fy * (3.0 - 2.0 * fy);
        let period = n as i32;
        let h = |x: i32, y: i32| hash(x.rem_euclid(period), y.rem_euclid(period), salt);
        let a = h(x0, y0);
        let b = h(x0 + 1, y0);
        let c = h(x0, y0 + 1);
        let d = h(x0 + 1, y0 + 1);
        let ab = a + (b - a) * ux;
        let cd = c + (d - c) * ux;
        ab + (cd - ab) * uy
    };
    let mut px = vec![0u8; (n * n * 2) as usize];
    for y in 0..n {
        for x in 0..n {
            let u = x as f32 / n as f32 * 8.0;
            let v = y as f32 / n as f32 * 8.0;
            let r = sample(u, v, 1);
            let g = sample(u * 2.0, v * 2.0, 2);
            let i = ((y * n + x) * 2) as usize;
            px[i] = (r * 255.0) as u8;
            px[i + 1] = (g * 255.0) as u8;
        }
    }
    px
}

const CLOUD_SHADER: &str = r#"
struct U {
    vp: mat4x4<f32>,
    snap: vec4<f32>,
    cam_mod: vec4<f32>,
    sun_col: vec4<f32>,
    cloud_col: vec4<f32>,
    deep_col: vec4<f32>,
    fog_col: vec4<f32>,
}
@group(0) @binding(0) var<uniform> u: U;
@group(0) @binding(1) var noise_tex: texture_2d<f32>;
@group(0) @binding(2) var noise_samp: sampler;

struct Vin { @location(0) pos: vec3<f32> }
struct Vout {
    @builtin(position) clip: vec4<f32>,
    @location(0) rel: vec3<f32>,
    @location(1) h: f32,
    @location(2) layer: f32,
}

fn sample_h(wp: vec2<f32>, layer: f32) -> f32 {
    let period = 1024.0;
    let drift = vec2<f32>(u.snap.z * 1.1, u.snap.z * 0.4);
    if (layer < 0.5) {
        let a = textureSampleLevel(noise_tex, noise_samp, (wp + drift) / period, 0.0).r;
        let b = textureSampleLevel(noise_tex, noise_samp, (wp * 4.0 - vec2<f32>(u.snap.z * 2.3, -u.snap.z * 1.7)) / period, 0.0).g;
        return a * 0.75 + b * 0.25;
    }
    if (layer < 1.5) {
        let a = textureSampleLevel(noise_tex, noise_samp, (wp * 1.7 + drift * 0.6) / period, 0.0).r;
        let b = textureSampleLevel(noise_tex, noise_samp, (wp * 5.5 - drift) / period, 0.0).g;
        return a * 0.62 + b * 0.38;
    }
    let streak = textureSampleLevel(noise_tex, noise_samp, vec2<f32>(wp.x * 0.35, wp.y * 2.8) / period + drift / period, 0.0).r;
    return streak;
}

@vertex
fn vs(i: Vin) -> Vout {
    let rel = i.pos.xy - u.snap.xy;
    let wp = rel + u.cam_mod.xy;
    let layer = i.pos.z;
    let h = sample_h(wp, layer);
    var y = u.snap.w + (h - 0.5) * 9.0;
    if (layer > 0.5 && layer < 1.5) {
        y = u.sun_col.w + (h - 0.5) * 18.0;
    } else if (layer > 1.5) {
        y = u.deep_col.w + (h - 0.5) * 4.0;
    }
    var o: Vout;
    o.rel = vec3<f32>(rel.x, y, rel.y);
    o.h = h;
    o.layer = layer;
    o.clip = u.vp * vec4<f32>(o.rel, 1.0);
    return o;
}

@fragment
fn fs(i: Vout) -> @location(0) vec4<f32> {
    let dx = dpdx(i.rel);
    let dy = dpdy(i.rel);
    var n = normalize(cross(dx, dy));
    if (n.y < 0.0) { n = -n; }
    var t = smoothstep(0.25, 0.85, i.h);
    var alpha = 1.0;
    if (i.layer > 0.5 && i.layer < 1.5) {
        t = smoothstep(0.48, 0.82, i.h);
        alpha = t * 0.78;
        if (alpha < 0.04) { discard; }
    } else if (i.layer > 1.5) {
        t = smoothstep(0.58, 0.90, i.h);
        alpha = t * 0.38;
        if (alpha < 0.03) { discard; }
    }
    var c = mix(u.deep_col.rgb, u.cloud_col.rgb, t);
    c = c * (0.75 + 0.25 * n.y);
    c = c + u.sun_col.rgb * pow(t, 3.0) * 0.12;
    let d = length(i.rel.xz);
    let f = smoothstep(u.cam_mod.z * 0.35, u.cam_mod.z * 1.4, d);
    // Looking down from high altitude: thin the cumulus/cirrus veil so islands stay readable.
    let high_cam = smoothstep(620.0, 860.0, u.fog_col.w);
    let below = clamp(-i.rel.y / 80.0, 0.0, 1.0);
    alpha = alpha * (1.0 - 0.42 * high_cam * below);
    return vec4<f32>(mix(c, u.fog_col.rgb, f), alpha);
}
"#;

const SKY_SHADER: &str = r#"
struct U {
    inv_vp: mat4x4<f32>,
    zenith: vec4<f32>,
    horizon: vec4<f32>,
    sun_dir: vec4<f32>,
    sun_col: vec4<f32>,
    moon_dir: vec4<f32>,
    misc: vec4<f32>,
}
@group(0) @binding(0) var<uniform> u: U;

struct Vout {
    @builtin(position) clip: vec4<f32>,
    @location(0) ndc: vec2<f32>,
}

@vertex
fn vs(@builtin(vertex_index) i: u32) -> Vout {
    let x = f32(i32(i & 1u) * 4 - 1);
    let y = f32(i32(i & 2u) * 2 - 1);
    var o: Vout;
    o.clip = vec4<f32>(x, y, 0.0, 1.0);
    o.ndc = vec2<f32>(x, y);
    return o;
}

fn hash3(p: vec3<f32>) -> f32 {
    return fract(sin(dot(p, vec3<f32>(12.9898, 78.233, 37.719))) * 43758.5453);
}

@fragment
fn fs(i: Vout) -> @location(0) vec4<f32> {
    let w = u.inv_vp * vec4<f32>(i.ndc, 1.0, 1.0);
    let d = normalize(w.xyz / max(abs(w.w), 0.0001) * sign(w.w));
    let h = d.y;
    let alt = smoothstep(150.0, 850.0, u.misc.z);
    var zenith = mix(u.zenith.rgb, vec3<f32>(0.18, 0.28, 0.62), alt * 0.72);
    var horizon = mix(u.horizon.rgb, vec3<f32>(0.78, 0.84, 0.92), alt * 0.45);
    var c = mix(horizon, zenith, pow(clamp(h, 0.0, 1.0), 0.55));
    c = mix(c, horizon * 0.92, clamp(-h * 3.0, 0.0, 1.0));
    let s = max(dot(d, normalize(u.sun_dir.xyz)), 0.0);
    let dusk = u.misc.y;
    let time = u.misc.x;
    let contrast = 1.0 + alt * 0.35;
    c = c + u.sun_col.rgb * (pow(s, 900.0) * 3.0 * contrast + pow(s, 30.0) * 0.25 + pow(s, 4.0) * 0.08) * (1.0 - dusk * 0.6);
    let m = dot(d, normalize(u.moon_dir.xyz));
    let ang = acos(clamp(m, -1.0, 1.0));
    let ringm = smoothstep(0.012, 0.0, abs(ang - 0.10)) + 0.35 * smoothstep(0.006, 0.0, abs(ang - 0.135));
    let disc = smoothstep(0.085, 0.075, ang) * 0.25;
    c = c + vec3<f32>(0.95, 0.90, 1.0) * (ringm * 0.9 + disc) * dusk;
    let g = floor(d * 220.0);
    let st = step(0.9965, hash3(g)) * smoothstep(0.0, 0.25, h);
    let tw = 0.6 + 0.4 * sin(time * 2.0 + hash3(g + vec3<f32>(3.1, 3.1, 3.1)) * 40.0);
    let star_k = max(dusk, alt * 0.55 * (1.0 - dusk * 0.35));
    c = c + vec3<f32>(st * tw) * star_k * 0.9;
    let band = sin(d.x * 4.0 + sin(d.z * 3.0 + time * 0.07) * 2.0 + time * 0.05);
    let au = smoothstep(0.6, 1.0, band) * smoothstep(0.15, 0.45, h) * smoothstep(0.95, 0.5, h);
    c = c + mix(vec3<f32>(0.2, 0.9, 0.7), vec3<f32>(0.7, 0.4, 1.0), d.z * 0.5 + 0.5) * au * 0.35 * dusk;
    return vec4<f32>(c, 1.0);
}
"#;

fn fx_pipeline(device: &wgpu::Device, layout: &wgpu::BindGroupLayout, format: wgpu::TextureFormat) -> wgpu::RenderPipeline {
    let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("world-fx"),
        source: wgpu::ShaderSource::Wgsl(FX_SHADER.into()),
    });
    let pipe_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("world-fx"),
        bind_group_layouts: &[layout],
        push_constant_ranges: &[],
    });
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("world-fx"),
        layout: Some(&pipe_layout),
        vertex: wgpu::VertexState {
            module: &shader,
            entry_point: Some("vs"),
            buffers: &[wgpu::VertexBufferLayout {
                array_stride: std::mem::size_of::<Vert>() as u64,
                step_mode: wgpu::VertexStepMode::Vertex,
                attributes: &wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3, 2 => Float32x3, 3 => Float32x2, 4 => Float32x2],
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
            front_face: wgpu::FrontFace::Ccw,
            ..Default::default()
        },
        depth_stencil: Some(wgpu::DepthStencilState {
            format: wgpu::TextureFormat::Depth32Float,
            depth_write_enabled: false,
            depth_compare: DEPTH_COMPARE,
            stencil: Default::default(),
            bias: Default::default(),
        }),
        multisample: Default::default(),
        multiview: None,
        cache: None,
    })
}

const FX_SHADER: &str = r#"
struct U {
    vp: mat4x4<f32>,
    offset: vec4<f32>,
    fog: vec4<f32>,
    sun: vec4<f32>,
    cloud: vec4<f32>,
    sun_dir: vec4<f32>,
    amb_top: vec4<f32>,
    amb_bot: vec4<f32>,
    cam: vec4<f32>,
}
@group(0) @binding(0) var<uniform> u: U;

struct Vin {
    @location(0) pos: vec3<f32>,
    @location(1) nrm: vec3<f32>,
    @location(2) col: vec3<f32>,
    @location(3) uv: vec2<f32>,
    @location(4) tex: vec2<f32>,
}
struct Vout {
    @builtin(position) clip: vec4<f32>,
    @location(0) col: vec3<f32>,
    @location(1) alpha: f32,
    @location(2) rel: vec3<f32>,
}

@vertex
fn vs(i: Vin) -> Vout {
    let p = i.pos + u.offset.xyz;
    var o: Vout;
    o.clip = u.vp * vec4<f32>(p, 1.0);
    o.col = i.col;
    o.alpha = clamp(i.tex.y, 0.0, 1.0);
    o.rel = p;
    return o;
}

@fragment
fn fs(i: Vout) -> @location(0) vec4<f32> {
    if (i.alpha < 0.02) { discard; }
    let dist = length(i.rel);
    let fade = 1.0 - smoothstep(u.fog.w * 0.55, u.fog.w, dist);
    return vec4<f32>(i.col, i.alpha * fade);
}
"#;

fn ui_pipeline(
    device: &wgpu::Device,
    format: wgpu::TextureFormat,
) -> (wgpu::RenderPipeline, wgpu::BindGroup, wgpu::Texture) {
    let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("ui"),
        source: wgpu::ShaderSource::Wgsl(UI_SHADER.into()),
    });
    let tex = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("font"),
        size: wgpu::Extent3d { width: ATLAS, height: ATLAS, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::R8Unorm,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    let view = tex.create_view(&Default::default());
    let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
        label: Some("font"),
        mag_filter: wgpu::FilterMode::Linear,
        min_filter: wgpu::FilterMode::Linear,
        ..Default::default()
    });
    let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("ui"),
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
        label: Some("ui"),
        layout: &layout,
        entries: &[
            wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&view) },
            wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(&sampler) },
        ],
    });
    let pipe_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("ui"),
        bind_group_layouts: &[&layout],
        push_constant_ranges: &[],
    });
    let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("ui"),
        layout: Some(&pipe_layout),
        vertex: wgpu::VertexState {
            module: &shader,
            entry_point: Some("vs"),
            buffers: &[wgpu::VertexBufferLayout {
                array_stride: std::mem::size_of::<UiVert>() as u64,
                step_mode: wgpu::VertexStepMode::Vertex,
                attributes: &wgpu::vertex_attr_array![0 => Float32x2, 1 => Float32x2, 2 => Float32x4],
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
    (pipeline, bind, tex)
}

const BLIT_SHADER: &str = r#"
@group(0) @binding(0) var shot_tex: texture_2d<f32>;
@group(0) @binding(1) var shot_samp: sampler;

struct Vout {
    @builtin(position) clip: vec4<f32>,
    @location(0) uv: vec2<f32>,
}

@vertex
fn vs(@builtin(vertex_index) i: u32) -> Vout {
    var out: Vout;
    let x = f32((i << 1u) & 2u);
    let y = f32(i & 2u);
    out.uv = vec2<f32>(x, y);
    out.clip = vec4<f32>(x * 2.0 - 1.0, 1.0 - y * 2.0, 0.0, 1.0);
    return out;
}

@fragment
fn fs(in: Vout) -> @location(0) vec4<f32> {
    return textureSample(shot_tex, shot_samp, in.uv);
}
"#;

fn blit_pipeline(
    device: &wgpu::Device,
    format: wgpu::TextureFormat,
) -> (wgpu::RenderPipeline, wgpu::BindGroupLayout, wgpu::Sampler) {
    let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("shot-blit"),
        source: wgpu::ShaderSource::Wgsl(BLIT_SHADER.into()),
    });
    let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
        label: Some("shot-blit"),
        mag_filter: wgpu::FilterMode::Nearest,
        min_filter: wgpu::FilterMode::Nearest,
        ..Default::default()
    });
    let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("shot-blit"),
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
    let pipe_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("shot-blit"),
        bind_group_layouts: &[&layout],
        push_constant_ranges: &[],
    });
    let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("shot-blit"),
        layout: Some(&pipe_layout),
        vertex: wgpu::VertexState {
            module: &shader,
            entry_point: Some("vs"),
            buffers: &[],
            compilation_options: Default::default(),
        },
        fragment: Some(wgpu::FragmentState {
            module: &shader,
            entry_point: Some("fs"),
            targets: &[Some(wgpu::ColorTargetState {
                format,
                blend: None,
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
    (pipeline, layout, sampler)
}

const UI_SHADER: &str = r#"
@group(0) @binding(0) var font_tex: texture_2d<f32>;
@group(0) @binding(1) var font_samp: sampler;

struct Vin {
    @location(0) pos: vec2<f32>,
    @location(1) uv: vec2<f32>,
    @location(2) col: vec4<f32>,
}

struct Vout {
    @builtin(position) clip: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) col: vec4<f32>,
}

@vertex
fn vs(i: Vin) -> Vout {
    var o: Vout;
    o.clip = vec4<f32>(i.pos, 0.0, 1.0);
    o.uv = i.uv;
    o.col = i.col;
    return o;
}

@fragment
fn fs(i: Vout) -> @location(0) vec4<f32> {
    let a = textureSample(font_tex, font_samp, i.uv).r * i.col.a;
    return vec4<f32>(i.col.rgb, a);
}
"#;

const SHADER: &str = r#"
struct U {
    vp: mat4x4<f32>,
    offset: vec4<f32>,
    fog: vec4<f32>,
    sun: vec4<f32>,
    cloud: vec4<f32>,
    sun_dir: vec4<f32>,
    amb_top: vec4<f32>,
    amb_bot: vec4<f32>,
    cam: vec4<f32>,
}
@group(0) @binding(0) var<uniform> u: U;

struct Vin {
    @location(0) pos: vec3<f32>,
    @location(1) nrm: vec3<f32>,
    @location(2) col: vec3<f32>,
    @location(3) uv: vec2<f32>,
    @location(4) tex: vec2<f32>,
}
@group(0) @binding(1) var atlas: texture_2d<f32>;
@group(0) @binding(2) var atlas_samp: sampler;
struct Vout {
    @builtin(position) clip: vec4<f32>,
    @location(0) lit: vec3<f32>,
    @location(1) uv: vec2<f32>,
    @location(2) tex: vec2<f32>,
    @location(3) rel: vec3<f32>,
}

@vertex
fn vs(i: Vin) -> Vout {
    let p = i.pos + u.offset.xyz;
    var o: Vout;
    o.clip = u.vp * vec4<f32>(p, 1.0);
    // Reversed-Z: pull the held item toward the near plane (1.0) so it stays in front.
    if (u.cam.w > 0.5) {
        o.clip.z = o.clip.w - (o.clip.w - o.clip.z) * 0.02;
    }
    let n = normalize(i.nrm);
    let sun = normalize(u.sun_dir.xyz);
    let diff = max(dot(n, sun), 0.0);
    let wrap = max(dot(n, sun) * 0.5 + 0.5, 0.0);
    let sky = 1.0;
    let sun_k = smoothstep(0.5, 1.0, sky);
    let amb = mix(u.amb_bot.rgb, u.amb_top.rgb, n.y * 0.5 + 0.5);
    let side = 1.0 - step(0.5, abs(n.y));
    let grad = mix(0.80, 1.0, clamp(i.uv.y, 0.0, 1.0));
    let shade = mix(1.0, grad, side);
    let light = amb * 0.9 * (0.18 + 0.82 * sky) + u.sun.rgb * (diff * 0.55 * sun_k + wrap * 0.12 * sky);
    o.lit = i.col * light * shade;
    o.uv = i.uv;
    o.tex = i.tex;
    o.rel = p;
    return o;
}

fn fogged(c: vec3<f32>, pos: vec3<f32>) -> vec3<f32> {
    // Radial fog stays tuned for render distance 45. Height haze only thickens
    // when looking down from altitude, so a high horizontal vista stays crisp.
    let dist = length(pos);
    let high = smoothstep(24.0, 72.0, -u.cloud.w);
    let start = mix(u.offset.w, u.fog.w * 0.58, high);
    let radial = smoothstep(start, u.fog.w, dist);
    let look_down = clamp(-pos.y / max(dist, 0.001), 0.0, 1.0);
    let alt = smoothstep(90.0, 620.0, u.cam.y);
    let drop = max(u.cam.y - (u.cam.y + pos.y), 0.0);
    let haze = alt * look_down * (1.0 - exp(-drop * 0.0042));
    let f = max(radial, haze * 0.42);
    let h = smoothstep(u.cloud.w + 9.0, u.cloud.w - 1.0, pos.y);
    let lifted = mix(c, u.cloud.rgb, h * 0.85);
    return mix(lifted, u.fog.xyz, f);
}

fn tone(c: vec3<f32>) -> vec3<f32> {
    return c / (1.0 + max(c - vec3<f32>(0.8), vec3<f32>(0.0)) * 0.9);
}

@fragment
fn fs(i: Vout) -> @location(0) vec4<f32> {
    var detail = 1.0;
    if (i.tex.x >= 0.0) {
        let tile = i.tex.x * 2.0 + i.tex.y;
        let col_i = tile % 16.0;
        let row_i = floor(tile / 16.0);
        let suv = (vec2<f32>(col_i, row_i) + clamp(i.uv, vec2<f32>(0.001), vec2<f32>(0.999))) * vec2<f32>(64.0 / 1024.0, 64.0 / 3072.0);
        // Atlas R is brightness/2 (0.5 means unchanged). G is the glow channel.
        let sample = textureSample(atlas, atlas_samp, suv);
        detail = sample.r * 2.0;
        let glow = sample.g;
        let lit = fogged(tone(i.lit * detail + vec3<f32>(1.05, 0.92, 0.62) * glow), i.rel);
        return vec4<f32>(lit, 1.0);
    }
    let lit = fogged(tone(i.lit * detail), i.rel);
    return vec4<f32>(lit, 1.0);
}
"#;

#[cfg(test)]
mod wgsl {
    fn check(src: &str) {
        let module = naga::front::wgsl::parse_str(src).unwrap_or_else(|err| panic!("{err:?}"));
        let mut validator = naga::valid::Validator::new(
            naga::valid::ValidationFlags::all(),
            naga::valid::Capabilities::default(),
        );
        if let Err(err) = validator.validate(&module) {
            panic!("{err:?}");
        }
    }

    #[test]
    fn sky_cloud_and_figure_shaders_validate() {
        check(super::SKY_SHADER);
        check(super::CLOUD_SHADER);
        check(super::SHADER);
        check(super::FX_SHADER);
        check(super::BLIT_SHADER);
    }

    #[test]
    fn reversed_z_maps_near_to_one_and_far_to_zero() {
        let near = 0.08;
        let far = 45.0 * 24.0 * 0.98 * 1.2;
        let proj = super::reversed_z_perspective(70.0_f32.to_radians(), 16.0 / 9.0, near, far);
        let n = proj * glam::Vec4::new(0.0, 0.0, -near, 1.0);
        let f = proj * glam::Vec4::new(0.0, 0.0, -far, 1.0);
        let nz = n.z / n.w;
        let fz = f.z / f.w;
        assert!((nz - 1.0).abs() < 1e-4, "near maps to {nz}");
        assert!(fz.abs() < 1e-4, "far maps to {fz}");
        assert_eq!(super::DEPTH_CLEAR, 0.0);
        assert_eq!(super::DEPTH_COMPARE, wgpu::CompareFunction::Greater);
    }
}
