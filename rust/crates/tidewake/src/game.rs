//! The sky, the player, and one simulation step. The window loop lives in main.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Instant;

use glam::{Mat4, Vec3};
use tidewake_core::chunk::{self, Chunk};
use tidewake_core::columns::Generator;
use tidewake_core::config::{CHUNK, EYE, FAR_DISTANCE_MAX, LAYER, REACH, VERSION, VIEW_DISTANCE_MAX, VIEW_DISTANCE_MIN};
use tidewake_core::hex::{center, cell_at, chunk_of};
use tidewake_core::lesson;
use tidewake_core::mobs::{Mob, MobStore};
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
use winit::window::Window;

use tidewake_render::{RenderWorld, SectionKey};
use tidewake_ui::{present, Bearing, Fonts, PlayPrefs, Screen, UiAction, UiInput, UiModel, UiPathNode, UiSlot};

use crate::music::{self, PlayCtx};
use crate::pool;
use crate::sfx::{self, Cue};

const EYE_FALLBACK: f64 = EYE;

const GEN_PER_FRAME: usize = 2;
/// Far columns use the coarse generator, so the ring can fill faster than detail.
const LOD_GEN_PER_FRAME: usize = 6;
const UPLOAD_PER_FRAME: usize = 3;
/// LOD meshes are cheap run-length prisms; upload a few whole far columns each frame.
const LOD_UPLOAD_PER_FRAME: usize = 6;
/// Section snapshots built on the main thread each frame. Nearest first.
const REMESH_PER_FRAME: usize = 4;
/// Whole far columns remeshed per frame. A 1000-layer column holds many sections,
/// so the near 4-section cap would leave the LOD band empty for a long time.
const LOD_REMESH_COLUMNS: usize = 3;
const FAR_CAP: i32 = FAR_DISTANCE_MAX;

pub(crate) struct Keys {
    pub(crate) w: bool,
    pub(crate) a: bool,
    pub(crate) s: bool,
    pub(crate) d: bool,
    pub(crate) up: bool,
    /// C, and Shift while flying: move down.
    pub(crate) down: bool,
    /// Shift: crouch on the ground. Also stops a right-click from using a block.
    pub(crate) crouch: bool,
    /// Ctrl: sprint.
    pub(crate) fast: bool,
    pub(crate) mine: bool,
    pub(crate) place: bool,
}

pub(crate) struct Cam {
    pub(crate) x: f64,
    pub(crate) y: f64,
    pub(crate) z: f64,
    pub(crate) yaw: f32,
    pub(crate) pitch: f32,
}

pub(crate) struct Slot {
    pub(crate) cpu: Chunk,
    /// Section meshes a worker finished. Uploaded only if `edit` still matches.
    /// `(edit, meshes, replace_column)`.
    pub(crate) ready: Option<(u64, Vec<(i32, tidewake_mesh::MeshData)>, bool)>,
    pub(crate) lod: bool,
    pub(crate) dirty: bool,
    /// Section rows still waiting for a remesh snapshot.
    pub(crate) pending: Vec<i32>,
    /// Bumped when a neighbouring column arrives or an edit lands.
    pub(crate) mesh_stamp: u64,
    /// `mesh_stamp` captured when the in-flight remesh snapshot was taken.
    pub(crate) snap_stamp: u64,
    /// Cached sky-blocker bits so remesh snapshots skip the full-column walk.
    pub(crate) sky: tidewake_mesh::SkyBits,
}

/// Rolling frame-phase times for the F3 overlay. Hidden frames skip the clocks.
#[derive(Clone, Debug, Default)]
pub(crate) struct FrameTimes {
    pub gpu: String,
    pub fps: f32,
    pub frame_ms: f32,
    pub columns: u32,
    pub sections: u32,
    pub draws: u32,
    pub chunk_drain: f32,
    pub rebuild_beacons: f32,
    pub remesh_snapshot: f32,
    pub render_prepare: f32,
    pub draw_opaque: f32,
    pub draw_trans: f32,
    pub clouds_post: f32,
    pub ui: f32,
    pub present: f32,
}

impl FrameTimes {
    fn blend(slot: &mut f32, sample: f32) {
        if *slot <= 0.0 {
            *slot = sample;
        } else {
            *slot = *slot * 0.85 + sample * 0.15;
        }
    }

    pub(crate) fn record(&mut self, sample: &FrameTimes) {
        self.gpu = sample.gpu.clone();
        self.fps = sample.fps;
        Self::blend(&mut self.frame_ms, sample.frame_ms);
        self.columns = sample.columns;
        self.sections = sample.sections;
        self.draws = sample.draws;
        Self::blend(&mut self.chunk_drain, sample.chunk_drain);
        Self::blend(&mut self.rebuild_beacons, sample.rebuild_beacons);
        Self::blend(&mut self.remesh_snapshot, sample.remesh_snapshot);
        Self::blend(&mut self.render_prepare, sample.render_prepare);
        Self::blend(&mut self.draw_opaque, sample.draw_opaque);
        Self::blend(&mut self.draw_trans, sample.draw_trans);
        Self::blend(&mut self.clouds_post, sample.clouds_post);
        Self::blend(&mut self.ui, sample.ui);
        Self::blend(&mut self.present, sample.present);
    }
}

pub(crate) struct Game {
    pub(crate) gen: Generator,
    pub(crate) cam: Cam,
    pub(crate) keys: Keys,
    pub(crate) grabbed: bool,
    pub(crate) chunks: HashMap<(i32, i32), Slot>,
    pub(crate) last: Instant,
    pub(crate) fps_t: f32,
    pub(crate) fps_n: u32,
    pub(crate) shown_fps: f32,
    pub(crate) gen_ms: f32,
    pub(crate) screen: Screen,
    pub(crate) player: Player,
    pub(crate) tutorial: bool,
    /// Per-slot respawn wait for the lesson cast, seconds.
    pub(crate) cast_cool: Vec<f32>,
    pub(crate) cast_live: Vec<bool>,
    pub(crate) cast_dead: Vec<bool>,
    lesson_xz: (f64, f64),
    pub(crate) fonts: Fonts,
    pub(crate) mouse: [f32; 2],
    pub(crate) clicked: bool,
    pub(crate) ui_in: UiInput,
    pub(crate) seed_text: String,
    pub(crate) load_err: Option<String>,
    pub(crate) quit: bool,
    pub(crate) jump_edge: bool,
    /// 0 first person, 1 behind, 2 in front. Starts in first person, matching 1.4.6.
    pub(crate) cam_view: u8,
    pub(crate) toast_title: String,
    pub(crate) toast_sub: String,
    pub(crate) toast_left: f32,
    pub(crate) sky_title: String,
    pub(crate) focus_name: bool,
    pub(crate) dreamer_pick: bool,
    pub(crate) drag_slider: Option<usize>,
    pub(crate) sky_sel: Option<usize>,
    pub(crate) sky_scroll: i32,
    pub(crate) modal: u8,
    pub(crate) rename_text: String,
    pub(crate) sky_info: Vec<String>,
    pub(crate) mouse_left: bool,
    pub(crate) prefs: PlayPrefs,
    pub(crate) drag_pref: Option<u8>,
    pub(crate) last_sky: Option<(usize, std::time::Instant)>,
    pub(crate) time: f32,
    pub(crate) save: SkySave,
    pub(crate) spawn: (f64, f64, f64),
    pub(crate) listed: Vec<String>,
    pub(crate) music: Option<music::Music>,
    pub(crate) sfx: Option<sfx::Sfx>,
    pub(crate) music_volume: f32,
    pub(crate) sfx_volume: f32,
    pub(crate) step_t: f32,
    pub(crate) bite_cue: bool,
    pub(crate) mine_sound: f32,
    pub(crate) raining: bool,
    pub(crate) mobs: MobStore,
    pub(crate) mobs_ready: bool,
    /// Forget the GPU sections on the next step. Set on every world change.
    pub(crate) drop_sections: bool,
    /// Eye x, y, z and yaw/pitch in degrees, read once from `TIDEWAKE_CAM`.
    pinned_cam: Option<(f64, f64, f64, f32, f32)>,
    pub(crate) glimmer: Glimmer,
    pub(crate) motes: Vec<(f64, f64, f64)>,
    pub(crate) mining: Option<((i64, i64, i32), f32)>,
    /// Seconds until the next melee strike can land.
    pub(crate) attack_cd: f32,
    pub(crate) panel: Option<Panel>,
    pub(crate) settings: Settings,
    pub(crate) slider: usize,
    pub(crate) cast: Option<fish::Cast>,
    pub(crate) command: Option<String>,
    pub(crate) menu_from: Screen,
    pub(crate) journal_tab: usize,
    pub(crate) look_sens: f32,
    pub(crate) invert_y: bool,
    pub(crate) crops: Vec<(i64, i64, i32, f32)>,
    /// Title and menus show a live generated sky behind the buttons.
    pub(crate) menu_world: bool,
    pub(crate) load_frac: f32,
    /// F4. Flying (F) is only available once this is on, matching 1.4.6.
    pub(crate) dev: bool,
    pub(crate) show_debug: bool,
    pub(crate) hide_hud: bool,
    pub(crate) pool: pool::Pool,
    pub(crate) queued: std::collections::HashSet<(i32, i32)>,
    /// Columns that currently have meshes uploaded to the GPU.
    pub(crate) drawn_columns: std::collections::HashSet<(i32, i32)>,
    /// Headless stand-in for GPU sections so tests can count uploaded LOD meshes.
    /// `(opaque, cutout, translucent)`.
    pub(crate) cpu_sections: HashMap<tidewake_render::SectionKey, (bool, bool, bool)>,
    /// Last `(view, far)` the streamer applied. `None` until the first tick.
    last_stream_radii: Option<(i32, i32)>,
    pub(crate) world_version: u64,
    pub(crate) edit_version: u64,
    pub(crate) cache: tidewake_core::cache::ChunkCache,
    pub(crate) acc: f32,
    pub(crate) prev_feet: (f64, f64, f64),
    pub(crate) render_feet: (f64, f64, f64),
    prev_eye: f64,
    render_eye: f64,
    pub(crate) craft_n: u8,
    pub(crate) grid: Vec<tidewake_core::save::Slot>,
    pub(crate) cursor_item: Option<tidewake_core::save::Slot>,
    pub(crate) book_scroll: i32,
    pub(crate) path_sel: usize,
    pub(crate) path_scroll: f32,
    pub(crate) tide_rush: f32,
    pub(crate) mob_spawn_t: f32,
    pub(crate) drops: tidewake_core::drops::DroppedItemStore,
    pub(crate) last_safe: tidewake_core::rescue::SafeRing,
    /// 0..1 cloud-surge veil for Wave 2. Counts down after a void rescue.
    pub(crate) void_rescue_veil: f32,
    slow_fall: f32,
    fall_immune: f32,
    /// Last grounded feet y, used so a mid-fall save writes a safe pose.
    last_ground_y: Option<f64>,
    /// Held walk is ignored until this hits 0 after a rescue.
    move_suppress: f32,
    /// Waiting for rescue columns to stream in. Gravity is frozen.
    rescue_wait: Option<(i64, i64)>,
    /// Columns pinned so a rescue destination cannot unload mid-wait.
    rescue_pins: std::collections::HashSet<(i32, i32)>,
    pub(crate) pickup_combo: f32,
    pub(crate) beacons: Vec<tidewake_core::updraft::UpdraftColumn>,
    pub(crate) drag_from: Option<(u8, u16)>,
    pub(crate) look_hint: String,
    pub(crate) admin_scroll: i32,
    pub(crate) right_clicked: bool,
    pub(crate) released: bool,
    pub(crate) wheel: f32,
    pub(crate) wants_cursor: bool,
    pub(crate) spawn_salt: u32,
    /// Python `session.swing`: 1 at the start of a mine or use, decays at 3.5/s.
    swing: f32,
    /// Python `session.walk`: advances while moving, drives the held-item bob.
    walk_phase: f32,
    /// True for a newly dreamed sky, so loading can settle spawn like Python `finish_loading`.
    fresh_sky: bool,
    pub(crate) pos1: Option<(i64, i64, i32)>,
    pub(crate) pos2: Option<(i64, i64, i32)>,
    pub(crate) undo: Vec<Vec<(i64, i64, i32, u8)>>,
    hotbar_label: f32,
    last_hotbar: usize,
    pub(crate) profile: FrameTimes,
    pub(crate) gpu_label: String,
}

impl Keys {
    pub(crate) fn idle() -> Self {
        Self {
            w: false,
            a: false,
            s: false,
            d: false,
            up: false,
            down: false,
            crouch: false,
            fast: false,
            mine: false,
            place: false,
        }
    }
}

#[derive(Clone, Copy)]
pub(crate) enum Panel {
    Kiln(usize),
    Chest(usize),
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

    fn column_loaded(&self, q: i64, r: i64) -> bool {
        let (cq, cr) = chunk_of(q, r);
        self.chunks.contains_key(&(cq, cr))
    }
}

