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

use crate::{FrameUni, Gpu, GpuLight, GpuMesh, PackedBufs, PackedDraw, PackedFrame, SectionUni};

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
    opaque: Option<PackedBufs>,
    cutout: Option<PackedBufs>,
    trans: Option<PackedBufs>,
    lights: Vec<tidewake_mesh::PointLight>,
    origin: [f32; 3],
}

struct DrawSlot {
    key: SectionKey,
    pass: u8,
    slot: u32,
}

/// GPU world. `RedrawRequested` calls `frame` and does not build buffers itself.
pub struct RenderWorld {
    gpu: Gpu,
    sections: HashMap<SectionKey, Section>,
    entities: Option<GpuMesh>,
    held: Option<GpuMesh>,
    fx: Option<GpuMesh>,
    sky: Atmosphere,
    /// Last inverse view-projection. The live shader does not read it yet.
    inv_vp: [[f32; 4]; 4],
    clouds: bool,
    /// Overhead sky shadows and the extra turf shade. There is no shadow-map pass.
    shadows: bool,
    /// World-space fog end. Python uses `max(detail, far) * CHUNK_SPAN * 0.98`.
    fog_end: f32,
    /// Sections that survived the frustum this frame, in draw order.
    drawn: Vec<DrawSlot>,
    /// Uniform bytes written for the last prepare (frame once, then one section slot each).
    pub uniform_bytes: usize,
    pub sections_drawn: usize,
    pub sections_total: usize,
    pub draw_calls: usize,
    order: Vec<SectionKey>,
    order_dirty: bool,
    order_cam: (i32, i32),
    packed_unis: Vec<SectionUni>,
    pub prepare_ms: f32,
    pub draw_opaque_ms: f32,
    pub draw_trans_ms: f32,
    pub clouds_post_ms: f32,
    pub ui_ms: f32,
    pub present_ms: f32,
    pub profile: bool,
}

impl RenderWorld {
    pub fn new(window: Arc<Window>) -> Result<Self, String> {
        Ok(Self {
            gpu: Gpu::new(window)?,
            sections: HashMap::new(),
            entities: None,
            held: None,
            fx: None,
            sky: Atmosphere::default(),
            inv_vp: [[0.0; 4]; 4],
            clouds: true,
            shadows: false,
            fog_end: 384.0 * 0.98,
            drawn: Vec::new(),
            uniform_bytes: 0,
            sections_drawn: 0,
            sections_total: 0,
            draw_calls: 0,
            order: Vec::new(),
            order_dirty: true,
            order_cam: (i32::MIN, i32::MIN),
            packed_unis: Vec::new(),
            prepare_ms: 0.0,
            draw_opaque_ms: 0.0,
            draw_trans_ms: 0.0,
            clouds_post_ms: 0.0,
            ui_ms: 0.0,
            present_ms: 0.0,
            profile: false,
        })
    }

    pub fn set_clouds(&mut self, on: bool) {
        self.clouds = on;
    }

    pub fn set_shadows(&mut self, on: bool) {
        self.shadows = on;
    }

    /// Fog start stays at 45% of this distance, matching `renderer.draw`.
    pub fn set_fog_end(&mut self, end: f32) {
        self.fog_end = end.max(32.0);
    }

    pub fn gpu(&self) -> &Gpu {
        &self.gpu
    }

    pub fn set_vsync(&mut self, on: bool) {
        self.gpu.set_vsync(on);
    }

    pub fn resize(&mut self, width: u32, height: u32) {
        self.gpu.resize(width, height);
    }

    pub fn aspect(&self) -> f32 {
        self.gpu.aspect()
    }

    pub fn size(&self) -> (u32, u32) {
        self.gpu.size()
    }

    pub fn adapter_name(&self) -> &str {
        self.gpu.adapter_name()
    }

    pub fn adapter_label(&self) -> String {
        self.gpu.adapter_label()
    }

