//! Tidewake 2.1. Fly a generated v6 sky: hex islands, fog, near and far meshes.
//!
//! Release builds on Windows are a windowed app: double-clicking Tidewake.exe
//! does not open a console. Panics are written to tidewake-error.log.

#![cfg_attr(all(not(debug_assertions), target_os = "windows"), windows_subsystem = "windows")]

mod figure;
mod music;
mod pool;

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Instant;

use glam::{Mat4, Vec3, Vec4};
use tidewake_core::chunk::{self, Chunk};
use tidewake_core::columns::Generator;
use tidewake_core::config::{CHUNK, FOV_DEG, LAYER, REACH, VERSION};
use tidewake_core::hex::{center, cell_at, chunk_of};
use tidewake_core::lesson;
use tidewake_core::mobs::Mob;
use tidewake_core::mine;
use tidewake_core::player::{raycast, Cells, Player};
use tidewake_core::glimmer::Glimmer;
use tidewake_core::save::{self, SkySave};
use tidewake_core::stations::{Chest, Kiln};
use tidewake_core::tide;
use tidewake_core::farm;
use tidewake_core::fish;
use tidewake_core::path;
use tidewake_core::settings::Settings;
use winit::application::ApplicationHandler;
use winit::dpi::LogicalSize;
use winit::event::{DeviceEvent, ElementState, MouseButton, MouseScrollDelta, WindowEvent};
use winit::event_loop::{ActiveEventLoop, EventLoop};
use winit::keyboard::{KeyCode, PhysicalKey};
use winit::window::{CursorGrabMode, Window, WindowId};

use tidewake_render::{FrameUni, Gpu, GpuMesh};
use tidewake_ui::{Button, Fonts, Writer};
const GEN_PER_FRAME: usize = 2;
const UPLOAD_PER_FRAME: usize = 3;

struct Keys {
    w: bool,
    a: bool,
    s: bool,
    d: bool,
    up: bool,
    /// C, and Shift while flying: move down.
    down: bool,
    /// Shift: crouch on the ground. Also stops a right-click from using a block.
    crouch: bool,
    /// Ctrl: sprint.
    fast: bool,
    mine: bool,
    place: bool,
}

struct Cam {
    x: f64,
    y: f64,
    z: f64,
    yaw: f32,
    pitch: f32,
}

struct Slot {
    cpu: Chunk,
    gpu: Option<GpuMesh>,
    /// Section meshes built on a worker. Uploaded as-is, then dropped.
    ready: Option<tidewake_mesh::CpuMesh>,
    lod: bool,
    dirty: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Screen {
    Title,
    Skies,
    NewSky,
    Settings,
    Loading,
    Play,
    Pause,
    Journal,
    Backpack,
}

struct Game {
    gen: Generator,
    cam: Cam,
    keys: Keys,
    grabbed: bool,
    chunks: HashMap<(i32, i32), Slot>,
    last: Instant,
    fps_t: f32,
    fps_n: u32,
    shown_fps: f32,
    gen_ms: f32,
    screen: Screen,
    player: Player,
    tutorial: bool,
    fonts: Fonts,
    mouse: [f32; 2],
    clicked: bool,
    seed_text: String,
    load_err: Option<String>,
    quit: bool,
    jump_edge: bool,
    /// 0 first person, 1 behind, 2 in front. Starts behind so the wanderer is in view.
    cam_view: u8,
    time: f32,
    figure_gpu: Option<GpuMesh>,
    save: SkySave,
    spawn: (f64, f64, f64),
    listed: Vec<String>,
    music: Option<music::Music>,
    mobs: Vec<Mob>,
    mobs_ready: bool,
    cloud_gpu: Option<GpuMesh>,
    mob_gpu: Option<GpuMesh>,
    glimmer: Glimmer,
    motes: Vec<(f64, f64, f64)>,
    mining: Option<((i64, i64, i32), f32)>,
    panel: Option<Panel>,
    settings: Settings,
    slider: usize,
    cast: Option<fish::Cast>,
    command: Option<String>,
    menu_from: Screen,
    journal_tab: usize,
    look_sens: f32,
    invert_y: bool,
    crops: Vec<(i64, i64, i32, f32)>,
    /// Title and menus show a live generated sky behind the buttons.
    menu_world: bool,
    load_frac: f32,
    /// F4. Flying (F) is only available once this is on, matching 1.4.6.
    dev: bool,
    show_debug: bool,
    hide_hud: bool,
    pool: pool::Pool,
    queued: std::collections::HashSet<(i32, i32)>,
    world_version: u64,
    edit_version: u64,
    cache: tidewake_core::cache::ChunkCache,
    acc: f32,
    prev_feet: (f64, f64, f64),
    render_feet: (f64, f64, f64),
}


#[derive(Clone, Copy)]
enum Panel {
    Kiln(usize),
    Chest(usize),
}

struct App {
    window: Option<Arc<Window>>,
    gpu: Option<Gpu>,
    game: Option<Game>,
    frames: u32,
    frame_limit: Option<u32>,
}

impl App {
    fn new() -> Self {
        let frame_limit = std::env::var("TIDEWAKE_FRAMES").ok().and_then(|s| s.parse().ok());
        Self { window: None, gpu: None, game: None, frames: 0, frame_limit }
    }
}

impl Cells for Game {
    fn get(&self, q: i64, r: i64, y: i32) -> u8 {
        let (cq, cr) = chunk_of(q, r);
        let lq = q.rem_euclid(CHUNK as i64) as i32;
        let lr = r.rem_euclid(CHUNK as i64) as i32;
        self.chunks.get(&(cq, cr)).map(|s| s.cpu.get(lq, y, lr)).unwrap_or(0)
    }

    fn meta(&self, q: i64, r: i64, y: i32) -> u8 {
        let (cq, cr) = chunk_of(q, r);
        let lq = q.rem_euclid(CHUNK as i64) as i32;
        let lr = r.rem_euclid(CHUNK as i64) as i32;
        self.chunks.get(&(cq, cr)).map(|s| s.cpu.get_meta(lq, y, lr)).unwrap_or(0)
    }
}

impl Game {
    fn boot() -> Self {
        let mut game = Self {
            gen: Generator::new(7, Settings::default()),
            cam: Cam { x: 0.0, y: 40.0, z: 0.0, yaw: 0.4, pitch: 0.0 },
            keys: Keys { w: false, a: false, s: false, d: false, up: false, down: false, crouch: false, fast: false, mine: false, place: false },
            grabbed: false,
            chunks: HashMap::new(),
            last: Instant::now(),
            fps_t: 0.0,
            fps_n: 0,
            shown_fps: 0.0,
            gen_ms: 0.0,
            screen: Screen::Title,
            player: Player::at_feet(0.0, 40.0, 0.0),
            tutorial: false,
            fonts: Fonts::load(),
            mouse: [0.0, 0.0],
            clicked: false,
            seed_text: String::new(),
            load_err: None,
            quit: false,
            jump_edge: false,
            cam_view: 1,
            time: 0.0,
            figure_gpu: None,
            save: SkySave::fresh("unsaved", 7, false, 0.0, 40.0, 0.0),
            spawn: (0.0, 40.0, 0.0),
            listed: Vec::new(),
            music: None,
            mobs: Vec::new(),
            mobs_ready: false,
            cloud_gpu: None,
            mob_gpu: None,
            glimmer: Glimmer::default(),
            motes: Vec::new(),
            mining: None,
            panel: None,
            settings: Settings::default(),
            slider: 0,
            cast: None,
            command: None,
            menu_from: Screen::Title,
            journal_tab: 0,
            look_sens: 1.0,
            invert_y: false,
            crops: Vec::new(),
            menu_world: false,
            load_frac: 0.0,
            dev: false,
            show_debug: false,
            hide_hud: false,
            pool: pool::Pool::new(),
            queued: std::collections::HashSet::new(),
            world_version: 1,
            edit_version: 0,
            cache: tidewake_core::cache::ChunkCache::new(48),
            acc: 0.0,
            prev_feet: (0.0, 40.0, 0.0),
            render_feet: (0.0, 40.0, 0.0),
        };
        match std::env::var("TIDEWAKE_PLAY").ok().as_deref() {
            Some("tutorial") => game.begin(true, 1),
            Some("sky") => game.begin(false, 7),
            _ => {
                game.music = music::Music::menu();
            }
        }
        match std::env::var("TIDEWAKE_SCREEN").ok().as_deref() {
            Some("skies") => {
                game.listed = save::list(&save::skies_dir());
                game.screen = Screen::Skies;
            }
            Some("settings") => game.screen = Screen::Settings,
            Some("newsky") => game.screen = Screen::NewSky,
            _ => {}
        }
        if std::env::var("TIDEWAKE_VIEW").ok().as_deref() == Some("third") {
            game.cam_view = 1;
        }
        game
    }

    fn begin(&mut self, tutorial: bool, seed: i64) {
        self.tutorial = tutorial;
        self.forget_world();
        self.menu_world = false;
        self.load_frac = 0.0;
        self.load_err = None;
        self.screen = Screen::Loading;
        if tutorial {
            let (x, y, z) = lesson::spawn();
            self.player = Player::at_feet(x, y, z);
            log::info!("lesson island at {x:.1}, {y:.1}, {z:.1}");
        } else {
            self.gen = Generator::new(seed, self.settings);
            let (x, _y, z) = chunk::find_spawn(&self.gen);
            let (q, r) = cell_at(x, z);
            let col = self.gen.sample(q, r);
            let feet = (col.top as f64 + 1.0) * LAYER + 0.02;
            self.player = Player::at_feet(x, feet, z);
            log::info!("new sky seed {seed} at {x:.1}, feet {feet:.1}, {z:.1}");
        }
        self.player.yaw = 0.4;
        self.player.pitch = -0.15;
        self.spawn = (self.player.x, self.player.y, self.player.z);
        self.prev_feet = (self.player.x, self.player.y, self.player.z);
        self.render_feet = self.prev_feet;
        let name = if tutorial { "the-lesson".into() } else { format!("sky-{seed}") };
        self.save = SkySave::fresh(name, seed, tutorial, self.player.x, self.player.y, self.player.z);
        self.music = music::Music::start();
        self.sync_cam();
    }

    fn store_player_in_save(&mut self) {
        self.save.x = self.player.x;
        self.save.y = self.player.y;
        self.save.z = self.player.z;
        self.save.yaw = self.player.yaw;
        self.save.pitch = self.player.pitch;
    }

    fn apply_save_to_player(&mut self) {
        self.player.x = self.save.x;
        self.player.y = self.save.y;
        self.player.z = self.save.z;
        self.player.yaw = self.save.yaw;
        self.player.pitch = self.save.pitch;
        self.sync_cam();
    }

    fn load_named(&mut self, name: &str) {
        let Ok(saved) = save::read(&save::skies_dir(), name) else { return };
        self.begin(saved.tutorial, saved.seed);
        self.save = saved;
        self.apply_save_to_player();
    }

    fn write_save(&mut self) {
        if self.save.tutorial {
            return;
        }
        self.store_player_in_save();
        if let Err(err) = save::write(&save::skies_dir(), &self.save) {
            log::warn!("could not save: {err}");
        }
    }

    fn sync_cam(&mut self) {
        let (x, y, z) = self.player.eye_pos();
        self.cam.x = x;
        self.cam.y = y;
        self.cam.z = z;
        self.cam.yaw = self.player.yaw;
        self.cam.pitch = self.player.pitch;
    }

