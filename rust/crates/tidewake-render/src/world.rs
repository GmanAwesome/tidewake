//! The world the window draws. Sections live here, keyed so a near mesh and a
//! far mesh of the same column never share a slot.
//!
//! The live shader still reads one packed `FrameUni` per draw. On the CPU that
//! uniform is split the way the next shader will bind it:
//! `@group(0)` is the frame (`vp`, `inv_vp`, camera, time, `Atmosphere`) and
//! `@group(1)` is the section's world offset. `frame` writes the packed uniform
//! from those two pieces, so the picture does not change.

use std::collections::HashMap;
use std::sync::Arc;

use winit::window::Window;

use tidewake_mesh::{MeshData, Vert};
use tidewake_ui::UiVert;

use crate::{FrameUni, Gpu, GpuLight, GpuMesh};

/// Sky the frame is drawn under. Colours match `tide::atmosphere`.
#[derive(Clone, Copy)]
pub struct Atmosphere {
    pub zenith: [f32; 3],
    pub horizon: [f32; 3],
    pub sun_dir: [f32; 3],
    pub sun_color: [f32; 3],
    pub fog: [f32; 3],
    pub cloud_top: [f32; 3],
    pub cloud_deep: [f32; 3],
    pub time: f32,
}

impl Default for Atmosphere {
    fn default() -> Self {
        Self {
            zenith: [0.46, 0.66, 0.94],
            horizon: [0.96, 0.89, 0.86],
            sun_dir: [0.4, 0.8, 0.2],
            sun_color: [1.0, 0.93, 0.82],
            fog: [0.96, 0.89, 0.86],
            cloud_top: [1.0, 0.97, 0.96],
            cloud_deep: [0.78, 0.76, 0.90],
            time: 0.0,
        }
    }
}

/// `(column q, column r, section y, lod)`. `lod` 0 is near, 1 is far.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct SectionKey {
    pub cq: i32,
    pub cr: i32,
    pub sy: i32,
    pub lod: u8,
}

struct Section {
    opaque: GpuMesh,
    cutout: GpuMesh,
    trans: GpuMesh,
    lights: Vec<tidewake_mesh::PointLight>,
    origin: [f32; 3],
    #[allow(dead_code)]
    lod: u8,
}

/// GPU world. `RedrawRequested` calls `frame` and does not build buffers itself.
pub struct RenderWorld {
    gpu: Gpu,
    sections: HashMap<SectionKey, Section>,
    entities: Option<GpuMesh>,
    sky: Atmosphere,
    /// Last inverse view-projection. The live shader does not read it yet.
    inv_vp: [[f32; 4]; 4],
    clouds: bool,
    /// World-space fog end. Python uses `max(detail, far) * CHUNK_SPAN * 0.98`.
    fog_end: f32,
}

impl RenderWorld {
    pub fn new(window: Arc<Window>) -> Result<Self, String> {
        Ok(Self {
            gpu: Gpu::new(window)?,
            sections: HashMap::new(),
            entities: None,
            sky: Atmosphere::default(),
            inv_vp: [[0.0; 4]; 4],
            clouds: true,
            fog_end: 384.0 * 0.98,
        })
    }

    pub fn set_clouds(&mut self, on: bool) {
        self.clouds = on;
    }

    /// Fog start stays at 45% of this distance, matching `renderer.draw`.
    pub fn set_fog_end(&mut self, end: f32) {
        self.fog_end = end.max(32.0);
    }

    pub fn gpu(&self) -> &Gpu {
        &self.gpu
    }

    pub fn resize(&mut self, width: u32, height: u32) {
        self.gpu.resize(width, height);
    }

    pub fn aspect(&self) -> f32 {
        self.gpu.aspect()
    }

    pub fn adapter_name(&self) -> &str {
        self.gpu.adapter_name()
    }

    pub fn upload_atlas(&self, pixels: &[u8]) {
        self.gpu.upload_atlas(pixels);
    }

    /// Replace one section. `world_offset` is the column origin the live
    /// vertices are relative to (x, 0, z). Packed vertices will use the
    /// section origin instead.
    pub fn upsert_section(&mut self, key: SectionKey, world_offset: [f32; 3], mesh: &MeshData) {
        let any = !mesh.packed_opaque.idx.is_empty()
            || !mesh.packed_cutout.idx.is_empty()
            || !mesh.packed_translucent.idx.is_empty();
        if !any {
            self.sections.remove(&key);
            return;
        }
        let origin = [world_offset[0], world_offset[1] + key.sy as f32 * 16.0 * 0.85, world_offset[2]];
        let section = Section {
            opaque: self.gpu.upload_packed(&mesh.packed_opaque.verts, &mesh.packed_opaque.idx),
            cutout: self.gpu.upload_packed(&mesh.packed_cutout.verts, &mesh.packed_cutout.idx),
            trans: self.gpu.upload_packed(&mesh.packed_translucent.verts, &mesh.packed_translucent.idx),
            lights: mesh.lights.clone(),
            origin,
            lod: key.lod,
        };
        self.sections.insert(key, section);
    }