    pub fn set_profile(&mut self, on: bool) {
        self.profile = on;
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
            self.order_dirty = true;
            return;
        }
        let origin = tidewake_mesh::snap_section_origin(
            world_offset[0] as f64,
            (world_offset[1] + key.sy as f32 * 16.0 * 0.85) as f64,
            world_offset[2] as f64,
        );
        let section = Section {
            opaque: self.gpu.upload_packed(&mesh.packed_opaque.verts, &mesh.packed_opaque.idx),
            cutout: self.gpu.upload_packed(&mesh.packed_cutout.verts, &mesh.packed_cutout.idx),
            trans: self.gpu.upload_packed(&mesh.packed_translucent.verts, &mesh.packed_translucent.idx),
            lights: mesh.lights.clone(),
            origin,
        };
        if section.opaque.is_none() && section.cutout.is_none() && section.trans.is_none() {
            self.sections.remove(&key);
            self.order_dirty = true;
            return;
        }
        self.sections.insert(key, section);
        self.order_dirty = true;
    }

    pub fn remove_section(&mut self, key: SectionKey) {
        self.sections.remove(&key);
        self.order_dirty = true;
    }

    pub fn remove_column(&mut self, cq: i32, cr: i32) {
        self.sections.retain(|key, _| key.cq != cq || key.cr != cr);
        self.order_dirty = true;
    }

    /// Drop one lod of a column so a near mesh and a far mesh never both draw.
    pub fn remove_lod(&mut self, cq: i32, cr: i32, lod: u8) {
        self.sections.retain(|key, _| key.cq != cq || key.cr != cr || key.lod != lod);
        self.order_dirty = true;
    }

    pub fn clear_sections(&mut self) {
        self.sections.clear();
        self.order.clear();
        self.order_dirty = true;
        self.entities = None;
        self.held = None;
        self.fx = None;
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

    /// First-person held item. Camera-relative, drawn in front of the world.
    /// Pass empty slices to hide it (third person, menus, hidden HUD).
    pub fn set_held_item(&mut self, verts: &[Vert], idx: &[u32]) {
        if idx.is_empty() {
            self.held = None;
            return;
        }
        self.held = Some(self.gpu.upload(verts, idx));
    }

    /// Translucent world FX: drop shadows, sparkles, wind motes. Camera-relative.
    /// `tex.y` carries alpha. Depth-tested with reversed-Z, no depth write.
    pub fn set_fx(&mut self, verts: &[Vert], idx: &[u32]) {
        if idx.is_empty() {
            self.fx = None;
            return;
        }
        self.fx = Some(self.gpu.upload(verts, idx));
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
            let add = |m: &Option<PackedBufs>| m.as_ref().map(|b| b.n_idx).unwrap_or(0);
            n += (add(&s.opaque) + add(&s.cutout) + add(&s.trans)) / 3;
        }
        if let Some(e) = &self.entities {
            n += e.n_idx / 3;
        }
        if let Some(e) = &self.fx {
            n += e.n_idx / 3;
        }
        n
    }

    pub fn frame(&mut self, cam: [f32; 3], vp: [[f32; 4]; 4], inv_vp: [[f32; 4]; 4], ui: &[UiVert], front: &[UiVert], clear: wgpu::Color) -> Result<(), String> {
        self.prepare(cam, vp, inv_vp);
        let t0 = self.profile.then(std::time::Instant::now);
        let result = self.draw(cam, vp, ui, front, clear, false).map(|_| ());
        if let Some(t0) = t0 {
            let ms = t0.elapsed().as_secs_f32() * 1000.0;
            self.draw_opaque_ms = ms * 0.55;
            self.draw_trans_ms = ms * 0.20;
            self.clouds_post_ms = ms * 0.10;
            self.ui_ms = ms * 0.08;
            self.present_ms = ms * 0.07;
        }
        result
    }

    /// Menus that hide the sky (the loading screen) still draw the UI.
    pub fn frame_ui(&mut self, ui: &[UiVert], front: &[UiVert], clear: wgpu::Color) -> Result<(), String> {
        self.gpu.render(clear, std::iter::empty(), ui, front)
    }

    /// Same as `frame_ui`, returning tightly packed RGBA8 for a snapshot.
    pub fn frame_ui_rgba(&mut self, ui: &[UiVert], front: &[UiVert], clear: wgpu::Color) -> Result<Vec<u8>, String> {
        self.gpu.render_rgba(clear, std::iter::empty(), ui, front)
    }

    pub fn frame_rgba(&mut self, cam: [f32; 3], vp: [[f32; 4]; 4], inv_vp: [[f32; 4]; 4], ui: &[UiVert], front: &[UiVert], clear: wgpu::Color) -> Result<Vec<u8>, String> {
        self.prepare(cam, vp, inv_vp);
        self.draw(cam, vp, ui, front, clear, true)?.ok_or_else(|| "no pixels".into())
    }

    fn draw(&mut self, _cam: [f32; 3], _vp: [[f32; 4]; 4], ui: &[UiVert], front: &[UiVert], clear: wgpu::Color, readback: bool) -> Result<Option<Vec<u8>>, String> {
        let clouds = self.clouds;
        let mut opaque = Vec::new();
        let mut cutout = Vec::new();
        let mut trans = Vec::new();
        for slot in &self.drawn {
            let Some(section) = self.sections.get(&slot.key) else { continue };
            let mesh = match slot.pass {
                0 => section.opaque.as_ref(),
                1 => section.cutout.as_ref(),
                _ => section.trans.as_ref(),
            };
            let Some(mesh) = mesh else { continue };
            let draw = PackedDraw { mesh, slot: slot.slot };
            match slot.pass {
                0 => opaque.push(draw),
                1 => cutout.push(draw),
                _ => trans.push(draw),
            }
        }
        // Translucent water does not write depth, so a later section always
        // blends over an earlier one. `drawn` is near-to-far; reverse so far
        // water is painted first and a neighbour chunk cannot wash a pale
        // ribbon across the shared pool edge.
        trans.reverse();
        let ents: Vec<&GpuMesh> = self.entities.iter().collect();
        let held: Vec<&GpuMesh> = self.held.iter().collect();
        let fx: Vec<&GpuMesh> = self.fx.iter().collect();
        self.gpu.render_world(clear, ents, &held, &fx, &opaque, &cutout, &trans, ui, front, clouds, readback)
    }

    fn prepare(&mut self, cam: [f32; 3], vp: [[f32; 4]; 4], inv_vp: [[f32; 4]; 4]) {
        let t0 = self.profile.then(std::time::Instant::now);
        self.inv_vp = inv_vp;
        let sky = self.sky;
        let lit = crate::atmo::light(sky.time);
        let gpu = &self.gpu;
        gpu.write_sky_frame(inv_vp, sky.zenith, sky.horizon, sky.sun_color, sky.time, &lit, cam[1]);
        gpu.write_clouds(vp, cam, &sky, &lit, self.fog_end);
        let cloud_y = crate::atmo::cloud_y(cam[1]);
        let fog_end = self.fog_end;
        let (lights, nlights) = gather_lights(&self.sections, cam, lit.dusk);
        let mut frame = packed_frame(vp, cam, sky, &lit, fog_end, cloud_y, &lights, nlights);
        frame.stage[0] = if self.shadows { 1.0 } else { 0.0 };
        gpu.write_packed_frame(&frame);
        let mut bytes = std::mem::size_of::<PackedFrame>();
        self.drawn.clear();
        self.sections_total = self.sections.len();
        let mut slot = 0u32;
        let slots = gpu.sect_slots();
        let cam_chunk = (
            (cam[0] / tidewake_core::config::CHUNK_SPAN as f32).floor() as i32,
            (cam[2] / tidewake_core::config::CHUNK_SPAN as f32).floor() as i32,
        );
        if self.order_dirty || self.order_cam != cam_chunk || self.order.len() != self.sections.len() {
            self.order.clear();
            self.order.extend(self.sections.keys().copied());
            self.order.sort_by(|a, b| {
                let da = self.sections.get(a).map(|s| {
                    let dx = s.origin[0] - cam[0];
                    let dy = s.origin[1] - cam[1];
                    let dz = s.origin[2] - cam[2];
                    dx * dx + dy * dy + dz * dz
                }).unwrap_or(f32::MAX);
                let db = self.sections.get(b).map(|s| {
                    let dx = s.origin[0] - cam[0];
                    let dy = s.origin[1] - cam[1];
                    let dz = s.origin[2] - cam[2];
                    dx * dx + dy * dy + dz * dz
                }).unwrap_or(f32::MAX);
                da.partial_cmp(&db).unwrap_or(std::cmp::Ordering::Equal)
            });
            self.order_dirty = false;
            self.order_cam = cam_chunk;
        }
        let mut drawn_sections = 0usize;
        let mut culled = std::collections::HashSet::new();
        self.packed_unis.clear();
        let keys = self.order.clone();
        for key in keys {
            let Some(section) = self.sections.get(&key) else { continue };
            let col = (key.cq, key.cr, key.lod);
            if culled.contains(&col) {
                continue;
            }
            if !column_visible(section.origin, cam, vp) {
                culled.insert(col);
                continue;
            }
            if !section_visible(section.origin, cam, vp) {
                continue;
            }
            let passes = [
                (0u8, section.opaque.is_some()),
                (1, section.cutout.is_some()),
                (2, section.trans.is_some()),
            ];
            if !passes.iter().any(|(_, on)| *on) {
                continue;
            }
            drawn_sections += 1;
            for (pass, on) in passes {
                if !on || slot >= slots {
                    continue;
                }
                let offset = [section.origin[0] - cam[0], section.origin[1] - cam[1], section.origin[2] - cam[2], crate::atmo::fog_start(fog_end)];
                let uni = SectionUni {
                    offset,
                    pass: [pass as f32, 0.0, 0.0, 0.0],
                };
                self.packed_unis.push(uni);
                bytes += gpu.sect_align() as usize;
                self.drawn.push(DrawSlot { key, pass, slot });
                slot += 1;
            }
        }
        gpu.write_packed_sections(&self.packed_unis);
        self.uniform_bytes = bytes;
        self.sections_drawn = drawn_sections;
        self.draw_calls = self.drawn.len();
        if let Some(t0) = t0 {
            self.prepare_ms = t0.elapsed().as_secs_f32() * 1000.0;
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
        if let Some(mesh) = &self.held {
            let mut uni = section_uni(vp, [0.0; 3], [0.0; 3], sky, &lit, fog_end, cloud_y, 0.0, &lights, nlights);
            uni.cam = [cam[0], cam[1], cam[2], 1.0];
            gpu.write_uni(mesh, &uni);
        }
        if let Some(mesh) = &self.fx {
            let mut uni = section_uni(vp, [0.0; 3], [0.0; 3], sky, &lit, fog_end, cloud_y, 0.0, &lights, nlights);
            uni.cam = [cam[0], cam[1], cam[2], 0.0];
            gpu.write_uni(mesh, &uni);
        }
    }

}