    fn step(&mut self, gpu: &Gpu, dt: f32) {
        let menu = matches!(self.screen, Screen::Title | Screen::Skies | Screen::NewSky | Screen::Settings);
        if menu {
            self.ensure_menu_world();
            self.time += dt;
            self.cam.yaw += dt * 0.12;
            self.player.yaw = self.cam.yaw;
        } else if !matches!(self.screen, Screen::Play | Screen::Loading | Screen::Pause | Screen::Journal | Screen::Backpack) {
            return;
        } else {
            self.time += dt;
        }
        self.acc += dt;
        let mut sim_steps = 0;
        while self.acc >= 1.0 / 60.0 && sim_steps < 5 {
            self.acc -= 1.0 / 60.0;
            sim_steps += 1;
        }
        for _ in 0..sim_steps {
            let dt = 1.0 / 60.0;
        if !menu {
        if self.screen == Screen::Play && self.load_err.is_none() {
            self.prev_feet = (self.player.x, self.player.y, self.player.z);
            let fwd = (self.keys.w as i32 as f32) - (self.keys.s as i32 as f32);
            let strafe = (self.keys.d as i32 as f32) - (self.keys.a as i32 as f32);
            let jump_pressed = self.jump_edge;
            self.jump_edge = false;
            let mut player = self.player.clone();
            let down = self.keys.down || (self.keys.crouch && self.player.drifting);
            player.update(self, dt, fwd, strafe, self.keys.up, jump_pressed, down, self.keys.fast, self.keys.crouch);
            self.player = player;
            if !self.player.drifting {
                let moving = self.player.vx.abs() + self.player.vz.abs() > 0.2;
                let moving = moving || self.keys.w || self.keys.a || self.keys.s || self.keys.d;
                self.save.tick(dt, moving, self.keys.fast);
                if self.save.health <= 0.0 {
                    self.player.x = self.spawn.0;
                    self.player.y = self.spawn.1;
                    self.player.z = self.spawn.2;
                    self.player.vx = 0.0;
                    self.player.vy = 0.0;
                    self.player.vz = 0.0;
                    self.save.health = 20.0;
                    self.save.food = 12.0;
                    self.prev_feet = (self.player.x, self.player.y, self.player.z);
                    self.render_feet = self.prev_feet;
                }
                if self.player.landed > 0.0 {
                    self.save.health = (self.save.health - self.player.landed).max(1.0);
                    self.player.landed = 0.0;
                }
                let cloud = tidewake_core::config::CLOUD_SEA as f64 * LAYER - 2.0;
                if self.player.y < cloud && !self.player.drifting {
                    self.player.x = self.spawn.0;
                    self.player.y = self.spawn.1;
                    self.player.z = self.spawn.2;
                    self.player.vx = 0.0;
                    self.player.vy = 0.0;
                    self.player.vz = 0.0;
                    self.prev_feet = (self.player.x, self.player.y, self.player.z);
                    self.render_feet = self.prev_feet;
                    if !self.save.dreamer {
                        self.save.health = (self.save.health - 3.0).max(1.0);
                    }
                }
            }
            self.save.stats.play += dt;
            self.grow_crops(dt);
            self.tick_cast(dt);
            let _ = path::poll(&mut self.save.stats);
            self.sync_cam();
            let dusk = tide::atmosphere(self.time).dusk;
            let (px, py, pz) = (self.player.x, self.player.y, self.player.z);
            let mut mobs = std::mem::take(&mut self.mobs);
            for mob in &mut mobs {
                mob.update(dt, self, px, py, pz, dusk, self.tutorial);
            }
            self.mobs = mobs;
        }
        if self.screen == Screen::Play && !self.mobs_ready {
            self.mobs_ready = true;
            let (x, y, z) = (self.player.x, self.player.y, self.player.z);
            if self.tutorial {
                for (name, line, q, r) in lesson::guides() {
                    let (gx, gz) = tidewake_core::hex::center(q, r);
                    let gy = (lesson::SURFACE as f64 + 1.0) * LAYER;
                    self.mobs.push(Mob::guide(name, line, gx, gy, gz));
                }
                for (kind, q, r, hover, tether) in lesson::cast() {
                    let (mx, mz) = tidewake_core::hex::center(q, r);
                    let my = (lesson::SURFACE as f64 + 1.0 + hover) * LAYER;
                    let mut mob = Mob::new(kind, mx, my, mz, 0.2);
                    mob.tether = Some(tether);
                    mob.home = (mx, my, mz);
                    mob.cruise_y = my;
                    self.mobs.push(mob);
                }
            } else {
                for (i, kind) in ["woolhop", "pebblebeak", "mossback", "islekit", "woolhop", "fairy"].into_iter().enumerate() {
                    let ang = i as f64 * 1.05;
                    self.mobs.push(Mob::new(kind, x + ang.cos() * 8.0, y, z + ang.sin() * 8.0, i as f32));
                }
                self.mobs.push(Mob::new("gloomling", x + 14.0, y, z, 0.0));
                self.mobs.push(Mob::new("skyjelly", x, y + 6.0, z + 10.0, 1.0));
            }
            self.motes.clear();
            for i in 0..10 {
                let ang = i as f64 * 0.9;
                let dist = 4.0 + (i % 4) as f64 * 2.0;
                self.motes.push((x + ang.cos() * dist, y + 1.2, z + ang.sin() * dist));
            }
        }
        if self.screen == Screen::Play {
            let mut smelted = 0;
            for kiln in &mut self.save.kilns {
                if kiln.tick(dt) {
                    smelted += 1;
                }
            }
            self.save.stats.smelted += smelted;
        }
        if self.screen == Screen::Play && self.keys.mine {
            self.dig(dt);
        } else {
            self.mining = None;
        }
        if self.screen == Screen::Play && self.keys.place {
            self.keys.place = false;
            self.place_block();
        }
        if self.screen == Screen::Play {
            let (px, py, pz) = (self.player.x, self.player.y + 1.0, self.player.z);
            self.motes.retain(|(x, y, z)| {
                let d = ((x - px).powi(2) + (y - py).powi(2) + (z - pz).powi(2)).sqrt();
                if d < 1.4 {
                    self.glimmer.catch_mote();
                    self.save.stats.motes += 1;
                    false
                } else {
                    true
                }
            });
        }
        }
        }
        let alpha = (self.acc * 60.0).clamp(0.0, 1.0) as f64;
        self.render_feet = (
            self.prev_feet.0 + (self.player.x - self.prev_feet.0) * alpha,
            self.prev_feet.1 + (self.player.y - self.prev_feet.1) * alpha,
            self.prev_feet.2 + (self.player.z - self.prev_feet.2) * alpha,
        );

        let (cq, cr) = chunk_of_cam(self.cam.x, self.cam.z);
        self.poll_jobs();
        let want = tidewake_core::stream::columns_in_view(cq, cr, self.cam.x, self.cam.z);
        let mut made = 0;
        for key in &want {
            if self.load_err.is_some() {
                break;
            }
            if self.chunks.contains_key(key) || self.queued.contains(key) {
                continue;
            }
            if made >= GEN_PER_FRAME {
                break;
            }
            if let Some(cpu) = self.cache.clone_of(key.0, key.1) {
                self.insert_ready(*key, cpu);
                continue;
            }
            let dist = tidewake_core::stream::column_distance(key.0, key.1, self.cam.x, self.cam.z);
            let lod = tidewake_core::stream::is_lod(key.0, key.1, self.cam.x, self.cam.z);
            let tutorial = self.tutorial && !self.menu_world;
            let seed = if self.menu_world { self.gen.seed } else { self.save.seed };
            self.pool.push(dist, *key, self.world_version, self.edit_version, tutorial, seed, self.settings, lod);
            self.queued.insert(*key);
            made += 1;
        }
        let gone: Vec<(i32, i32)> = self.chunks.keys().copied().filter(|k| {
            tidewake_core::stream::column_distance(k.0, k.1, self.cam.x, self.cam.z) > tidewake_core::stream::keep_radius()
        }).collect();
        for key in gone {
            if let Some(slot) = self.chunks.remove(&key) {
                self.cache.insert(slot.cpu);
            }
        }

        let mut uploaded = 0;
        let keys: Vec<(i32, i32)> = self.chunks.iter().filter(|(_, s)| s.dirty || s.ready.is_some()).map(|(k, _)| *k).collect();
        for key in keys {
            if uploaded >= UPLOAD_PER_FRAME {
                break;
            }
            let lod = tidewake_core::stream::is_lod(key.0, key.1, self.cam.x, self.cam.z);
            if let Some(ready) = self.chunks.get_mut(&key).and_then(|s| s.ready.take()) {
                let gpu_mesh = if ready.idx.is_empty() { None } else { Some(gpu.upload(&ready.verts, &ready.idx)) };
                if let Some(slot) = self.chunks.get_mut(&key) {
                    slot.gpu = gpu_mesh;
                    slot.lod = lod;
                    slot.dirty = false;
                }
                uploaded += 1;
                continue;
            }
            let owned = self.chunks.get(&key).unwrap().cpu.clone();
            let nb = |lq: i32, y: i32, lr: i32| -> u8 {
                let (ncq, nlq) = shift(key.0, lq);
                let (ncr, nlr) = shift(key.1, lr);
                self.chunks.get(&(ncq, ncr)).map(|s| s.cpu.get(nlq, y, nlr)).unwrap_or(0)
            };
            let parts = tidewake_mesh::mesh_solid_sections(&owned, &nb, lod);
            let cpu_mesh = tidewake_mesh::combine(parts.into_iter().map(|(_, data)| data).collect());
            let gpu_mesh = if cpu_mesh.idx.is_empty() {
                None
            } else {
                Some(gpu.upload(&cpu_mesh.verts, &cpu_mesh.idx))
            };
            if let Some(slot) = self.chunks.get_mut(&key) {
                slot.gpu = gpu_mesh;
                slot.lod = lod;
                slot.dirty = false;
            }
            uploaded += 1;
        }

        self.fps_t += dt;
        self.fps_n += 1;
        if self.fps_t >= 0.5 {
            self.shown_fps = self.fps_n as f32 / self.fps_t;
            self.fps_t = 0.0;
            self.fps_n = 0;
        }
        if self.screen == Screen::Loading && self.load_err.is_none() {
            let ready = self.chunks.keys().filter(|(a, b)| (a - cq).abs().max((b - cr).abs()) <= 1).count();
            self.load_frac = (ready as f32 / 9.0).clamp(0.0, 1.0);
            if ready >= 9 && std::env::var("TIDEWAKE_HOLD").ok().as_deref() != Some("loading") {
                self.load_frac = 1.0;
                self.screen = Screen::Play;
                log::info!("sky ready, walking");
            }
        }
    }

    fn forget_world(&mut self) {
        self.chunks.clear();
        self.queued.clear();
        self.cache.clear();
        self.world_version = self.world_version.wrapping_add(1);
        self.edit_version = self.edit_version.wrapping_add(1);
        self.pool.retarget(self.world_version, self.edit_version);
    }

    fn ensure_menu_world(&mut self) {
        if self.menu_world {
            return;
        }
        self.forget_world();
        self.menu_world = true;
        self.gen = Generator::new(11, self.settings);
        let (x, _y, z) = chunk::find_spawn(&self.gen);
        let (q, r) = cell_at(x, z);
        let col = self.gen.sample(q, r);
        let feet = (col.top as f64 + 1.0) * LAYER + 8.0;
        self.player = Player::at_feet(x, feet, z);
        self.player.pitch = -0.35;
        self.sync_cam();
        self.cam.y += 6.0;
    }

    fn reach(&self) -> f64 {
        REACH + if self.glimmer.has("reach") { 1.5 } else { 0.0 }
    }

    fn aim(&self) -> ((f64, f64, f64), (f64, f64, f64)) {
        let (ex, ey, ez) = self.player.eye_pos();
        let (fx, fy, fz) = look(self.player.yaw, self.player.pitch);
        ((ex, ey, ez), (fx as f64, fy as f64, fz as f64))
    }

    fn set_cell(&mut self, q: i64, r: i64, y: i32, mat: u8, meta: u8) {
        let (cq, cr) = chunk_of(q, r);
        let lq = q.rem_euclid(CHUNK as i64) as i32;
        let lr = r.rem_euclid(CHUNK as i64) as i32;
        if let Some(slot) = self.chunks.get_mut(&(cq, cr)) {
            slot.cpu.set(lq, y, lr, mat);
            slot.cpu.set_meta(lq, y, lr, meta);
            slot.dirty = true;
        }
        for (ncq, ncr) in tidewake_core::stream::dirty_neighbors(cq, cr, lq, lr) {
            if let Some(n) = self.chunks.get_mut(&(ncq, ncr)) {
                n.dirty = true;
            }
        }
        self.save.record_edit(q, r, y, mat, meta);
        self.edit_version = self.edit_version.wrapping_add(1);
        self.pool.set_versions(self.world_version, self.edit_version);
    }