    pub fn remove_section(&mut self, key: SectionKey) {
        self.sections.remove(&key);
    }

    pub fn remove_column(&mut self, cq: i32, cr: i32) {
        self.sections.retain(|key, _| key.cq != cq || key.cr != cr);
    }

    /// Drop one lod of a column so a near mesh and a far mesh never both draw.
    pub fn remove_lod(&mut self, cq: i32, cr: i32, lod: u8) {
        self.sections.retain(|key, _| key.cq != cq || key.cr != cr || key.lod != lod);
    }

    pub fn clear_sections(&mut self) {
        self.sections.clear();
        self.entities = None;
    }

    pub fn set_sky(&mut self, atmo: Atmosphere) {
        self.sky = atmo;
        self.gpu.write_sky(atmo.zenith, atmo.horizon, atmo.sun_color, atmo.time);
    }

    /// Wanderer, creatures, guides, and the selection box. Vertices are already
    /// camera-relative, so their section offset is zero.
    pub fn set_entities(&mut self, verts: &[Vert], idx: &[u32]) {
        if idx.is_empty() {
            self.entities = None;
            return;
        }
        self.entities = Some(self.gpu.upload(verts, idx));
    }

    /// Draw one isometric block icon into the frame. `slot` is a material id.
    /// `x, y, w, h` are framebuffer pixels, origin at the top left.
    /// Call this before `frame`. The UV of that cell is `icon_uv`.
    pub fn draw_icon(&mut self, slot: u32, x: f32, y: f32, w: f32, h: f32) {
        self.gpu.push_icon(slot, x, y, w, h);
    }

    pub fn icon_uv(&self, slot: u32) -> [f32; 4] {
        crate::icons::uv_rect(slot)
    }

    pub fn section_count(&self) -> usize {
        self.sections.len()
    }

    pub fn triangle_count(&self) -> u32 {
        let mut n = 0u32;
        for s in self.sections.values() {
            n += (s.opaque.n_idx + s.cutout.n_idx + s.trans.n_idx) / 3;
        }
        if let Some(e) = &self.entities {
            n += e.n_idx / 3;
        }
        n
    }

    pub fn frame(&mut self, cam: [f32; 3], vp: [[f32; 4]; 4], inv_vp: [[f32; 4]; 4], ui: &[UiVert], clear: wgpu::Color) -> Result<(), String> {
        self.prepare(cam, vp, inv_vp);
        self.draw(cam, vp, ui, clear, false).map(|_| ())
    }

    /// Menus that hide the sky (the loading screen) still draw the UI.
    pub fn frame_ui(&mut self, ui: &[UiVert], clear: wgpu::Color) -> Result<(), String> {
        self.gpu.render(clear, std::iter::empty(), ui)
    }

    pub fn frame_rgba(&mut self, cam: [f32; 3], vp: [[f32; 4]; 4], inv_vp: [[f32; 4]; 4], ui: &[UiVert], clear: wgpu::Color) -> Result<Vec<u8>, String> {
        self.prepare(cam, vp, inv_vp);
        self.draw(cam, vp, ui, clear, true)?.ok_or_else(|| "no pixels".into())
    }

    fn draw(&mut self, _cam: [f32; 3], _vp: [[f32; 4]; 4], ui: &[UiVert], clear: wgpu::Color, readback: bool) -> Result<Option<Vec<u8>>, String> {
        let clouds = self.clouds;
        let RenderWorld { gpu, sections, entities, .. } = self;
        let opaque: Vec<&GpuMesh> = sections.values().map(|s| &s.opaque).collect();
        let cutout: Vec<&GpuMesh> = sections.values().map(|s| &s.cutout).collect();
        let trans: Vec<&GpuMesh> = sections.values().map(|s| &s.trans).collect();
        let ents: Vec<&GpuMesh> = entities.iter().collect();
        gpu.render_world(clear, ents, &opaque, &cutout, &trans, ui, clouds, readback)
    }

