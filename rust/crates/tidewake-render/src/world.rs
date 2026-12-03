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

use crate::{FrameUni, Gpu, GpuMesh};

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
    mesh: GpuMesh,
    offset: [f32; 3],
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
}

impl RenderWorld {
    pub fn new(window: Arc<Window>) -> Result<Self, String> {
        Ok(Self {
            gpu: Gpu::new(window)?,
            sections: HashMap::new(),
            entities: None,
            sky: Atmosphere::default(),
            inv_vp: [[0.0; 4]; 4],
        })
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
        let (verts, idx) = flatten(mesh);
        if idx.is_empty() {
            self.sections.remove(&key);
            return;
        }
        let gpu_mesh = self.gpu.upload(&verts, &idx);
        self.sections.insert(key, Section { mesh: gpu_mesh, offset: world_offset, lod: key.lod });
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

    /// Icon quads for items and the journal. The live UI path still draws text
    /// through `UiFrame`; this is the hook Phase 1A/1B will fill.
    pub fn draw_icon(&mut self, _slot: u32, _x: f32, _y: f32, _w: f32, _h: f32) {}

    pub fn section_count(&self) -> usize {
        self.sections.len()
    }

    pub fn triangle_count(&self) -> u32 {
        let mut n = self.sections.values().map(|s| s.mesh.n_idx / 3).sum();
        if let Some(e) = &self.entities {
            n += e.n_idx / 3;
        }
        n
    }

    pub fn frame(&mut self, cam: [f32; 3], vp: [[f32; 4]; 4], inv_vp: [[f32; 4]; 4], ui: &[UiVert], clear: wgpu::Color) -> Result<(), String> {
        self.prepare(cam, vp, inv_vp);
        let RenderWorld { gpu, sections, entities, .. } = self;
        let mut draws: Vec<&GpuMesh> = sections.values().map(|s| &s.mesh).collect();
        if let Some(mesh) = entities.as_ref() {
            draws.push(mesh);
        }
        gpu.render(clear, draws, ui)
    }

    /// Menus that hide the sky (the loading screen) still draw the UI.
    pub fn frame_ui(&mut self, ui: &[UiVert], clear: wgpu::Color) -> Result<(), String> {
        self.gpu.render(clear, std::iter::empty(), ui)
    }

    pub fn frame_rgba(&mut self, cam: [f32; 3], vp: [[f32; 4]; 4], inv_vp: [[f32; 4]; 4], ui: &[UiVert], clear: wgpu::Color) -> Result<Vec<u8>, String> {
        self.prepare(cam, vp, inv_vp);
        let RenderWorld { gpu, sections, entities, .. } = self;
        let mut draws: Vec<&GpuMesh> = sections.values().map(|s| &s.mesh).collect();
        if let Some(mesh) = entities.as_ref() {
            draws.push(mesh);
        }
        gpu.render_rgba(clear, draws, ui)
    }

    fn prepare(&mut self, cam: [f32; 3], vp: [[f32; 4]; 4], inv_vp: [[f32; 4]; 4]) {
        self.inv_vp = inv_vp;
        let _kept_for_the_next_shader = self.inv_vp;
        let sky = self.sky;
        let gpu = &self.gpu;
        for section in self.sections.values() {
            let uni = section_uni(vp, cam, section.offset, sky, section.lod);
            gpu.write_uni(&section.mesh, &uni);
        }
        if let Some(mesh) = &self.entities {
            let uni = section_uni(vp, [0.0; 3], [0.0; 3], sky, 0);
            gpu.write_uni(mesh, &uni);
        }
    }

}

fn section_uni(vp: [[f32; 4]; 4], cam: [f32; 3], offset: [f32; 3], sky: Atmosphere, lod: u8) -> FrameUni {
    // Group 0 is vp / camera / atmosphere. Group 1 is `offset` (the section
    // origin). The live shader adds them: position + (origin - camera).
    FrameUni {
        vp,
        offset: [offset[0] - cam[0], offset[1] - cam[1], offset[2] - cam[2], 28.0],
        fog: [sky.fog[0], sky.fog[1], sky.fog[2], if lod == 0 { 150.0 } else { 220.0 }],
        sun: [sky.sun_color[0], sky.sun_color[1], sky.sun_color[2], 0.0],
    }
}

fn flatten(mesh: &MeshData) -> (Vec<Vert>, Vec<u32>) {
    let mut verts = Vec::new();
    let mut idx = Vec::new();
    for part in [&mesh.opaque, &mesh.cutout, &mesh.translucent] {
        let base = verts.len() as u32;
        verts.extend_from_slice(&part.verts);
        idx.extend(part.idx.iter().map(|i| i + base));
    }
    (verts, idx)
}