    fn dig(&mut self, dt: f32) {
        let ((ex, ey, ez), (dx, dy, dz)) = self.aim();
        let (hit, _) = raycast(self, ex, ey, ez, dx, dy, dz, self.reach(), true);
        let Some((q, r, y)) = hit else {
            self.mining = None;
            return;
        };
        let mat = self.get(q, r, y);
        if mat == 0 || mine::unbreakable(mat) {
            self.mining = None;
            return;
        }
        let held = self.save.hotbar.get(self.save.selected).map(|s| if s.count > 0 { s.id } else { 0 }).unwrap_or(0);
        let (secs, drops) = mine::mine_time(mat, held);
        let prog = match self.mining {
            Some((cell, p)) if cell == (q, r, y) => p,
            _ => 0.0,
        } + dt / secs;
        if prog < 1.0 {
            self.mining = Some(((q, r, y), prog));
            return;
        }
        let meta = self.meta(q, r, y);
        self.set_cell(q, r, y, 0, 0);
        if farm::is_crop(mat) {
            for (id, n) in farm::harvest(mat, meta) {
                self.save.give(id, n);
            }
            if meta >= farm::STAGES - 1 {
                self.save.stats.farmed += 1;
            }
        } else if drops {
            let roll = ((q.wrapping_mul(13) ^ r.wrapping_mul(7) ^ y as i64) as u32 % 1000) as f32 / 1000.0;
            for (id, n) in mine::drops_for(mat, roll) {
                if id != 0 {
                    self.save.give(id, n);
                }
            }
        }
        self.save.stats.mined += 1;
        self.mining = None;
    }

    fn place_block(&mut self) {
        let ((ex, ey, ez), (dx, dy, dz)) = self.aim();
        let (hit, prev) = raycast(self, ex, ey, ez, dx, dy, dz, self.reach(), true);
        if self.cast.is_some() {
            self.reel();
            return;
        }
        if self.try_tool() {
            return;
        }
        if !self.keys.crouch {
            if let Some((q, r, y)) = hit {
                let mat = self.get(q, r, y);
                if self.use_block(q, r, y, mat) {
                    return;
                }
            }
        }
        let Some((q, r, y)) = prev else { return };
        if y < 1 || y >= tidewake_core::config::LAYERS - 1 {
            return;
        }
        let cur = self.get(q, r, y);
        let petals = tidewake_core::materials::id_named("petals").unwrap_or(0);
        if cur != 0 && cur != tidewake_core::materials::id::WATER && cur != petals {
            return;
        }
        let sel = self.save.selected;
        let Some(slot) = self.save.hotbar.get(sel) else { return };
        if slot.count == 0 || slot.id == 0 || slot.id >= 256 {
            return;
        }
        let mat = slot.id as u8;
        let feet = (self.player.y / LAYER).floor() as i32;
        let head = ((self.player.y + self.player.eye) / LAYER).floor() as i32;
        if (feet..=head).contains(&y) && self.player.columns(self.player.x, self.player.z).contains(&(q, r)) && tidewake_core::materials::is_solid(mat)
        {
            return;
        }
        if mat == tidewake_core::materials::id::DOOR {
            let above = self.get(q, r, y + 1);
            if above != 0 && above != tidewake_core::materials::id::WATER {
                return;
            }
            self.set_cell(q, r, y, mat, 0);
            self.set_cell(q, r, y + 1, mat, 16);
        } else {
            self.set_cell(q, r, y, mat, 0);
        }
        let slot = &mut self.save.hotbar[sel];
        slot.count -= 1;
        if slot.count == 0 {
            slot.id = 0;
        }
        self.save.stats.placed += 1;
        if mat == tidewake_core::materials::id::DOOR {
            self.save.stats.doors += 1;
        }
        if mat == tidewake_core::materials::id::TINKER_BENCH {
            self.save.stats.tinker += 1;
        }
        self.stir_spire(q, r, y);
    }

    fn held_id(&self) -> u16 {
        self.save.hotbar.get(self.save.selected).map(|s| if s.count > 0 { s.id } else { 0 }).unwrap_or(0)
    }

    fn try_tool(&mut self) -> bool {
        let held = self.held_id();
        if held == fish::ROD {
            return self.cast_line();
        }
        if held == farm::HOE {
            return self.till();
        }
        if farm::plant_of(held).is_some() {
            return self.sow(held);
        }
        false
    }

    fn cast_line(&mut self) -> bool {
        if self.cast.is_some() {
            return false;
        }
        let ((ex, ey, ez), (dx, dy, dz)) = self.aim();
        let (hit, _) = raycast(self, ex, ey, ez, dx, dy, dz, self.reach(), false);
        let Some((q, r, y)) = hit else { return false };
        if self.get(q, r, y) != tidewake_core::materials::id::WATER {
            return false;
        }
        self.cast = Some(fish::Cast::start(((q as u32).wrapping_mul(17) ^ (r as u32)) as f32 / 1000.0 % 1.0));
        true
    }

    fn till(&mut self) -> bool {
        let ((ex, ey, ez), (dx, dy, dz)) = self.aim();
        let (hit, _) = raycast(self, ex, ey, ez, dx, dy, dz, self.reach(), true);
        let Some((q, r, y)) = hit else { return false };
        if !farm::tillable(self.get(q, r, y)) {
            return false;
        }
        self.set_cell(q, r, y, tidewake_core::materials::id::FARMLAND, 0);
        self.save.stats.tilled += 1;
        true
    }

    fn sow(&mut self, seed: u16) -> bool {
        let ((ex, ey, ez), (dx, dy, dz)) = self.aim();
        let (hit, _) = raycast(self, ex, ey, ez, dx, dy, dz, self.reach(), true);
        let Some((q, r, y)) = hit else { return false };
        if self.get(q, r, y) != tidewake_core::materials::id::FARMLAND {
            return false;
        }
        if self.get(q, r, y + 1) != 0 {
            return false;
        }
        let Some(crop) = farm::plant_of(seed) else { return false };
        self.set_cell(q, r, y + 1, crop, 0);
        self.crops.push((q, r, y + 1, 0.0));
        let sel = self.save.selected;
        let slot = &mut self.save.hotbar[sel];
        slot.count -= 1;
        if slot.count == 0 {
            slot.id = 0;
        }
        true
    }

    fn tick_cast(&mut self, dt: f32) {
        let Some(cast) = self.cast.as_mut() else { return };
        if cast.tick(dt) == Some(false) {
            self.cast = None;
        }
    }

    fn reel(&mut self) {
        let Some(cast) = self.cast else { return };
        if cast.t >= cast.wait && cast.t < cast.wait + cast.window {
            let dusk = tide::atmosphere(self.time).dusk > 0.45;
            let (id, n) = fish::catch_id(cast.t.fract(), dusk);
            self.save.give(id, n);
            self.save.stats.fished += 1;
        }
        self.cast = None;
    }

    fn grow_crops(&mut self, dt: f32) {
        let mut grown = Vec::new();
        for crop in &mut self.crops {
            crop.3 += dt;
            if crop.3 >= farm::grow_interval(false) {
                crop.3 = 0.0;
                grown.push((crop.0, crop.1, crop.2));
            }
        }
        for (q, r, y) in grown {
            let mat = self.get(q, r, y);
            if !farm::is_crop(mat) {
                continue;
            }
            let meta = self.meta(q, r, y);
            if meta + 1 < farm::STAGES {
                self.set_cell(q, r, y, mat, meta + 1);
            }
        }
        let keep: Vec<bool> = self.crops.iter().map(|(q, r, y, _)| farm::is_crop(self.get(*q, *r, *y))).collect();
        let mut i = 0;
        self.crops.retain(|_| {
            let ok = keep[i];
            i += 1;
            ok
        });
    }

    fn stir_spire(&mut self, q: i64, r: i64, y: i32) {
        use tidewake_core::hex::DIRS;
        use tidewake_core::materials::id;
        for (dq, dr) in DIRS {
            let (sq, sr) = (q + dq as i64, r + dr as i64);
            if self.get(sq, sr, y) != id::DORMANT_SPIRE {
                continue;
            }
            let full = DIRS.iter().all(|(aq, ar)| self.get(sq + *aq as i64, sr + *ar as i64, y) != 0);
            if !full {
                continue;
            }
            let mut yy = y;
            while self.get(sq, sr, yy) == id::DORMANT_SPIRE {
                self.set_cell(sq, sr, yy, id::AWAKE_SPIRE, 0);
                yy += 1;
            }
            self.save.give(263, 6);
            self.save.give(260, 1);
            self.save.stats.spires += 1;
            match self.save.stats.spires {
                1 => self.player.can_glide = true,
                2 => self.player.can_updraft = true,
                _ => {}
            }
        }
    }

    fn use_block(&mut self, q: i64, r: i64, y: i32, mat: u8) -> bool {
        use tidewake_core::materials::id;
        if mat == id::DOOR {
            let mt = self.meta(q, r, y);
            let opened = mt ^ 8;
            self.set_cell(q, r, y, mat, opened);
            let other_y = if mt & 16 != 0 { y - 1 } else { y + 1 };
            if self.get(q, r, other_y) == id::DOOR {
                let omt = self.meta(q, r, other_y);
                self.set_cell(q, r, other_y, id::DOOR, (omt & !8) | (opened & 8) | (omt & 16));
            }
            return true;
        }
        if mat == id::BEDROLL {
            let (x, z) = center(q, r);
            self.spawn = (x, (y as f64 + 1.0) * LAYER + 0.01, z);
            let dusk = tide::atmosphere(self.time).dusk;
            if dusk > 0.4 {
                self.time = 720.0 * self.time.div_euclid(720.0);
            }
            return true;
        }
        if mat == id::KILN {
            let idx = if let Some(i) = self.save.kilns.iter().position(|k| k.q == q && k.r == r && k.y == y) {
                i
            } else {
                self.save.kilns.push(Kiln::at(q, r, y));
                self.save.kilns.len() - 1
            };
            self.panel = Some(Panel::Kiln(idx));
            return true;
        }
        if mat == id::CHEST {
            let idx = if let Some(i) = self.save.chests.iter().position(|c| c.q == q && c.r == r && c.y == y) {
                i
            } else {
                self.save.chests.push(Chest::at(q, r, y));
                self.save.chests.len() - 1
            };
            self.panel = Some(Panel::Chest(idx));
            return true;
        }
        if mat == id::WAYSTONE {
            if self.glimmer.attune() {
                self.save.stats.waystones += 1;
            }
            return true;
        }
        false
    }

    fn deposit_held(&mut self) {
        let sel = self.save.selected;
        let Some(slot) = self.save.hotbar.get(sel).cloned() else { return };
        if slot.count == 0 {
            return;
        }
        match self.panel {
            Some(Panel::Kiln(i)) => {
                let kiln = &mut self.save.kilns[i];
                let dest = if tidewake_core::craft::fuel_of(slot.id).is_some() && kiln.input.count > 0 {
                    &mut kiln.fuel
                } else {
                    &mut kiln.input
                };
                if dest.count == 0 {
                    *dest = slot.clone();
                    self.save.hotbar[sel] = tidewake_core::save::Slot { id: 0, count: 0 };
                } else if dest.id == slot.id {
                    dest.count = dest.count.saturating_add(slot.count);
                    self.save.hotbar[sel] = tidewake_core::save::Slot { id: 0, count: 0 };
                }
            }
            Some(Panel::Chest(i)) => {
                let left = self.save.chests[i].deposit(slot.id, slot.count);
                if left == 0 {
                    self.save.hotbar[sel] = tidewake_core::save::Slot { id: 0, count: 0 };
                } else {
                    self.save.hotbar[sel].count = left;
                }
            }
            None => {}
        }
    }

    fn run_command(&mut self) {
        let line = self.command.take().unwrap_or_default();
        let mut parts = line.split_whitespace();
        match parts.next() {
            Some("fly") => self.player.drifting = !self.player.drifting,
            Some("dreamer") => {
                self.save.dreamer = !self.save.dreamer;
                self.player.drifting = self.save.dreamer;
                self.player.can_glide = true;
                self.player.can_updraft = true;
            }
            Some("tide") => self.time += 180.0,
            Some("give") => {
                let name = parts.next().unwrap_or("").replace('_', " ");
                let n: u16 = parts.next().and_then(|s| s.parse().ok()).unwrap_or(1);
                for id in 1..400u16 {
                    if tidewake_core::craft::name_of(id).eq_ignore_ascii_case(&name) {
                        self.save.give(id, n);
                        break;
                    }
                }
            }
            _ => {}
        }
    }

    fn nearest_guide(&self) -> Option<String> {
        let (px, pz) = (self.player.x, self.player.z);
        self.mobs.iter().filter_map(|m| {
            let line = m.line?;
            let name = m.name?;
            let d = (m.x - px).hypot(m.z - pz);
            (d < 4.5).then(|| (d, format!("{name}: {line}")))
        }).min_by(|a, b| a.0.total_cmp(&b.0)).map(|(_, s)| s)
    }