impl Game {
    pub(crate) fn boot() -> Self {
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
            cast_cool: Vec::new(),
            cast_live: Vec::new(),
            cast_dead: Vec::new(),
            lesson_xz: (0.0, 0.0),
            fonts: Fonts::load(),
            mouse: [0.0, 0.0],
            clicked: false,
            ui_in: UiInput::default(),
            seed_text: String::new(),
            load_err: None,
            quit: false,
            jump_edge: false,
            cam_view: 0,
            toast_title: String::new(),
            toast_sub: String::new(),
            toast_left: 0.0,
            sky_title: "My Sky".into(),
            focus_name: true,
            dreamer_pick: false,
            drag_slider: None,
            sky_sel: None,
            sky_scroll: 0,
            modal: 0,
            rename_text: String::new(),
            sky_info: Vec::new(),
            mouse_left: false,
            prefs: load_prefs(),
            drag_pref: None,
            last_sky: None,
            time: 0.0,
            save: SkySave::fresh("unsaved", 7, false, 0.0, 40.0, 0.0),
            spawn: (0.0, 40.0, 0.0),
            listed: Vec::new(),
            music: None,
            sfx: None,
            music_volume: 0.7,
            sfx_volume: 0.8,
            step_t: 0.0,
            bite_cue: false,
            mine_sound: 0.0,
            raining: false,
            mobs: MobStore::new(),
            mobs_ready: false,
            drop_sections: false,
            pinned_cam: parse_cam(),
            glimmer: Glimmer::default(),
            motes: Vec::new(),
            mining: None,
            attack_cd: 0.0,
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
            drawn_columns: std::collections::HashSet::new(),
            cpu_sections: HashMap::new(),
            last_stream_radii: None,
            world_version: 1,
            edit_version: 0,
            cache: tidewake_core::cache::ChunkCache::new(256),
            acc: 0.0,
            prev_feet: (0.0, 40.0, 0.0),
            render_feet: (0.0, 40.0, 0.0),
            prev_eye: EYE_FALLBACK,
            render_eye: EYE_FALLBACK,
            craft_n: 2,
            grid: vec![tidewake_core::save::Slot::empty(); 4],
            cursor_item: None,
            book_scroll: 0,
            path_sel: 0,
            path_scroll: 0.0,
            tide_rush: 0.0,
            mob_spawn_t: 1.0,
            drops: tidewake_core::drops::DroppedItemStore::new(),
            last_safe: tidewake_core::rescue::SafeRing::new(),
            void_rescue_veil: 0.0,
            slow_fall: 0.0,
            fall_immune: 0.0,
            last_ground_y: None,
            move_suppress: 0.0,
            rescue_wait: None,
            rescue_pins: std::collections::HashSet::new(),
            pickup_combo: 0.0,
            beacons: Vec::new(),
            drag_from: None,
            look_hint: String::new(),
            admin_scroll: 0,
            right_clicked: false,
            released: false,
            wheel: 0.0,
            wants_cursor: false,
            spawn_salt: 1,
            swing: 0.0,
            walk_phase: 0.0,
            fresh_sky: false,
            pos1: None,
            pos2: None,
            undo: Vec::new(),
            hotbar_label: 2.4,
            last_hotbar: 0,
            profile: FrameTimes::default(),
            gpu_label: String::new(),
        };
        match std::env::var("TIDEWAKE_PLAY").ok().as_deref() {
            Some("tutorial") => game.begin(true, 1),
            Some("sky") => game.begin(false, 7),
            _ => {}
        }
        // The Windows test runner hits an access violation if several tests open a
        // device at once. The shipped binary still opens music and effects.
        if cfg!(not(test)) {
            game.music = music::Music::open();
            game.sfx = game.music.as_ref().map(|music| sfx::Sfx::attach(music.handle()));
            if let Some(sfx) = game.sfx.as_mut() {
                sfx.set_volume(game.sfx_volume);
            }
        }
        match std::env::var("TIDEWAKE_SCREEN").ok().as_deref() {
            Some("skies") => {
                game.listed = save::list(&save::skies_dir());
                game.screen = Screen::Skies;
            }
            Some("settings") => game.screen = Screen::Settings,
            Some("newsky") => game.screen = Screen::NewSky,
            Some("backpack") => game.preview("backpack"),
            Some("bench") => game.preview("bench"),
            Some("kiln") => game.preview("kiln"),
            Some("chest") => game.preview("chest"),
            Some("path") => game.preview("path"),
            _ => {}
        }
        if std::env::var("TIDEWAKE_VIEW").ok().as_deref() == Some("third") {
            game.cam_view = 1;
        }
        if let Some(t) = std::env::var("TIDEWAKE_TIME").ok().and_then(|s| s.parse().ok()) {
            game.time = t;
        }
        if std::env::var("TIDEWAKE_HUD").ok().as_deref() == Some("0") {
            game.hide_hud = true;
        }
        game.apply_prefs();
        game
    }

    pub(crate) fn begin(&mut self, tutorial: bool, seed: i64) {
        self.tutorial = tutorial;
        self.forget_world();
        self.menu_world = false;
        self.load_frac = 0.0;
        self.load_err = None;
        self.screen = Screen::Loading;
        self.fresh_sky = !tutorial;
        self.pos1 = None;
        self.pos2 = None;
        self.undo.clear();
        if tutorial {
            let (x, y, z) = lesson::spawn();
            self.player = Player::at_feet(x, y, z);
            log::info!("lesson island at {x:.1}, {y:.1}, {z:.1}");
        } else {
            self.gen = Generator::new(seed, self.settings);
            let site = chunk::find_spawn(&self.gen);
            self.player = Player::at_feet(site.x, site.y, site.z);
            self.player.yaw = site.yaw;
            self.player.pitch = site.pitch;
            log::info!(
                "new sky seed {seed} at {:.1}, feet {:.1}, {:.1} yaw {:.1}° realm {}",
                site.x,
                site.y,
                site.z,
                site.yaw.to_degrees(),
                site.realm
            );
        }
        self.spawn = (self.player.x, self.player.y, self.player.z);
        self.prev_feet = (self.player.x, self.player.y, self.player.z);
        self.render_feet = self.prev_feet;
        self.prev_eye = self.player.eye_height();
        self.render_eye = self.prev_eye;
        self.crops.clear();
        self.clear_mobs();
        self.drops.clear();
        self.last_safe.clear();
        self.last_safe.seed_pose(self.spawn.0, self.spawn.1, self.spawn.2);
        self.last_ground_y = Some(self.spawn.1);
        self.move_suppress = 0.0;
        self.rescue_wait = None;
        self.rescue_pins.clear();
        self.void_rescue_veil = 0.0;
        self.slow_fall = 0.0;
        self.fall_immune = 0.0;
        self.beacons.clear();
        self.reset_dev_flags();
        let name = if tutorial { "the-lesson".into() } else { format!("sky-{seed}") };
        self.save = SkySave::fresh(name, seed, tutorial, self.player.x, self.player.y, self.player.z);
        self.save.yaw = self.player.yaw;
        self.save.pitch = self.player.pitch;
        self.save.spawn_x = self.spawn.0;
        self.save.spawn_y = self.spawn.1;
        self.save.spawn_z = self.spawn.2;
        self.cast_cool = vec![0.0; lesson::cast().len() + 1];
        self.cast_live = vec![false; lesson::cast().len() + 1];
        self.cast_dead = vec![false; lesson::cast().len() + 1];
        self.lesson_xz = (self.player.x, self.player.z);
        if tutorial {
            self.fill_tutorial_chests();
        }
        self.sync_cam();
    }

    fn reset_dev_flags(&mut self) {
        self.dev = false;
        self.player.noclip = false;
        self.player.drifting = false;
    }

    fn pose_is_void_or_falling(&self) -> bool {
        let (x, y, z) = (self.player.x, self.player.y, self.player.z);
        if tidewake_core::rescue::hard_backstop(x, y, z) {
            return true;
        }
        if self.rescue_wait.is_some() {
            return true;
        }
        if self.player.on_ground {
            return false;
        }
        tidewake_core::rescue::nothing_solid_within(self, x, y, z, tidewake_core::rescue::FALL_SAVE_DROP_M)
            || y < self.last_ground_y.unwrap_or(y) - 1.0
    }

    fn safe_save_pose(&self) -> (f64, f64, f64) {
        if !self.pose_is_void_or_falling()
            && self.player.x.is_finite()
            && self.player.y.is_finite()
            && self.player.z.is_finite()
        {
            return (self.player.x, self.player.y, self.player.z);
        }
        if let Some(spot) = self.last_safe.newest_first().into_iter().find(|s| s.y > tidewake_core::rescue::RESCUE_Y) {
            return (spot.x, spot.y, spot.z);
        }
        self.spawn
    }

    pub(crate) fn store_player_in_save(&mut self) {
        let (x, y, z) = self.safe_save_pose();
        self.save.x = x;
        self.save.y = y;
        self.save.z = z;
        self.save.yaw = self.player.yaw;
        self.save.pitch = self.player.pitch;
        self.save.spawn_x = self.spawn.0;
        self.save.spawn_y = self.spawn.1;
        self.save.spawn_z = self.spawn.2;
        self.save.safe_spots = self.last_safe.saved_spots();
    }

    pub(crate) fn apply_save_to_player(&mut self) {
        self.spawn = self.save.spawn_pose();
        self.last_safe.restore(&self.save.safe_spots);
        if self.last_safe.is_empty() {
            self.last_safe.seed_pose(self.spawn.0, self.spawn.1, self.spawn.2);
        }
        let (mut x, mut y, mut z) = (self.save.x, self.save.y, self.save.z);
        let voidish = !x.is_finite() || !y.is_finite() || !z.is_finite() || y < tidewake_core::rescue::RESCUE_Y;
        if voidish {
            if let Some(spot) = self.last_safe.newest_first().into_iter().next() {
                x = spot.x;
                y = spot.y;
                z = spot.z;
            } else {
                x = self.spawn.0;
                y = self.spawn.1;
                z = self.spawn.2;
            }
        }
        self.player.x = x;
        self.player.y = y;
        self.player.z = z;
        self.player.yaw = self.save.yaw;
        self.player.pitch = self.save.pitch;
        self.player.vx = 0.0;
        self.player.vy = 0.0;
        self.player.vz = 0.0;
        self.last_ground_y = Some(y);
        self.sync_cam();
    }

    pub(crate) fn load_named(&mut self, name: &str) {
        self.load_named_in(&save::skies_dir(), name);
    }

    pub(crate) fn load_named_in(&mut self, dir: &std::path::Path, name: &str) {
        let Ok(saved) = save::read(dir, name) else { return };
        self.begin(saved.tutorial, saved.seed);
        self.reset_dev_flags();
        self.fresh_sky = false;
        self.save = saved;
        self.save.ensure_inv();
        self.player.can_glide = self.save.stats.spires >= 1;
        self.player.can_updraft = self.save.stats.spires >= 2;
        self.apply_save_to_player();
        self.restore_crops();
    }

    fn restore_crops(&mut self) {
        self.crops.clear();
        for edit in &self.save.edits {
            if farm::is_crop(edit.mat) {
                self.crops.push((edit.q, edit.r, edit.y, 0.0));
            }
        }
    }

    pub(crate) fn write_save(&mut self) {
        self.write_save_in(&save::skies_dir());
    }

    /// Write the live sky. Tutorial skies and the title-backdrop world never touch disk.
    pub(crate) fn write_save_in(&mut self, dir: &std::path::Path) {
        if self.save.tutorial || self.menu_world {
            return;
        }
        self.store_player_in_save();
        if let Err(err) = save::write(dir, &self.save) {
            log::warn!("could not save: {err}");
        }
    }

    /// Play, and every overlay drawn over the live sky. Settings counts only when
    /// it was opened from an in-world screen such as Pause.
    pub(crate) fn in_world(&self) -> bool {
        self.screen.is_world() || (self.screen == Screen::Settings && self.menu_from.is_world())
    }

    /// Title, skies, new sky, and settings opened from those menus.
    pub(crate) fn menu_backdrop(&self) -> bool {
        menu_backdrop_screen(self.screen, self.menu_from)
    }

    fn pin_camera(&mut self) {
        let Some((x, eye_y, z, yaw, pitch)) = self.pinned_cam else { return };
        self.player.x = x;
        self.player.y = eye_y - self.player.eye;
        self.player.z = z;
        self.player.vx = 0.0;
        self.player.vy = 0.0;
        self.player.vz = 0.0;
        self.player.yaw = yaw.to_radians();
        self.player.pitch = pitch.to_radians();
        self.player.on_ground = false;
        self.prev_feet = (self.player.x, self.player.y, self.player.z);
        self.render_feet = self.prev_feet;
        self.prev_eye = self.player.eye_height();
        self.render_eye = self.prev_eye;
    }

    pub(crate) fn sync_cam(&mut self) {
        let (x, y, z) = self.player.eye_pos();
        self.cam.x = x;
        self.cam.y = y;
        self.cam.z = z;
        self.cam.yaw = self.player.yaw;
        self.cam.pitch = self.player.pitch;
    }

    pub(crate) fn cycle_view(&mut self) {
        self.cam_view = (self.cam_view + 1) % 3;
        let title = match self.cam_view {
            0 => "First person",
            1 => "Third person",
            _ => "Looking at you",
        };
        self.toast_title = title.into();
        self.toast_sub = "F5 cycles the camera, like in many sandbox games.".into();
        self.toast_left = 2.2;
    }

    pub(crate) fn step(&mut self, world: &mut RenderWorld, dt: f32) {
        self.toast_left = (self.toast_left - dt).max(0.0);
        let playing = self.in_world();
        let atmo = tide::atmosphere(self.time);
        let (water, under) = if playing { self.ear_context() } else { (false, 0.0) };
        let music_ctx = PlayCtx {
            playing,
            dusk: atmo.dusk,
            tutorial: self.tutorial && playing,
            water,
            rain: self.raining && playing,
            under,
        };
        let music_volume = self.music_volume;
        if let Some(music) = self.music.as_mut() {
            music.tick(music_ctx, music_volume, dt);
        }
        let menu = wants_menu_world(self.screen, self.menu_from);
        if menu {
            self.ensure_menu_world();
            self.time += dt;
            self.cam.yaw += dt * 0.12;
            self.player.yaw = self.cam.yaw;
        } else if !self.in_world() {
            world.set_held_item(&[], &[]);
            return;
        } else {
            self.advance_tide(dt);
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
        if self.pinned_cam.is_some() {
            self.pin_camera();
        } else if self.screen == Screen::Play && self.load_err.is_none() {
            self.prev_feet = (self.player.x, self.player.y, self.player.z);
            self.prev_eye = self.player.eye_height();
            self.mobs.snapshot_prev();
            if self.move_suppress > 0.0 {
                self.move_suppress = (self.move_suppress - dt).max(0.0);
            }
            if self.rescue_wait.is_some() {
                self.player.vx = 0.0;
                self.player.vy = 0.0;
                self.player.vz = 0.0;
                self.tick_void_rescue();
            } else {
            let mut fwd = (self.keys.w as i32 as f32) - (self.keys.s as i32 as f32);
            let mut strafe = (self.keys.d as i32 as f32) - (self.keys.a as i32 as f32);
            if self.move_suppress > 0.0 {
                fwd = 0.0;
                strafe = 0.0;
            }
            let jump_pressed = self.jump_edge;
            self.jump_edge = false;
            let mut player = self.player.clone();
            let down = self.keys.down || (self.keys.crouch && self.player.drifting);
            player.update(self, dt, fwd, strafe, self.keys.up, jump_pressed, down, self.keys.fast, self.keys.crouch);
            self.player = player;
            self.apply_updrafts(dt);
            if self.dev {
                self.save.health = 20.0;
                self.save.food = 20.0;
            }
            if !self.player.drifting {
                let moving = self.player.vx.abs() + self.player.vz.abs() > 0.2;
                let moving = moving || self.keys.w || self.keys.a || self.keys.s || self.keys.d;
                if !self.dev {
                    self.save.tick(dt, moving, self.keys.fast);
                }
                if self.save.health <= 0.0 {
                    self.teleport_to(self.spawn.0, self.spawn.1, self.spawn.2);
                    self.save.health = 20.0;
                    self.save.food = 12.0;
                }
                if self.player.landed > 0.0 {
                    self.cue(Cue::Land);
                    if !self.dev && self.fall_immune <= 0.0 {
                        self.save.health = (self.save.health - self.player.landed).max(1.0);
                    }
                    self.player.landed = 0.0;
                }
            }
            self.tick_void_rescue();
            }
            self.save.stats.play += dt;
            if self.tutorial {
                self.tick_lesson(dt);
            }
            let walk_spd = self.player.vx.hypot(self.player.vz);
            if self.player.on_ground && walk_spd > 0.5 && !self.player.drifting {
                self.walk_phase += walk_spd as f32 * dt;
            }
            let moving = self.player.on_ground && (self.player.vx.abs() + self.player.vz.abs() > 0.4);
            if moving {
                self.step_t -= dt;
                if self.step_t <= 0.0 {
                    self.step_t = if self.keys.fast { 0.28 } else { 0.42 };
                    let ground = self.ground_mat();
                    self.cue(Cue::Step(ground));
                }
            } else {
                self.step_t = 0.05;
            }
            self.grow_crops(dt);
            self.tick_cast(dt);
            let _ = path::poll(&mut self.save.stats);
            self.sync_cam();
            let dusk = tide::atmosphere(self.time).dusk;
            let (px, py, pz) = (self.player.x, self.player.y, self.player.z);
            let sense = tidewake_core::mobs::MobSense {
                px, py, pz,
                player_speed: self.player.vx.hypot(self.player.vz) as f32,
                crouching: self.player.crouching,
                sprinting: self.keys.fast,
                held: self.held_id(),
                dusk,
                peaceful: self.tutorial,
                raining: self.raining,
            };
            let mut mobs = std::mem::take(&mut self.mobs);
            mobs.update_all(dt, self, &sense);
            self.mobs = mobs;
            self.harvest_mob_drops();
            self.despawn_mobs();
            self.tick_gloom(dt);
            self.tick_loose(dt);
            self.refresh_look();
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
                self.replenish_tutorial();
                self.spawn_practice_gloom();
            }
            self.motes.clear();
            if self.prefs.motes {
                for i in 0..10 {
                    let ang = i as f64 * 0.9;
                    let dist = 4.0 + (i % 4) as f64 * 2.0;
                    self.motes.push((x + ang.cos() * dist, y + 1.2, z + ang.sin() * dist));
                }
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
        if self.save.selected != self.last_hotbar {
            self.last_hotbar = self.save.selected;
            self.hotbar_label = 2.4;
        } else if self.hotbar_label > 0.0 {
            self.hotbar_label = (self.hotbar_label - dt).max(0.0);
        }
        self.attack_cd = (self.attack_cd - dt).max(0.0);
        if self.screen == Screen::Play && self.keys.mine {
            self.dig(dt);
        } else {
            self.mining = None;
        }
        if self.screen == Screen::Play && self.keys.place {
            self.keys.place = false;
            self.place_block();
            self.swing = self.swing.max(0.45);
        }
        if self.screen == Screen::Play {
            let (px, py, pz) = (self.player.x, self.player.y + 1.0, self.player.z);
            let motes = std::mem::take(&mut self.motes);
            let mut keep = Vec::new();
            for (x, y, z) in motes {
                let d = ((x - px).powi(2) + (y - py).powi(2) + (z - pz).powi(2)).sqrt();
                if d < 1.4 {
                    let _ = self.save.give(263, 1);
                    self.save.stats.motes += 1;
                    self.cue(Cue::Chime);
                } else {
                    keep.push((x, y, z));
                }
            }
            self.motes = keep;
        }
        }
        }
        self.tick_held(world, dt);
        let alpha = (self.acc * 60.0).clamp(0.0, 1.0) as f64;
        self.render_feet = (
            self.prev_feet.0 + (self.player.x - self.prev_feet.0) * alpha,
            self.prev_feet.1 + (self.player.y - self.prev_feet.1) * alpha,
            self.prev_feet.2 + (self.player.z - self.prev_feet.2) * alpha,
        );
        self.render_eye = self.prev_eye + (self.player.eye_height() - self.prev_eye) * alpha;
        self.mobs.interpolate(alpha);

        if self.drop_sections {
            world.clear_sections();
            self.drawn_columns.clear();
            self.cpu_sections.clear();
            self.drop_sections = false;
        }
        if self.pinned_cam.is_some() {
            self.pin_camera();
            self.sync_cam();
        }
        let (cq, cr) = chunk_of_cam(self.cam.x, self.cam.z);
        if self.show_debug {
            self.profile.remesh_snapshot = 0.0;
            self.profile.rebuild_beacons = 0.0;
        }
        let t_drain = self.profile_clock();
        self.stream_tick(Some(world));
        self.note_phase(|p| p.chunk_drain = t_drain.map(|t| t.elapsed().as_secs_f32() * 1000.0).unwrap_or(0.0));

        self.fps_t += dt;
        self.fps_n += 1;
        if self.fps_t >= 0.5 {
            self.shown_fps = self.fps_n as f32 / self.fps_t;
            self.fps_t = 0.0;
            self.fps_n = 0;
        }
        if self.screen == Screen::Loading && self.load_err.is_none() {
            let ready = self.chunks.keys().filter(|(a, b)| (a - cq).abs().max((b - cr).abs()) <= 2).count();
            self.load_frac = (ready as f32 / 25.0).clamp(0.0, 1.0);
            if ready >= 25 && std::env::var("TIDEWAKE_HOLD").ok().as_deref() != Some("loading") {
                if self.fresh_sky {
                    self.settle_new_sky_spawn();
                    self.fresh_sky = false;
                }
                self.load_frac = 1.0;
                self.screen = Screen::Play;
                log::info!("sky ready, walking");
            }
        }
    }

    /// Load, unload, and remesh columns for the current camera and radii.
    /// `world` is absent in tests that have no GPU window.
    pub(crate) fn stream_tick(&mut self, mut world: Option<&mut RenderWorld>) {
        self.poll_jobs();
        self.apply_stream_radii(world.as_deref_mut());
        let (cq, cr) = chunk_of_cam(self.cam.x, self.cam.z);
        let (view, far) = self.stream_radii();
        let mut want = tidewake_core::stream::columns_in_view(cq, cr, self.cam.x, self.cam.z, view, far);
        if let Some((q, r)) = self.rescue_wait {
            for key in tidewake_core::rescue::pin_chunks_around(q, r) {
                self.rescue_pins.insert(key);
                if !want.contains(&key) {
                    want.insert(0, key);
                }
            }
        }
        let mut made = 0;
        let mut made_lod = 0;
        for key in &want {
            if self.load_err.is_some() {
                break;
            }
            let lod = tidewake_core::stream::is_lod(key.0, key.1, self.cam.x, self.cam.z, view);
            if let Some(slot) = self.chunks.get(key) {
                // Walking into a coarse far column rebuilds the full detail mesh.
                if !lod && slot.cpu.coarse && !self.queued.contains(key) && made < GEN_PER_FRAME {
                    let dist = tidewake_core::stream::column_distance(key.0, key.1, self.cam.x, self.cam.z);
                    let tutorial = self.tutorial && !self.menu_world;
                    let seed = if self.menu_world { self.gen.seed } else { self.save.seed };
                    self.pool.push(dist, *key, self.world_version, self.edit_version, tutorial, seed, self.settings, false);
                    self.queued.insert(*key);
                    made += 1;
                }
                continue;
            }
            if self.queued.contains(key) {
                continue;
            }
            if lod {
                if made_lod >= LOD_GEN_PER_FRAME {
                    continue;
                }
            } else if made >= GEN_PER_FRAME {
                continue;
            }
            if let Some(mut cpu) = self.cache.clone_of(key.0, key.1) {
                if cpu.coarse && !lod {
                    // Cached far voxels are missing caves and trees. Rebuild detail.
                } else {
                    self.save.apply_edits(&mut cpu);
                    self.insert_ready(*key, cpu);
                    continue;
                }
            }
            let dist = tidewake_core::stream::column_distance(key.0, key.1, self.cam.x, self.cam.z);
            let tutorial = self.tutorial && !self.menu_world;
            let seed = if self.menu_world { self.gen.seed } else { self.save.seed };
            self.pool.push(dist, *key, self.world_version, self.edit_version, tutorial, seed, self.settings, lod);
            self.queued.insert(*key);
            if lod {
                made_lod += 1;
            } else {
                made += 1;
            }
        }
        let gone: Vec<(i32, i32)> = self.chunks.keys().copied().filter(|k| {
            !self.rescue_pins.contains(k)
                && tidewake_core::stream::column_distance(k.0, k.1, self.cam.x, self.cam.z)
                    > tidewake_core::stream::keep_radius(far)
        }).collect();
        for key in &gone {
            self.unload_column(*key, world.as_deref_mut());
        }
        if !gone.is_empty() {
            self.despawn_mobs();
        }

        let mut uploaded = 0;
        let mut uploaded_lod = 0;
        let mut snaps_left = REMESH_PER_FRAME;
        let mut lod_cols_left = LOD_REMESH_COLUMNS;
        let mut keys: Vec<(f64, (i32, i32))> = self
            .chunks
            .iter()
            .filter(|(_, s)| s.dirty || s.ready.is_some())
            .map(|(k, _)| (tidewake_core::stream::column_distance(k.0, k.1, self.cam.x, self.cam.z), *k))
            .collect();
        keys.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
        for (dist, key) in keys {
            let lod = tidewake_core::stream::is_lod(key.0, key.1, self.cam.x, self.cam.z, view);
            if let Some(slot) = self.chunks.get_mut(&key) {
                if slot.lod != lod {
                    slot.lod = lod;
                    slot.dirty = true;
                    slot.pending.clear();
                }
            }
            let upload_cap = if lod { uploaded_lod < LOD_UPLOAD_PER_FRAME } else { uploaded < UPLOAD_PER_FRAME };
            if upload_cap {
                if let Some((edit, ready, replace)) = self.chunks.get_mut(&key).and_then(|s| s.ready.take()) {
                    if edit != self.edit_version {
                        if let Some(slot) = self.chunks.get_mut(&key) {
                            slot.dirty = true;
                            slot.pending.clear();
                        }
                    } else {
                        self.upload_sections(world.as_deref_mut(), key, lod, &ready, replace);
                        if replace {
                            if let Some(slot) = self.chunks.get_mut(&key) {
                                slot.dirty = true;
                            }
                        }
                        if lod {
                            uploaded_lod += 1;
                        } else {
                            uploaded += 1;
                        }
                    }
                }
            }
            if self.queued.contains(&key) {
                continue;
            }
            if lod {
                if lod_cols_left == 0 {
                    continue;
                }
            } else if snaps_left == 0 {
                continue;
            }
            let Some(slot) = self.chunks.get(&key) else { continue };
            if !slot.dirty {
                continue;
            }
            // Near water needs neighbour columns so pool edges do not keep a skirt.
            // Far columns can mesh as soon as they exist; a later neighbour arrival remeshes.
            if !lod && !self.mesh_neighbors_ready(key) {
                continue;
            }
            if slot.pending.is_empty() {
                let cam_sy = (self.cam.y / (16.0 * tidewake_core::config::LAYER)).floor() as i32;
                let mut sys = slot.cpu.solid_sections();
                sys.sort_by_key(|sy| (sy - cam_sy).abs());
                if let Some(slot) = self.chunks.get_mut(&key) {
                    slot.pending = sys;
                }
            }
            let pending_n = self.chunks.get(&key).map(|s| s.pending.len()).unwrap_or(0);
            let take = if lod { pending_n } else { snaps_left.min(pending_n) };
            if take == 0 {
                if let Some(slot) = self.chunks.get_mut(&key) {
                    slot.dirty = false;
                }
                continue;
            }
            let batch: Vec<i32> = self.chunks.get_mut(&key).map(|s| s.pending.drain(..take).collect()).unwrap_or_default();
            if lod {
                lod_cols_left -= 1;
            } else {
                snaps_left -= batch.len();
            }
            let t_snap = self.profile_clock();
            let snaps = self.section_snaps(key, lod, &batch);
            if let Some(t) = t_snap {
                let ms = t.elapsed().as_secs_f32() * 1000.0;
                self.profile.remesh_snapshot += ms;
            }
            if let Some(slot) = self.chunks.get_mut(&key) {
                slot.snap_stamp = slot.mesh_stamp;
            }
            self.pool.push_remesh(dist, key, self.world_version, self.edit_version, lod, snaps);
            self.queued.insert(key);
            if let Some(slot) = self.chunks.get_mut(&key) {
                slot.lod = lod;
                slot.dirty = !slot.pending.is_empty();
            }
        }
    }

    /// When detail or far distance changes, drop columns past the new keep
    /// radius, ignore pending work outside the new load radius, and remesh
    /// any column whose LOD flag no longer matches.
    fn apply_stream_radii(&mut self, world: Option<&mut RenderWorld>) {
        let radii = self.stream_radii();
        if self.last_stream_radii == Some(radii) {
            return;
        }
        self.last_stream_radii = Some(radii);
        let (view, far) = radii;
        let keep = tidewake_core::stream::keep_radius(far);
        let load = tidewake_core::stream::load_radius(far);
        let gone: Vec<(i32, i32)> = self.chunks.keys().copied().filter(|k| {
            !self.rescue_pins.contains(k)
                && tidewake_core::stream::column_distance(k.0, k.1, self.cam.x, self.cam.z) > keep
        }).collect();
        let mut world = world;
        for key in &gone {
            self.unload_column(*key, world.as_deref_mut());
        }
        if !gone.is_empty() {
            self.despawn_mobs();
        }
        self.queued.retain(|key| {
            self.chunks.contains_key(key)
                || tidewake_core::stream::column_distance(key.0, key.1, self.cam.x, self.cam.z) <= load
        });
        let queued = self.queued.clone();
        let loaded: std::collections::HashSet<(i32, i32)> = self.chunks.keys().copied().collect();
        self.pool.retain_queued(|key| loaded.contains(&key) || queued.contains(&key));
        for (key, slot) in self.chunks.iter_mut() {
            let lod = tidewake_core::stream::is_lod(key.0, key.1, self.cam.x, self.cam.z, view);
            if slot.lod != lod {
                slot.lod = lod;
                slot.dirty = true;
                slot.pending.clear();
                slot.ready = None;
            }
        }
    }

    fn unload_column(&mut self, key: (i32, i32), world: Option<&mut RenderWorld>) {
        if let Some(slot) = self.chunks.remove(&key) {
            self.drop_column_beacons(key);
            self.cache.insert(slot.cpu);
            self.drawn_columns.remove(&key);
            self.cpu_sections.retain(|sec, _| sec.cq != key.0 || sec.cr != key.1);
            if let Some(world) = world {
                world.remove_column(key.0, key.1);
            }
        }
    }

    pub(crate) fn forget_world(&mut self) {
        self.chunks.clear();
        self.queued.clear();
        self.drawn_columns.clear();
        self.cpu_sections.clear();
        self.last_stream_radii = None;
        self.cache.clear();
        self.world_version = self.world_version.wrapping_add(1);
        self.edit_version = self.edit_version.wrapping_add(1);
        self.pool.retarget(self.world_version, self.edit_version);
        self.drop_sections = true;
        self.clear_mobs();
        self.drops.clear();
        self.last_safe.clear();
        self.last_ground_y = None;
        self.move_suppress = 0.0;
        self.rescue_wait = None;
        self.rescue_pins.clear();
        self.beacons.clear();
        self.void_rescue_veil = 0.0;
        self.reset_dev_flags();
    }

    fn clear_mobs(&mut self) {
        self.mobs.clear();
        self.mobs_ready = false;
        self.mob_spawn_t = 1.0;
    }

    fn spawn_mined_drop(
        &mut self,
        q: i64,
        r: i64,
        y: i32,
        id: u16,
        count: u16,
        uses: u16,
        player: (f64, f64, f64),
        salt: u32,
    ) {
        let (cx, cz) = center(q, r);
        let x = cx;
        let z = cz;
        let mut yy = (y as f64 + 0.35) * LAYER;
        let ly = (yy / LAYER).floor() as i32;
        if tidewake_core::materials::is_solid(self.get(q, r, ly)) {
            yy += LAYER;
        }
        self.drops.spawn_mined_at(x, yy, z, id, count, uses, player, salt);
        let _ = (cx, cz);
    }

    #[cfg_attr(not(test), allow(dead_code))]
    pub(crate) fn rebuild_beacons(&mut self) {
        self.beacons.clear();
        let keys: Vec<(i32, i32)> = self.chunks.keys().copied().collect();
        for key in keys {
            if let Some(slot) = self.chunks.get(&key) {
                let found = scan_column_beacons(&slot.cpu);
                self.beacons.extend(found);
            }
        }
    }

    fn drop_column_beacons(&mut self, key: (i32, i32)) {
        let q0 = key.0 as i64 * CHUNK as i64;
        let r0 = key.1 as i64 * CHUNK as i64;
        self.beacons.retain(|b| {
            let cq = (b.q.div_euclid(CHUNK as i64)) as i32;
            let cr = (b.r.div_euclid(CHUNK as i64)) as i32;
            !(cq == key.0 && cr == key.1 && b.q >= q0 && b.r >= r0)
        });
    }

    fn add_column_beacons(&mut self, chunk: &Chunk) {
        self.beacons.extend(scan_column_beacons(chunk));
    }

    fn stream_radii(&self) -> (i32, i32) {
        let view = self.prefs.view_distance;
        (view, self.prefs.far_distance.max(view))
    }

    fn profile_clock(&self) -> Option<Instant> {
        self.show_debug.then(Instant::now)
    }

    fn note_phase(&mut self, f: impl FnOnce(&mut FrameTimes)) {
        if self.show_debug {
            f(&mut self.profile);
        }
    }

    fn apply_updrafts(&mut self, dt: f32) {
        if self.slow_fall > 0.0 {
            self.slow_fall = (self.slow_fall - dt).max(0.0);
            if self.player.vy < -tidewake_core::config::GLIDE_FALL {
                self.player.vy = -tidewake_core::config::GLIDE_FALL;
            }
        }
        if self.fall_immune > 0.0 {
            self.fall_immune = (self.fall_immune - dt).max(0.0);
        }
        let plunge = tidewake_core::rescue::plunge_veil(self.player.y);
        if plunge > self.void_rescue_veil {
            self.void_rescue_veil = (self.void_rescue_veil + dt * 2.4).min(plunge);
        } else if self.void_rescue_veil > 0.0 {
            self.void_rescue_veil = (self.void_rescue_veil - dt / 1.2).max(0.0);
        }
        self.void_rescue_veil = tidewake_core::rescue::veil_alpha(self.void_rescue_veil);
        if self.player.drifting {
            return;
        }
        let beacons = self.beacons.clone();
        let lift = tidewake_core::updraft::lift_at(
            &self.gen,
            self,
            &beacons,
            self.player.x,
            self.player.y,
            self.player.z,
        );
        if lift > 0.0 {
            self.player.vy = self.player.vy.max(lift);
            self.player.on_ground = false;
        }
    }

    /// Place the wanderer and clear motion, camera lag, and fall state.
    pub(crate) fn teleport_to(&mut self, x: f64, y: f64, z: f64) {
        self.player.x = x;
        self.player.y = y;
        self.player.z = z;
        self.player.vx = 0.0;
        self.player.vy = 0.0;
        self.player.vz = 0.0;
        self.player.gliding = false;
        self.player.climbing = false;
        self.player.on_ground = false;
        self.player.air_jumps = 0;
        self.player.landed = 0.0;
        self.player.eye_offset = 0.0;
        self.prev_feet = (x, y, z);
        self.render_feet = self.prev_feet;
        self.prev_eye = self.player.eye_height();
        self.render_eye = self.prev_eye;
        self.last_ground_y = Some(y);
        self.sync_cam();
    }

    fn finish_rescue(&mut self, x: f64, y: f64, z: f64, need_pad: bool) {
        if need_pad {
            self.place_emergency_pad(x, y, z);
        }
        self.rescue_wait = None;
        self.rescue_pins.clear();
        self.teleport_to(x, y, z);
        self.slow_fall = tidewake_core::rescue::SLOW_FALL_SECS;
        self.fall_immune = tidewake_core::rescue::IMMUNE_SECS;
        self.move_suppress = tidewake_core::rescue::MOVE_SUPPRESS_SECS;
        self.void_rescue_veil = 1.0;
        self.toast("The cloud sea carried you back.", "", 2.8);
        self.cue(Cue::Whoosh);
        self.cue(Cue::Chime);
    }

    /// Last-resort pad. Only air is replaced, so builds stay intact.
    fn place_emergency_pad(&mut self, x: f64, y: f64, z: f64) {
        let (q, r) = cell_at(x, z);
        let mut top = ((y / LAYER).floor() as i32 - 1).max(tidewake_core::config::CLOUD_SEA);
        for _ in 0..8 {
            let mut blocked = false;
            for dq in -1..=1 {
                for dr in -1..=1 {
                    if self.get(q + dq, r + dr, top) != 0 && self.get(q + dq, r + dr, top) != tidewake_core::materials::id::STONE {
                        blocked = true;
                    }
                }
            }
            if !blocked {
                break;
            }
            top += 1;
        }
        for dq in -1..=1 {
            for dr in -1..=1 {
                if self.get(q + dq, r + dr, top) == 0 {
                    self.set_cell(q + dq, r + dr, top, tidewake_core::materials::id::STONE, 0);
                }
            }
        }
    }

    pub(crate) fn tick_void_rescue(&mut self) {
        if self.player.on_ground {
            self.last_ground_y = Some(self.player.y);
        }

        let mut ring = std::mem::take(&mut self.last_safe);
        ring.note(
            self,
            self.player.x,
            self.player.y,
            self.player.z,
            self.player.on_ground,
        );
        self.last_safe = ring;

        let needs = self.rescue_wait.is_some()
            || tidewake_core::rescue::hard_backstop(self.player.x, self.player.y, self.player.z);
        if !needs {
            return;
        }

        let player = (self.player.x, self.player.y, self.player.z);
        match tidewake_core::rescue::choose_rescue(self, &self.last_safe, player, self.spawn) {
            tidewake_core::rescue::RescueChoice::Wait { q, r } => {
                self.rescue_wait = Some((q, r));
                for key in tidewake_core::rescue::pin_chunks_around(q, r) {
                    self.rescue_pins.insert(key);
                }
                self.player.vx = 0.0;
                self.player.vy = 0.0;
                self.player.vz = 0.0;
            }
            tidewake_core::rescue::RescueChoice::Place { x, y, z, pad } => {
                let (tq, tr) = cell_at(x, z);
                if !tidewake_core::rescue::neighborhood_loaded(self, tq, tr) {
                    self.rescue_wait = Some((tq, tr));
                    for key in tidewake_core::rescue::pin_chunks_around(tq, tr) {
                        self.rescue_pins.insert(key);
                    }
                    self.player.vx = 0.0;
                    self.player.vy = 0.0;
                    self.player.vz = 0.0;
                    return;
                }
                self.finish_rescue(x, y, z, pad);
            }
        }
    }

    /// Headless play step used by rescue tests: motion, freeze-while-waiting, then rescue.
    #[cfg(test)]
    pub(crate) fn tick_play_sim(&mut self, dt: f32) {
        if self.move_suppress > 0.0 {
            self.move_suppress = (self.move_suppress - dt).max(0.0);
        }
        if self.rescue_wait.is_some() {
            self.player.vx = 0.0;
            self.player.vy = 0.0;
            self.player.vz = 0.0;
            self.tick_void_rescue();
            self.sync_cam();
            return;
        }
        let mut fwd = (self.keys.w as i32 as f32) - (self.keys.s as i32 as f32);
        let mut strafe = (self.keys.d as i32 as f32) - (self.keys.a as i32 as f32);
        if self.move_suppress > 0.0 {
            fwd = 0.0;
            strafe = 0.0;
        }
        let mut player = self.player.clone();
        player.update(self, dt, fwd, strafe, false, false, false, self.keys.fast, false);
        self.player = player;
        self.tick_void_rescue();
        self.sync_cam();
    }

    pub(crate) fn despawn_mobs(&mut self) {
        let (px, pz) = (self.player.x, self.player.z);
        let loaded: Vec<bool> = self.mobs.iter().map(|m| {
            let (q, r) = cell_at(m.x, m.z);
            self.column_loaded(q, r)
        }).collect();
        let mut i = 0;
        self.mobs.retain(|m| {
            let keep_col = loaded.get(i).copied().unwrap_or(false);
            i += 1;
            if m.name.is_some() {
                return m.alive;
            }
            if !m.alive {
                return false;
            }
            if m.hp <= 0.0 {
                return true;
            }
            m.alive && keep_col && (m.x - px).hypot(m.z - pz) < m.despawn_range()
                && m.y >= tidewake_core::config::CLOUD_SEA as f64 * LAYER - 4.0
        });
    }

    pub(crate) fn ensure_menu_world(&mut self) {
        if self.in_world() || self.menu_world {
            return;
        }
        self.forget_world();
        self.menu_world = true;
        self.gen = Generator::new(11, self.settings);
        let site = chunk::find_spawn(&self.gen);
        let feet = site.y + 8.0;
        self.player = Player::at_feet(site.x, feet, site.z);
        self.player.pitch = -0.35;
        self.sync_cam();
        self.cam.y += 6.0;
    }

    pub(crate) fn reach(&self) -> f64 {
        REACH + if self.dev { 6.0 } else { 0.0 } + if self.glimmer.has("reach") { 1.5 } else { 0.0 }
    }

    pub(crate) fn aim(&self) -> ((f64, f64, f64), (f64, f64, f64)) {
        let (ex, ey, ez) = self.player.eye_pos();
        let (fx, fy, fz) = look(self.player.yaw, self.player.pitch);
        ((ex, ey, ez), (fx as f64, fy as f64, fz as f64))
    }

    pub(crate) fn set_cell(&mut self, q: i64, r: i64, y: i32, mat: u8, meta: u8) {
        let (cq, cr) = chunk_of(q, r);
        let lq = q.rem_euclid(CHUNK as i64) as i32;
        let lr = r.rem_euclid(CHUNK as i64) as i32;
        let mut was_beacon = false;
        if let Some(slot) = self.chunks.get_mut(&(cq, cr)) {
            was_beacon = slot.cpu.get(lq, y, lr) == tidewake_core::materials::id::UPDRAFT_BEACON;
            slot.cpu.set(lq, y, lr, mat);
            slot.cpu.set_meta(lq, y, lr, meta);
            slot.sky.set_cell(lq, lr, y, mat);
            slot.dirty = true;
            slot.mesh_stamp = slot.mesh_stamp.wrapping_add(1);
        }
        let now_beacon = mat == tidewake_core::materials::id::UPDRAFT_BEACON;
        if was_beacon || now_beacon {
            self.beacons.retain(|b| !(b.q == q && b.r == r && b.y0 == y));
            if now_beacon {
                self.beacons.push(tidewake_core::updraft::beacon_column(q, r, y));
            }
        }
        for (ncq, ncr) in tidewake_core::stream::dirty_neighbors(cq, cr, lq, lr) {
            if let Some(n) = self.chunks.get_mut(&(ncq, ncr)) {
                n.dirty = true;
                n.mesh_stamp = n.mesh_stamp.wrapping_add(1);
            }
        }
        self.save.record_edit(q, r, y, mat, meta);
        self.edit_version = self.edit_version.wrapping_add(1);
        self.pool.set_versions(self.world_version, self.edit_version);
    }

    pub(crate) fn dig(&mut self, dt: f32) {
        let ((ex, ey, ez), (dx, dy, dz)) = self.aim();
        match tidewake_core::combat::select_aim(self, &self.mobs, ex, ey, ez, dx, dy, dz, self.reach()) {
            tidewake_core::combat::AimHit::Mob { id, .. } => {
                self.mining = None;
                self.strike_mob(id);
                return;
            }
            tidewake_core::combat::AimHit::None => {
                self.mining = None;
                return;
            }
            tidewake_core::combat::AimHit::Block { .. } => {}
        }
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
        } + if self.dev { 1.0 } else { dt / secs };
        self.mine_sound -= dt;
        if self.mine_sound <= 0.0 {
            self.mine_sound = 0.28;
            self.cue(Cue::Mine(mat));
        }
        if prog < 1.0 {
            self.mining = Some(((q, r, y), prog));
            self.swing = 1.0;
            return;
        }
        let meta = self.meta(q, r, y);
        self.set_cell(q, r, y, 0, 0);
        let salt = (q.wrapping_mul(13) ^ r.wrapping_mul(7) ^ y as i64) as u32;
        let player = (self.player.x, self.player.y, self.player.z);
        if farm::is_crop(mat) {
            let roll = (salt % 1000) as f32 / 1000.0;
            for (id, n) in farm::harvest_roll(mat, meta, roll) {
                self.spawn_mined_drop(q, r, y, id, n, 0, player, salt);
            }
            if meta >= farm::STAGES - 1 {
                self.save.stats.farmed += 1;
            }
        } else if drops {
            let roll = (salt % 1000) as f32 / 1000.0;
            for (id, n) in mine::drops_for(mat, roll) {
                if id != 0 {
                    self.spawn_mined_drop(q, r, y, id, n, 0, player, salt);
                }
            }
        }
        self.save.stats.mined += 1;
        self.cue(Cue::Break(mat));
        self.mining = None;
    }

    fn strike_mob(&mut self, id: u64) {
        if self.attack_cd > 0.0 {
            return;
        }
        let held = self.held_id();
        let dmg = if self.dev { 999.0 } else { tidewake_core::combat::held_damage(held) };
        let (px, pz) = (self.player.x, self.player.z);
        let Some(mob) = self.mobs.iter_mut().find(|m| m.id == id) else { return };
        let practice = mob.practice;
        if !tidewake_core::combat::strike(mob, dmg, px, pz) {
            return;
        }
        self.attack_cd = tidewake_core::combat::ATTACK_COOLDOWN;
        self.swing = 1.0;
        self.cue(Cue::Mine(tidewake_core::materials::id::TURF));
        if practice {
            self.save.lesson.mark(12);
        }
    }

    pub(crate) fn harvest_mob_drops(&mut self) {
        let player = (self.player.x, self.player.y, self.player.z);
        let mut spawned = Vec::new();
        for mob in self.mobs.iter_mut() {
            if !mob.drops_ready {
                continue;
            }
            mob.drops_ready = false;
            let salt = (mob.id as u32).wrapping_mul(747796405).wrapping_add(mob.tick);
            spawned.push((mob.kind, mob.x, mob.y, mob.z, salt));
        }
        for (kind, x, y, z, salt) in spawned {
            for (i, (id, n)) in tidewake_core::combat::roll_drops(kind, salt).into_iter().enumerate() {
                self.drops.spawn_mined_at(x, y + 0.45, z, id, n, 0, player, salt.wrapping_add(i as u32));
            }
        }
    }

    pub(crate) fn place_block(&mut self) {
        let ((ex, ey, ez), (dx, dy, dz)) = self.aim();
        let (hit, prev) = raycast(self, ex, ey, ez, dx, dy, dz, self.reach(), true);
        if self.cast.is_some() {
            self.reel();
            return;
        }
        let held = self.held_id();
        if held >= 256 && tidewake_core::craft::food_of(held) > 0 {
            self.try_eat();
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
        if !self.dev {
            let slot = &mut self.save.hotbar[sel];
            slot.count -= 1;
            if slot.count == 0 {
                slot.id = 0;
            }
        }
        self.save.stats.placed += 1;
        self.cue(Cue::Place);
        if self.tutorial {
            self.save.lesson.mark(6);
            if mat == tidewake_core::materials::id::GLOWSTICK {
                self.save.lesson.mark(12);
            }
        }
        if mat == tidewake_core::materials::id::DOOR {
            self.save.stats.doors += 1;
        }
        if mat == tidewake_core::materials::id::TINKER_BENCH {
            self.save.stats.tinker += 1;
        }
        self.offer_spire(q, r, y);
    }

    pub(crate) fn held_id(&self) -> u16 {
        self.save.hotbar.get(self.save.selected).map(|s| if s.count > 0 { s.id } else { 0 }).unwrap_or(0)
    }

    /// First-person held block, tool, or empty mitten. Hidden in third person.
    fn tick_held(&mut self, world: &mut RenderWorld, dt: f32) {
        self.swing = (self.swing - dt * 3.5).max(0.0);
        if self.mining.is_some() {
            self.swing = 1.0;
        }
        let show = self.screen == Screen::Play && self.cam_view == 0 && !self.hide_hud && self.load_err.is_none();
        if !show {
            world.set_held_item(&[], &[]);
            return;
        }
        let bob = if self.prefs.head_bob {
            (self.walk_phase * 2.2).sin() * 0.015
        } else {
            0.0
        };
        let mesh = tidewake_mesh::held_item_mesh(tidewake_mesh::HeldPose {
            yaw: self.player.yaw,
            pitch: self.player.pitch,
            bob,
            swing: self.swing,
            item: self.held_id(),
        });
        world.set_held_item(&mesh.verts, &mesh.idx);
    }

    pub(crate) fn try_tool(&mut self) -> bool {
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

    pub(crate) fn cast_line(&mut self) -> bool {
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

    pub(crate) fn till(&mut self) -> bool {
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

    pub(crate) fn sow(&mut self, seed: u16) -> bool {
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
        if self.tutorial && farm::hydrated(self, q, r, y) {
            self.save.lesson.mark(11);
        }
        let sel = self.save.selected;
        let slot = &mut self.save.hotbar[sel];
        slot.count -= 1;
        if slot.count == 0 {
            slot.id = 0;
        }
        true
    }

    fn ground_mat(&self) -> u8 {
        use tidewake_core::materials;
        let y = ((self.player.y - 0.05) / LAYER).floor() as i32;
        let (q, r) = cell_at(self.player.x, self.player.z);
        let m = self.get(q, r, y);
        if m > 0 && materials::is_solid(m) {
            return m;
        }
        for (q2, r2) in self.player.columns(self.player.x, self.player.z) {
            let m = self.get(q2, r2, y);
            if m > 0 && materials::is_solid(m) {
                return m;
            }
        }
        0
    }

    /// Eye in water, and 1 when a roof and a floor enclose the player (`session.sky_at` < 0.3).
    fn ear_context(&self) -> (bool, f32) {
        use tidewake_core::config::LAYERS;
        use tidewake_core::materials::{self, id};
        let (ex, ey, ez) = self.player.eye_pos();
        let (q, r) = cell_at(ex, ez);
        let y = (ey / LAYER).floor() as i32;
        let water = self.get(q, r, y) == id::WATER;
        let y0 = y + 1;
        let top = (y0 + 24).min(LAYERS);
        let mut roof = false;
        for k in y0..top {
            let m = self.get(q, r, k);
            if m != id::CANOPY && materials::get(m).kind == materials::KIND_FULL {
                roof = true;
                break;
            }
        }
        let mut under = 0.0;
        if roof {
            let bot = (y0 - 24).max(0);
            for k in bot..(y0 - 1).max(bot) {
                let m = self.get(q, r, k);
                if materials::get(m).kind == materials::KIND_FULL {
                    under = 1.0;
                    break;
                }
            }
        }
        (water, under)
    }

    pub(crate) fn cue(&mut self, cue: Cue) {
        if let Some(sfx) = self.sfx.as_ref() {
            sfx.play(cue);
        }
    }

    pub(crate) fn try_eat(&mut self) -> bool {
        let id = self.save.hotbar.get(self.save.selected).map(|s| if s.count > 0 { s.id } else { 0 }).unwrap_or(0);
        if self.save.eat() {
            self.note_eat(id);
            self.cue(Cue::Eat);
            true
        } else {
            false
        }
    }

    pub(crate) fn tick_cast(&mut self, dt: f32) {
        let status = {
            let Some(cast) = self.cast.as_mut() else {
                self.bite_cue = false;
                return;
            };
            let ended = cast.tick(dt) == Some(false);
            let biting = cast.t >= cast.wait && cast.t < cast.wait + cast.window;
            (ended, biting)
        };
        if status.0 {
            self.cast = None;
            self.bite_cue = false;
            return;
        }
        if status.1 && !self.bite_cue {
            self.bite_cue = true;
            self.cue(Cue::Bite);
        }
    }

    pub(crate) fn reel(&mut self) {
        let Some(cast) = self.cast else { return };
        if cast.t >= cast.wait && cast.t < cast.wait + cast.window {
            let dusk = tide::atmosphere(self.time).dusk > 0.45;
            let realm = self.gen.sample(cell_at(self.player.x, self.player.z).0, cell_at(self.player.x, self.player.z).1).realm;
            let (id, n) = fish::roll_catch(realm, dusk, cast.t.fract());
            self.save.give(id, n);
            self.save.stats.fished += 1;
            if self.tutorial {
                self.save.lesson.mark(10);
            }
        }
        self.cast = None;
        self.bite_cue = false;
    }

    pub(crate) fn grow_crops(&mut self, dt: f32) {
        let wet: Vec<bool> = self.crops.iter().map(|crop| farm::hydrated(self, crop.0, crop.1, crop.2.saturating_sub(1))).collect();
        let mut grown = Vec::new();
        for (crop, wet) in self.crops.iter_mut().zip(wet) {
            crop.3 += dt;
            if crop.3 >= farm::grow_interval(wet) {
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

    pub(crate) fn use_block(&mut self, q: i64, r: i64, y: i32, mat: u8) -> bool {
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
            if self.tutorial && opened & 8 != 0 {
                self.save.lesson.mark(7);
            }
            return true;
        }
        if mat == id::BEDROLL {
            let (x, z) = center(q, r);
            let feet = (y as f64 + 1.0) * LAYER + 0.01;
            self.spawn = (x, feet, z);
            self.save.spawn_x = x;
            self.save.spawn_y = feet;
            self.save.spawn_z = z;
            self.teleport_to(x, feet, z);
            let dusk = tide::atmosphere(self.time).dusk;
            if dusk > 0.4 {
                self.time = 720.0 * self.time.div_euclid(720.0);
            }
            return true;
        }
        if mat == id::TINKER_BENCH {
            self.open_craft(3);
            return true;
        }
        if mat == id::KILN {
            let idx = if let Some(i) = self.save.kilns.iter().position(|k| k.q == q && k.r == r && k.y == y) {
                i
            } else {
                self.save.kilns.push(Kiln::at(q, r, y));
                self.save.kilns.len() - 1
            };
            self.open_kiln(idx);
            return true;
        }
        if mat == id::CHEST {
            let idx = if let Some(i) = self.save.chests.iter().position(|c| c.q == q && c.r == r && c.y == y) {
                i
            } else {
                self.save.chests.push(Chest::at(q, r, y));
                self.save.chests.len() - 1
            };
            self.open_chest(idx);
            return true;
        }
        if mat == id::WAYSTONE {
            if self.save.count_item(263) >= 1 {
                self.save.remove_item(263, 1);
                self.save.stats.waystones += 1;
                self.save.lesson.mark(13);
                self.toast("The waystone remembers you", "Attune a second waystone and travel between them for free.", 4.0);
                self.cue(Cue::Chime);
            } else {
                self.toast("Not enough Glimmer", "Catch a floating mote: just walk into it.", 3.5);
            }
            return true;
        }
        false
    }

    pub(crate) fn deposit_held(&mut self) {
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
                    self.save.hotbar[sel] = tidewake_core::save::Slot { id: 0, count: 0, uses: 0 };
                } else if dest.id == slot.id {
                    dest.count = dest.count.saturating_add(slot.count);
                    self.save.hotbar[sel] = tidewake_core::save::Slot { id: 0, count: 0, uses: 0 };
                }
            }
            Some(Panel::Chest(i)) => {
                let left = self.save.chests[i].deposit(slot.id, slot.count);
                self.note_store();
                if left == 0 {
                    self.save.hotbar[sel] = tidewake_core::save::Slot { id: 0, count: 0, uses: 0 };
                } else {
                    self.save.hotbar[sel].count = left;
                }
            }
            None => {}
        }
    }

    pub(crate) fn run_command(&mut self) {
        self.run_whisper();
    }

    fn fill_tutorial_chests(&mut self) {
        for (q, r, y, items) in lesson::chest_loot() {
            if self.save.chests.iter().any(|c| c.q == q && c.r == r && c.y == y) {
                continue;
            }
            let mut chest = Chest::at(q, r, y);
            for (id, n) in items {
                let _ = chest.deposit(id, n);
            }
            self.save.chests.push(chest);
        }
    }

    #[cfg(test)]
    pub(crate) fn spawn_practice_gloom_for_test(&mut self) {
        let (q, r) = lesson::practice_gloom();
        let (x, z) = center(q, r);
        let y = (lesson::SURFACE as f64 + 1.0) * LAYER;
        let mut mob = Mob::new("gloomling", x, y, z, 0.0);
        mob.practice = true;
        mob.tether = Some(4.0);
        mob.home = (x, y, z);
        self.mobs.push(mob);
    }

    #[cfg(test)]
    pub(crate) fn wayfinder_for_test(&self) -> Vec<tidewake_ui::Bearing> {
        self.wayfinder()
    }

    fn spawn_practice_gloom(&mut self) {
        if self.mobs.iter().any(|m| m.practice && m.alive) {
            return;
        }
        let slot = lesson::cast().len();
        if self.cast_cool.get(slot).copied().unwrap_or(0.0) > 0.0 {
            return;
        }
        let (q, r) = lesson::practice_gloom();
        let (x, z) = center(q, r);
        if self.cast_dead.get(slot).copied().unwrap_or(false) && self.lesson_in_view(x, z) {
            return;
        }
        let y = (lesson::SURFACE as f64 + 1.0) * LAYER;
        let mut mob = Mob::new("gloomling", x, y, z, 0.0);
        mob.practice = true;
        mob.tether = Some(4.0);
        mob.home = (x, y, z);
        mob.speed *= 0.45;
        self.mobs.push(mob);
    }

    pub(crate) fn lesson_in_view(&self, x: f64, z: f64) -> bool {
        let dx = x - self.player.x;
        let dz = z - self.player.z;
        let dist = dx.hypot(dz);
        if dist > 48.0 || dist < 0.4 {
            return dist < 0.4;
        }
        let (fx, _, fz) = look(self.player.yaw, 0.0);
        let dot = (dx as f32 * fx + dz as f32 * fz) / dist as f32;
        dot > 0.25
    }

    pub(crate) fn lesson_prompt(&self) -> String {
        let step = self.save.lesson.step;
        let spots = lesson::guides();
        if let Some((name, line, _, _)) = spots.get(step as usize) {
            format!("{name}: {line}")
        } else {
            "Aster: The sky is yours. Leave the lesson to dream a new sky.".into()
        }
    }

    pub(crate) fn note_pickup(&mut self, id: u16, n: u16) {
        if !self.tutorial {
            return;
        }
        if id == lesson::HEARTWOOD_ITEM {
            self.save.lesson.heartwood = self.save.lesson.heartwood.saturating_add(n);
        }
        if id == lesson::RAW_HOPMEAT {
            self.save.lesson.mark(9);
        }
    }

    pub(crate) fn note_craft(&mut self, id: u16) {
        if !self.tutorial {
            return;
        }
        if id == lesson::TINKER_BENCH_ITEM {
            self.save.lesson.mark(2);
        }
        if id == lesson::STONE_PICK && self.craft_n >= 3 {
            self.save.lesson.mark(3);
        }
    }

    pub(crate) fn note_eat(&mut self, id: u16) {
        if self.tutorial && id == lesson::ROAST_HOPMEAT {
            self.save.lesson.mark(16);
        }
    }

    pub(crate) fn note_store(&mut self) {
        if self.tutorial {
            self.save.lesson.mark(5);
        }
    }

    pub(crate) fn note_smelt_taken(&mut self) {
        if self.tutorial {
            self.save.lesson.mark(4);
        }
    }

    pub(crate) fn tick_lesson(&mut self, dt: f32) {
        let dx = self.player.x - self.lesson_xz.0;
        let dz = self.player.z - self.lesson_xz.1;
        self.save.lesson.walk_m += dx.hypot(dz) as f32;
        self.lesson_xz = (self.player.x, self.player.z);
        for cool in &mut self.cast_cool {
            *cool = (*cool - dt).max(0.0);
        }
        // Creature lesson: crouch within 3 m of an islekit, or a follower woolhop for 5 s.
        if self.save.lesson.step == 7 {
            let crouch = self.player.crouching;
            let near_kit = self.mobs.iter().any(|m| {
                m.alive && m.kind == "islekit" && (m.x - self.player.x).hypot(m.z - self.player.z) < 3.0
            });
            if crouch && near_kit {
                self.save.lesson.mark(8);
            }
            let followed = self.mobs.iter().any(|m| {
                m.alive && m.kind == "woolhop" && m.persona.follows_player
                    && (m.x - self.player.x).hypot(m.z - self.player.z) < 6.0
            });
            if followed {
                self.save.lesson.follow_s += dt;
                if self.save.lesson.follow_s >= 5.0 {
                    self.save.lesson.mark(8);
                }
            }
        }
        if self.save.lesson.step == 13 {
            let near = |cell: (i64, i64)| {
                let (x, z) = center(cell.0, cell.1);
                (self.player.x - x).hypot(self.player.z - z) < 4.0
            };
            if near(lesson::waystone()) || near(lesson::tidewell()) {
                self.save.lesson.mark(13);
            }
        }
        if self.save.lesson.step >= 14 {
            let (cq, cr) = lesson::clocktower();
            let (x, z) = center(cq, cr);
            if (self.player.x - x).hypot(self.player.z - z) < 8.0 {
                self.save.lesson.mark(14);
            }
        }
        let slot = lesson::cast().len();
        let live = self.mobs.iter().any(|m| m.practice && m.alive);
        if self.cast_live.get(slot).copied().unwrap_or(false) && !live {
            if let Some(cool) = self.cast_cool.get_mut(slot) {
                *cool = 50.0;
            }
            if let Some(dead) = self.cast_dead.get_mut(slot) {
                *dead = true;
            }
        }
        if let Some(flag) = self.cast_live.get_mut(slot) {
            *flag = live;
        }
        self.advance_lesson();
        self.spawn_practice_gloom();
    }

    fn lesson_ready(&self, step: u8) -> bool {
        let p = &self.save.lesson;
        match step {
            0 => p.walk_m >= 15.0,
            1 => p.heartwood >= 4,
            2 => p.done(2),
            3 => p.done(3),
            4 => p.done(4),
            5 => p.done(5),
            6 => p.done(6) && p.done(7),
            7 => p.done(8),
            8 => p.done(9),
            9 => p.done(16),
            10 => p.done(10),
            11 => p.done(11),
            12 => p.done(12),
            13 => p.done(13),
            14 => p.done(14),
            _ => false,
        }
    }

    fn advance_lesson(&mut self) {
        while (self.save.lesson.step as usize) < 15 && self.lesson_ready(self.save.lesson.step) {
            let step = self.save.lesson.step;
            self.save.lesson.step = step.saturating_add(1);
            let line = lesson::next_toast(step);
            self.toast(line, "", 3.4);
        }
    }

    pub(crate) fn nearest_guide(&self) -> Option<String> {
        let (px, pz) = (self.player.x, self.player.z);
        self.mobs.iter().filter_map(|m| {
            let line = m.line?;
            let name = m.name?;
            let d = (m.x - px).hypot(m.z - pz);
            (d < 4.5).then(|| (d, format!("{name}: {line}")))
        }).min_by(|a, b| a.0.total_cmp(&b.0)).map(|(_, s)| s)
    }

    pub(crate) fn panel_line(&self) -> Option<String> {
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

    pub(crate) fn withdraw_panel(&mut self) {
        let taken = match self.panel {
            Some(Panel::Kiln(i)) => {
                let out = self.save.kilns[i].output.clone();
                if out.count > 0 {
                    self.save.kilns[i].output = tidewake_core::save::Slot { id: 0, count: 0, uses: 0 };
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

    fn gift_line(&self) -> String {
        let mut gifts = Vec::new();
        if self.player.can_glide {
            gifts.push("Glide");
        }
        if self.player.can_updraft {
            gifts.push("Updraft");
        }
        if self.save.stats.spires >= 3 {
            gifts.push("Tidecall");
        }
        gifts.join("  ·  ")
    }

    fn bearing_of(&self, x: f64, z: f64, kind: u8) -> Bearing {
        let dx = x - self.player.x;
        let dz = z - self.player.z;
        let mut rel = dx.atan2(-dz) - self.player.yaw as f64;
        let pi = std::f64::consts::PI;
        rel = (rel + pi).rem_euclid(pi * 2.0) - pi;
        Bearing { rel: rel.to_degrees() as f32, meters: (dx * dx + dz * dz).sqrt() as f32, kind }
    }

    fn wayfinder(&self) -> Vec<Bearing> {
        if self.tutorial && matches!(self.screen, Screen::Play | Screen::Pause) {
            let step = self.save.lesson.step as usize;
            if let Some((_, _, q, r)) = lesson::guides().get(step) {
                let (x, z) = center(*q, *r);
                return vec![self.bearing_of(x, z, 2)];
            }
            return Vec::new();
        }
        if !matches!(self.screen, Screen::Play | Screen::Pause) {
            return Vec::new();
        }
        use tidewake_core::materials::id;
        const REGION: i64 = 88;
        let (pq, pr) = cell_at(self.player.x, self.player.z);
        let reach = 320_i64;
        let mut marks = vec![self.bearing_of(self.spawn.0, self.spawn.2, 2)];
        let rq0 = (pq - reach).div_euclid(REGION);
        let rq1 = (pq + reach).div_euclid(REGION);
        let rr0 = (pr - reach).div_euclid(REGION);
        let rr1 = (pr + reach).div_euclid(REGION);
        for rq in rq0..=rq1 {
            for rr in rr0..=rr1 {
                let Some(sp) = tidewake_core::chunk::spire_at(&self.gen, rq, rr) else { continue };
                let (x, z) = center(sp.q, sp.r);
                let awake = self.get(sp.q, sp.r, sp.top + 1) == id::AWAKE_SPIRE
                    || self.save.edits.iter().any(|e| e.q == sp.q && e.r == sp.r && e.mat == id::AWAKE_SPIRE);
                marks.push(self.bearing_of(x, z, u8::from(awake)));
            }
        }
        marks.into_iter().filter(|m| m.kind == 0).min_by(|a, b| a.meters.total_cmp(&b.meters)).into_iter().collect()
    }

    pub(crate) fn ui(&mut self, fw: f32, fh: f32) -> (Vec<tidewake_ui::UiVert>, Vec<tidewake_ui::UiVert>, Vec<tidewake_ui::IconSpot>) {
        self.ui_in.fw = fw;
        self.ui_in.fh = fh;
        self.ui_in.cursor = self.mouse;
        if !self.mouse_left {
            self.drag_slider = None;
            self.drag_pref = None;
        }
        self.ui_in.left_down = self.mouse_left;
        self.ui_in.left_pressed = self.clicked;
        self.ui_in.left_released = self.released;
        self.ui_in.right_pressed = self.right_clicked;
        self.ui_in.scroll = self.wheel;
        self.ui_in.shift = self.keys.crouch;
        let model = self.ui_model();
        let frame = present(&model, &self.ui_in, &mut self.fonts);
        let clicked = self.clicked;
        self.clicked = false;
        self.right_clicked = false;
        self.released = false;
        self.wheel = 0.0;
        self.ui_in.left_pressed = false;
        self.ui_in.left_released = false;
        self.ui_in.right_pressed = false;
        self.ui_in.text.clear();
        self.ui_in.backspace = false;
        self.ui_in.enter = false;
        self.ui_in.esc = false;
        self.ui_in.tab = false;
        self.ui_in.arrows = [false; 4];
        self.ui_in.scroll = 0.0;
        let clicked_ui = clicked && !frame.actions.is_empty();
        for action in frame.actions {
            self.apply_ui(action);
        }
        if clicked_ui {
            self.cue(Cue::Click);
        }
        let mut verts = frame.font_verts;
        verts.extend(frame.icon_verts);
        (verts, frame.front_verts, frame.icons)
    }

    pub(crate) fn ui_model(&self) -> UiModel {
        let hotbar = self.save.hotbar.iter().map(Self::view_slot).collect();
        let bag = self.save.bag.iter().map(Self::view_slot).collect();
        let grid = self.grid.iter().map(Self::view_slot).collect();
        let recipes = if matches!(self.screen, Screen::Backpack) { self.recipe_rows() } else { Vec::new() };
        let output = tidewake_core::bag::craft_match(&self.grid, self.craft_n as usize)
            .map(|(id, n)| UiSlot::of(id, tidewake_core::craft::name_of(id), n as i32))
            .unwrap_or_else(UiSlot::empty);
        let (kiln_in, kiln_fuel, kiln_out, kiln_burn, kiln_prog, kiln_hint) = self.kiln_view();
        let chest = if let Some(Panel::Chest(i)) = self.panel {
            self.save.chests.get(i).map(|c| c.slots.iter().map(Self::view_slot).collect()).unwrap_or_default()
        } else {
            Vec::new()
        };
        let biting = self.cast.as_ref().map(|c| c.t >= c.wait && c.t < c.wait + c.window);
        UiModel {
            screen: self.screen,
            time: self.time,
            listed: self.listed.clone(),
            seed_text: self.seed_text.clone(),
            slider: self.slider,
            settings: self.settings,
            look_sens: self.look_sens,
            invert_y: self.invert_y,
            music_on: self.music.is_some(),
            sky_name: self.save.name.clone(),
            play_minutes: (self.save.stats.play / 60.0) as i32,
            health: self.save.health,
            food: self.save.food,
            selected: self.save.selected,
            hotbar,
            tutorial: self.tutorial,
            load_frac: self.load_frac,
            load_err: self.load_err.clone(),
            hide_hud: self.hide_hud,
            show_debug: self.show_debug,
            shown_fps: self.shown_fps,
            eye: {
                let (x, y, z) = self.player.eye_pos();
                [x, y, z]
            },
            glimmer: self.save.count_item(263) as i32,
            panel: self.panel_line(),
            talk: if self.tutorial && self.screen == Screen::Play {
                Some(self.lesson_prompt())
            } else {
                self.nearest_guide()
            },
            biting,
            command: self.command.clone(),
            journal_tab: self.journal_tab,
            version: VERSION,
            spires: self.save.stats.spires,
            gifts: self.gift_line(),
            bearings: self.wayfinder(),
            sky_title: self.sky_title.clone(),
            focus_name: self.focus_name,
            dreamer_pick: self.dreamer_pick,
            drag_slider: self.drag_slider,
            sky_sel: self.sky_sel,
            sky_scroll: self.sky_scroll,
            modal: self.modal,
            rename_text: self.rename_text.clone(),
            sky_info: self.sky_info.clone(),
            prefs: self.prefs.clone(),
            drag_pref: self.drag_pref,
            toast_title: if self.toast_left > 0.0 { self.toast_title.clone() } else { String::new() },
            toast_sub: if self.toast_left > 0.0 { self.toast_sub.clone() } else { String::new() },
            toast_left: self.toast_left,
            bag,
            held: self.cursor_item.as_ref().map(Self::view_slot),
            grid,
            craft_n: self.craft_n,
            output,
            recipes,
            recipe_scroll: self.book_scroll,
            chest,
            kiln_in,
            kiln_fuel,
            kiln_out,
            kiln_burn,
            kiln_prog,
            kiln_hint,
            path_sel: self.path_sel,
            path_scroll: self.path_scroll,
            path: self.path_nodes(),
            achieved: self.save.stats.achieved.clone(),
            look_hint: self.look_hint.clone(),
            dev: self.dev,
            drifting: self.player.drifting,
            noclip: self.player.noclip,
            fly_speed: self.player.fly_speed as f32,
            cell: {
                let (q, r) = cell_at(self.player.x, self.player.z);
                [q, r, (self.player.y / LAYER).floor() as i64]
            },
            chunk: {
                let (q, r) = cell_at(self.player.x, self.player.z);
                let (cq, cr) = tidewake_core::hex::chunk_of(q, r);
                [cq, cr]
            },
            biome: {
                let (q, r) = cell_at(self.player.x, self.player.z);
                let realm = self.gen.sample(q, r).realm as usize;
                tidewake_core::biomes::REALM_NAMES.get(realm).copied().unwrap_or("?").to_string()
            },
            admin_items: if self.screen == Screen::Admin {
                tidewake_core::craft::admin_items()
            } else {
                Vec::new()
            },
            admin_scroll: self.admin_scroll,
            raining: self.raining,
            dusk_critters: self.prefs.dusk_critters,
            pos_next_is_2: self.pos1.is_some() && self.pos2.is_none(),
            mine_prog: self.mining.map(|(_, p)| p).unwrap_or(0.0),
            hotbar_label: self.hotbar_label,
            void_rescue_veil: tidewake_core::rescue::veil_alpha(self.void_rescue_veil),
            gpu_label: if self.show_debug { self.profile.gpu.clone() } else { String::new() },
            frame_ms: self.profile.frame_ms,
            loaded_columns: self.profile.columns,
            visible_sections: self.profile.sections,
            draw_calls: self.profile.draws,
            phase_ms: [
                self.profile.chunk_drain,
                self.profile.rebuild_beacons,
                self.profile.remesh_snapshot,
                self.profile.render_prepare,
                self.profile.draw_opaque,
                self.profile.draw_trans,
                self.profile.clouds_post,
                self.profile.ui,
                self.profile.present,
            ],
        }
    }

    fn path_nodes(&self) -> Vec<UiPathNode> {
        let nodes = tidewake_core::path::NODES;
        nodes
            .iter()
            .map(|node| UiPathNode {
                title: node.title.into(),
                how: node.how.into(),
                parent: node.parent.and_then(|id| nodes.iter().position(|n| n.id == id)),
                col: node.col,
                row: node.row,
                done: self.save.stats.achieved.iter().any(|a| a == node.id),
            })
            .collect()
    }

    fn kiln_view(&self) -> (UiSlot, UiSlot, UiSlot, f32, f32, String) {
        let Some(Panel::Kiln(i)) = self.panel else {
            return (UiSlot::empty(), UiSlot::empty(), UiSlot::empty(), 0.0, 0.0, String::new());
        };
        let Some(k) = self.save.kilns.get(i) else {
            return (UiSlot::empty(), UiSlot::empty(), UiSlot::empty(), 0.0, 0.0, String::new());
        };
        let burn = if k.burn_max > 0.0 { (k.burn / k.burn_max).clamp(0.0, 1.0) } else { 0.0 };
        let hint = if k.input.count > 0 {
            if let Some(res) = tidewake_core::craft::smelt(k.input.id) {
                format!("makes {}", tidewake_core::craft::name_of(res))
            } else {
                "this won't smelt".into()
            }
        } else {
            "ores, sand, clay, stone, hopmeat, wood".into()
        };
        (Self::view_slot(&k.input), Self::view_slot(&k.fuel), Self::view_slot(&k.output), burn, k.prog.clamp(0.0, 1.0), hint)
    }

    pub(crate) fn apply_ui(&mut self, action: UiAction) {
        match action {
            UiAction::OpenSkies => {
                self.refresh_skies();
                self.screen = Screen::Skies;
                self.modal = 0;
            }
            UiAction::BeginTutorial => self.begin(true, 1),
            UiAction::OpenSettings => {
                self.menu_from = self.screen;
                self.screen = Screen::Settings;
            }
            UiAction::OpenJournal { tab } => {
                self.menu_from = self.screen;
                self.journal_tab = tab;
                self.screen = Screen::Journal;
            }
            UiAction::Quit => self.quit = true,
            UiAction::LoadSky(name) => self.load_named(&name),
            UiAction::OpenNewSky => {
                self.screen = Screen::NewSky;
                self.seed_text.clear();
                self.focus_name = true;
                if self.sky_title.trim().is_empty() {
                    self.sky_title = "My Sky".into();
                }
            }
            UiAction::ShowTitle => self.screen = Screen::Title,
            UiAction::Dream => self.dream(),
            UiAction::ShowSkies => self.screen = Screen::Skies,
            UiAction::CycleLook => {
                self.look_sens = if self.look_sens > 1.4 { 0.6 } else { self.look_sens + 0.2 };
            }
            UiAction::ToggleInvert => self.invert_y = !self.invert_y,
            UiAction::CloseMenu => self.screen = self.menu_from,
            UiAction::Resume => self.screen = Screen::Play,
            UiAction::SaveAndLeave => {
                self.write_save();
                self.screen = Screen::Title;
                self.menu_world = false;
                self.forget_world();
            }
            UiAction::SetTab(tab) => self.journal_tab = tab,
            UiAction::CloseBackpack => self.screen = Screen::Play,
            UiAction::SeedPush(text) => self.push_text(&text),
            UiAction::SeedPop => { self.pop_text(); }
            UiAction::SliderStep(delta) => {
                let n = 12i32;
                self.slider = (self.slider as i32 + delta).rem_euclid(n) as usize;
            }
            UiAction::SliderNudge(delta) => self.settings.nudge(self.slider, delta),
            UiAction::FocusName => self.focus_name = true,
            UiAction::FocusSeed => self.focus_name = false,
            UiAction::RollSeed => {
                self.seed_text = dream_name();
                self.focus_name = false;
            }
            UiAction::ResetShape => {
                self.settings = Settings::default();
                self.slider = 0;
            }
            UiAction::SetDreamer(on) => self.dreamer_pick = on,
            UiAction::GrabSlider(i) => self.drag_slider = Some(i),
            UiAction::SliderSet(i, value) => {
                let cur = self.settings.get(tidewake_core::settings::KEYS[i % 12]);
                self.settings.nudge(i, value - cur);
                self.slider = i % 12;
            }
            UiAction::SelectSky(i) => self.select_sky(i),
            UiAction::LoadSelected => self.load_selected(),
            UiAction::SkyScroll(delta) => {
                let max = self.listed.len().saturating_sub(6) as i32;
                self.sky_scroll = (self.sky_scroll + delta).clamp(0, max);
            }
            UiAction::OpenRename => {
                if let Some(name) = self.sky_sel.and_then(|i| self.listed.get(i)).cloned() {
                    self.rename_text = name;
                    self.modal = 1;
                }
            }
            UiAction::OpenLetGo => {
                if self.sky_sel.is_some() {
                    self.modal = 2;
                }
            }
            UiAction::ConfirmLetGo => self.let_go_sky(),
            UiAction::CancelModal => self.modal = 0,
            UiAction::CommitRename => self.commit_rename(),
            UiAction::PrefToggle(id) => {
                self.toggle_pref(id);
                self.apply_prefs();
            }
            UiAction::GrabPref(id) => self.drag_pref = Some(id),
            UiAction::PrefSet(id, value) => {
                self.set_pref(id, value);
                self.apply_prefs();
            }
            UiAction::CraftPocket => {}
            UiAction::SlotPress { kind, index, right, shift } => self.press_slot(kind, index, right, shift),
            UiAction::SlotRelease { kind, index } => self.release_slot(kind, index),
            UiAction::RecipeClick(index) => self.fill_from_recipe(index),
            UiAction::BookScroll(delta) => self.on_book_scroll(delta),
            UiAction::CloseContainer => self.close_container(),
            UiAction::OpenPath => self.open_path(),
            UiAction::PathPick(i) => self.pick_path(i),
            UiAction::PathScroll(delta) => self.path_scroll = (self.path_scroll + delta).clamp(-40.0, 480.0),
            UiAction::DropCursor => self.drop_cursor(),
            UiAction::CloseAdmin => self.close_admin(),
            UiAction::AdminCmd(cmd) => self.admin_cmd(&cmd),
            UiAction::AdminGive(id) => self.admin_give(id),
            UiAction::AdminScroll(delta) => {
                self.admin_scroll = (self.admin_scroll + delta).max(0);
            }
        }
    }

    fn toggle_pref(&mut self, id: u8) {
        let p = &mut self.prefs;
        match id {
            3 => p.invert_y = !p.invert_y,
            8 => p.fullscreen = !p.fullscreen,
            9 => p.vsync = !p.vsync,
            10 => p.clouds = !p.clouds,
            11 => p.head_bob = !p.head_bob,
            12 => p.motes = !p.motes,
            13 => p.creatures = !p.creatures,
            14 => p.dusk_critters = !p.dusk_critters,
            16 => p.shadows = !p.shadows,
            _ => {}
        }
        save_prefs(p);
    }

    fn set_pref(&mut self, id: u8, value: i32) {
        let p = &mut self.prefs;
        match id {
            0 => p.view_distance = value.clamp(VIEW_DISTANCE_MIN, VIEW_DISTANCE_MAX),
            1 => p.far_distance = value.clamp(p.view_distance, FAR_CAP),
            2 => p.sensitivity = value.clamp(20, 300),
            4 => p.music = value.clamp(0, 100),
            5 => p.sounds = value.clamp(0, 100),
            6 => p.ui_scale = value.clamp(0, 4),
            7 => p.fps_limit = [30, 60, 90, 120, 144, 0][value.clamp(0, 5) as usize],
            15 => p.fov = value.clamp(50, 110),
            _ => {}
        }
        if p.far_distance < p.view_distance {
            p.far_distance = p.view_distance;
        }
        save_prefs(p);
    }

    fn apply_prefs(&mut self) {
        self.look_sens = self.prefs.sensitivity as f32 / 100.0;
        self.invert_y = self.prefs.invert_y;
        self.music_volume = self.prefs.music as f32 / 100.0;
        self.sfx_volume = self.prefs.sounds as f32 / 100.0;
        if let Some(sfx) = self.sfx.as_mut() {
            sfx.set_volume(self.sfx_volume);
        }
        if !self.prefs.motes {
            self.motes.clear();
        }
        if !self.prefs.creatures {
            self.mobs.retain(|m| m.name.is_some());
        }
        if !self.prefs.dusk_critters {
            self.mobs.retain(|m| m.kind != "gloomling" && m.kind != "brute");
        }
    }

    fn push_text(&mut self, text: &str) {
        let buf = if self.modal == 1 {
            &mut self.rename_text
        } else if self.focus_name {
            &mut self.sky_title
        } else {
            &mut self.seed_text
        };
        if buf.len() < 40 && text.chars().all(|c| c.is_ascii_graphic() || c == ' ') {
            buf.push_str(text);
        }
    }

    fn pop_text(&mut self) {
        let buf = if self.modal == 1 {
            &mut self.rename_text
        } else if self.focus_name {
            &mut self.sky_title
        } else {
            &mut self.seed_text
        };
        buf.pop();
    }

    fn refresh_skies(&mut self) {
        let dir = save::skies_dir();
        self.listed = save::list(&dir);
        self.sky_info = self.listed.iter().map(|name| match save::read(&dir, name) {
            Ok(s) => {
                let mode = if s.dreamer { "Dreamer" } else { "Wanderer" };
                format!("{mode}  ·  {} spires awake  ·  {} min", s.stats.spires, (s.stats.play / 60.0) as i32)
            }
            Err(_) => String::new(),
        }).collect();
        if self.sky_sel.is_some_and(|i| i >= self.listed.len()) {
            self.sky_sel = None;
        }
    }

    fn select_sky(&mut self, index: usize) {
        let now = std::time::Instant::now();
        if let Some((prev, at)) = self.last_sky {
            if prev == index && now.duration_since(at).as_secs_f32() < 0.4 {
                if let Some(name) = self.listed.get(index).cloned() {
                    self.load_named(&name);
                }
                return;
            }
        }
        self.sky_sel = Some(index);
        self.last_sky = Some((index, now));
    }

    fn load_selected(&mut self) {
        let index = self.sky_sel.unwrap_or(0);
        if let Some(name) = self.listed.get(index).cloned() {
            self.load_named(&name);
        }
    }

    fn commit_rename(&mut self) {
        let Some(index) = self.sky_sel else { return };
        let Some(old) = self.listed.get(index).cloned() else { return };
        let new_name = self.rename_text.trim();
        if new_name.is_empty() {
            return;
        }
        let dir = save::skies_dir();
        if let Ok(mut sky) = save::read(&dir, &old) {
            sky.name = new_name.to_string();
            let _ = save::write(&dir, &sky);
            if old != sky.name {
                let _ = std::fs::remove_file(dir.join(format!("{old}.json")));
            }
        }
        self.modal = 0;
        self.refresh_skies();
    }

    fn let_go_sky(&mut self) {
        if let Some(name) = self.sky_sel.and_then(|i| self.listed.get(i)).cloned() {
            let _ = std::fs::remove_file(save::skies_dir().join(format!("{name}.json")));
        }
        self.sky_sel = None;
        self.modal = 0;
        self.refresh_skies();
    }

    pub(crate) fn dream(&mut self) {
        let seed = seed_from_text(&self.seed_text).unwrap_or_else(random_seed);
        let name = {
            let t = self.sky_title.trim();
            if t.is_empty() { "My Sky".to_string() } else { t.to_string() }
        };
        let dreamer = self.dreamer_pick;
        self.begin(false, seed);
        self.save.name = name;
        self.save.dreamer = dreamer;
        if dreamer {
            self.player.drifting = true;
            self.player.can_glide = true;
            self.player.can_updraft = true;
        }
    }

    pub(crate) fn poll_jobs(&mut self) {
        for job in self.pool.drain() {
            self.queued.remove(&job.key);
            self.gen_ms = job.started.elapsed().as_secs_f32() * 1000.0;
            if job.skipped || job.version != self.world_version {
                if let Some(slot) = self.chunks.get_mut(&job.key) {
                    slot.dirty = true;
                }
                continue;
            }
            match job.result {
                Ok(pool::Built::Column { mut chunk }) => {
                    let (_, far) = self.stream_radii();
                    let dist = tidewake_core::stream::column_distance(job.key.0, job.key.1, self.cam.x, self.cam.z);
                    if dist > tidewake_core::stream::load_radius(far) {
                        continue;
                    }
                    self.save.apply_edits(&mut chunk);
                    self.insert_ready(job.key, chunk);
                    // The worker meshed this column against air, which emits vertical
                    // water walls on every unloaded border. Skip that first upload and
                    // remesh once neighbour columns are present so fen-pool water never
                    // keeps a pale chunk-edge skirt.
                    if let Some(slot) = self.chunks.get_mut(&job.key) {
                        slot.ready = None;
                        slot.dirty = true;
                        slot.pending.clear();
                    }
                }
                Ok(pool::Built::Remesh { sections }) => {
                    if let Some(slot) = self.chunks.get_mut(&job.key) {
                        slot.ready = Some((job.edit, sections, false));
                    }
                }
                Err(msg) => {
                    self.load_err = Some(format!("{msg} Esc returns to the title."));
                }
            }
        }
    }

    pub(crate) fn insert_ready(&mut self, key: (i32, i32), cpu: Chunk) {
        let (cq, cr) = chunk_of_cam(self.cam.x, self.cam.z);
        let _ = (cq, cr);
        let (view, _) = self.stream_radii();
        let lod = tidewake_core::stream::is_lod(
            key.0,
            key.1,
            self.cam.x,
            self.cam.z,
            view,
        );
        let fresh = !self.chunks.contains_key(&key);
        if !fresh {
            self.drop_column_beacons(key);
        }
        let sky = tidewake_mesh::SkyBits::from_chunk(&cpu);
        self.add_column_beacons(&cpu);
        self.chunks.insert(key, Slot {
            cpu,
            ready: None,
            lod,
            dirty: true,
            pending: Vec::new(),
            mesh_stamp: 1,
            snap_stamp: 0,
            sky,
        });
        // Hex-adjacent columns, including the diagonal seams `(1, -1)` and `(-1, 1)`.
        // Water sections on those borders must remesh: the earlier snapshot treated
        // the missing neighbour as air and emitted a vertical water wall.
        for (dq, dr) in tidewake_core::stream::neighbor_dirs() {
            if let Some(n) = self.chunks.get_mut(&(key.0 + dq, key.1 + dr)) {
                n.dirty = true;
                n.mesh_stamp = n.mesh_stamp.wrapping_add(1);
                n.pending.clear();
            }
        }
        // Square-diagonal columns fill the padded snapshot corners Python `pad_chunk` copies.
        for (dq, dr) in [(1, 1), (-1, -1)] {
            if let Some(n) = self.chunks.get_mut(&(key.0 + dq, key.1 + dr)) {
                n.dirty = true;
                n.mesh_stamp = n.mesh_stamp.wrapping_add(1);
                n.pending.clear();
            }
        }
        if fresh && self.screen == Screen::Play && self.prefs.creatures && !self.tutorial {
            let dist = tidewake_core::stream::column_distance(key.0, key.1, self.player.x, self.player.z);
            let (view, _) = self.stream_radii();
            if dist <= tidewake_core::stream::detail_radius(view) {
                self.try_spawn_ground(false);
            }
        }
    }

    fn mesh_neighbors_ready(&self, key: (i32, i32)) -> bool {
        let (_, far) = self.stream_radii();
        let limit = tidewake_core::stream::load_radius(far);
        for a in -1..=1 {
            for b in -1..=1 {
                if a == 0 && b == 0 {
                    continue;
                }
                let n = (key.0 + a, key.1 + b);
                if self.chunks.contains_key(&n) {
                    continue;
                }
                if tidewake_core::stream::column_distance(n.0, n.1, self.cam.x, self.cam.z) <= limit {
                    return false;
                }
            }
        }
        true
    }

    fn settle_new_sky_spawn(&mut self) {
        let site = chunk::find_spawn(&self.gen);
        let mut map = std::collections::HashMap::new();
        for (key, slot) in &self.chunks {
            map.insert(*key, slot.cpu.clone());
        }
        let settled = chunk::settle_spawn(&map, site);
        self.player = tidewake_core::player::Player::at_feet(settled.x, settled.y, settled.z);
        self.player.yaw = settled.yaw;
        self.player.pitch = settled.pitch;
        self.spawn = (settled.x, settled.y, settled.z);
        self.prev_feet = self.spawn;
        self.render_feet = self.spawn;
        self.save.x = settled.x;
        self.save.y = settled.y;
        self.save.z = settled.z;
        self.save.yaw = settled.yaw;
        self.save.pitch = settled.pitch;
        self.save.spawn_x = settled.x;
        self.save.spawn_y = settled.y;
        self.save.spawn_z = settled.z;
        self.last_safe.clear();
        self.last_safe.seed_pose(settled.x, settled.y, settled.z);
        self.last_ground_y = Some(settled.y);
        self.sync_cam();
        log::info!(
            "settled spawn at {:.1}, feet {:.1}, {:.1} q {} r {} top {}",
            settled.x,
            settled.y,
            settled.z,
            settled.q,
            settled.r,
            settled.top
        );
    }

    pub(crate) fn view_cam(&self) -> (f64, f64, f64, f32, f32) {
        let real = self.player.eye_pos();
        let (ex, ey, ez) = if self.screen == Screen::Play {
            let (x, y, z) = self.render_feet;
            (x, y + self.render_eye, z)
        } else {
            real
        };
        let yaw = self.player.yaw;
        let pitch = self.player.pitch;
        if self.menu_backdrop() {
            return (self.cam.x, self.cam.y, self.cam.z, self.cam.yaw, self.cam.pitch);
        }
        let mut ey = ey;
        if self.prefs.head_bob && self.player.on_ground && self.cam_view == 0 {
            let spd = self.player.vx.hypot(self.player.vz);
            if spd > 0.2 {
                ey += (self.walk_phase * 2.2).sin() as f64 * 0.04;
            }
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

    pub(crate) fn upload_sections(
        &mut self,
        mut world: Option<&mut RenderWorld>,
        key: (i32, i32),
        lod: bool,
        parts: &[(i32, tidewake_mesh::MeshData)],
        replace: bool,
    ) {
        let lod_u = u8::from(lod);
        if replace {
            self.cpu_sections.retain(|sec, _| sec.cq != key.0 || sec.cr != key.1 || sec.lod != lod_u);
            if let Some(world) = world.as_deref_mut() {
                world.remove_lod(key.0, key.1, lod_u);
            }
        }
        let pending_done = self.chunks.get(&key).map(|s| s.pending.is_empty()).unwrap_or(true);
        if pending_done {
            self.cpu_sections.retain(|sec, _| sec.cq != key.0 || sec.cr != key.1 || sec.lod != 1 - lod_u);
            if let Some(world) = world.as_deref_mut() {
                world.remove_lod(key.0, key.1, 1 - lod_u);
            }
        }
        let q0 = key.0 as i64 * CHUNK as i64;
        let r0 = key.1 as i64 * CHUNK as i64;
        let (ox, oz) = center(q0, r0);
        let offset = tidewake_mesh::snap_section_origin(ox, 0.0, oz);
        for (sy, data) in parts {
            let empty = data.packed_opaque.idx.is_empty()
                && data.packed_cutout.idx.is_empty()
                && data.packed_translucent.idx.is_empty();
            let section = SectionKey { cq: key.0, cr: key.1, sy: *sy, lod: lod_u };
            if empty {
                self.cpu_sections.remove(&section);
                if let Some(world) = world.as_deref_mut() {
                    world.remove_section(section);
                }
            } else {
                self.cpu_sections.insert(
                    section,
                    (
                        !data.packed_opaque.idx.is_empty(),
                        !data.packed_cutout.idx.is_empty(),
                        !data.packed_translucent.idx.is_empty(),
                    ),
                );
                if let Some(world) = world.as_deref_mut() {
                    world.upsert_section(section, offset, data);
                }
            }
        }
        self.drawn_columns.insert(key);
        if let Some(slot) = self.chunks.get_mut(&key) {
            slot.lod = lod;
            let neighbors_changed = slot.mesh_stamp != slot.snap_stamp;
            slot.dirty = !slot.pending.is_empty() || neighbors_changed;
        }
    }

    pub(crate) fn section_snaps(&self, key: (i32, i32), lod: bool, sys: &[i32]) -> Vec<tidewake_core::stream::PaddedSnapshot> {
        let mut out = Vec::with_capacity(sys.len());
        for &sy in sys {
            let mut blocks = Box::new([0u8; 18 * 18 * 18]);
            let y0 = sy * 16;
            for ly in -1..17 {
                for lz in -1..17 {
                    for lx in -1..17 {
                        let id = self.block_at(key.0, key.1, lx, y0 + ly, lz);
                        let x = (lx + 1) as usize;
                        let y = (ly + 1) as usize;
                        let z = (lz + 1) as usize;
                        blocks[(y * 18 + z) * 18 + x] = id;
                    }
                }
            }
            let mut realm = [0u8; 256];
            if let Some(slot) = self.chunks.get(&key) {
                let n = realm.len().min(slot.cpu.realm.len());
                realm[..n].copy_from_slice(&slot.cpu.realm[..n]);
            }
            let mut snap = tidewake_core::stream::PaddedSnapshot {
                key: tidewake_core::stream::SectionKey { cq: key.0, cr: key.1, sy, lod: u8::from(lod) },
                blocks,
                realm,
                version: self.world_version,
                edit: self.edit_version,
                sky_span: [0; 18 * 18],
            };
            tidewake_mesh::fill_sky_span_cached(&mut snap, &|lq, lr| {
                let (ncq, nlq) = shift(key.0, lq);
                let (ncr, nlr) = shift(key.1, lr);
                self.chunks.get(&(ncq, ncr)).map(|slot| (&slot.sky, nlq, nlr))
            });
            out.push(snap);
        }
        out
    }

    fn block_at(&self, cq: i32, cr: i32, lq: i32, y: i32, lr: i32) -> u8 {
        let (ncq, nlq) = shift(cq, lq);
        let (ncr, nlr) = shift(cr, lr);
        self.chunks.get(&(ncq, ncr)).map(|slot| slot.cpu.get(nlq, y, nlr)).unwrap_or(0)
    }

    pub(crate) fn mob_draw_pos(&self, id: u64) -> (f64, f64, f64) {
        self.mobs.draw_pos(id)
    }

    pub(crate) fn mob_draw_pose(&self, id: u64) -> tidewake_core::mobs::MobPose {
        self.mobs.draw_pose(id)
    }

    pub(crate) fn camera(&self, aspect: f32) -> ( [f32; 3], [[f32; 4]; 4], [[f32; 4]; 4] ) {
        let (view, far) = self.stream_radii();
        let fog = tidewake_core::stream::fog_end(view, far);
        let proj = tidewake_render::reversed_z_perspective((self.prefs.fov as f32).to_radians(), aspect, 0.08, fog * 1.2);
        let (cx, cy, cz, yaw, pitch) = self.view_cam();
        let (fx, fy, fz) = look(yaw, pitch);
        let view = Mat4::look_to_rh(Vec3::ZERO, Vec3::new(fx, fy, fz), Vec3::Y);
        let vp = proj * view;
        let inv = vp.inverse();
        ([cx as f32, cy as f32, cz as f32], vp.to_cols_array_2d(), inv.to_cols_array_2d())
    }
}

pub(crate) fn logical_size(window: &Window) -> (f32, f32) {
    let scale = window.scale_factor();
    let size = window.inner_size().to_logical::<f32>(scale);
    (size.width.max(1.0), size.height.max(1.0))
}

fn parse_cam() -> Option<(f64, f64, f64, f32, f32)> {
    let spec = std::env::var("TIDEWAKE_CAM").ok()?;
    let mut parts = spec.split(',');
    let num = |s: Option<&str>| s.and_then(|v| v.trim().parse::<f64>().ok());
    Some((num(parts.next())?, num(parts.next())?, num(parts.next())?, num(parts.next())? as f32, num(parts.next())? as f32))
}

fn scan_column_beacons(chunk: &Chunk) -> Vec<tidewake_core::updraft::UpdraftColumn> {
    let mut out = Vec::new();
    let beacon = tidewake_core::materials::id::UPDRAFT_BEACON;
    let q0 = chunk.cq as i64 * CHUNK as i64;
    let r0 = chunk.cr as i64 * CHUNK as i64;
    let Some((lo, hi)) = chunk.solid_sy_range else { return out };
    for lq in 0..CHUNK {
        for lr in 0..CHUNK {
            for sy in lo..=hi {
                let y0 = sy as i32 * 16;
                for y in y0..(y0 + 16).min(tidewake_core::config::LAYERS) {
                    if chunk.get(lq, y, lr) == beacon {
                        out.push(tidewake_core::updraft::beacon_column(
                            q0 + lq as i64,
                            r0 + lr as i64,
                            y,
                        ));
                    }
                }
            }
        }
    }
    out
}

fn shift(origin: i32, local: i32) -> (i32, i32) {
    let q = origin as i64 * CHUNK as i64 + local as i64;
    (q.div_euclid(CHUNK as i64) as i32, q.rem_euclid(CHUNK as i64) as i32)
}

fn chunk_of_cam(x: f64, z: f64) -> (i32, i32) {
    let (q, r) = tidewake_core::hex::cell_at(x, z);
    chunk_of(q, r)
}

/// Java `String.hashCode`, matching `noise.seed_from_text`. Integers pass through.
fn prefs_path() -> std::path::PathBuf {
    let skies = save::skies_dir();
    skies.parent().unwrap_or(std::path::Path::new(".")).join("settings.json")
}

fn load_prefs() -> PlayPrefs {
    let Ok(text) = std::fs::read_to_string(prefs_path()) else { return PlayPrefs::default() };
    parse_prefs(&text)
}

fn parse_prefs(text: &str) -> PlayPrefs {
    let mut prefs = PlayPrefs::default();
    for line in text.lines() {
        let Some((k, v)) = line.split_once('=') else { continue };
        let k = k.trim();
        let v = v.trim();
        match k {
            "view_distance" => prefs.view_distance = v.parse().unwrap_or(prefs.view_distance),
            "far_distance" => prefs.far_distance = v.parse().unwrap_or(prefs.far_distance),
            "sensitivity" => prefs.sensitivity = v.parse().unwrap_or(prefs.sensitivity),
            "invert_y" => prefs.invert_y = v == "1",
            "music" => prefs.music = v.parse().unwrap_or(prefs.music),
            "sounds" => prefs.sounds = v.parse().unwrap_or(prefs.sounds),
            "ui_scale" => prefs.ui_scale = v.parse().unwrap_or(prefs.ui_scale),
            "fps_limit" => prefs.fps_limit = v.parse().unwrap_or(prefs.fps_limit),
            "fullscreen" => prefs.fullscreen = v == "1",
            "vsync" => prefs.vsync = v == "1",
            "clouds" => prefs.clouds = v == "1",
            "head_bob" => prefs.head_bob = v == "1",
            "motes" => prefs.motes = v == "1",
            "creatures" => prefs.creatures = v == "1",
            "dusk_critters" => prefs.dusk_critters = v == "1",
            "fov" => prefs.fov = v.parse().unwrap_or(prefs.fov),
            "shadows" => prefs.shadows = v == "1",
            _ => {}
        }
    }
    prefs.view_distance = prefs.view_distance.clamp(VIEW_DISTANCE_MIN, VIEW_DISTANCE_MAX);
    prefs.far_distance = prefs.far_distance.clamp(prefs.view_distance, FAR_CAP.max(prefs.view_distance));
    prefs.fov = prefs.fov.clamp(50, 110);
    prefs
}

fn prefs_text(p: &PlayPrefs) -> String {
    format!(
        "view_distance={}\nfar_distance={}\nsensitivity={}\ninvert_y={}\nmusic={}\nsounds={}\nui_scale={}\nfps_limit={}\nfullscreen={}\nvsync={}\nclouds={}\nhead_bob={}\nmotes={}\ncreatures={}\ndusk_critters={}\nfov={}\nshadows={}\n",
        p.view_distance,
        p.far_distance,
        p.sensitivity,
        u8::from(p.invert_y),
        p.music,
        p.sounds,
        p.ui_scale,
        p.fps_limit,
        u8::from(p.fullscreen),
        u8::from(p.vsync),
        u8::from(p.clouds),
        u8::from(p.head_bob),
        u8::from(p.motes),
        u8::from(p.creatures),
        u8::from(p.dusk_critters),
        p.fov,
        u8::from(p.shadows),
    )
}

fn save_prefs(p: &PlayPrefs) {
    let _ = std::fs::write(prefs_path(), prefs_text(p));
}

fn seed_from_text(text: &str) -> Option<i64> {
    let text = text.trim();
    if text.is_empty() {
        return None;
    }
    if let Ok(v) = text.parse::<i64>() {
        return Some(v);
    }
    let mut h: u32 = 0;
    for ch in text.chars() {
        h = h.wrapping_mul(31).wrapping_add(ch as u32);
    }
    Some(h as i32 as i64)
}

fn random_seed() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos() as i64).unwrap_or(7)
}

/// Evocative adjectives and colors for rolled sky seeds. Exactly 100 unique words.
const DREAM_A: &[&str] = &[
    "amber", "velvet", "hollow", "silver", "lumen", "misty", "honey", "tidal", "rose", "mossy",
    "hairy", "cedar", "lavender", "verdigris", "glimmer", "golden", "azure", "frost", "quiet", "starlit",
    "dusky", "gentle", "wandering", "feather", "drowsy", "pearly", "coral", "ivory", "saffron", "indigo",
    "violet", "copper", "bronze", "opal", "dawn", "dusk", "twilight", "moonlit", "sunlit", "cloudy",
    "breezy", "windy", "rainy", "snowy", "dewy", "foggy", "hazy", "pale", "bright", "soft",
    "warm", "cool", "wild", "sleepy", "dreamy", "floating", "drifting", "glowing", "shining", "crystal",
    "woolly", "fluffy", "silky", "leafy", "grassy", "floral", "blooming", "autumn", "spring", "summer",
    "winter", "rosy", "teal", "sage", "mint", "peach", "lilac", "plum", "ochre", "umber",
    "russet", "cobalt", "cerulean", "turquoise", "emerald", "jade", "ruby", "garnet", "lucid", "serene",
    "calm", "still", "lofty", "airy", "veiled", "gilded", "pastel", "radiant", "shimmer", "gleam",
];

/// Nouns from Tidewake's floating-sky world for rolled sky seeds. Exactly 100 unique words.
const DREAM_B: &[&str] = &[
    "moth", "harbor", "lantern", "meadow", "spire", "drift", "orchard", "willow", "atoll", "cairn",
    "cock", "woolhop", "skerry", "updraft", "tide", "cloud", "island", "isle", "reef", "kite",
    "bell", "garden", "loom", "comet", "whale", "jelly", "fairy", "beetle", "turtle", "pebble",
    "mossback", "islekit", "shard", "prism", "lagoon", "cove", "bay", "cliff", "ridge", "vale",
    "grove", "fen", "steppe", "mesa", "canyon", "downs", "balloon", "tower", "ruin", "blossom",
    "petal", "fern", "reed", "moss", "lichen", "geode", "quartz", "mote", "breeze", "zephyr",
    "rain", "snow", "mist", "fog", "dew", "frost", "gale", "star", "moon", "sun",
    "nest", "hive", "burrow", "den", "bridge", "path", "stair", "gate", "hearth", "cottage",
    "mill", "well", "brook", "pond", "lake", "shore", "dune", "crag", "peak", "crest",
    "knoll", "dale", "glen", "hollow", "glade", "thicket", "canopy", "bloom", "berry", "wheat",
];

static DREAM_ROLL: AtomicU64 = AtomicU64::new(0);

/// Mix clock, process, a counter, and OS hasher entropy, then run SplitMix64.
/// Clock nanos alone are a poor source on Windows, where the timer ticks in 100 ns steps.
fn dream_entropy() -> u64 {
    use std::collections::hash_map::RandomState;
    use std::hash::{BuildHasher, Hasher};

    let n = DREAM_ROLL.fetch_add(1, Ordering::Relaxed);
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0);
    let pid = std::process::id() as u64;
    let mut hasher = RandomState::new().build_hasher();
    hasher.write_u64(nanos);
    hasher.write_u64(pid);
    hasher.write_u64(n);
    let mixed = hasher.finish() ^ nanos.rotate_left(17) ^ pid.rotate_left(31) ^ n.wrapping_mul(0x9E3779B97F4A7C15);
    tidewake_core::noise::splitmix64(mixed)
}

fn dream_name() -> String {
    let a = DREAM_A[(dream_entropy() as usize) % DREAM_A.len()];
    let b = DREAM_B[(dream_entropy() as usize) % DREAM_B.len()];
    let n = (dream_entropy() % 10_000) as u32;
    format!("{a}-{b}-{n:04}")
}

fn look(yaw: f32, pitch: f32) -> (f32, f32, f32) {
    // Python forward_vector: yaw 0 looks down -z, positive pitch looks up.
    let cp = pitch.cos();
    (yaw.sin() * cp, pitch.sin(), -yaw.cos() * cp)
}

/// True when this screen is drawn over the live sky the player is in.
/// Settings counts only when it was opened from an in-world screen such as Pause.
pub(crate) fn in_world_screen(screen: Screen, menu_from: Screen) -> bool {
    screen.is_world() || (screen == Screen::Settings && menu_from.is_world())
}

/// Title, skies, new sky, and settings opened from those menus.
pub(crate) fn menu_backdrop_screen(screen: Screen, menu_from: Screen) -> bool {
    matches!(screen, Screen::Title | Screen::Skies | Screen::NewSky)
        || (screen == Screen::Settings && !in_world_screen(screen, menu_from))
}

/// Whether the next step should swap in the title-backdrop sky.
/// Pure so tests can drive the same decision `Game::step` uses.
pub(crate) fn wants_menu_world(screen: Screen, menu_from: Screen) -> bool {
    menu_backdrop_screen(screen, menu_from)
}


#[cfg(test)]
mod music_world {
    use super::Screen;

    #[test]
    fn a_chest_or_kiln_stays_in_world_and_the_title_does_not() {
        assert!(Screen::Play.is_world());
        assert!(Screen::Pause.is_world());
        assert!(Screen::Journal.is_world());
        assert!(Screen::Backpack.is_world());
        assert!(Screen::Loading.is_world());
        assert!(Screen::Kiln.is_world());
        assert!(Screen::Chest.is_world());
        assert!(Screen::Path.is_world());
        assert!(Screen::Admin.is_world());
        assert!(!Screen::Title.is_world());
        assert!(!Screen::Skies.is_world());
        assert!(!Screen::NewSky.is_world());
        assert!(!Screen::Settings.is_world());
    }

    #[test]
    fn void_rescue_resets_velocity_and_uses_a_hard_backstop_in_flight() {
        let mut game = crate::game::Game::boot();
        game.screen = Screen::Play;
        game.dev = false;
        game.player.drifting = false;
        game.player.noclip = false;
        for cq in -1..=1 {
            for cr in -1..=1 {
                let mut chunk = tidewake_core::chunk::Chunk::blank(cq, cr);
                for lq in 0..tidewake_core::config::CHUNK {
                    for lr in 0..tidewake_core::config::CHUNK {
                        chunk.set(lq, 20, lr, tidewake_core::materials::id::STONE);
                    }
                }
                game.insert_ready((cq, cr), chunk);
            }
        }
        let (x, z) = tidewake_core::hex::center(0, 0);
        game.spawn = (x, 21.0 * tidewake_core::config::LAYER + 0.001, z);
        game.player.x = x;
        game.player.z = z;
        game.player.y = game.spawn.1;
        game.player.on_ground = true;
        game.tick_void_rescue();
        game.player.y = 1.0;
        game.player.on_ground = false;
        game.player.vy = -18.0;
        game.player.vx = 3.0;
        game.player.landed = 6.0;
        let health = game.save.health;
        game.tick_void_rescue();
        assert!(game.player.y > 8.0, "rescued y {}", game.player.y);
        assert_eq!(game.player.vx, 0.0);
        assert_eq!(game.player.vy, 0.0);
        assert_eq!(game.player.vz, 0.0);
        assert_eq!(game.player.landed, 0.0);
        assert!((game.save.health - health).abs() < 1e-4);
        assert!(game.void_rescue_veil > 0.9);
        assert_eq!(game.toast_title, "The cloud sea carried you back.");

        game.player.y = 20.0;
        game.player.on_ground = false;
        game.player.vy = -12.0;
        game.dev = true;
        game.player.drifting = true;
        game.tick_void_rescue();
        assert!(game.player.y < 21.0, "F4 fly above the backstop stays put");
        game.player.y = 1.0;
        game.tick_void_rescue();
        assert!(game.player.y > 8.0, "flight still hits the hard lower bound");
        game.player.drifting = false;
        game.player.noclip = true;
        game.player.y = 1.0;
        game.player.on_ground = false;
        game.tick_void_rescue();
        assert!(game.player.y > 8.0, "noclip still hits the hard lower bound");
        game.player.noclip = false;
        game.save.dreamer = true;
        game.player.y = 20.0;
        game.player.on_ground = false;
        game.tick_void_rescue();
        assert!(game.player.y < 21.0, "Dreamer above the backstop stays put");
        game.player.y = 1.0;
        game.tick_void_rescue();
        assert!(game.player.y > 8.0, "Dreamer still hits the hard lower bound");
    }

    #[test]
    fn forget_world_and_begin_clear_every_creature() {
        let mut game = crate::game::Game::boot();
        game.mobs.push(tidewake_core::mobs::Mob::new("woolhop", 0.0, 40.0, 0.0, 0.0));
        game.mobs.snapshot_prev();
        game.mobs.interpolate(1.0);
        game.mobs_ready = true;
        game.forget_world();
        assert!(game.mobs.is_empty(), "forget_world left {} mobs", game.mobs.len());
        assert!(!game.mobs_ready);
        game.mobs.push(tidewake_core::mobs::Mob::new("skyjelly", 4.0, 46.0, 0.0, 0.0));
        game.mobs_ready = true;
        game.begin(false, 7);
        assert!(game.mobs.is_empty(), "begin left {} mobs", game.mobs.len());
        assert!(!game.mobs_ready);
    }

    #[test]
    #[ignore]
    fn perf_baseline() {
        use std::time::Instant;
        use tidewake_core::chunk::generate;
        use tidewake_core::columns::Generator;
        use tidewake_core::settings::Settings;

        let g = Generator::new(7, Settings::default());
        for radius in [1i32, 2, 3, 4] {
            let mut game = crate::game::Game::boot();
            game.chunks.clear();
            game.beacons.clear();
            for cq in -radius..=radius {
                for cr in -radius..=radius {
                    let chunk = generate(&g, cq, cr);
                    let sky = tidewake_mesh::SkyBits::from_chunk(&chunk);
                    game.chunks.insert(
                        (cq, cr),
                        crate::game::Slot {
                            cpu: chunk,
                            ready: None,
                            lod: false,
                            dirty: false,
                            pending: Vec::new(),
                            mesh_stamp: 1,
                            snap_stamp: 0,
                            sky,
                        },
                    );
                }
            }
            game.rebuild_beacons();
            let n = 8usize;
            let t0 = Instant::now();
            for _ in 0..n {
                game.rebuild_beacons();
            }
            let full_ms = t0.elapsed().as_secs_f64() * 1000.0 / n as f64;
            let sample = game.chunks.get(&(0, 0)).unwrap().cpu.clone();
            let t1 = Instant::now();
            for _ in 0..n {
                game.drop_column_beacons((0, 0));
                game.add_column_beacons(&sample);
            }
            let inc_ms = t1.elapsed().as_secs_f64() * 1000.0 / n as f64;
            println!(
                "PERF rebuild_beacons: {} columns, full {full_ms:.3} ms/call, incremental {inc_ms:.3} ms/call, {} beacons",
                game.chunks.len(),
                game.beacons.len()
            );
        }

        let mut game = crate::game::Game::boot();
        game.chunks.clear();
        for cq in -1..=1 {
            for cr in -1..=1 {
                let chunk = generate(&g, cq, cr);
                game.insert_ready((cq, cr), chunk);
            }
        }
        let key = (0, 0);
        let sys: Vec<i32> = game.chunks.get(&key).map(|s| s.cpu.solid_sections()).unwrap_or_default();
        let take: Vec<i32> = sys.iter().copied().take(4).collect();
        let _ = game.section_snaps(key, false, &take);
        let n = 16usize;
        let t0 = Instant::now();
        for _ in 0..n {
            let _ = game.section_snaps(key, false, &take);
        }
        let ms = t0.elapsed().as_secs_f64() * 1000.0 / n as f64;
        println!(
            "PERF remesh_snapshot: {} sections, {ms:.3} ms/batch (includes full-column sky-span walk)",
            take.len()
        );
    }

    #[test]
    fn settings_clamp_view_distance_up_to_45() {
        assert_eq!(tidewake_core::config::VIEW_DISTANCE_MAX, 45);
        let mut prefs = tidewake_ui::PlayPrefs::default();
        prefs.view_distance = 80;
        prefs.far_distance = 90;
        prefs.view_distance = prefs.view_distance.clamp(
            tidewake_core::config::VIEW_DISTANCE_MIN,
            tidewake_core::config::VIEW_DISTANCE_MAX,
        );
        prefs.far_distance = prefs.far_distance.clamp(prefs.view_distance, super::FAR_CAP.max(prefs.view_distance));
        assert_eq!(prefs.view_distance, 45);
        assert_eq!(prefs.far_distance, 45);
        let mut game = crate::game::Game::boot();
        game.set_pref(0, 45);
        game.set_pref(1, 45);
        assert_eq!(game.prefs.view_distance, 45);
        assert!(game.prefs.far_distance >= 45);
    }

    #[test]
    fn missing_shadows_key_defaults_off() {
        assert!(!tidewake_ui::PlayPrefs::default().shadows);
        let prefs = super::parse_prefs("view_distance=8\nclouds=1\nfov=70\n");
        assert!(!prefs.shadows, "existing prefs without a shadows key stay off");
        let on = super::parse_prefs("shadows=1\n");
        assert!(on.shadows);
        let off = super::parse_prefs("shadows=0\n");
        assert!(!off.shadows);
    }

    #[test]
    fn shadows_pref_round_trips_through_the_settings_file() {
        let mut prefs = tidewake_ui::PlayPrefs::default();
        assert!(!prefs.shadows);
        let saved_off = super::prefs_text(&prefs);
        assert!(saved_off.contains("shadows=0\n"));
        assert!(!super::parse_prefs(&saved_off).shadows);

        prefs.shadows = true;
        let saved_on = super::prefs_text(&prefs);
        assert!(saved_on.contains("shadows=1\n"));
        let loaded = super::parse_prefs(&saved_on);
        assert!(loaded.shadows);
        assert_eq!(loaded.fov, prefs.fov);
        assert_eq!(loaded.clouds, prefs.clouds);
    }

    fn head_bob(phase: f32) -> f64 {
        (phase * 2.2).sin() as f64 * 0.04
    }

    #[test]
    fn head_bob_phase_follows_speed_without_jumping_when_pace_changes() {
        let mut phase = 0.0f32;
        let mut last = head_bob(phase);
        // Walk, then hurry, then ease off. Absolute time * speed would jump here.
        for (dt, spd) in [(1.0 / 60.0, 4.6f32), (1.0 / 60.0, 4.6), (1.0 / 60.0, 7.4), (1.0 / 60.0, 3.0)] {
            phase += dt * spd;
            let now = head_bob(phase);
            assert!((now - last).abs() < 0.02, "bob jumped {last} -> {now}");
            last = now;
        }
    }
}

#[cfg(test)]
mod settings_world {
    use super::{in_world_screen, wants_menu_world, Game, Screen};
    use tidewake_core::chunk::Chunk;
    use tidewake_core::hex::{cell_at, chunk_of};
    use tidewake_core::materials::id;
    use tidewake_core::save::{self, Slot};
    use tidewake_ui::UiAction;

    fn temp_skies(tag: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "tidewake-settings-{tag}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0)
        ));
        std::fs::create_dir_all(&dir).expect("temp skies dir");
        dir
    }

    fn run_transition(game: &mut Game) {
        if wants_menu_world(game.screen, game.menu_from) {
            game.ensure_menu_world();
        }
    }

    fn load_blank_around_player(game: &mut Game) {
        let (q, r) = cell_at(game.player.x, game.player.z);
        let (cq, cr) = chunk_of(q, r);
        for dq in -1..=1 {
            for dr in -1..=1 {
                game.insert_ready((cq + dq, cr + dr), Chunk::blank(cq + dq, cr + dr));
            }
        }
        game.screen = Screen::Play;
    }

    #[test]
    fn settings_from_pause_keeps_the_live_sky() {
        assert!(!Screen::Settings.is_world());
        assert!(in_world_screen(Screen::Settings, Screen::Pause));
        assert!(!wants_menu_world(Screen::Settings, Screen::Pause));
        assert!(wants_menu_world(Screen::Settings, Screen::Title));

        let dir = temp_skies("pause");
        let mut game = Game::boot();
        game.begin(false, 7);
        load_blank_around_player(&mut game);
        game.write_save_in(&dir);

        let (q, r) = cell_at(game.player.x, game.player.z);
        game.set_cell(q, r, 20, id::STONE, 0);
        game.save.ensure_inv();
        let _ = game.save.give(id::STONE as u16, 5);
        game.drops.spawn_toss(Slot::stack(id::STONE as u16, 1), game.player.x, game.player.y + 1.2, game.player.z, 0.0, 0.0, 0.0);

        let seed = game.gen.seed;
        let save_name = game.save.name.clone();
        let save_seed = game.save.seed;
        let pos = (game.player.x, game.player.y, game.player.z);
        let facing = (game.player.yaw, game.player.pitch);
        let prev_feet = game.prev_feet;
        let chunks: Vec<(i32, i32)> = {
            let mut keys: Vec<_> = game.chunks.keys().copied().collect();
            keys.sort();
            keys
        };
        let drops = game.drops.len();
        let world_version = game.world_version;
        let stone = game.save.count_item(id::STONE as u16);

        game.screen = Screen::Pause;
        game.apply_ui(UiAction::OpenSettings);
        assert_eq!(game.screen, Screen::Settings);
        assert_eq!(game.menu_from, Screen::Pause);
        assert!(game.in_world());
        assert!(!game.menu_backdrop());
        run_transition(&mut game);
        game.apply_ui(UiAction::CloseMenu);

        assert_eq!(game.screen, Screen::Pause);
        assert_eq!(game.gen.seed, seed);
        assert_eq!(game.save.name, save_name);
        assert_eq!(game.save.seed, save_seed);
        assert_eq!((game.player.x, game.player.y, game.player.z), pos);
        assert_eq!((game.player.yaw, game.player.pitch), facing);
        assert_eq!(game.prev_feet, prev_feet);
        let mut after: Vec<(i32, i32)> = game.chunks.keys().copied().collect();
        after.sort();
        assert_eq!(after, chunks);
        assert_eq!(game.drops.len(), drops);
        assert_eq!(game.world_version, world_version);
        assert!(!game.menu_world);

        // Save & Leave writes through `write_save`; tests pass the directory so they
        // do not depend on the process-global `TIDEWAKE_DATA`.
        game.write_save_in(&dir);
        let saved = save::read(&dir, &save_name).expect("save json");
        assert!((saved.x - pos.0).abs() < 1e-9);
        assert!((saved.y - pos.1).abs() < 1e-9);
        assert!((saved.z - pos.2).abs() < 1e-9);
        assert!(saved.edits.iter().any(|e| e.q == q && e.r == r && e.y == 20 && e.mat == id::STONE));
        assert_eq!(saved.count_item(id::STONE as u16), stone);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn settings_from_title_still_loads_the_seed_eleven_backdrop() {
        let mut game = Game::boot();
        game.screen = Screen::Title;
        game.menu_from = Screen::Title;
        game.apply_ui(UiAction::OpenSettings);
        assert_eq!(game.screen, Screen::Settings);
        assert!(!game.in_world());
        assert!(game.menu_backdrop());
        run_transition(&mut game);
        game.apply_ui(UiAction::CloseMenu);
        assert_eq!(game.screen, Screen::Title);
        assert!(game.menu_world);
        assert_eq!(game.gen.seed, 11);
        run_transition(&mut game);
        assert!(game.menu_world);
        assert_eq!(game.gen.seed, 11);
    }

    #[test]
    fn write_save_leaves_the_file_alone_when_the_backdrop_is_forced() {
        let dir = temp_skies("backdrop");
        let mut game = Game::boot();
        game.begin(false, 7);
        game.screen = Screen::Play;
        game.write_save_in(&dir);
        let path = dir.join(format!("{}.json", game.save.name));
        let before = std::fs::read(&path).expect("saved sky");

        game.menu_world = true;
        game.player.x += 12.0;
        game.player.y += 3.0;
        game.player.z -= 4.0;
        game.write_save_in(&dir);
        let after = std::fs::read(&path).expect("saved sky");
        assert_eq!(before, after);
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[cfg(test)]
mod far_lod {
    use super::{Game, Screen};
    use tidewake_core::stream::{columns_in_view, is_lod};
    use tidewake_render::{prepare_cpu, PrepareSection};

    fn mesh_nonempty(flags: (bool, bool, bool)) -> bool {
        flags.0 || flags.1 || flags.2
    }

    fn boot_stream(view: i32, far: i32) -> Game {
        let mut game = Game::boot();
        game.begin(false, 7);
        game.screen = Screen::Play;
        game.prefs.view_distance = view;
        game.prefs.far_distance = far;
        game.prefs.creatures = false;
        game.player.x = 0.0;
        game.player.y = 80.0;
        game.player.z = 0.0;
        game.player.yaw = 0.0;
        game.player.pitch = -0.2;
        game.render_feet = (0.0, 80.0, 0.0);
        game.prev_feet = (0.0, 80.0, 0.0);
        game.render_eye = game.player.eye_height();
        game.prev_eye = game.render_eye;
        game.sync_cam();
        game
    }

    /// Pump the streamer until every wanted column is loaded and meshed.
    /// Each step waits for the worker pool, so slow 2-core runners finish by
    /// iteration count rather than a wall-clock cutoff.
    fn stream_until_idle(game: &mut Game, view: i32, far: i32) {
        const MAX_STEPS: usize = 20_000;
        for step in 0..MAX_STEPS {
            game.stream_tick(None);
            wait_for_pool(game);
            if stream_settled(game, view, far) {
                // One more tick so the last finished jobs upload.
                game.stream_tick(None);
                wait_for_pool(game);
                game.stream_tick(None);
                if stream_settled(game, view, far) {
                    return;
                }
            }
            let _ = step;
        }
        let (want_lod, loaded_lod, meshed_lod, drawn_lod, loaded) = lod_counts(game, view, far);
        panic!(
            "stream did not settle in {MAX_STEPS} steps: loaded {loaded}, lod {loaded_lod}/{want_lod}, meshed {meshed_lod}, drawn {drawn_lod}, queued {}",
            game.queued.len()
        );
    }

    fn wait_for_pool(game: &Game) {
        let mut spins = 0usize;
        while !game.pool.is_idle() {
            // Yield the core so a 2-thread runner can finish generate/remesh jobs.
            std::thread::sleep(std::time::Duration::from_millis(1));
            spins += 1;
            if spins > 600_000 {
                panic!("chunk pool stayed busy");
            }
        }
    }

    fn stream_settled(game: &Game, view: i32, far: i32) -> bool {
        if !game.queued.is_empty() || !game.pool.is_idle() {
            return false;
        }
        let want = columns_in_view(0, 0, game.cam.x, game.cam.z, view, far);
        if want.iter().any(|key| !game.chunks.contains_key(key)) {
            return false;
        }
        game.chunks.values().all(|slot| !slot.dirty && slot.ready.is_none() && slot.pending.is_empty())
    }

    fn lod_counts(game: &Game, view: i32, far: i32) -> (usize, usize, usize, usize, usize) {
        let want = columns_in_view(0, 0, game.cam.x, game.cam.z, view, far);
        let want_lod = want
            .iter()
            .filter(|(a, b)| is_lod(*a, *b, game.cam.x, game.cam.z, view))
            .count();
        let loaded_lod = game
            .chunks
            .keys()
            .filter(|(a, b)| is_lod(*a, *b, game.cam.x, game.cam.z, view))
            .count();
        let meshed_lod = game
            .cpu_sections
            .iter()
            .filter(|(key, flags)| key.lod == 1 && mesh_nonempty(**flags))
            .count();
        let mut sections = Vec::new();
        for (key, flags) in &game.cpu_sections {
            if !mesh_nonempty(*flags) {
                continue;
            }
            let q0 = key.cq as i64 * tidewake_core::config::CHUNK as i64;
            let r0 = key.cr as i64 * tidewake_core::config::CHUNK as i64;
            let (ox, oz) = tidewake_core::hex::center(q0, r0);
            sections.push(PrepareSection {
                key: *key,
                origin: tidewake_mesh::snap_section_origin(ox, key.sy as f64 * 16.0 * 0.85, oz),
                opaque: flags.0,
                cutout: flags.1,
                trans: flags.2,
            });
        }
        let (cam, vp, _) = game.camera(16.0 / 9.0);
        let fog = tidewake_core::stream::fog_end(view, far);
        let drawn = prepare_cpu(&sections, cam, vp, fog);
        let drawn_lod = drawn.iter().filter(|d| d.key.lod == 1).count();
        (want_lod, loaded_lod, meshed_lod, drawn_lod, game.chunks.len())
    }

    #[test]
    fn far_lod_columns_mesh_and_draw_at_view8_far16() {
        let mut game = boot_stream(8, 16);
        stream_until_idle(&mut game, 8, 16);
        let (want_lod, loaded_lod, meshed_lod, drawn_lod, loaded) = lod_counts(&game, 8, 16);
        assert_eq!(
            loaded_lod, want_lod,
            "LOD columns loaded {loaded_lod}/{want_lod} (total loaded {loaded}, meshed {meshed_lod}, drawn {drawn_lod})"
        );
        assert!(
            meshed_lod >= 800,
            "far LOD sections uploaded {meshed_lod}, loaded_lod {loaded_lod}"
        );
        assert!(drawn_lod > 0, "no LOD sections survived frustum/draw prepare");
        let coarse = game.chunks.values().filter(|s| s.cpu.coarse).count();
        assert!(coarse > 0, "far columns should use the coarse generator");
        let near_full = game
            .chunks
            .iter()
            .filter(|(k, s)| !is_lod(k.0, k.1, game.cam.x, game.cam.z, 8) && !s.cpu.coarse)
            .count();
        assert!(near_full > 50, "detail columns stayed coarse: {near_full}");
    }

    #[test]
    fn raising_far_distance_loads_and_meshes_more_lod() {
        let mut near = boot_stream(8, 16);
        let mut wide = boot_stream(8, 32);
        stream_until_idle(&mut near, 8, 16);
        stream_until_idle(&mut wide, 8, 32);
        let (_, _, meshed16, drawn16, loaded16) = lod_counts(&near, 8, 16);
        let (want32, loaded_lod32, meshed32, drawn32, loaded32) = lod_counts(&wide, 8, 32);
        assert!(
            loaded32 > loaded16,
            "far 32 should keep more columns than far 16: {loaded32} vs {loaded16}"
        );
        assert_eq!(
            loaded_lod32, want32,
            "far 32 LOD columns loaded {loaded_lod32}/{want32}"
        );
        assert!(
            meshed32 > meshed16,
            "far 32 should mesh more LOD sections than far 16: {meshed32} vs {meshed16}"
        );
        assert!(drawn16 > 0 && drawn32 > 0, "LOD draws far16={drawn16} far32={drawn32}");
        let fog16 = tidewake_core::stream::fog_end(8, 16);
        let fog32 = tidewake_core::stream::fog_end(8, 32);
        assert!(fog32 > fog16 + 100.0, "fog end should grow with far distance");
    }
}

#[cfg(test)]
mod stream_radii {
    use super::{Game, Screen};
    use tidewake_core::chunk::Chunk;
    use tidewake_core::stream::{column_distance, is_lod, keep_radius};

    fn place_column(game: &mut Game, key: (i32, i32), view: i32) {
        game.insert_ready(key, Chunk::blank(key.0, key.1));
        if let Some(slot) = game.chunks.get_mut(&key) {
            slot.dirty = false;
            slot.ready = None;
            slot.pending.clear();
            slot.lod = is_lod(key.0, key.1, game.cam.x, game.cam.z, view);
        }
        game.drawn_columns.insert(key);
    }

    fn fill_view(game: &mut Game, far: i32) {
        // A 45-chunk disk is thousands of 1008-layer columns. Place the columns a
        // load at that radius would keep: the near field, the LOD band, and a
        // ring past the later keep radius of 8.
        let samples = [
            (0, 0),
            (1, 0),
            (6, 0),
            (8, -10),
            (9, 0),
            (12, 0),
            (20, 0),
            (30, 4),
            (0, 40),
        ];
        for key in samples {
            if column_distance(key.0, key.1, game.cam.x, game.cam.z) <= keep_radius(far) {
                place_column(game, key, game.prefs.view_distance);
            }
        }
        for slot in game.chunks.values_mut() {
            slot.dirty = false;
            slot.ready = None;
            slot.pending.clear();
        }
        game.queued.insert((30, 4));
    }

    #[test]
    fn lowering_view_and_far_from_45_to_8_unloads_and_relods() {
        let mut game = Game::boot();
        game.cam.x = 0.0;
        game.cam.z = 0.0;
        game.prefs.view_distance = 45;
        game.prefs.far_distance = 45;
        fill_view(&mut game, 45);
        game.stream_tick(None);
        assert!(game.chunks.contains_key(&(20, 0)), "far column from the 45 load should still be present");
        assert!(game.drawn_columns.contains(&(20, 0)));

        game.screen = Screen::Settings;
        game.menu_from = Screen::Pause;
        game.prefs.view_distance = 8;
        game.prefs.far_distance = 8;
        assert!(game.in_world(), "in-world Settings must keep streaming the live sky");
        game.stream_tick(None);

        let keep = keep_radius(8);
        for key in game.chunks.keys() {
            let dist = column_distance(key.0, key.1, game.cam.x, game.cam.z);
            assert!(dist <= keep, "loaded column {key:?} dist {dist} beyond keep {keep}");
        }
        for key in &game.drawn_columns {
            let dist = column_distance(key.0, key.1, game.cam.x, game.cam.z);
            assert!(dist <= keep, "drawn column {key:?} dist {dist} beyond keep {keep}");
        }
        for (key, slot) in &game.chunks {
            let want = is_lod(key.0, key.1, game.cam.x, game.cam.z, 8);
            assert_eq!(slot.lod, want, "column {key:?} lod {} want {want}", slot.lod);
        }
        for key in &game.queued {
            let dist = column_distance(key.0, key.1, game.cam.x, game.cam.z);
            assert!(
                dist <= tidewake_core::stream::load_radius(8) || dist <= keep,
                "queued column {key:?} dist {dist} still pending after shrink"
            );
        }
    }
}

#[cfg(test)]
mod void_rescue {
    use super::{Game, Screen};
    use tidewake_core::chunk::Chunk;
    use tidewake_core::config::{CHUNK, LAYER};
    use tidewake_core::hex::{cell_at, center, chunk_of};
    use tidewake_core::materials::id;
    use tidewake_core::player::Cells;
    use tidewake_core::save;

    fn island_chunk(cq: i32, cr: i32, layer: i32) -> Chunk {
        let mut chunk = Chunk::blank(cq, cr);
        for lq in 0..CHUNK {
            for lr in 0..CHUNK {
                let q = cq as i64 * CHUNK as i64 + lq as i64;
                let r = cr as i64 * CHUNK as i64 + lr as i64;
                if tidewake_core::hex::hex_distance(q, r, 0, 0) <= 4 {
                    chunk.set(lq, layer, lr, id::STONE);
                }
            }
        }
        chunk
    }

    fn load_island(game: &mut Game, layer: i32) {
        for cq in -1..=1 {
            for cr in -1..=1 {
                game.insert_ready((cq, cr), island_chunk(cq, cr, layer));
            }
        }
        game.screen = Screen::Play;
        game.prefs.creatures = false;
        let (x, z) = center(0, 0);
        let y = (layer as f64 + 1.0) * LAYER + 0.001;
        game.spawn = (x, y, z);
        game.player.x = x;
        game.player.y = y;
        game.player.z = z;
        game.player.on_ground = true;
        game.player.drifting = false;
        game.player.noclip = false;
        game.dev = false;
        game.last_safe.clear();
        game.tick_void_rescue();
        game.sync_cam();
    }

    fn start_fall(game: &mut Game) {
        game.player.on_ground = false;
        game.player.vy = -2.0;
        game.player.y += 0.4;
        let (x, z) = center(8, 0);
        game.player.x = x;
        game.player.z = z;
        game.sync_cam();
    }

    fn walk_off_island(game: &mut Game) {
        let (x, z) = center(4, 0);
        game.player.x = x;
        game.player.z = z;
        game.player.yaw = std::f32::consts::FRAC_PI_2;
        game.player.on_ground = true;
        game.keys.w = true;
        game.sync_cam();
        for _ in 0..80 {
            game.tick_play_sim(0.05);
            if !game.player.on_ground {
                game.keys.w = false;
                game.player.vx = 0.0;
                game.player.vz = 0.0;
                return;
            }
        }
        panic!(
            "never walked off the island, x {} z {} y {}",
            game.player.x, game.player.z, game.player.y
        );
    }

    fn rescued(game: &Game) -> bool {
        game.toast_title == "The cloud sea carried you back." && game.rescue_wait.is_none()
    }

    fn fall_until_rescued(game: &mut Game, dt: f32, limit: f32) -> f32 {
        let mut t = 0.0;
        while t < limit {
            if game.rescue_wait.is_some() {
                game.stream_tick(None);
            }
            game.tick_play_sim(dt);
            t += dt;
            if rescued(game) {
                return t;
            }
        }
        panic!("not rescued after {limit}s, y {}", game.player.y);
    }

    /// Fall until the cloud-sea plane, refusing any earlier rescue, then stay put.
    fn fall_to_bottom_then_stay(game: &mut Game, dt: f32, limit: f32, island_layer: i32) {
        let start_y = game.player.y;
        let health = game.save.health;
        let mut t = 0.0;
        let mut passed_old_drop = start_y - 14.0 <= tidewake_core::rescue::RESCUE_Y;
        let mut passed_old_freefall = false;
        while t < limit {
            let y_before = game.player.y;
            if game.rescue_wait.is_some() {
                game.stream_tick(None);
            }
            game.tick_play_sim(dt);
            t += dt;
            if rescued(game) {
                break;
            }
            if y_before >= tidewake_core::rescue::RESCUE_Y {
                assert_ne!(
                    game.toast_title, "The cloud sea carried you back.",
                    "rescued early at y {y_before} after {t}s"
                );
                assert!(
                    game.player.y < y_before + 1e-6 || game.rescue_wait.is_some(),
                    "should keep falling above the rescue plane, y {y_before} -> {}",
                    game.player.y
                );
                if start_y - game.player.y >= 14.0 {
                    passed_old_drop = true;
                    if start_y - 14.0 > tidewake_core::rescue::RESCUE_Y {
                        assert!(
                            game.player.y > tidewake_core::rescue::RESCUE_Y,
                            "14 m drop from a high island is still above the rescue plane"
                        );
                    }
                }
                if t >= 1.5 && game.player.y > tidewake_core::rescue::RESCUE_Y {
                    passed_old_freefall = true;
                }
            }
        }
        assert!(rescued(game), "not rescued after {t}s, y {}", game.player.y);
        if start_y - tidewake_core::rescue::RESCUE_Y > 14.0 {
            assert!(passed_old_drop, "high fall should pass the old 14 m trigger");
        }
        if start_y > 40.0 {
            assert!(passed_old_freefall, "high fall should pass the old 1.5 s trigger");
        }
        assert!(
            game.player.y > island_layer as f64 * LAYER,
            "rescued y {}",
            game.player.y
        );
        assert!(
            (game.save.health - health).abs() < 1e-4,
            "fall damage applied on rescue, health {}",
            game.save.health
        );
        settle(game, 1.0);
        assert!(
            game.player.y > island_layer as f64 * LAYER,
            "fell again to {}",
            game.player.y
        );
    }

    fn settle(game: &mut Game, secs: f32) {
        let dt = 0.05;
        let mut t = 0.0;
        while t < secs {
            if game.rescue_wait.is_some() {
                game.stream_tick(None);
            }
            game.tick_play_sim(dt);
            t += dt;
        }
    }

    fn restore_until_ready(game: &mut Game) {
        // Taller columns take longer to rebuild after an unload, so wait long
        // enough for the 1008-layer generator to finish under test load.
        for _ in 0..240 {
            game.stream_tick(None);
            game.tick_void_rescue();
            if game.rescue_wait.is_none() && game.player.y > tidewake_core::rescue::RESCUE_Y {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(15));
        }
    }

    #[test]
    fn walking_off_an_island_falls_to_the_bottom_then_stays() {
        let mut game = Game::boot();
        load_island(&mut game, 20);
        walk_off_island(&mut game);
        fall_to_bottom_then_stay(&mut game, 0.05, 5.0, 20);
    }

    #[test]
    fn fast_fall_with_clamped_dt_reaches_the_bottom() {
        let mut game = Game::boot();
        load_island(&mut game, 20);
        start_fall(&mut game);
        fall_to_bottom_then_stay(&mut game, 0.05, 5.0, 20);
    }

    #[test]
    fn fall_from_layer_1000_reaches_the_bottom() {
        let mut game = Game::boot();
        load_island(&mut game, 1000);
        walk_off_island(&mut game);
        for _ in 0..5 {
            game.tick_play_sim(0.05);
            assert!(
                game.player.y > tidewake_core::rescue::RESCUE_Y,
                "layer-1000 fall should still be above the rescue plane after 5 fast steps, y {}",
                game.player.y
            );
            assert_ne!(game.toast_title, "The cloud sea carried you back.");
        }
        fall_to_bottom_then_stay(&mut game, 0.05, 45.0, 1000);
    }

    #[test]
    fn walking_dev_mode_falls_to_the_bottom() {
        let mut game = Game::boot();
        load_island(&mut game, 20);
        game.set_dev(true);
        game.toggle_fly();
        assert!(game.dev && !game.player.drifting);
        walk_off_island(&mut game);
        fall_to_bottom_then_stay(&mut game, 0.05, 5.0, 20);
    }

    #[test]
    fn dev_resets_on_world_switch() {
        let mut game = Game::boot();
        game.set_dev(true);
        assert!(game.dev);
        game.begin(false, 11);
        assert!(!game.dev, "begin clears F4");
        game.set_dev(true);
        game.forget_world();
        assert!(!game.dev, "forget_world clears F4");
        game.set_dev(true);
        let dir = std::env::temp_dir().join(format!("tidewake-dev-reset-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        game.begin(false, 7);
        game.screen = Screen::Play;
        game.write_save_in(&dir);
        let name = game.save.name.clone();
        game.set_dev(true);
        game.load_named_in(&dir, &name);
        assert!(!game.dev, "load_named clears F4");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn new_world_seeds_the_safe_ring() {
        let mut game = Game::boot();
        game.begin(false, 7);
        assert!(!game.last_safe.is_empty(), "spawn is recorded when a sky begins");
        load_island(&mut game, 20);
        game.last_safe.clear();
        start_fall(&mut game);
        fall_until_rescued(&mut game, 0.05, 5.0);
        assert!(game.player.y > 20.0 * LAYER);
    }

    #[test]
    fn mined_out_last_safe_falls_back() {
        let mut game = Game::boot();
        load_island(&mut game, 20);
        for cq in -1..=1 {
            for cr in -1..=1 {
                game.insert_ready((cq, cr), island_chunk(cq, cr, 20));
            }
        }
        let (q, r) = cell_at(game.player.x, game.player.z);
        game.set_cell(q, r, 20, 0, 0);
        start_fall(&mut game);
        fall_until_rescued(&mut game, 0.05, 5.0);
        let (rq, rr) = cell_at(game.player.x, game.player.z);
        assert_ne!((rq, rr), (q, r), "did not land on the mined cell");
        assert!(game.get(rq, rr, 20) == id::STONE || game.player.y > 20.0 * LAYER);
    }

    #[test]
    fn unloaded_cached_target_waits_and_keeps_the_pad() {
        let mut game = Game::boot();
        load_island(&mut game, 20);
        for q in -5..=5 {
            for r in -5..=5 {
                if tidewake_core::hex::hex_distance(q, r, 0, 0) <= 4 {
                    game.set_cell(q, r, 20, 0, 0);
                }
            }
        }
        let keys: Vec<(i32, i32)> = game.chunks.keys().copied().collect();
        for key in keys {
            game.unload_column(key, None);
        }
        start_fall(&mut game);
        game.tick_void_rescue();
        game.player.y = 4.0;
        game.player.on_ground = false;
        game.tick_void_rescue();
        restore_until_ready(&mut game);
        assert!(game.player.y > 8.0, "rescued y {}", game.player.y);
        let (q, r) = cell_at(game.spawn.0, game.spawn.2);
        let pad_y = (game.player.y / LAYER).floor() as i32 - 1;
        assert_eq!(game.get(q, r, pad_y.max(1)), id::STONE, "pad exists after cached restore");
        settle(&mut game, 1.2);
        assert!(game.player.y > 8.0, "fell through after pad rescue, y {}", game.player.y);
    }

    #[test]
    fn unloaded_uncached_target_waits_for_terrain() {
        let mut game = Game::boot();
        load_island(&mut game, 20);
        game.chunks.clear();
        game.cache.clear();
        start_fall(&mut game);
        game.player.y = 4.0;
        game.tick_void_rescue();
        assert!(game.rescue_wait.is_some() || game.player.y > 8.0);
        restore_until_ready(&mut game);
        assert!(game.player.y > 8.0, "y {}", game.player.y);
        settle(&mut game, 1.0);
        assert!(game.player.y > 8.0, "fell again y {}", game.player.y);
    }

    #[test]
    fn lowering_render_distance_mid_fall_still_rescues() {
        let mut game = Game::boot();
        load_island(&mut game, 20);
        game.prefs.view_distance = 8;
        game.prefs.far_distance = 8;
        start_fall(&mut game);
        game.prefs.view_distance = 3;
        game.prefs.far_distance = 3;
        game.stream_tick(None);
        let t = fall_until_rescued(&mut game, 0.05, 5.0);
        if game.rescue_wait.is_some() {
            restore_until_ready(&mut game);
        }
        assert!(game.player.y > 20.0 * LAYER, "y {} after {t}s", game.player.y);
        settle(&mut game, 1.0);
        assert!(game.player.y > 20.0 * LAYER);
    }

    #[test]
    fn save_mid_fall_loads_onto_safe_ground() {
        let mut game = Game::boot();
        load_island(&mut game, 20);
        game.save.tutorial = false;
        game.save.name = format!("fall-{}", std::process::id());
        start_fall(&mut game);
        for _ in 0..8 {
            game.tick_play_sim(0.05);
        }
        assert!(game.player.y < game.spawn.1 - 1.0, "should be mid-fall");
        let dir = std::env::temp_dir().join(format!("tidewake-midfall-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        game.write_save_in(&dir);
        let saved = save::read(&dir, &game.save.name).unwrap();
        assert!(saved.y > 20.0 * LAYER, "saved y {} should be safe ground", saved.y);
        let name = game.save.name.clone();
        game.load_named_in(&dir, &name);
        for cq in -1..=1 {
            for cr in -1..=1 {
                game.insert_ready((cq, cr), island_chunk(cq, cr, 20));
            }
        }
        game.screen = Screen::Play;
        assert!(game.player.y > 20.0 * LAYER, "loaded y {}", game.player.y);
        settle(&mut game, 0.8);
        assert!(game.player.y > 20.0 * LAYER, "loaded into a fall, y {}", game.player.y);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn cached_column_restore_applies_edits() {
        let mut game = Game::boot();
        load_island(&mut game, 20);
        let (q, r) = (0, 0);
        game.set_cell(q, r, 20, id::STONE, 0);
        let (cq, cr) = chunk_of(q, r);
        game.unload_column((cq, cr), None);
        game.set_cell(q, r, 21, id::STONE, 0);
        game.sync_cam();
        game.stream_tick(None);
        assert_eq!(game.get(q, r, 21), id::STONE, "edit applied when the cached column returns");
        assert_eq!(game.get(q, r, 20), id::STONE);
    }

    #[test]
    fn edge_cell_is_not_preferred_over_interior() {
        let mut game = Game::boot();
        load_island(&mut game, 20);
        let y = 21.0 * LAYER + 0.001;
        assert!(tidewake_core::rescue::is_interior_spot(&game, 0, 0, y));
        let (ex, ez) = center(4, 0);
        game.player.x = ex;
        game.player.z = ez;
        game.player.y = y;
        game.player.on_ground = true;
        game.tick_void_rescue();
        start_fall(&mut game);
        fall_until_rescued(&mut game, 0.05, 5.0);
        let (q, r) = cell_at(game.player.x, game.player.z);
        assert!(
            tidewake_core::rescue::is_interior_spot(&game, q, r, game.player.y),
            "rescued to edge cell {q},{r}"
        );
    }
}

#[cfg(test)]
mod dream_seed_names {
    use super::{dream_name, seed_from_text, DREAM_A, DREAM_B};
    use std::collections::HashSet;

    fn valid_word(word: &str) -> bool {
        !word.is_empty() && word.bytes().all(|b| b.is_ascii_lowercase())
    }

    fn parse_dream(name: &str) -> (&str, &str, u32) {
        let mut parts = name.split('-');
        let a = parts.next().expect("adjective");
        let b = parts.next().expect("noun");
        let n = parts.next().expect("number");
        assert!(parts.next().is_none(), "expected three parts, got {name}");
        assert_eq!(n.len(), 4, "number must be zero-padded to 4 digits: {name}");
        assert!(n.bytes().all(|c| c.is_ascii_digit()), "number must be digits: {name}");
        (a, b, n.parse().expect("number"))
    }

    #[test]
    fn lists_have_exactly_100_unique_valid_words() {
        assert_eq!(DREAM_A.len(), 100);
        assert_eq!(DREAM_B.len(), 100);
        let a: HashSet<_> = DREAM_A.iter().copied().collect();
        let b: HashSet<_> = DREAM_B.iter().copied().collect();
        assert_eq!(a.len(), 100);
        assert_eq!(b.len(), 100);
        assert!(DREAM_A.iter().all(|w| valid_word(w)));
        assert!(DREAM_B.iter().all(|w| valid_word(w)));
        for word in ["amber", "velvet", "hollow", "silver", "lumen", "misty", "honey", "tidal", "rose", "mossy", "hairy"] {
            assert!(a.contains(word), "list A missing {word}");
        }
        for word in ["moth", "harbor", "lantern", "meadow", "spire", "drift", "orchard", "willow", "atoll", "cairn", "cock"] {
            assert!(b.contains(word), "list B missing {word}");
        }
    }

    #[test]
    fn rolled_names_match_word_word_nnnn() {
        for _ in 0..32 {
            let name = dream_name();
            let (a, b, n) = parse_dream(&name);
            assert!(DREAM_A.contains(&a), "unknown first word in {name}");
            assert!(DREAM_B.contains(&b), "unknown second word in {name}");
            assert!(n <= 9999);
            assert!(name.len() < 40, "rolled name must fit the seed field: {name}");
        }
        assert_eq!(parse_dream("misty-lantern-0042"), ("misty", "lantern", 42));
        assert_eq!(parse_dream("amber-moth-0000"), ("amber", "moth", 0));
        assert_eq!(parse_dream("hairy-cock-9999"), ("hairy", "cock", 9999));
    }

    #[test]
    fn thousand_rolls_vary_first_words_and_numbers() {
        let mut first = HashSet::new();
        let mut numbers = HashSet::new();
        let mut min_n = 9999u32;
        let mut max_n = 0u32;
        for _ in 0..1000 {
            let name = dream_name();
            let (a, _, n) = parse_dream(&name);
            first.insert(a.to_string());
            numbers.insert(n);
            min_n = min_n.min(n);
            max_n = max_n.max(n);
        }
        assert!(
            first.len() >= 60,
            "1000 rolls should cover many first words, got {}",
            first.len()
        );
        assert!(min_n <= 100, "numbers should reach toward 0000, min {min_n:04}");
        assert!(max_n >= 9900, "numbers should reach toward 9999, max {max_n:04}");
        assert!(numbers.len() > 500, "numbers should spread across 0000-9999, got {}", numbers.len());
    }

    #[test]
    fn same_typed_name_maps_to_the_same_seed() {
        let name = "misty-lantern-0042";
        assert_eq!(seed_from_text(name), seed_from_text(name));
        assert_eq!(seed_from_text("  misty-lantern-0042  "), seed_from_text(name));
        assert_ne!(seed_from_text(name), seed_from_text("misty-lantern-0043"));
        assert_eq!(seed_from_text("4096"), Some(4096));
        assert_eq!(seed_from_text(""), None);
        // Java String.hashCode, matching the rest of the seed pipeline.
        let mut h: u32 = 0;
        for ch in name.chars() {
            h = h.wrapping_mul(31).wrapping_add(ch as u32);
        }
        assert_eq!(seed_from_text(name), Some(h as i32 as i64));
    }
}