    fn prepare(&mut self, cam: [f32; 3], vp: [[f32; 4]; 4], inv_vp: [[f32; 4]; 4]) {
        self.inv_vp = inv_vp;
        let sky = self.sky;
        let lit = crate::atmo::light(sky.time);
        let gpu = &self.gpu;
        gpu.write_sky_frame(inv_vp, sky.zenith, sky.horizon, sky.sun_color, sky.time, &lit);
        gpu.write_clouds(vp, cam, &sky, &lit);
        let cloud_y = crate::atmo::cloud_y(cam[1]);
        let fog_end = self.fog_end;
        let (lights, nlights) = gather_lights(&self.sections, cam, lit.dusk);
        for section in self.sections.values() {
            for (mesh, pass) in [(&section.opaque, 0.0), (&section.cutout, 1.0), (&section.trans, 2.0)] {
                let uni = section_uni(vp, cam, section.origin, sky, &lit, fog_end, cloud_y, pass, &lights, nlights);
                gpu.write_uni(mesh, &uni);
            }
        }
        if let Some(mesh) = &self.entities {
            // Entities are already camera-relative, so both the origin and the
            // subtracted camera are zero. `cam` is still stored for the packed
            // shader; the figure shader ignores it.
            let uni = section_uni(vp, [0.0; 3], [0.0; 3], sky, &lit, fog_end, cloud_y, 0.0, &lights, nlights);
            // Keep the real camera on the uniform so a later packed figure pass
            // can rebuild world positions. Figures themselves are camera-relative.
            let mut uni = uni;
            uni.cam = [cam[0], cam[1], cam[2], 0.0];
            gpu.write_uni(mesh, &uni);
        }
    }

}

fn section_uni(
    vp: [[f32; 4]; 4],
    cam: [f32; 3],
    origin: [f32; 3],
    sky: Atmosphere,
    lit: &crate::atmo::Light,
    fog_end: f32,
    cloud_y: f32,
    pass: f32,
    lights: &[GpuLight; 32],
    nlights: u32,
) -> FrameUni {
    let end = fog_end;
    let fog = crate::atmo::fog_color(sky.horizon, sky.zenith);
    let cloud = [sky.cloud_top[0] * 0.92, sky.cloud_top[1] * 0.92, sky.cloud_top[2] * 0.92];
    FrameUni {
        vp,
        offset: [origin[0] - cam[0], origin[1] - cam[1], origin[2] - cam[2], end * 0.45],
        fog: [fog[0], fog[1], fog[2], end],
        sun: [lit.sun_col[0], lit.sun_col[1], lit.sun_col[2], sky.time],
        cloud: [cloud[0], cloud[1], cloud[2], cloud_y],
        sun_dir: [lit.light_dir[0], lit.light_dir[1], lit.light_dir[2], lit.dusk],
        amb_top: [lit.amb_top[0], lit.amb_top[1], lit.amb_top[2], 0.0],
        amb_bot: [lit.amb_bot[0], lit.amb_bot[1], lit.amb_bot[2], lit.glow],
        cam: [cam[0], cam[1], cam[2], 0.0],
        pass: [pass, nlights as f32, 1.0, 0.0],
        lights: *lights,
    }
}

fn gather_lights(sections: &HashMap<SectionKey, Section>, cam: [f32; 3], dusk: f32) -> ([GpuLight; 32], u32) {
    let mut cand: Vec<(f32, GpuLight)> = Vec::new();
    let boost = 0.45 + 0.75 * dusk;
    for section in sections.values() {
        for light in &section.lights {
            let p = [
                light.pos_rad[0] + section.origin[0] - cam[0],
                light.pos_rad[1] + section.origin[1] - cam[1],
                light.pos_rad[2] + section.origin[2] - cam[2],
            ];
            let d = (p[0] * p[0] + p[1] * p[1] + p[2] * p[2]).sqrt();
            let rad = light.pos_rad[3].max(0.5);
            if d > rad + 6.0 {
                continue;
            }
            let score = d / rad;
            cand.push((
                score,
                GpuLight {
                    pos_rad: [p[0], p[1], p[2], rad],
                    color: [light.rgb_emit[0] * boost, light.rgb_emit[1] * boost, light.rgb_emit[2] * boost, 1.0],
                },
            ));
        }
    }
    cand.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
    let n = cand.len().min(32);
    let mut lights = [GpuLight { pos_rad: [0.0, 0.0, 0.0, 1.0], color: [0.0; 4] }; 32];
    for (i, (_, light)) in cand.into_iter().take(n).enumerate() {
        lights[i] = light;
    }
    (lights, n as u32)
}