    fn panel_line(&self) -> Option<String> {
        match self.panel? {
            Panel::Kiln(i) => {
                let k = self.save.kilns.get(i)?;
                Some(format!(
                    "Kiln   in {} x{}   fuel {} x{}   out {} x{}   burn {:.0}s",
                    tidewake_core::craft::name_of(k.input.id),
                    k.input.count,
                    tidewake_core::craft::name_of(k.fuel.id),
                    k.fuel.count,
                    tidewake_core::craft::name_of(k.output.id),
                    k.output.count,
                    k.burn.max(0.0)
                ))
            }
            Panel::Chest(i) => {
                let chest = self.save.chests.get(i)?;
                let n: u16 = chest.slots.iter().map(|s| s.count).sum();
                let first = chest.slots.iter().find(|s| s.count > 0);
                let name = first.map(|s| tidewake_core::craft::name_of(s.id)).unwrap_or_else(|| "empty".into());
                Some(format!("Chest   {n} items   next {name}   F store   V take"))
            }
        }
    }

    fn withdraw_panel(&mut self) {
        let taken = match self.panel {
            Some(Panel::Kiln(i)) => {
                let out = self.save.kilns[i].output.clone();
                if out.count > 0 {
                    self.save.kilns[i].output = tidewake_core::save::Slot { id: 0, count: 0 };
                    Some(out)
                } else {
                    None
                }
            }
            Some(Panel::Chest(i)) => self.save.chests[i].withdraw(),
            None => None,
        };
        if let Some(slot) = taken {
            self.save.give(slot.id, slot.count);
        }
    }