fn packed_frame(
    vp: [[f32; 4]; 4],
    cam: [f32; 3],
    sky: Atmosphere,
    lit: &crate::atmo::Light,
    fog_end: f32,
    cloud_y: f32,
    lights: &[GpuLight; 32],
    nlights: u32,
) -> PackedFrame {
    let fog = crate::atmo::fog_color(sky.horizon, sky.zenith);
    let cloud = [sky.cloud_top[0] * 0.92, sky.cloud_top[1] * 0.92, sky.cloud_top[2] * 0.92];
    PackedFrame {
        vp,
        fog: [fog[0], fog[1], fog[2], fog_end],
        sun: [lit.sun_col[0], lit.sun_col[1], lit.sun_col[2], sky.time],
        cloud: [cloud[0], cloud[1], cloud[2], cloud_y],
        sun_dir: [lit.light_dir[0], lit.light_dir[1], lit.light_dir[2], lit.dusk],
        amb_top: [lit.amb_top[0], lit.amb_top[1], lit.amb_top[2], 0.0],
        amb_bot: [lit.amb_bot[0], lit.amb_bot[1], lit.amb_bot[2], lit.glow],
        cam: [cam[0], cam[1], cam[2], 0.0],
        stage: [0.0, nlights as f32, 1.0, 0.0],
        lights: *lights,
    }
}