    fn ui(&mut self, fw: f32, fh: f32) -> Vec<tidewake_ui::UiVert> {
        let mut verts = Vec::new();
        let clicked = self.clicked;
        let (mx, my) = (self.mouse[0], self.mouse[1]);
        let ink = [0.24, 0.22, 0.34, 1.0];
        let muted = [0.50, 0.47, 0.60, 1.0];
        let white = [1.0, 1.0, 1.0, 1.0];
        let peach = [0.98, 0.64, 0.54, 1.0];
        let panel = self.panel_line();
        let talk = self.nearest_guide();
        {
            let mut ui = Writer { fonts: &mut self.fonts, verts: &mut verts, w: fw, h: fh };
            match self.screen {
                Screen::Title => {
                    let cx = fw * 0.5;
                    let ly = fh * 0.68;
                    let crest_y = from_bottom(fh, ly + 58.0, 0.0);
                    let word_y = from_bottom(fh, ly, 0.0);
                    let colors = [
                        [0.80, 0.72, 0.62, 0.96],
                        [0.42, 0.70, 0.95, 0.96],
                        [1.00, 0.84, 0.45, 0.96],
                        [0.52, 0.82, 0.48, 0.96],
                    ];
                    for k in 0..3 {
                        let phase = (self.time * 0.28 + k as f32 / 3.0).fract();
                        let rad = 22.0 + 70.0 * phase;
                        let a = (0.5 * (1.0 - phase).powf(1.2)).max(0.0);
                        ui.hexagon(cx, from_bottom(fh, ly + 10.0, 0.0), rad, [0.98, 0.90, 0.72, a]);
                    }
                    for i in 0..6 {
                        let ang = i as f32 * std::f32::consts::TAU / 6.0;
                        let pulse = 1.0 + 0.08 * (self.time * 1.6 + i as f32 * 0.9).sin();
                        let bob = (self.time * 1.25 + i as f32).sin() * 2.4;
                        ui.hexagon(cx + ang.cos() * 20.0, crest_y + ang.sin() * 20.0 - bob, 11.0 * pulse, colors[i % 4]);
                    }
                    ui.hexagon(cx, crest_y, 12.0 * (1.0 + 0.06 * (self.time * 2.0).sin()), [1.0, 1.0, 1.0, 0.95]);
                    ui.text(0, "Tidewake", cx, word_y, 64.0, white, true);
                    let lw = 160.0 * (0.72 + 0.08 * (self.time * 1.1).sin());
                    ui.rect(cx - lw * 0.5, from_bottom(fh, ly - 36.0, 2.2), lw, 2.2, [0.98, 0.86, 0.62, 0.85]);
                    ui.text(1, "a cozy sky of hexagons, tides and sleeping spires", cx, from_bottom(fh, ly - 58.0, 0.0), 16.0, [1.0, 1.0, 1.0, 0.88], true);
                    let labels = ["Wander", "Learn to play", "Settings", "How to play", "Leave"];
                    for (i, (label, b)) in labels.iter().zip(title_buttons(fw, fh)).enumerate() {
                        pill(&mut ui, b, label, i == 0);
                    }
                    ui.text(1, "The clouds remember everything.", cx, from_bottom(fh, 22.0, 0.0), 14.0, [1.0, 1.0, 1.0, 0.86], true);
                    ui.text(2, "Tidewake 2.1", 16.0, from_bottom(fh, 8.0, 0.0), 13.0, [1.0, 1.0, 1.0, 0.72], false);
                }
                Screen::Skies => {
                    ui.rect(0.0, 0.0, fw, fh, [0.20, 0.16, 0.32, 0.25]);
                    let chrome = skies_chrome(fw, fh);
                    paper_panel(&mut ui, chrome.panel);
                    ui.text(0, "Your Skies", fw * 0.5, chrome.panel.y + 48.0, 32.0, ink, true);
                    ui.text(1, "Each sky is its own endless archipelago.", fw * 0.5, chrome.panel.y + 78.0, 14.0, muted, true);
                    if self.listed.is_empty() {
                        ui.text(1, "No skies yet. Dream one up!", fw * 0.5, chrome.panel.y + chrome.panel.h * 0.46, 16.0, muted, true);
                    } else {
                        for (name, b) in self.listed.iter().take(6).zip(chrome.rows) {
                            ui.rect(b.x, b.y, b.w, b.h, [1.0, 1.0, 1.0, 1.0]);
                            ui.hexagon(b.x + 28.0, b.y + b.h * 0.5, 14.0, [0.80, 0.84, 0.96, 1.0]);
                            ui.text(2, name, b.x + 56.0, b.y + b.h * 0.62, 16.0, ink, false);
                        }
                    }
                    let labels = ["Enter", "New Sky", "Rename", "Let go", "Back"];
                    for (i, (label, b)) in labels.iter().zip(chrome.actions).enumerate() {
                        pill(&mut ui, b, label, i == 0);
                    }
                }
                Screen::NewSky => {
                    ui.rect(0.0, 0.0, fw, fh, [0.20, 0.16, 0.32, 0.25]);
                    let (panel, dream, back) = newsky_chrome(fw, fh);
                    paper_panel(&mut ui, panel);
                    ui.text(0, "Dream a New Sky", panel.x + 28.0, panel.y + 42.0, 32.0, ink, false);
                    ui.text(1, "Name", panel.x + 28.0, panel.y + 88.0, 12.0, muted, false);
                    ui.rect(panel.x + 28.0, panel.y + 96.0, panel.w * 0.28, 36.0, white);
                    ui.text(1, "My Sky", panel.x + 40.0, panel.y + 120.0, 16.0, ink, false);
                    ui.text(1, "Seed (or empty for a surprise)", panel.x + panel.w * 0.34, panel.y + 88.0, 12.0, muted, false);
                    ui.rect(panel.x + panel.w * 0.34, panel.y + 96.0, panel.w * 0.28, 36.0, [1.0, 1.0, 1.0, 1.0]);
                    let shown = if self.seed_text.is_empty() { "surprise me".to_string() } else { self.seed_text.clone() };
                    ui.text(1, &shown, panel.x + panel.w * 0.34 + 12.0, panel.y + 120.0, 16.0, ink, false);
                    ui.text(2, "World shape", panel.x + 28.0, panel.y + 156.0, 14.0, ink, false);
                    for i in 0..12 {
                        let col = i % 2;
                        let row = i / 2;
                        let x = panel.x + 28.0 + col as f32 * (panel.w * 0.48);
                        let y = panel.y + 176.0 + row as f32 * 42.0;
                        let key = tidewake_core::settings::KEYS[i];
                        let label = tidewake_core::settings::LABELS[i];
                        let on = self.slider % 12 == i;
                        ui.rect(x, y, panel.w * 0.44, 34.0, if on { [1.0, 0.93, 0.88, 1.0] } else { [0.97, 0.95, 0.98, 1.0] });
                        ui.text(1, &format!("{label}    {}", self.settings.get(key)), x + 10.0, y + 24.0, 13.0, ink, false);
                    }
                    ui.text(1, "Arrows pick a slider and change it. Enter dreams the sky.", panel.x + 28.0, panel.y + panel.h - 78.0, 13.0, muted, false);
                    pill(&mut ui, dream, "Dream it", true);
                    pill(&mut ui, back, "Back", false);
                }
                Screen::Settings => {
                    ui.rect(0.0, 0.0, fw, fh, [0.20, 0.16, 0.32, 0.30]);
                    let (panel, done) = settings_chrome(fw, fh);
                    paper_panel(&mut ui, panel);
                    ui.text(0, "Settings", fw * 0.5, panel.y + 48.0, 32.0, ink, true);
                    let rows = [
                        format!("Look speed    {:.0}%", self.look_sens * 100.0),
                        format!("Invert look    {}", if self.invert_y { "on" } else { "off" }),
                        format!("Music    {}", if self.music.is_some() { "on" } else { "off" }),
                        "Cloud sea    on".to_string(),
                    ];
                    for (i, line) in rows.iter().enumerate() {
                        let y = panel.y + 90.0 + i as f32 * 52.0;
                        ui.rect(panel.x + 26.0, y, panel.w - 52.0, 42.0, [1.0, 1.0, 1.0, 0.9]);
                        ui.text(1, line, panel.x + 42.0, y + 28.0, 16.0, ink, false);
                    }
                    ui.text(1, "Left and right change look speed. Click invert to flip it.", panel.x + 26.0, panel.y + panel.h - 90.0, 13.0, muted, false);
                    pill(&mut ui, done, "Done", true);
                }
                Screen::Pause => {
                    ui.rect(0.0, 0.0, fw, fh, [0.20, 0.16, 0.32, 0.35]);
                    ui.text(0, "Resting", fw * 0.5, from_bottom(fh, fh * 0.74, 0.0), 40.0, white, true);
                    let mins = (self.save.stats.play / 60.0) as i32;
                    ui.text(1, &format!("{}  ·  {} min wandered", self.save.name, mins), fw * 0.5, from_bottom(fh, fh * 0.74 - 40.0, 0.0), 14.0, [1.0, 1.0, 1.0, 0.9], true);
                    let labels = ["Back to the sky", "Journal", "The Path", "Settings", "Save and leave"];
                    for (i, (label, b)) in labels.iter().zip(rest_buttons(fw, fh)).enumerate() {
                        pill(&mut ui, b, label, i == 0);
                    }
                }
                Screen::Journal => {
                    ui.rect(0.0, 0.0, fw, fh, [0.20, 0.16, 0.32, 0.35]);
                    let panel = Button { x: (fw - (920.0_f32).min(fw - 30.0)) * 0.5, y: from_bottom(fh, (fh - (600.0_f32).min(fh - 30.0)) * 0.5, (600.0_f32).min(fh - 30.0)), w: (920.0_f32).min(fw - 30.0), h: (600.0_f32).min(fh - 30.0) };
                    paper_panel(&mut ui, panel);
                    ui.text(0, "Journal", panel.x + 30.0, panel.y + 48.0, 32.0, ink, false);
                    let tabs = ["Basics", "Crafting", "Creatures", "Spires", "Controls"];
                    for (i, name) in tabs.iter().enumerate() {
                        let tw = 104.0;
                        let tx = panel.x + panel.w - 30.0 - (tabs.len() - i) as f32 * (tw + 8.0);
                        let b = Button { x: tx, y: panel.y + 22.0, w: tw, h: 36.0 };
                        if i == self.journal_tab {
                            ui.rect(b.x, b.y, b.w, b.h, peach);
                            ui.text(2, name, b.x + b.w * 0.5, b.y + 24.0, 13.0, white, true);
                        } else {
                            pill(&mut ui, b, name, false);
                        }
                    }
                    let body = journal_body(self.journal_tab);
                    for (i, line) in body.iter().enumerate() {
                        ui.text(1, line, panel.x + 34.0, panel.y + 100.0 + i as f32 * 22.0, 14.0, ink, false);
                    }
                    let close = Button { x: panel.x + panel.w - 170.0, y: panel.y + panel.h - 60.0, w: 140.0, h: 38.0 };
                    pill(&mut ui, close, "Close", true);
                }
                Screen::Backpack => {
                    ui.rect(0.0, 0.0, fw, fh, [0.20, 0.16, 0.32, 0.35]);
                    let pw = 640.0_f32.min(fw - 40.0);
                    let ph = 420.0_f32.min(fh - 40.0);
                    let panel = Button { x: (fw - pw) * 0.5, y: (fh - ph) * 0.5, w: pw, h: ph };
                    paper_panel(&mut ui, panel);
                    ui.text(0, "Backpack", panel.x + 26.0, panel.y + 42.0, 26.0, ink, false);
                    ui.text(1, "Craft on the grid. Right-click uses or places. 1-9 picks a slot.", panel.x + 26.0, panel.y + 70.0, 13.0, muted, false);
                    for i in 0..9 {
                        let x = panel.x + 26.0 + (i % 9) as f32 * 64.0;
                        let y = panel.y + 100.0;
                        let on = i == self.save.selected;
                        ui.rect(x, y, 56.0, 56.0, if on { [1.0, 0.93, 0.88, 1.0] } else { [1.0, 1.0, 1.0, 0.7] });
                        if let Some(s) = self.save.hotbar.get(i) {
                            if s.count > 0 {
                                let name = tidewake_core::craft::name_of(s.id);
                                ui.text(1, &name.chars().take(8).collect::<String>(), x + 28.0, y + 24.0, 11.0, ink, true);
                                ui.text(2, &format!("{}", s.count), x + 28.0, y + 44.0, 12.0, ink, true);
                            }
                        }
                        ui.text(1, &format!("{}", i + 1), x + 6.0, y + 16.0, 10.0, muted, false);
                    }
                    ui.text(2, "Pocket craft", panel.x + 26.0, panel.y + 190.0, 14.0, ink, false);
                    ui.text(1, "The first four slots are the 2x2 pocket. Right-click a bench for the full grid.", panel.x + 26.0, panel.y + 214.0, 13.0, muted, false);
                    let close = Button { x: panel.x + panel.w - 170.0, y: panel.y + panel.h - 60.0, w: 140.0, h: 38.0 };
                    pill(&mut ui, close, "Close", true);
                }
                Screen::Loading => {
                    ui.rect(0.0, 0.0, fw, fh, [0.95, 0.88, 0.86, 1.0]);
                    ui.rect(0.0, 0.0, fw, fh * 0.5, [0.84, 0.82, 0.95, 0.55]);
                    let colors = [
                        [0.93, 0.45, 0.38, 1.0],
                        [0.38, 0.62, 0.92, 1.0],
                        [0.45, 0.78, 0.42, 1.0],
                        [0.72, 0.52, 0.90, 1.0],
                    ];
                    let cx = fw * 0.5;
                    let cy = fh * 0.42;
                    for i in 0..7 {
                        let a = i as f32 / 7.0 * std::f32::consts::TAU + self.time * 1.4;
                        let on = (i as f32) / 7.0 < self.load_frac;
                        let mut col = colors[i % 4];
                        if !on {
                            col[3] = 0.35;
                        }
                        ui.hexagon(cx + a.cos() * 46.0, cy + a.sin() * 46.0, 12.0, col);
                    }
                    let title = if self.tutorial { "The Lesson" } else { "New Sky" };
                    ui.text(0, title, cx, fh * 0.58, 36.0, [0.18, 0.12, 0.28, 1.0], true);
                    let bar_w = (fw * 0.36).max(220.0);
                    let bar_x = (fw - bar_w) * 0.5;
                    ui.rect(bar_x, fh * 0.64, bar_w, 16.0, [0.78, 0.74, 0.82, 1.0]);
                    ui.rect(bar_x, fh * 0.64, bar_w * self.load_frac.clamp(0.0, 1.0), 16.0, [0.55, 0.42, 0.22, 1.0]);
                    if let Some(err) = &self.load_err {
                        ui.text(1, "This sky could not be built.", cx, fh * 0.72, 18.0, [0.70, 0.20, 0.24, 1.0], true);
                        ui.text(1, err, cx, fh * 0.76, 15.0, [0.35, 0.30, 0.42, 1.0], true);
                        ui.text(1, "Press Esc to go back to the title.", cx, fh * 0.82, 16.0, [0.18, 0.12, 0.28, 1.0], true);
                    } else {
                        let stage = LOAD_LINES[((self.time * 0.4) as usize) % LOAD_LINES.len()];
                        let pct = (self.load_frac * 100.0).clamp(0.0, 100.0) as i32;
                        ui.text(1, &format!("{stage}...  {pct}%"), cx, fh * 0.72, 18.0, [0.35, 0.30, 0.42, 1.0], true);
                    }
                }
                Screen::Play => {
                    ui.hexagon(fw * 0.5, fh * 0.5, 7.0, [1.0, 1.0, 1.0, 0.0]);
                    ui.circle(fw * 0.5, fh * 0.5, 2.0, [1.0, 1.0, 1.0, 0.9]);
                    if !self.hide_hud {
                        let tide_name = tide::atmosphere(self.time).name;
                        let size = 50.0;
                        let gap = 6.0;
                        let total = 9.0 * size + 8.0 * gap;
                        let hx = fw * 0.5 - total * 0.5;
                        let hy = from_bottom(fh, 14.0, size);
                        ui.rect(hx - 8.0, hy - 8.0, total + 16.0, size + 16.0, [0.2, 0.15, 0.3, 0.30]);
                        for k in 0..9 {
                            let x = hx + k as f32 * (size + gap);
                            let sel = k == self.save.selected;
                            let y = hy - if sel { 4.0 } else { 0.0 };
                            ui.rect(x, y, size, size, [1.0, 1.0, 1.0, if sel { 0.92 } else { 0.55 }]);
                            if let Some(s) = self.save.hotbar.get(k) {
                                if s.count > 0 {
                                    let name = tidewake_core::craft::name_of(s.id);
                                    ui.text(2, &name.chars().take(7).collect::<String>(), x + size * 0.5, y + 28.0, 11.0, ink, true);
                                    ui.text(1, &format!("{}", s.count), x + size * 0.5, y + 42.0, 11.0, muted, true);
                                }
                            }
                            ui.text(1, &format!("{}", k + 1), x + 6.0, y + 16.0, 10.0, [0.3, 0.25, 0.4, 0.7], false);
                        }
                        if let Some(label) = self.save.hotbar.get(self.save.selected).filter(|s| s.count > 0) {
                            let name = tidewake_core::craft::name_of(label.id);
                            ui.text(2, &name, fw * 0.5, hy - 18.0, 14.0, white, true);
                        }
                        let by = from_bottom(fh, 14.0 + size + 46.0, 0.0);
                        for k in 0..10 {
                            let x = hx + k as f32 * 20.0 + 8.0;
                            let v = ((self.save.health - k as f32 * 2.0) / 2.0).clamp(0.0, 1.0);
                            ui.hexagon(x, by, 8.0, [0.3, 0.2, 0.3, 0.45]);
                            if v > 0.0 {
                                ui.hexagon(x, by, 7.0 * (0.55 + 0.45 * v), [1.0, 0.42, 0.52, 1.0]);
                            }
                        }
                        for k in 0..10 {
                            let x = hx + total - k as f32 * 20.0 - 8.0;
                            let v = ((self.save.food - k as f32 * 2.0) / 2.0).clamp(0.0, 1.0);
                            ui.circle(x, by, 7.5, [0.3, 0.2, 0.3, 0.45]);
                            if v > 0.0 {
                                ui.circle(x, by, 6.5 * (0.55 + 0.45 * v), [1.0, 0.76, 0.40, 1.0]);
                            }
                        }
                        let dx = 44.0;
                        let dy = 44.0;
                        ui.circle(dx, dy, 26.0, [0.2, 0.15, 0.3, 0.30]);
                        let dusk = tide::dusk_amount(tide::phase_of(self.time));
                        ui.circle(dx, dy, 22.0, if dusk < 0.5 { [0.98, 0.88, 0.62, 1.0] } else { [0.62, 0.58, 0.92, 1.0] });
                        ui.text(2, tide_name, dx + 36.0, dy + 6.0, 14.0, white, false);
                        ui.text(1, &format!("glimmer {}", self.glimmer.motes), dx + 36.0, dy + 24.0, 12.0, [1.0, 1.0, 1.0, 0.85], false);
                        if !self.tutorial {
                            let ww = 380.0;
                            let wh = 26.0;
                            ui.rect(fw * 0.5 - ww * 0.5, 12.0, ww, wh, [0.2, 0.15, 0.3, 0.28]);
                            ui.text(1, "sleeping spires wait past the next island", fw * 0.5, 52.0, 12.0, [1.0, 1.0, 1.0, 0.85], true);
                        }
                        if self.time < 40.0 && !self.show_debug {
                            ui.text(1, "Hold left click: mine   ·   Right click: place / use   ·   E backpack   ·   J journal   ·   F4 dev mode", 14.0, from_bottom(fh, 156.0, 0.0), 11.0, [1.0, 1.0, 1.0, 0.8], false);
                        }
                        if self.show_debug {
                            let (x, y, z) = self.player.eye_pos();
                            ui.text(1, &format!("{VERSION}  {:.0} fps  {:.0}, {:.0}, {:.0}  layer {:.0}", self.shown_fps, x, y, z, y / LAYER), 14.0, 78.0, 13.0, white, false);
                        }
                        if let Some(line) = panel.as_deref() {
                            ui.text(2, line, fw * 0.5, fh * 0.5 - 48.0, 14.0, [1.0, 0.95, 0.75, 1.0], true);
                        }
                        if self.cast.is_some() {
                            let biting = self.cast.is_some_and(|c| c.t >= c.wait && c.t < c.wait + c.window);
                            ui.text(2, if biting { "A bite!  Right-click to reel" } else { "Waiting…  the bobber will dip" }, fw * 0.5, fh * 0.5 - 48.0, 14.0, white, true);
                        }
                        if let Some(line) = talk.as_deref() {
                            ui.text(2, line, fw * 0.5, fh * 0.5 - 86.0, 14.0, white, true);
                        }
                    }
                    if let Some(cmd) = &self.command {
                        ui.text(1, &format!("/{cmd}"), 32.0, fh - 80.0, 16.0, ink, false);
                    }
                }
            }
        }
        if clicked {
            self.click_at(mx, my, fw, fh);
        }
        self.clicked = false;
        verts
    }

    fn click_at(&mut self, mx: f32, my: f32, fw: f32, fh: f32) {
        match self.screen {
            Screen::Title => {
                let buttons = title_buttons(fw, fh);
                if buttons[0].hit(mx, my) {
                    self.listed = save::list(&save::skies_dir());
                    self.screen = Screen::Skies;
                } else if buttons[1].hit(mx, my) {
                    self.begin(true, 1);
                } else if buttons[2].hit(mx, my) {
                    self.menu_from = Screen::Title;
                    self.screen = Screen::Settings;
                } else if buttons[3].hit(mx, my) {
                    self.menu_from = Screen::Title;
                    self.journal_tab = 0;
                    self.screen = Screen::Journal;
                } else if buttons[4].hit(mx, my) {
                    self.quit = true;
                }
            }
            Screen::Skies => {
                let chrome = skies_chrome(fw, fh);
                let mut hit_sky = None;
                for (name, b) in self.listed.iter().take(6).zip(chrome.rows) {
                    if b.hit(mx, my) {
                        hit_sky = Some(name.clone());
                    }
                }
                if let Some(name) = hit_sky {
                    self.load_named(&name);
                } else if chrome.actions[0].hit(mx, my) {
                    if let Some(name) = self.listed.first() {
                        let name = name.clone();
                        self.load_named(&name);
                    }
                } else if chrome.actions[1].hit(mx, my) {
                    self.screen = Screen::NewSky;
                    self.seed_text.clear();
                } else if chrome.actions[4].hit(mx, my) {
                    self.screen = Screen::Title;
                }
            }
            Screen::NewSky => {
                let (_, dream, back) = newsky_chrome(fw, fh);
                if dream.hit(mx, my) { self.dream(); }
                else if back.hit(mx, my) { self.screen = Screen::Skies; }
            }
            Screen::Settings => {
                let (_, done) = settings_chrome(fw, fh);
                let rows = settings_rows(fw, fh);
                if rows[0].hit(mx, my) {
                    self.look_sens = if self.look_sens > 1.4 { 0.6 } else { self.look_sens + 0.2 };
                } else if rows[1].hit(mx, my) {
                    self.invert_y = !self.invert_y;
                } else if done.hit(mx, my) {
                    self.screen = self.menu_from;
                }
            }
            Screen::Pause => {
                let b = rest_buttons(fw, fh);
                if b[0].hit(mx, my) {
                    self.screen = Screen::Play;
                } else if b[1].hit(mx, my) {
                    self.menu_from = Screen::Pause;
                    self.journal_tab = 0;
                    self.screen = Screen::Journal;
                } else if b[2].hit(mx, my) {
                    self.menu_from = Screen::Pause;
                    self.journal_tab = 3;
                    self.screen = Screen::Journal;
                } else if b[3].hit(mx, my) {
                    self.menu_from = Screen::Pause;
                    self.screen = Screen::Settings;
                } else if b[4].hit(mx, my) {
                    self.write_save();
                    self.screen = Screen::Title;
                    self.menu_world = false;
                    self.forget_world();
                }
            }
            Screen::Journal => {
                for (i, b) in journal_tabs(fw, fh).into_iter().enumerate() {
                    if b.hit(mx, my) {
                        self.journal_tab = i;
                        return;
                    }
                }
                if journal_close(fw, fh).hit(mx, my) {
                    self.screen = self.menu_from;
                }
            }
            Screen::Backpack => {
                if backpack_close(fw, fh).hit(mx, my) {
                    self.screen = Screen::Play;
                }
            }
            _ => {}
        }
    }

    fn dream(&mut self) {
        let seed = if self.seed_text.trim().is_empty() {
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos() as i64)
                .unwrap_or(7)
        } else {
            self.seed_text.trim().parse::<i64>().unwrap_or_else(|_| {
                self.seed_text.bytes().fold(0i64, |h, b| h.wrapping_mul(31).wrapping_add(b as i64))
            })
        };
        self.begin(false, seed);
    }

    fn poll_jobs(&mut self) {
        for job in self.pool.drain() {
            self.queued.remove(&job.key);
            self.gen_ms = job.started.elapsed().as_secs_f32() * 1000.0;
            if job.skipped || job.version != self.world_version {
                continue;
            }
            match job.result {
                Ok((mut cpu, mesh)) => {
                    self.save.apply_edits(&mut cpu);
                    self.insert_ready(job.key, cpu);
                    if let Some(slot) = self.chunks.get_mut(&job.key) {
                        slot.ready = Some(mesh);
                        slot.dirty = false;
                    }
                }
                Err(msg) => {
                    self.load_err = Some(format!("{msg} Esc returns to the title."));
                }
            }
        }
    }

    fn insert_ready(&mut self, key: (i32, i32), cpu: Chunk) {
        let (cq, cr) = chunk_of_cam(self.cam.x, self.cam.z);
        let _ = (cq, cr);
        let lod = tidewake_core::stream::is_lod(key.0, key.1, self.cam.x, self.cam.z);
        self.chunks.insert(key, Slot { cpu, gpu: None, ready: None, lod, dirty: true });
        for (dq, dr) in tidewake_core::stream::neighbor_dirs() {
            if let Some(n) = self.chunks.get_mut(&(key.0 + dq, key.1 + dr)) {
                n.dirty = true;
            }
        }
    }

    fn view_cam(&self) -> (f64, f64, f64, f32, f32) {
        let real = self.player.eye_pos();
        let (ex, ey, ez) = if self.screen == Screen::Play {
            let (x, y, z) = self.render_feet;
            (x, y + (real.1 - self.player.y), z)
        } else {
            real
        };
        let yaw = self.player.yaw;
        let pitch = self.player.pitch;
        if matches!(self.screen, Screen::Title | Screen::Skies | Screen::NewSky | Screen::Settings) {
            return (self.cam.x, self.cam.y, self.cam.z, self.cam.yaw, self.cam.pitch);
        }
        if self.cam_view == 0 || self.screen != Screen::Play {
            return (ex, ey, ez, yaw, pitch);
        }
        let (fx, fy, fz) = look(yaw, pitch);
        let sign = if self.cam_view == 2 { 1.0 } else { -1.0 };
        let dist = if self.cam_view == 2 { 2.6 } else { 4.0 };
        let mut best = (ex, ey, ez);
        for i in 1..=16 {
            let t = dist * i as f64 / 16.0;
            let nx = ex + sign * fx as f64 * t;
            let ny = ey + sign * fy as f64 * t;
            let nz = ez + sign * fz as f64 * t;
            let (q, r) = cell_at(nx, nz);
            let ly = (ny / LAYER).floor() as i32;
            if tidewake_core::materials::is_solid(self.get(q, r, ly)) {
                break;
            }
            best = (nx, ny, nz);
        }
        if self.cam_view == 2 {
            (best.0, best.1, best.2, yaw + std::f32::consts::PI, -pitch)
        } else {
            (best.0, best.1, best.2, yaw, pitch)
        }
    }

    fn draws(&self, gpu: &Gpu) -> Vec<&GpuMesh> {
        let aspect = gpu.aspect();
        let proj = wgpu_projection(FOV_DEG.to_radians(), aspect, 0.08, 800.0);
        let (cx, cy, cz, yaw, pitch) = self.view_cam();
        let (fx, fy, fz) = look(yaw, pitch);
        let view = Mat4::look_to_rh(Vec3::ZERO, Vec3::new(fx, fy, fz), Vec3::Y);
        let vp = proj * view;
        let mut out = Vec::new();
        for ((cq, cr), slot) in &self.chunks {
            let Some(mesh) = slot.gpu.as_ref() else { continue };
            let q0 = *cq as i64 * CHUNK as i64;
            let r0 = *cr as i64 * CHUNK as i64;
            let (ox, oz) = center(q0, r0);
            let atmo = tide::atmosphere(self.time);
            let horizon = atmo.horizon;
            let sun = atmo.sun;
            let uni = FrameUni {
                vp: vp.to_cols_array_2d(),
                offset: [(ox - cx) as f32, (0.0 - cy) as f32, (oz - cz) as f32, 28.0],
                fog: [horizon[0], horizon[1], horizon[2], if slot.lod { 220.0 } else { 150.0 }],
                sun: [sun[0], sun[1], sun[2], 0.0],
            };
            gpu.write_uni(mesh, &uni);
            out.push(mesh);
        }
        for mesh in [self.cloud_gpu.as_ref(), self.mob_gpu.as_ref(), self.figure_gpu.as_ref()].into_iter().flatten() {
            let atmo = tide::atmosphere(self.time);
            let horizon = atmo.horizon;
            let sun = atmo.sun;
            let uni = FrameUni {
                vp: vp.to_cols_array_2d(),
                offset: [0.0, 0.0, 0.0, 28.0],
                fog: [horizon[0], horizon[1], horizon[2], 150.0],
                sun: [sun[0], sun[1], sun[2], 0.0],
            };
            gpu.write_uni(mesh, &uni);
            out.push(mesh);
        }
        out
    }
}

const LOAD_LINES: [&str; 5] = [
    "Gathering clouds",
    "Waking the wind",
    "Sorting hexagons",
    "Tuning the tides",
    "Polishing crystals",
];

/// Python's GUI origin is the bottom-left. `bottom` is that y, `h` is the widget height.
fn from_bottom(fh: f32, bottom: f32, h: f32) -> f32 {
    fh - bottom - h
}

fn title_buttons(fw: f32, fh: f32) -> [Button; 5] {
    let bw = 268.0;
    let bh = 44.0;
    let x = (fw - bw) * 0.5;
    let y0 = fh * 0.34;
    std::array::from_fn(|i| {
        let bottom = y0 - i as f32 * 54.0;
        Button { x, y: from_bottom(fh, bottom, bh), w: bw, h: bh }
    })
}

struct SkiesChrome {
    panel: Button,
    rows: [Button; 6],
    actions: [Button; 5],
}

fn skies_chrome(fw: f32, fh: f32) -> SkiesChrome {
    let pw = (760.0_f32).min(fw - 40.0);
    let ph = (560.0_f32).min(fh - 40.0);
    let px = (fw - pw) * 0.5;
    let py = (fh - ph) * 0.5;
    let bw = (pw - 48.0 - 40.0) / 5.0;
    let bh = 38.0;
    let by = py + 24.0;
    let actions = std::array::from_fn(|i| Button {
        x: px + 24.0 + i as f32 * (bw + 10.0),
        y: from_bottom(fh, by, bh),
        w: bw,
        h: bh,
    });
    let row_h = 52.0;
    let rows = std::array::from_fn(|i| Button {
        x: px + 24.0,
        y: from_bottom(fh, py + ph - 110.0 - (i as f32 + 1.0) * row_h, row_h - 8.0),
        w: pw - 48.0,
        h: row_h - 8.0,
    });
    SkiesChrome {
        panel: Button { x: px, y: from_bottom(fh, py, ph), w: pw, h: ph },
        rows,
        actions,
    }
}

fn newsky_chrome(fw: f32, fh: f32) -> (Button, Button, Button) {
    let pw = (1080.0_f32).min(fw - 24.0);
    let ph = (680.0_f32).min(fh - 20.0);
    let px = (fw - pw) * 0.5;
    let py = (fh - ph) * 0.5;
    let bw = (pw - 56.0 - 12.0) / 2.0;
    let dream = Button { x: px + 28.0, y: from_bottom(fh, py + 26.0, 42.0), w: bw, h: 42.0 };
    let back = Button { x: px + 28.0 + bw + 12.0, y: dream.y, w: bw, h: 42.0 };
    (Button { x: px, y: from_bottom(fh, py, ph), w: pw, h: ph }, dream, back)
}

fn settings_chrome(fw: f32, fh: f32) -> (Button, Button) {
    let pw = (860.0_f32).min(fw - 30.0);
    let ph = (520.0_f32).min(fh - 30.0);
    let px = (fw - pw) * 0.5;
    let py = (fh - ph) * 0.5;
    let done = Button { x: fw * 0.5 - 110.0, y: from_bottom(fh, py + 22.0, 40.0), w: 220.0, h: 40.0 };
    (Button { x: px, y: from_bottom(fh, py, ph), w: pw, h: ph }, done)
}

fn pill(ui: &mut Writer, b: Button, label: &str, primary: bool) {
    let fill = if primary { [0.98, 0.64, 0.54, 1.0] } else { [0.99, 0.97, 0.95, 0.96] };
    let ink = if primary { [1.0, 1.0, 1.0, 1.0] } else { [0.24, 0.22, 0.34, 1.0] };
    ui.rect(b.x, b.y + 2.0, b.w, b.h, [0.30, 0.24, 0.40, 0.18]);
    ui.rect(b.x, b.y, b.w, b.h, fill);
    ui.text(2, label, b.x + b.w * 0.5, b.y + b.h * 0.68, 14.0, ink, true);
}

fn paper_panel(ui: &mut Writer, b: Button) {
    ui.rect(b.x, b.y + 6.0, b.w, b.h, [0.15, 0.10, 0.25, 0.18]);
    ui.rect(b.x, b.y, b.w, b.h, [0.99, 0.97, 0.94, 0.96]);
}