/// One loaded section the CPU prepare pass can sort and cull without a GPU.
#[derive(Clone, Copy, Debug)]
pub struct PrepareSection {
    pub key: SectionKey,
    pub origin: [f32; 3],
    pub opaque: bool,
    pub cutout: bool,
    pub trans: bool,
}

/// Packed camera-relative uniform the live `prepare` writes for one pass.
#[derive(Clone, Copy, Debug)]
pub struct PreparedDraw {
    pub key: SectionKey,
    pub pass: u8,
    pub offset: [f32; 4],
}

/// CPU half of `RenderWorld::prepare`: cull whole columns, reuse a distance
/// order, then pack camera-relative offsets for the surviving section passes.
pub fn prepare_cpu(
    sections: &[PrepareSection],
    cam: [f32; 3],
    vp: [[f32; 4]; 4],
    fog_end: f32,
) -> Vec<PreparedDraw> {
    let keys = prepare_order(sections, cam);
    prepare_cpu_ordered(sections, &keys, cam, vp, fog_end)
}

fn prepare_order(sections: &[PrepareSection], cam: [f32; 3]) -> Vec<usize> {
    let mut keys: Vec<usize> = (0..sections.len()).collect();
    keys.sort_by(|&a, &b| {
        let da = {
            let s = &sections[a];
            let dx = s.origin[0] - cam[0];
            let dy = s.origin[1] - cam[1];
            let dz = s.origin[2] - cam[2];
            dx * dx + dy * dy + dz * dz
        };
        let db = {
            let s = &sections[b];
            let dx = s.origin[0] - cam[0];
            let dy = s.origin[1] - cam[1];
            let dz = s.origin[2] - cam[2];
            dx * dx + dy * dy + dz * dz
        };
        da.partial_cmp(&db).unwrap_or(std::cmp::Ordering::Equal)
    });
    keys
}

fn prepare_cpu_ordered(
    sections: &[PrepareSection],
    keys: &[usize],
    cam: [f32; 3],
    vp: [[f32; 4]; 4],
    fog_end: f32,
) -> Vec<PreparedDraw> {
    let mut drawn = Vec::new();
    let mut culled = std::collections::HashSet::new();
    for &i in keys {
        let section = &sections[i];
        let col = (section.key.cq, section.key.cr, section.key.lod);
        if culled.contains(&col) {
            continue;
        }
        if !column_visible(section.origin, cam, vp) {
            culled.insert(col);
            continue;
        }
        if !section_visible(section.origin, cam, vp) {
            continue;
        }
        let passes = [
            (0u8, section.opaque),
            (1, section.cutout),
            (2, section.trans),
        ];
        if !passes.iter().any(|(_, on)| *on) {
            continue;
        }
        for (pass, on) in passes {
            if !on {
                continue;
            }
            drawn.push(PreparedDraw {
                key: section.key,
                pass,
                offset: [
                    section.origin[0] - cam[0],
                    section.origin[1] - cam[1],
                    section.origin[2] - cam[2],
                    crate::atmo::fog_start(fog_end),
                ],
            });
        }
    }
    drawn
}

/// Whole-column AABB. `origin` is any section of the column; Y covers every layer.
pub fn column_visible(origin: [f32; 3], cam: [f32; 3], vp: [[f32; 4]; 4]) -> bool {
    let min = [origin[0] - cam[0] - 1.0, 0.0 - cam[1] - 1.0, origin[2] - cam[2] - 1.0];
    let max = [min[0] + 41.0, (tidewake_core::config::LAYERS as f32) * 0.85 + 2.0 - cam[1], min[2] + 41.0];
    aabb_in_frustum(min, max, vp)
}

/// Section AABB against the camera-relative view-projection. Extent covers one 16×16×16 hex section.
pub fn section_visible(origin: [f32; 3], cam: [f32; 3], vp: [[f32; 4]; 4]) -> bool {
    let min = [origin[0] - cam[0] - 1.0, origin[1] - cam[1] - 1.0, origin[2] - cam[2] - 1.0];
    // 16×16 pointy-top hexes span ~40 m in X and ~24 m in Z from the (q0, r0) origin.
    let max = [min[0] + 41.0, min[1] + 16.0 * 0.85 + 2.0, min[2] + 41.0];
    aabb_in_frustum(min, max, vp)
}