fn journal_body(tab: usize) -> Vec<String> {
    match tab {
        1 => vec![
            "Press E for the backpack.".into(),
            "The first four hotbar slots are a 2x2 pocket.".into(),
            "Heartwood becomes Planks. Planks become Sticks and a Tinker Bench.".into(),
            "Right-click a placed bench for the wider grid.".into(),
            "A Kiln (stone in a ring) smelts ore, sand, clay and hopmeat.".into(),
        ],
        2 => vec![
            "Woolhop — fluffy and calm. Drops fluff and hopmeat.".into(),
            "Pebblebeak — a round little bird. Drops plumes and eggs.".into(),
            "Mossback — a slow tortoise. Drops mossrock and vines.".into(),
            "Skywhale — a huge peaceful drifter between the islands.".into(),
            "Fairy — a tiny glow near flowers. Harmless.".into(),
            "Gloomling — comes out at dusk and fades in the light.".into(),
        ],
        3 => vec![
            "Dormant spires stand on old plinths.".into(),
            "Place what they long for on the six hexes around the base.".into(),
            "Each awakening teaches Glide, then Updraft, then Tidecall.".into(),
            "The wayfinder at the top of the screen points toward the next one.".into(),
        ],
        4 => vec![
            "W A S D / mouse — walk and look".into(),
            "Space — jump, hold to glide, climb vines".into(),
            "Shift — crouch     Ctrl — hurry     C — down".into(),
            "Left click — mine     Right click — place, use, eat".into(),
            "1-9 / wheel — hotbar     E — backpack     J — journal".into(),
            "T — tidecall once learned     Enter or / — a command".into(),
            "F1 hide HUD    F3 details    F4 dev mode    F fly    F5 camera".into(),
            "Esc — rest".into(),
        ],
        _ => vec![
            "Mine — hold left click. Wood comes off by hand; stone needs a pick.".into(),
            "Build — pick a slot with 1-9 or the wheel, then right click.".into(),
            "Craft — press E. Heartwood to Planks, then a Tinker Bench.".into(),
            "Smelt — a Kiln turns ore into ingots and cooks hopmeat.".into(),
            "Eat — right click food. Hearts return when you are well fed.".into(),
            "Tides — the sky turns between Lighttide and Dusktide.".into(),
            "Fall into the clouds and they carry you back.".into(),
        ],
    }
}

fn journal_tabs(fw: f32, fh: f32) -> [Button; 5] {
    let pw = (920.0_f32).min(fw - 30.0);
    let ph = (600.0_f32).min(fh - 30.0);
    let px = (fw - pw) * 0.5;
    let py_bottom = (fh - ph) * 0.5;
    let top = from_bottom(fh, py_bottom, ph);
    std::array::from_fn(|i| {
        let tw = 104.0;
        Button {
            x: px + pw - 30.0 - (5 - i) as f32 * (tw + 8.0),
            y: top + 22.0,
            w: tw,
            h: 36.0,
        }
    })
}

fn journal_close(fw: f32, fh: f32) -> Button {
    let pw = (920.0_f32).min(fw - 30.0);
    let ph = (600.0_f32).min(fh - 30.0);
    let px = (fw - pw) * 0.5;
    let top = from_bottom(fh, (fh - ph) * 0.5, ph);
    Button { x: px + pw - 170.0, y: top + ph - 60.0, w: 140.0, h: 38.0 }
}

fn backpack_close(fw: f32, fh: f32) -> Button {
    let pw = 640.0_f32.min(fw - 40.0);
    let ph = 420.0_f32.min(fh - 40.0);
    let px = (fw - pw) * 0.5;
    let py = (fh - ph) * 0.5;
    Button { x: px + pw - 170.0, y: py + ph - 60.0, w: 140.0, h: 38.0 }
}

fn settings_rows(fw: f32, fh: f32) -> [Button; 4] {
    let (panel, _) = settings_chrome(fw, fh);
    std::array::from_fn(|i| Button {
        x: panel.x + 26.0,
        y: panel.y + 90.0 + i as f32 * 52.0,
        w: panel.w - 52.0,
        h: 42.0,
    })
}

fn rest_buttons(fw: f32, fh: f32) -> [Button; 5] {
    let bw = 260.0;
    let bh = 42.0;
    let x = fw * 0.5 - bw * 0.5;
    let y0 = fh * 0.52;
    std::array::from_fn(|i| {
        let bottom = y0 - i as f32 * 52.0;
        Button { x, y: from_bottom(fh, bottom, bh), w: bw, h: bh }
    })
}

fn logical_size(window: &Window) -> (f32, f32) {
    let scale = window.scale_factor();
    let size = window.inner_size().to_logical::<f32>(scale);
    (size.width.max(1.0), size.height.max(1.0))
}

fn to_logical(physical: f64, scale: f64) -> f32 {
    (physical / scale.max(0.5)) as f32
}

fn shift(origin: i32, local: i32) -> (i32, i32) {
    let q = origin as i64 * CHUNK as i64 + local as i64;
    (q.div_euclid(CHUNK as i64) as i32, q.rem_euclid(CHUNK as i64) as i32)
}

fn chunk_of_cam(x: f64, z: f64) -> (i32, i32) {
    let (q, r) = tidewake_core::hex::cell_at(x, z);
    chunk_of(q, r)
}

fn look(yaw: f32, pitch: f32) -> (f32, f32, f32) {
    // Python forward_vector: yaw 0 looks down -z, positive pitch looks up.
    let cp = pitch.cos();
    (yaw.sin() * cp, pitch.sin(), -yaw.cos() * cp)
}

/// glam's perspective is OpenGL clip z in [-1, 1]. wgpu clips z to [0, 1],
/// so without this remap the near half of every prism is discarded and only
/// the inside of the far wall remains.
fn wgpu_projection(fov: f32, aspect: f32, near: f32, far: f32) -> Mat4 {
    let to_wgpu = Mat4::from_cols(
        Vec4::new(1.0, 0.0, 0.0, 0.0),
        Vec4::new(0.0, 1.0, 0.0, 0.0),
        Vec4::new(0.0, 0.0, 0.5, 0.0),
        Vec4::new(0.0, 0.0, 0.5, 1.0),
    );
    to_wgpu * Mat4::perspective_rh(fov, aspect, near, far)
}