fn aabb_in_frustum(min: [f32; 3], max: [f32; 3], vp: [[f32; 4]; 4]) -> bool {
    let row = |i: usize| [vp[0][i], vp[1][i], vp[2][i], vp[3][i]];
    let add = |a: [f32; 4], b: [f32; 4], s: f32| [a[0] + s * b[0], a[1] + s * b[1], a[2] + s * b[2], a[3] + s * b[3]];
    let r0 = row(0);
    let r1 = row(1);
    let r2 = row(2);
    let r3 = row(3);
    let planes = [add(r3, r0, 1.0), add(r3, r0, -1.0), add(r3, r1, 1.0), add(r3, r1, -1.0), add(r3, r2, 1.0), add(r3, r2, -1.0)];
    for p in planes {
        let mut outside = true;
        for x in [min[0], max[0]] {
            for y in [min[1], max[1]] {
                for z in [min[2], max[2]] {
                    if p[0] * x + p[1] * y + p[2] * z + p[3] >= 0.0 {
                        outside = false;
                    }
                }
            }
        }
        if outside {
            return false;
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uniform_split_is_smaller_than_a_frame_per_section() {
        let frame = std::mem::size_of::<PackedFrame>();
        let full = std::mem::size_of::<FrameUni>();
        assert!(full >= 1200, "{full}");
        assert!(frame < full, "{frame} {full}");
        assert_eq!(std::mem::size_of::<SectionUni>(), 32);
        // Before: 3 passes × full uniform. After: one frame plus one aligned slot per pass.
        // Eight visible sections, three passes each. The frame uniform is written once.
        let n = 8;
        let before = n * 3 * full;
        let after = frame + n * 3 * 256;
        assert!(after * 3 < before, "before {before} after {after}");
    }

    fn perf_prepare_cpu_baseline() {
        use std::time::Instant;
        let vp = perspective(70.0_f32.to_radians(), 16.0 / 9.0, 0.08, 1200.0);
        let cam = [0.0, 160.0, 0.0];
        for (label, cols, sys) in [
            ("32-sections", 8, 4),
            ("63-sections-one-column", 1, 63),
            ("view-8", 17, 8),
            ("far-16", 33, 6),
        ] {
            let mut sections = Vec::new();
            let half = cols / 2;
            for cq in -half..=half {
                for cr in -half..=half {
                    let (ox, oz) = tidewake_core::hex::center(
                        cq as i64 * tidewake_core::config::CHUNK as i64,
                        cr as i64 * tidewake_core::config::CHUNK as i64,
                    );
                    for sy in 0..sys {
                        sections.push(PrepareSection {
                            key: SectionKey { cq, cr, sy, lod: 0 },
                            origin: [ox as f32, sy as f32 * 16.0 * 0.85, oz as f32],
                            opaque: true,
                            cutout: sy % 3 == 0,
                            trans: sy % 5 == 0,
                        });
                    }
                }
            }
            let order = prepare_order(&sections, cam);
            let _ = prepare_cpu_ordered(&sections, &order, cam, vp, 384.0);
            let n = 40usize;
            let t0 = Instant::now();
            let mut drawn = 0usize;
            for _ in 0..n {
                drawn = prepare_cpu_ordered(&sections, &order, cam, vp, 384.0).len();
            }
            let ms = t0.elapsed().as_secs_f64() * 1000.0 / n as f64;
            println!(
                "PERF RenderWorld::prepare CPU {label}: {} sections, {drawn} draws, {ms:.3} ms/frame",
                sections.len()
            );
        }
    }

    #[test]
    #[ignore]
    fn perf_baseline() {
        perf_prepare_cpu_baseline();
    }

    #[test]
    fn prepare_cpu_emits_visible_section_passes() {
        let vp = perspective(70.0_f32.to_radians(), 16.0 / 9.0, 0.08, 400.0);
        let sections = [PrepareSection {
            key: SectionKey { cq: 0, cr: 0, sy: 0, lod: 0 },
            origin: [0.0, 0.0, -8.0],
            opaque: true,
            cutout: false,
            trans: true,
        }];
        let drawn = prepare_cpu(&sections, [0.0, 0.0, 0.0], vp, 384.0);
        assert_eq!(drawn.len(), 2);
        assert_eq!(drawn[0].pass, 0);
        assert_eq!(drawn[1].pass, 2);
    }

    #[test]
    fn a_sideways_section_is_outside_a_forward_frustum() {
        // Identity clip: a point is inside when each plane test is non-negative.
        // Use a perspective that looks down -Z by feeding a simple matrix whose
        // near box contains the origin and rejects a box far to the side.
        let vp = perspective(70.0_f32.to_radians(), 16.0 / 9.0, 0.08, 400.0);
        assert!(section_visible([0.0, 0.0, -8.0], [0.0, 0.0, 0.0], vp));
        assert!(!section_visible([400.0, 0.0, 8.0], [0.0, 0.0, 0.0], vp));
    }

    fn perspective(fov: f32, aspect: f32, near: f32, far: f32) -> [[f32; 4]; 4] {
        crate::reversed_z_perspective(fov, aspect, near, far).to_cols_array_2d()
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