impl ApplicationHandler for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }
        let attrs = Window::default_attributes()
            .with_title(format!("Tidewake {VERSION}"))
            .with_inner_size(LogicalSize::new(1280.0, 720.0));
        let window = match event_loop.create_window(attrs) {
            Ok(w) => Arc::new(w),
            Err(err) => {
                log::error!("could not open a window: {err}");
                event_loop.exit();
                return;
            }
        };
        match Gpu::new(Arc::clone(&window)) {
            Ok(gpu) => {
                log::info!("Tidewake {VERSION} ({})", gpu.adapter_name());
                self.game = Some(Game::boot());
                self.gpu = Some(gpu);
                self.window = Some(window);
            }
            Err(err) => {
                note_error(&format!("graphics init failed: {err}"));
                event_loop.exit();
            }
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        let Some(window) = self.window.clone() else { return };
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::Focused(false) => {
                let _ = window.set_cursor_grab(CursorGrabMode::None);
                window.set_cursor_visible(true);
                if let Some(game) = self.game.as_mut() {
                    game.grabbed = false;
                }
            }
            WindowEvent::Resized(size) => {
                if let Some(gpu) = self.gpu.as_mut() {
                    gpu.resize(size.width, size.height);
                }
            }
            WindowEvent::CursorMoved { position, .. } => {
                if let Some(game) = self.game.as_mut() {
                    // winit reports physical pixels. Buttons are laid out in
                    // logical pixels, so divide by the window scale. This is
                    // what makes a click land at 100%, 125%, 150% and 200%.
                    let logical = position.to_logical::<f32>(window.scale_factor());
                    game.mouse = [logical.x, logical.y];
                }
            }
            WindowEvent::MouseWheel { delta, .. } => {
                if let Some(game) = self.game.as_mut() {
                    if game.screen == Screen::Play {
                        let dy = match delta {
                            MouseScrollDelta::LineDelta(_, y) => y,
                            MouseScrollDelta::PixelDelta(p) => p.y as f32 / 40.0,
                        };
                        if dy.abs() > 0.01 {
                            let step: i32 = if dy > 0.0 { -1 } else { 1 };
                            let n = game.save.selected as i32;
                            game.save.selected = (n + step).rem_euclid(9) as usize;
                        }
                    }
                }
            }
            WindowEvent::MouseInput { state, button, .. } => {
                if let Some(game) = self.game.as_mut() {
                    if game.screen == Screen::Play {
                        if !game.grabbed && state == ElementState::Pressed {
                            let _ = window.set_cursor_grab(CursorGrabMode::Locked);
                            window.set_cursor_visible(false);
                            game.grabbed = true;
                        } else if button == MouseButton::Left {
                            game.keys.mine = state == ElementState::Pressed;
                        } else if button == MouseButton::Right && state == ElementState::Pressed {
                            game.keys.place = true;
                        }
                    } else if state == ElementState::Pressed {
                        game.clicked = true;
                    }
                }
            }
            WindowEvent::KeyboardInput { event, .. } => {
                let down = event.state == ElementState::Pressed;
                let Some(game) = self.game.as_mut() else { return };
                if game.command.is_some() && down {
                    if let Some(text) = event.text.as_deref() {
                        if let Some(cmd) = game.command.as_mut() {
                            if text.chars().all(|c| c.is_ascii_graphic() || c == ' ') && cmd.len() < 48 {
                                cmd.push_str(text);
                            }
                        }
                    }
                } else if game.screen == Screen::NewSky && down {
                    if let Some(text) = event.text.as_deref() {
                        if text.chars().all(|c| c.is_ascii_digit() || c == '-') && game.seed_text.len() < 18 {
                            game.seed_text.push_str(text);
                        }
                    }
                }
                if let PhysicalKey::Code(code) = event.physical_key {
                    match code {
                        KeyCode::KeyW => game.keys.w = down,
                        KeyCode::KeyA => game.keys.a = down,
                        KeyCode::KeyS => game.keys.s = down,
                        KeyCode::KeyD => game.keys.d = down,
                        KeyCode::Space => {
                            game.keys.up = down;
                            if down { game.jump_edge = true; }
                        }
                        KeyCode::ShiftLeft | KeyCode::ShiftRight => game.keys.crouch = down,
                        KeyCode::KeyC => game.keys.down = down,
                        KeyCode::ControlLeft | KeyCode::ControlRight => game.keys.fast = down,
                        KeyCode::ArrowUp => {
                            if game.screen == Screen::Play {
                                game.keys.w = down;
                            } else if down && (game.screen == Screen::NewSky || game.screen == Screen::Settings) {
                                game.slider = (game.slider + 11) % 12;
                            }
                        }
                        KeyCode::ArrowDown => {
                            if game.screen == Screen::Play {
                                game.keys.s = down;
                            } else if down && (game.screen == Screen::NewSky || game.screen == Screen::Settings) {
                                game.slider = (game.slider + 1) % 12;
                            }
                        }
                        KeyCode::ArrowLeft => {
                            if game.screen == Screen::Play {
                                game.keys.a = down;
                            } else if down && (game.screen == Screen::NewSky || game.screen == Screen::Settings) {
                                game.settings.nudge(game.slider, -5);
                            }
                        }
                        KeyCode::ArrowRight => {
                            if game.screen == Screen::Play {
                                game.keys.d = down;
                            } else if down && (game.screen == Screen::NewSky || game.screen == Screen::Settings) {
                                game.settings.nudge(game.slider, 5);
                            }
                        }
                        KeyCode::F1 if down && game.screen == Screen::Play => game.hide_hud = !game.hide_hud,
                        KeyCode::F3 if down && game.screen == Screen::Play => game.show_debug = !game.show_debug,
                        KeyCode::F4 if down && game.screen == Screen::Play => game.dev = !game.dev,
                        KeyCode::KeyF if down && game.screen == Screen::Play && game.dev => {
                            game.player.drifting = !game.player.drifting;
                        }
                        KeyCode::F5 if down && game.screen == Screen::Play => {
                            game.cam_view = (game.cam_view + 1) % 3;
                        }
                        KeyCode::Enter | KeyCode::NumpadEnter if down && game.screen == Screen::NewSky => game.dream(),
                        KeyCode::Enter | KeyCode::NumpadEnter if down && game.command.is_some() => game.run_command(),
                        KeyCode::Backspace if down && game.screen == Screen::NewSky && game.command.is_none() => { game.seed_text.pop(); }
                        KeyCode::Backspace if down => { if let Some(cmd) = game.command.as_mut() { cmd.pop(); } }
                        KeyCode::KeyR if down && game.screen == Screen::Play => { game.save.eat(); }
                        KeyCode::KeyJ if down && (game.screen == Screen::Play || game.screen == Screen::Pause) => {
                            game.menu_from = game.screen;
                            game.journal_tab = 0;
                            game.screen = Screen::Journal;
                        }
                        KeyCode::Slash if down && game.screen == Screen::Play => game.command = Some(String::new()),
                        KeyCode::KeyT if down && game.screen == Screen::Play && game.save.stats.spires >= 3 => {
                            game.time += 180.0;
                        }
                        KeyCode::KeyE if down && game.screen == Screen::Play => {
                            let _ = window.set_cursor_grab(CursorGrabMode::None);
                            window.set_cursor_visible(true);
                            game.grabbed = false;
                            game.menu_from = Screen::Play;
                            game.screen = Screen::Backpack;
                        }
                        KeyCode::KeyE if down && game.screen == Screen::Backpack => {
                            game.screen = Screen::Play;
                        }
                        KeyCode::KeyF if down && game.screen == Screen::Play => game.deposit_held(),
                        KeyCode::KeyV if down && game.screen == Screen::Play => game.withdraw_panel(),
                        KeyCode::KeyG if down && game.screen == Screen::Play => {
                            if let Some(id) = game.glimmer.next_gift() {
                                if game.glimmer.buy(id) {
                                    game.save.stats.gifts += 1;
                                }
                            }
                        }
                        KeyCode::Digit1 if down => game.save.selected = 0,
                        KeyCode::Digit2 if down => game.save.selected = 1,
                        KeyCode::Digit3 if down => game.save.selected = 2,
                        KeyCode::Digit4 if down => game.save.selected = 3,
                        KeyCode::Digit5 if down => game.save.selected = 4,
                        KeyCode::Digit6 if down => game.save.selected = 5,
                        KeyCode::Digit7 if down => game.save.selected = 6,
                        KeyCode::Digit8 if down => game.save.selected = 7,
                        KeyCode::Digit9 if down => game.save.selected = 8,
                        KeyCode::Escape if down => {
                            if game.command.is_some() {
                                game.command = None;
                                return;
                            }
                            if game.screen == Screen::Journal || game.screen == Screen::Backpack || game.screen == Screen::Settings && game.menu_from == Screen::Pause {
                                game.screen = game.menu_from;
                                return;
                            }
                            if game.panel.is_some() {
                                game.panel = None;
                                return;
                            }
                            if game.screen == Screen::Play {
                                game.screen = Screen::Pause;
                                let _ = window.set_cursor_grab(CursorGrabMode::None);
                                window.set_cursor_visible(true);
                                game.grabbed = false;
                                return;
                            }
                            if game.screen == Screen::Pause {
                                game.screen = Screen::Play;
                                return;
                            }
                            let _ = window.set_cursor_grab(CursorGrabMode::None);
                            window.set_cursor_visible(true);
                            game.grabbed = false;
                            if game.screen == Screen::Play {
                                game.write_save();
                            }
                            if game.screen != Screen::Title {
                                game.screen = Screen::Title;
                                game.menu_world = false;
                                game.forget_world();
                                game.load_err = None;
                            }
                        }
                        _ => {}
                    }
                }
            }
            WindowEvent::RedrawRequested => {
                let (pixels, shown_fps, gen_ms, cam_y, fps_n, quit) = {
                    let Some(game) = self.game.as_mut() else { return };
                    let Some(gpu) = self.gpu.as_ref() else { return };
                    let now = Instant::now();
                    let dt = (now - game.last).as_secs_f32().clamp(0.0, 0.05);
                    game.last = now;
                    game.step(gpu, dt);
                    let pixels = if game.fonts.dirty { Some(game.fonts.pixels.clone()) } else { None };
                    (pixels, game.shown_fps, game.gen_ms, game.cam.y, game.fps_n, game.quit)
                };
                if quit {
                    event_loop.exit();
                    return;
                }
                if let Some(px) = pixels {
                    if let Some(gpu) = self.gpu.as_ref() {
                        gpu.upload_atlas(&px);
                    }
                    if let Some(game) = self.game.as_mut() {
                        game.fonts.dirty = false;
                    }
                }
                let figure_cpu = {
                    let game = self.game.as_ref().unwrap();
                    if game.screen == Screen::Play && game.cam_view != 0 {
                        let walking = game.player.vx.abs() + game.player.vz.abs() > 0.15;
                        let (cx, cy, cz, _, _) = game.view_cam();
                        Some(figure::place(
                            &figure::wanderer(game.time, walking),
                            game.player.yaw,
                            [game.render_feet.0, game.render_feet.1, game.render_feet.2],
                            [cx, cy, cz],
                        ))
                    } else {
                        None
                    }
                };
                if let Some(cpu) = figure_cpu {
                    let uploaded = self.gpu.as_ref().unwrap().upload(&cpu.verts, &cpu.idx);
                    self.game.as_mut().unwrap().figure_gpu = Some(uploaded);
                } else if let Some(game) = self.game.as_mut() {
                    game.figure_gpu = None;
                }
                let (cloud_cpu, mob_cpu) = {
                    let game = self.game.as_ref().unwrap();
                    let backdrop = matches!(
                        game.screen,
                        Screen::Play | Screen::Pause | Screen::Title | Screen::Skies | Screen::NewSky | Screen::Settings
                    );
                    if backdrop {
                        let (cx, cy, cz, _, _) = game.view_cam();
                        let cloud = tidewake_mesh::cloud_sea(game.time, [cx, cy, cz]);
                        let mut mobs = tidewake_mesh::CpuMesh { verts: Vec::new(), idx: Vec::new() };
                        for mob in game.mobs.iter().filter(|m| m.alive) {
                            let walking = mob.vx.abs() + mob.vz.abs() > 0.1;
                            let body = figure::creature(mob.kind, mob.t, walking);
                            let placed = figure::place(&body, mob.yaw, [mob.x, mob.y, mob.z], [cx, cy, cz]);
                            let base = mobs.verts.len() as u32;
                            mobs.verts.extend(placed.verts);
                            mobs.idx.extend(placed.idx.into_iter().map(|i| i + base));
                        }
                        (Some(cloud), Some(mobs))
                    } else {
                        (None, None)
                    }
                };
                if let Some(cpu) = cloud_cpu {
                    self.game.as_mut().unwrap().cloud_gpu = Some(self.gpu.as_ref().unwrap().upload(&cpu.verts, &cpu.idx));
                }
                if let Some(cpu) = mob_cpu {
                    let gpu_mesh = if cpu.idx.is_empty() { None } else { Some(self.gpu.as_ref().unwrap().upload(&cpu.verts, &cpu.idx)) };
                    self.game.as_mut().unwrap().mob_gpu = gpu_mesh;
                }
                let (lw, lh) = logical_size(&window);
                let ui = self.game.as_mut().unwrap().ui(lw, lh);
                let screen = self.game.as_ref().unwrap().screen;
                let playing = !matches!(screen, Screen::Title | Screen::Skies | Screen::NewSky | Screen::Settings)
                    || self.game.as_ref().unwrap().menu_world;
                let playing = playing && screen != Screen::Loading;
                let draws: Vec<&GpuMesh> = if playing {
                    self.game.as_ref().unwrap().draws(self.gpu.as_ref().unwrap())
                } else {
                    Vec::new()
                };
                let n = draws.len();
                let tris: u32 = draws.iter().map(|m| m.n_idx / 3).sum();
                let ui_quads = ui.len() / 6;
                let atmo = tide::atmosphere(self.game.as_ref().unwrap().time);
                let (zenith, horizon, sun) = (atmo.zenith, atmo.horizon, atmo.sun);
                let play_time = self.game.as_ref().unwrap().time;
                self.gpu.as_ref().unwrap().write_sky(zenith, horizon, sun, play_time);
                let clear = if screen == Screen::Loading {
                    wgpu::Color { r: 0.95, g: 0.88, b: 0.86, a: 1.0 }
                } else if playing {
                    wgpu::Color { r: horizon[0] as f64, g: horizon[1] as f64, b: horizon[2] as f64, a: 1.0 }
                } else {
                    wgpu::Color { r: 0.55, g: 0.62, b: 0.78, a: 1.0 }
                };
                let shot = std::env::var("TIDEWAKE_SHOT").ok();
                let take = shot.is_some() && self.frame_limit.is_some_and(|lim| self.frames + 1 >= lim);
                let rendered = if take {
                    match self.gpu.as_mut().unwrap().render_rgba(clear, draws, &ui) {
                        Ok(px) => {
                            let size = window.inner_size();
                            if let Err(err) = write_ppm(shot.as_deref().unwrap_or("shot.ppm"), size.width, size.height, &px) {
                                log::error!("shot failed: {err}");
                            } else {
                                log::info!("wrote {}", shot.unwrap_or_default());
                            }
                            Ok(())
                        }
                        Err(err) => Err(err),
                    }
                } else {
                    self.gpu.as_mut().unwrap().render(clear, draws, &ui)
                };
                if let Err(err) = rendered {
                    log::error!("render failed: {err}");
                    event_loop.exit();
                    return;
                }
                if fps_n == 0 {
                    let _ = window.set_title(&format!(
                        "Tidewake {VERSION}  —  {:.0} fps  —  {} chunks  —  gen {:.1} ms",
                        shown_fps, n, gen_ms
                    ));
                }
                self.frames = self.frames.saturating_add(1);
                if self.frame_limit.is_some_and(|lim| self.frames >= lim) {
                    log::info!(
                        "drew {} frame(s) at {:.0} fps, {} chunks, {} tris, {} ui, last gen {:.1} ms, cam y {:.1} (layer {:.0})",
                        self.frames,
                        shown_fps,
                        n,
                        tris,
                        ui_quads,
                        gen_ms,
                        cam_y,
                        cam_y / LAYER
                    );
                    event_loop.exit();
                }
            }
            _ => {}
        }
    }

    fn device_event(&mut self, _event_loop: &ActiveEventLoop, _id: winit::event::DeviceId, event: DeviceEvent) {
        if let DeviceEvent::MouseMotion { delta } = event {
            if let Some(game) = self.game.as_mut() {
                    if game.grabbed && game.screen == Screen::Play {
                    // 0.12 degrees per pixel at 100% sensitivity, matching app.py.
                    // winit's dy is positive when the mouse moves down; Python's dy is positive upward.
                    let sens = 0.12_f32.to_radians() * game.look_sens;
                    let dy = if game.invert_y { delta.1 } else { -delta.1 };
                    game.player.yaw += delta.0 as f32 * sens;
                    game.player.pitch = (game.player.pitch + dy as f32 * sens).clamp((-89.0_f32).to_radians(), 89.0_f32.to_radians());
                    game.sync_cam();
                }
            }
        }
    }

    fn about_to_wait(&mut self, _event_loop: &ActiveEventLoop) {
        if let Some(window) = self.window.as_ref() {
            window.request_redraw();
        }
    }
}

fn write_ppm(path: &str, w: u32, h: u32, rgba: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    let mut f = std::fs::File::create(path)?;
    write!(f, "P6\n{w} {h}\n255\n")?;
    for px in rgba.chunks(4) {
        if px.len() >= 3 {
            f.write_all(&px[..3])?;
        }
    }
    Ok(())
}

fn error_log_path() -> std::path::PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.join("tidewake-error.log")))
        .unwrap_or_else(|| std::path::PathBuf::from("tidewake-error.log"))
}

fn note_error(msg: &str) {
    log::error!("{msg}");
    let _ = std::fs::write(error_log_path(), msg);
}

fn main() {
    let prev = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let msg = format!("Tidewake panic: {info}\n");
        let _ = std::fs::write(error_log_path(), &msg);
        prev(info);
    }));
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info")).init();
    log::info!("Tidewake {VERSION}");
    let event_loop = EventLoop::new().expect("event loop");
    let mut app = App::new();
    event_loop.run_app(&mut app).expect("event loop run");
}

#[cfg(test)]
mod ui_tests {
    use super::*;

    #[test]
    fn new_sky_click_lands_on_the_drawn_button_at_every_scale() {
        let (fw, fh) = (1280.0, 720.0);
        let title = title_buttons(fw, fh);
        assert_eq!(title.len(), 5);
        assert!(title[0].hit(title[0].x + 4.0, title[0].y + 4.0));
        assert!(!title[0].hit(title[1].x + 4.0, title[1].y + 4.0));
        let skies = skies_chrome(fw, fh);
        assert!(skies.actions[1].hit(skies.actions[1].x + 4.0, skies.actions[1].y + 4.0));
        assert!(!skies.actions[1].hit(skies.actions[4].x + 2.0, skies.actions[4].y + 2.0));
        for scale in [1.0, 1.25, 1.5, 2.0] {
            let px = (title[0].x + 12.0) as f64 * scale;
            let py = (title[0].y + 12.0) as f64 * scale;
            assert!(title[0].hit(to_logical(px, scale), to_logical(py, scale)));
        }
    }
}
