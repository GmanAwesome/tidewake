//! Screens and the HUD. Hit rectangles are the same rects that are drawn.

use tidewake_core::settings::{Settings, KEYS, LABELS};
use tidewake_core::tide;

use crate::{Button, Fonts, Writer};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Screen {
    Title,
    Skies,
    NewSky,
    Settings,
    Loading,
    Play,
    Pause,
    Journal,
    Backpack,
    Kiln,
    Chest,
    Path,
    Admin,
}

impl Screen {
    /// Play, and every screen drawn over a live sky. Title, skies, new sky, and settings are not.
    pub fn is_world(self) -> bool {
        !matches!(self, Screen::Title | Screen::Skies | Screen::NewSky | Screen::Settings)
    }
}

#[derive(Clone, Debug)]
pub enum UiAction {
    OpenSkies,
    BeginTutorial,
    OpenSettings,
    OpenJournal { tab: usize },
    Quit,
    LoadSky(String),
    OpenNewSky,
    ShowTitle,
    Dream,
    ShowSkies,
    CycleLook,
    ToggleInvert,
    CloseMenu,
    Resume,
    SaveAndLeave,
    SetTab(usize),
    CloseBackpack,
    SeedPush(String),
    SeedPop,
    SliderStep(i32),
    SliderNudge(i32),
    FocusName,
    FocusSeed,
    RollSeed,
    ResetShape,
    SetDreamer(bool),
    SliderSet(usize, i32),
    GrabSlider(usize),
    SelectSky(usize),
    LoadSelected,
    SkyScroll(i32),
    OpenRename,
    OpenLetGo,
    ConfirmLetGo,
    CancelModal,
    CommitRename,
    PrefToggle(u8),
    PrefSet(u8, i32),
    GrabPref(u8),
    CraftPocket,
    /// `kind`: 0 hotbar, 1 bag, 2 craft grid, 3 output, 4 chest, 5 kiln.
    SlotPress { kind: u8, index: u16, right: bool, shift: bool },
    SlotRelease { kind: u8, index: u16 },
    RecipeClick(u16),
    BookScroll(i32),
    CloseContainer,
    OpenPath,
    PathPick(usize),
    PathScroll(f32),
    DropCursor,
    CloseAdmin,
    AdminCmd(String),
    AdminGive(u16),
    AdminScroll(i32),
}

/// One hotbar or backpack cell. An empty label means the slot is empty.
#[derive(Clone, Debug)]
pub struct UiSlot {
    pub id: u16,
    pub label: String,
    pub count: i32,
    pub uses: i32,
    pub max_uses: i32,
}

impl UiSlot {
    pub fn empty() -> Self {
        Self { id: 0, label: String::new(), count: 0, uses: 0, max_uses: 0 }
    }

    pub fn of(id: u16, label: impl Into<String>, count: i32) -> Self {
        let max_uses = tidewake_core::craft::fresh_uses(id) as i32;
        Self { id, label: label.into(), count, uses: max_uses, max_uses }
    }
}

/// One step on the Path, already resolved for the open sky.
#[derive(Clone, Debug)]
pub struct UiPathNode {
    pub title: String,
    pub how: String,
    pub parent: Option<usize>,
    pub col: i32,
    pub row: i32,
    pub done: bool,
}

/// One row in the recipe book.
#[derive(Clone, Debug)]
pub struct UiRecipe {
    pub index: u16,
    pub result: u16,
    pub count: u16,
    pub title: String,
    pub needs: String,
    pub ready: bool,
}

/// A mark on the wayfinder. `rel` is degrees, -180..180, with 0 straight ahead.
#[derive(Clone, Copy, Debug)]
pub struct Bearing {
    pub rel: f32,
    pub meters: f32,
    pub kind: u8,
}

/// Plain numbers the screens are allowed to read. No GPU, no world.
pub struct UiModel {
    pub screen: Screen,
    pub time: f32,
    pub listed: Vec<String>,
    pub seed_text: String,
    pub slider: usize,
    pub settings: Settings,
    pub look_sens: f32,
    pub invert_y: bool,
    pub music_on: bool,
    pub sky_name: String,
    pub play_minutes: i32,
    pub health: f32,
    pub food: f32,
    pub selected: usize,
    pub hotbar: Vec<UiSlot>,
    pub tutorial: bool,
    pub load_frac: f32,
    pub load_err: Option<String>,
    pub hide_hud: bool,
    pub show_debug: bool,
    pub shown_fps: f32,
    pub eye: [f64; 3],
    pub glimmer: i32,
    pub panel: Option<String>,
    pub talk: Option<String>,
    /// `Some(true)` while a fish is biting.
    pub biting: Option<bool>,
    pub command: Option<String>,
    pub journal_tab: usize,
    pub version: &'static str,
    pub spires: u32,
    pub gifts: String,
    pub bearings: Vec<Bearing>,
    pub sky_title: String,
    pub focus_name: bool,
    pub dreamer_pick: bool,
    pub drag_slider: Option<usize>,
    pub sky_sel: Option<usize>,
    pub sky_scroll: i32,
    /// 0 none, 1 rename, 2 let-go confirm.
    pub modal: u8,
    pub rename_text: String,
    pub sky_info: Vec<String>,
    pub prefs: PlayPrefs,
    pub drag_pref: Option<u8>,
    pub toast_title: String,
    pub toast_sub: String,
    pub toast_left: f32,
    pub bag: Vec<UiSlot>,
    pub held: Option<UiSlot>,
    pub grid: Vec<UiSlot>,
    /// 2 for the backpack, 3 for a Tinker Bench.
    pub craft_n: u8,
    pub output: UiSlot,
    pub recipes: Vec<UiRecipe>,
    pub recipe_scroll: i32,
    pub chest: Vec<UiSlot>,
    pub kiln_in: UiSlot,
    pub kiln_fuel: UiSlot,
    pub kiln_out: UiSlot,
    /// 0..1 flame, and 0..1 smelt progress.
    pub kiln_burn: f32,
    pub kiln_prog: f32,
    pub kiln_hint: String,
    pub path_sel: usize,
    pub path_scroll: f32,
    pub path: Vec<UiPathNode>,
    pub achieved: Vec<String>,
    pub look_hint: String,
    /// F4. Hearts hide and the control strip replaces them, matching 1.4.6.
    pub dev: bool,
    pub drifting: bool,
    pub noclip: bool,
    pub fly_speed: f32,
    /// Axial cell q, r and the layer under the feet.
    pub cell: [i64; 3],
    pub chunk: [i32; 2],
    pub biome: String,
    pub admin_items: Vec<(u16, String)>,
    pub admin_scroll: i32,
    pub raining: bool,
    pub dusk_critters: bool,
    pub pos_next_is_2: bool,
    /// 0..1 survival mining progress. Python draws a ring of 18 dots around the reticle.
    pub mine_prog: f32,
    /// Seconds left on the selected-item name above the hotbar.
    pub hotbar_label: f32,
    /// 0..1 cloud-surge veil after a void fall. Clamped before drawing.
    pub void_rescue_veil: f32,
    /// F3 profiler. Empty when the overlay is hidden.
    pub gpu_label: String,
    pub frame_ms: f32,
    pub loaded_columns: u32,
    pub visible_sections: u32,
    pub draw_calls: u32,
    pub phase_ms: [f32; 9],
}

/// Player preferences, matching the 1.4.6 settings screen. World-shape sliders stay on `Settings`.
#[derive(Clone, Debug)]
pub struct PlayPrefs {
    pub view_distance: i32,
    pub far_distance: i32,
    pub sensitivity: i32,
    pub invert_y: bool,
    pub music: i32,
    pub sounds: i32,
    pub ui_scale: i32,
    pub fps_limit: i32,
    pub fullscreen: bool,
    pub vsync: bool,
    pub clouds: bool,
    pub head_bob: bool,
    pub motes: bool,
    pub creatures: bool,
    pub dusk_critters: bool,
    pub fov: i32,
    /// Cast/sun and overhead sky shadows. Off until the player turns them on.
    pub shadows: bool,
}

impl Default for PlayPrefs {
    fn default() -> Self {
        Self {
            view_distance: 8,
            far_distance: 16,
            sensitivity: 100,
            invert_y: false,
            music: 70,
            sounds: 80,
            ui_scale: 0,
            fps_limit: 60,
            fullscreen: false,
            vsync: true,
            clouds: true,
            head_bob: true,
            motes: true,
            creatures: true,
            dusk_critters: true,
            fov: 70,
            shadows: false,
        }
    }
}

/// What the window saw since the last frame.
#[derive(Clone, Debug)]
pub struct UiInput {
    pub cursor: [f32; 2],
    pub left_down: bool,
    pub left_pressed: bool,
    pub left_released: bool,
    pub right_down: bool,
    pub right_pressed: bool,
    pub right_released: bool,
    pub dragging: bool,
    pub shift: bool,
    pub scroll: f32,
    pub text: String,
    pub backspace: bool,
    pub enter: bool,
    pub esc: bool,
    pub tab: bool,
    /// Up, down, left, right. True on the frame the key went down.
    pub arrows: [bool; 4],
    pub fw: f32,
    pub fh: f32,
}

impl Default for UiInput {
    fn default() -> Self {
        Self {
            cursor: [0.0, 0.0],
            left_down: false,
            left_pressed: false,
            left_released: false,
            right_down: false,
            right_pressed: false,
            right_released: false,
            dragging: false,
            shift: false,
            scroll: 0.0,
            text: String::new(),
            backspace: false,
            enter: false,
            esc: false,
            tab: false,
            arrows: [false; 4],
            fw: 1280.0,
            fh: 720.0,
        }
    }
}

/// One isometric block icon. Coordinates are logical pixels, origin at the top left.
#[derive(Clone, Copy, Debug)]
pub struct IconSpot {
    pub id: u32,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

/// What to draw, and what the click or key meant.
pub struct UiFrame {
    pub font_verts: Vec<crate::UiVert>,
    pub icon_verts: Vec<crate::UiVert>,
    /// Stack counts, drawn after item icons.
    pub front_verts: Vec<crate::UiVert>,
    /// Block ids the shell passes to `RenderWorld::draw_icon`.
    pub icons: Vec<IconSpot>,
    pub actions: Vec<UiAction>,
    pub captures_keyboard: bool,
    pub captures_mouse: bool,
}

const LOAD_LINES: [&str; 5] = [
    "Gathering clouds",
    "Waking the wind",
    "Sorting hexagons",
    "Tuning the tides",
    "Polishing crystals",
];

pub fn interface_scale(choice: i32, fw: f32, fh: f32) -> f32 {
    match choice {
        1 => 0.8,
        2 => 1.0,
        3 => 1.25,
        4 => 1.5,
        _ => (fw / 1280.0).min(fh / 720.0).clamp(0.7, 2.5),
    }
}

pub fn present(model: &UiModel, input: &UiInput, fonts: &mut Fonts) -> UiFrame {
    let scale = interface_scale(model.prefs.ui_scale, input.fw, input.fh);
    let mut input = input.clone();
    input.fw /= scale;
    input.fh /= scale;
    input.cursor[0] /= scale;
    input.cursor[1] /= scale;
    let mut font_verts = Vec::new();
    let mut icon_verts = Vec::new();
    let mut front_verts = Vec::new();
    let mut icons = Vec::new();
    let fw = input.fw;
    let fh = input.fh;
    {
        let mut ui = Writer {
            fonts,
            verts: &mut font_verts,
            icons: &mut icon_verts,
            spots: &mut icons,
            front: &mut front_verts,
            w: fw,
            h: fh,
        };
        draw(&mut ui, model, &input);
    }
    let mut actions = Vec::new();
    if input.left_pressed {
        actions.extend(hit(model, input.cursor[0], input.cursor[1], fw, fh));
    }
    actions.extend(crate::inventory::interact(model, &input));
    if model.screen == Screen::Admin && input.scroll.abs() > 0.05 {
        actions.push(UiAction::AdminScroll(if input.scroll > 0.0 { -3 } else { 3 }));
    }
    let typing = model.screen == Screen::NewSky || model.modal == 1;
    if typing {
        if !input.text.is_empty() {
            actions.push(UiAction::SeedPush(input.text.clone()));
        }
        if input.backspace {
            actions.push(UiAction::SeedPop);
        }
    }
    if model.screen == Screen::NewSky && input.enter {
        actions.push(UiAction::Dream);
    }
    if model.modal == 1 && input.enter {
        actions.push(UiAction::CommitRename);
    }
    if model.screen == Screen::Skies && model.modal == 0 {
        if input.enter {
            actions.push(UiAction::LoadSelected);
        }
        if input.scroll.abs() > 0.05 {
            actions.push(UiAction::SkyScroll(if input.scroll > 0.0 { -1 } else { 1 }));
        }
    }
    if input.left_down {
        if let Some(index) = model.drag_slider {
            if let Some(value) = world_slider_value(input.fw, input.fh, input.cursor[0], index) {
                actions.push(UiAction::SliderSet(index, value));
            }
        }
        if let Some(id) = model.drag_pref {
            let (panel, _) = settings_chrome(input.fw, input.fh);
            if let Some(row) = settings_controls(panel).get(id as usize).copied() {
                if let Some(value) = pref_value_at(row, input.cursor[0], id as usize) {
                    actions.push(UiAction::PrefSet(id, value));
                }
            }
        }
    }
    // World-shape sliders belong to Dream a New Sky only. Settings arrows
    // change look speed and must not nudge island generation.
    if model.screen == Screen::NewSky {
        if input.arrows[0] {
            actions.push(UiAction::SliderStep(-1));
        }
        if input.arrows[1] {
            actions.push(UiAction::SliderStep(1));
        }
        let step = if input.shift { 5 } else { 1 };
        if input.arrows[2] {
            actions.push(UiAction::SliderNudge(-step));
        }
        if input.arrows[3] {
            actions.push(UiAction::SliderNudge(step));
        }
    } else if model.screen == Screen::Settings && (input.arrows[2] || input.arrows[3]) {
        let delta = if input.arrows[2] { -5 } else { 5 };
        let value = (model.prefs.sensitivity + delta).clamp(20, 300);
        actions.push(UiAction::PrefSet(2, value));
    }
    let menu = !matches!(model.screen, Screen::Play | Screen::Loading);
    for icon in &mut icons {
        icon.x *= scale;
        icon.y *= scale;
        icon.w *= scale;
        icon.h *= scale;
    }
    UiFrame {
        font_verts,
        icon_verts,
        front_verts,
        icons,
        actions,
        captures_keyboard: model.screen == Screen::NewSky || model.modal == 1 || model.command.is_some(),
        captures_mouse: menu || model.screen == Screen::Loading,
    }
}

fn draw(ui: &mut Writer, model: &UiModel, input: &UiInput) {
    let fw = input.fw;
    let fh = input.fh;
    let ink = [0.24, 0.22, 0.34, 1.0];
    let muted = [0.50, 0.47, 0.60, 1.0];
    let white = [1.0, 1.0, 1.0, 1.0];
    let peach = [0.98, 0.64, 0.54, 1.0];
    match model.screen {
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
                let phase = (model.time * 0.28 + k as f32 / 3.0).fract();
                let rad = 22.0 + 70.0 * phase;
                let a = (0.5 * (1.0 - phase).powf(1.2)).max(0.0);
                ui.hexagon(cx, from_bottom(fh, ly + 10.0, 0.0), rad, [0.98, 0.90, 0.72, a]);
            }
            for i in 0..6 {
                let ang = i as f32 * std::f32::consts::TAU / 6.0;
                let pulse = 1.0 + 0.08 * (model.time * 1.6 + i as f32 * 0.9).sin();
                let bob = (model.time * 1.25 + i as f32).sin() * 2.4;
                ui.hexagon(cx + ang.cos() * 20.0, crest_y + ang.sin() * 20.0 - bob, 11.0 * pulse, colors[i % 4]);
            }
            ui.hexagon(cx, crest_y, 12.0 * (1.0 + 0.06 * (model.time * 2.0).sin()), [1.0, 1.0, 1.0, 0.95]);
            ui.text(0, "Tidewake", cx, word_y, 64.0, white, true);
            let lw = 160.0 * (0.72 + 0.08 * (model.time * 1.1).sin());
            ui.rect(cx - lw * 0.5, from_bottom(fh, ly - 36.0, 2.2), lw, 2.2, [0.98, 0.86, 0.62, 0.85]);
            ui.text(1, "a cozy sky of hexagons, tides and sleeping spires", cx, from_bottom(fh, ly - 58.0, 0.0), 16.0, [1.0, 1.0, 1.0, 0.88], true);
            let labels = ["Wander", "Learn to play", "Settings", "How to play", "Leave"];
            let s = ui_scale(fw, fh);
            for (i, (label, b)) in labels.iter().zip(title_buttons(fw, fh)).enumerate() {
                pill(ui, b, label, i == 0, input);
            }
            ui.text(1, "The clouds remember everything.", cx, from_bottom(fh, 36.0 * s, 0.0), 14.0 * s, [1.0, 1.0, 1.0, 0.86], true);
            ui.text(2, "Tidewake 2.1", 16.0, from_bottom(fh, 8.0, 0.0), 13.0, [1.0, 1.0, 1.0, 0.72], false);
        }
        Screen::Skies => {
            ui.rect(0.0, 0.0, fw, fh, [0.20, 0.16, 0.32, 0.25]);
            let chrome = skies_chrome(fw, fh);
            paper_panel(ui, chrome.panel);
            ui.text(0, "Your Skies", fw * 0.5, chrome.panel.y + 48.0, 32.0, ink, true);
            ui.text(1, "Each sky is its own endless archipelago.", fw * 0.5, chrome.panel.y + 78.0, 14.0, muted, true);
            if model.listed.is_empty() {
                ui.text(1, "No skies yet. Dream one up!", fw * 0.5, chrome.panel.y + chrome.panel.h * 0.46, 16.0, muted, true);
            } else {
                let start = model.sky_scroll.max(0) as usize;
                for (i, b) in chrome.rows.iter().enumerate() {
                    let Some(name) = model.listed.get(start + i) else { break };
                    let sel = model.sky_sel == Some(start + i);
                    let hover = b.hit(input.cursor[0], input.cursor[1]);
                    if sel {
                        ui.round_rect(b.x - 2.0, b.y - 2.0, b.w + 4.0, b.h + 4.0, 12.0, peach);
                    }
                    ui.round_rect(b.x, b.y, b.w, b.h, 10.0, if sel { [1.0, 0.93, 0.88, 1.0] } else if hover { white } else { [0.97, 0.95, 0.97, 1.0] });
                    ui.hexagon(b.x + 28.0, b.y + b.h * 0.5, 14.0, [0.80, 0.84, 0.96, 1.0]);
                    ui.text(2, name, b.x + 56.0, b.y + b.h * 0.42, 16.0, ink, false);
                    let info = model.sky_info.get(start + i).map(|s| s.as_str()).unwrap_or("");
                    ui.text(1, info, b.x + 56.0, b.y + b.h * 0.74, 12.0, muted, false);
                }
                if model.listed.len() > 6 {
                    ui.text(1, "scroll for more", fw * 0.5, chrome.actions[0].y - 16.0, 12.0, muted, true);
                }
            }
            if model.modal == 1 || model.modal == 2 {
                draw_sky_modal(ui, model, input, fw, fh, ink, muted, white);
            }
            let labels = ["Enter", "New Sky", "Rename", "Let go", "Back"];
            for (i, (label, b)) in labels.iter().zip(chrome.actions).enumerate() {
                pill(ui, b, label, i == 0, input);
            }
        }
        Screen::NewSky => {
            ui.rect(0.0, 0.0, fw, fh, [0.20, 0.16, 0.32, 0.25]);
            let (panel, dream, back) = newsky_chrome(fw, fh);
            paper_panel(ui, panel);
            ui.text(0, "Dream a New Sky", panel.x + 28.0, panel.y + 42.0, 32.0, ink, false);
            let reset = Button { x: panel.x + panel.w - 148.0, y: panel.y + 18.0, w: 120.0, h: 32.0 };
            pill(ui, reset, "Reset", false, input);
            let (name_b, seed_b, roll) = newsky_name_seed_roll(panel);
            ui.text(1, "Name", name_b.x, name_b.y - 6.0, 12.0, muted, false);
            text_field(ui, name_b, &model.sky_title, "My Sky", model.focus_name, model.time);
            ui.text(1, "Seed (or empty for a surprise)", seed_b.x, seed_b.y - 6.0, 12.0, muted, false);
            text_field(ui, seed_b, &model.seed_text, "surprise me", !model.focus_name, model.time);
            pill(ui, roll, "Roll", false, input);
            let mode_x = roll.x + roll.w + 16.0;
            ui.text(1, "Way of play", mode_x, name_b.y - 6.0, 12.0, muted, false);
            for (i, (label, on)) in [("Wanderer", !model.dreamer_pick), ("Dreamer", model.dreamer_pick)].iter().enumerate() {
                let b = Button { x: mode_x + i as f32 * 110.0, y: name_b.y, w: 104.0, h: 36.0 };
                ui.round_rect(b.x, b.y, b.w, b.h, 10.0, if *on { [1.0, 0.93, 0.88, 1.0] } else { [0.97, 0.95, 0.98, 1.0] });
                ui.text(2, label, b.x + b.w * 0.5, b.y + 24.0, 13.0, ink, true);
            }
            ui.text(2, "World shape", panel.x + 28.0, panel.y + 156.0, 14.0, ink, false);
            for (i, b) in world_sliders(panel).iter().copied().enumerate() {
                let on = model.slider % 12 == i || model.drag_slider == Some(i);
                let value = model.settings.get(KEYS[i]);
                ui.round_rect(b.x, b.y, b.w, b.h, 8.0, if on { [1.0, 0.96, 0.92, 1.0] } else { [0.97, 0.95, 0.98, 1.0] });
                ui.text(1, LABELS[i], b.x + 10.0, b.y + 22.0, 12.0, ink, false);
                let (tx0, tx1) = (b.x + b.w * 0.42, b.x + b.w - 46.0);
                let ty = b.y + b.h * 0.5;
                let t = value as f32 / 100.0;
                ui.round_rect(tx0, ty - 3.0, (tx1 - tx0).max(8.0), 6.0, 3.0, [0.85, 0.83, 0.91, 1.0]);
                ui.round_rect(tx0, ty - 3.0, (tx1 - tx0).max(8.0) * t, 6.0, 3.0, [0.55, 0.50, 0.86, 1.0]);
                ui.hexagon(tx0 + (tx1 - tx0) * t, ty, 7.0, white);
                ui.text(2, &format!("{value}"), b.x + b.w - 8.0, b.y + 22.0, 12.0, muted, false);
            }
            ui.text(1, "Drag a slider, or use the arrows. Enter dreams the sky.", panel.x + 28.0, panel.y + panel.h - 78.0, 13.0, muted, false);
            pill(ui, dream, "Dream it", true, input);
            pill(ui, back, "Back", false, input);
        }
        Screen::Settings => {
            ui.rect(0.0, 0.0, fw, fh, [0.20, 0.16, 0.32, 0.30]);
            let (panel, done) = settings_chrome(fw, fh);
            paper_panel(ui, panel);
            ui.text(0, "Settings", fw * 0.5, panel.y + 36.0, 28.0, ink, true);
            for (i, row) in settings_controls(panel).iter().enumerate() {
                let hot = row.hit(input.cursor[0], input.cursor[1]) || model.drag_pref == Some(i as u8);
                if pref_toggle(i) {
                    toggle_row(ui, *row, pref_name(i), pref_on(&model.prefs, i), hot);
                } else {
                    let (value, shown) = pref_slider(&model.prefs, i);
                    let (lo, hi) = pref_range(i);
                    ui.round_rect(row.x, row.y, row.w, row.h, 8.0, if hot { [1.0, 1.0, 1.0, 0.98] } else { [1.0, 1.0, 1.0, 0.86] });
                    ui.text(1, pref_name(i), row.x + 10.0, row.y + 22.0, 13.0, ink, false);
                    let tx0 = row.x + row.w * 0.46;
                    let tx1 = row.x + row.w - 8.0;
                    let t = if hi > lo { (value - lo) as f32 / (hi - lo) as f32 } else { 0.0 };
                    ui.round_rect(tx0, row.y + row.h * 0.5 - 3.0, (tx1 - tx0).max(4.0), 6.0, 3.0, [0.85, 0.83, 0.91, 1.0]);
                    ui.round_rect(tx0, row.y + row.h * 0.5 - 3.0, (tx1 - tx0).max(4.0) * t.clamp(0.0, 1.0), 6.0, 3.0, [0.55, 0.50, 0.86, 1.0]);
                    ui.hexagon(tx0 + (tx1 - tx0) * t.clamp(0.0, 1.0), row.y + row.h * 0.5, 6.0, white);
                    let tw = ui.fonts.width(2, &shown, 11.0);
                    ui.text(2, &shown, row.x + row.w - 8.0 - tw, row.y + 14.0, 11.0, muted, false);
                }
            }
            pill(ui, done, "Done", true, input);
        }
        Screen::Pause => {
            draw_void_veil(ui, model, fw, fh);
            ui.rect(0.0, 0.0, fw, fh, [0.20, 0.16, 0.32, 0.35]);
            ui.text(0, "Resting", fw * 0.5, from_bottom(fh, fh * 0.74, 0.0), 40.0, white, true);
            let word = if model.spires == 1 { "spire" } else { "spires" };
            ui.text(
                1,
                &format!("{}  ·  {} {word} awake  ·  {} min wandered", model.sky_name, model.spires, model.play_minutes),
                fw * 0.5,
                from_bottom(fh, fh * 0.74 - 40.0, 0.0),
                14.0,
                [1.0, 1.0, 1.0, 0.9],
                true,
            );
            let labels = ["Back to the sky", "Journal", "The Path", "Settings", "Save and leave"];
            for (i, (label, b)) in labels.iter().zip(rest_buttons(fw, fh)).enumerate() {
                pill(ui, b, label, i == 0, input);
            }
        }
        Screen::Journal => {
            ui.rect(0.0, 0.0, fw, fh, [0.20, 0.16, 0.32, 0.35]);
            let panel = journal_panel(fw, fh);
            paper_panel(ui, panel);
            ui.text(0, "Journal", panel.x + 30.0, panel.y + 48.0, 32.0, ink, false);
            let tabs = ["Basics", "Crafting", "Creatures", "Spires", "Controls"];
            for (i, name) in tabs.iter().enumerate() {
                let b = journal_tabs(fw, fh)[i];
                if i == model.journal_tab {
                    ui.round_rect(b.x, b.y, b.w, b.h, 6.0, peach);
                    ui.text(2, name, b.x + b.w * 0.5, b.y + 24.0, 13.0, white, true);
                } else {
                    pill(ui, b, name, false, input);
                }
            }
            let body = journal_body(model.journal_tab);
            for (i, line) in body.iter().enumerate() {
                ui.text(1, line, panel.x + 34.0, panel.y + 100.0 + i as f32 * 22.0, 14.0, ink, false);
            }
            pill(ui, journal_close(fw, fh), "Close", true, input);
        }
        Screen::Backpack => crate::inventory::draw_pack(ui, model, input),
        Screen::Kiln => crate::inventory::draw_kiln(ui, model, input),
        Screen::Chest => crate::inventory::draw_chest(ui, model, input),
        Screen::Path => crate::inventory::draw_path(ui, model, input),
        Screen::Admin => draw_admin(ui, model, input, fw, fh, ink, muted, white, peach),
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
                let a = i as f32 / 7.0 * std::f32::consts::TAU + model.time * 1.4;
                let on = (i as f32) / 7.0 < model.load_frac;
                let mut col = colors[i % 4];
                if !on {
                    col[3] = 0.35;
                }
                ui.hexagon(cx + a.cos() * 46.0, cy + a.sin() * 46.0, 12.0, col);
            }
            let title = if model.tutorial { "The Lesson" } else { "New Sky" };
            ui.text(0, title, cx, fh * 0.58, 36.0, [0.18, 0.12, 0.28, 1.0], true);
            let bar_w = (fw * 0.36).max(220.0);
            let bar_x = (fw - bar_w) * 0.5;
            ui.rect(bar_x, fh * 0.64, bar_w, 16.0, [0.78, 0.74, 0.82, 1.0]);
            ui.rect(bar_x, fh * 0.64, bar_w * model.load_frac.clamp(0.0, 1.0), 16.0, [0.55, 0.42, 0.22, 1.0]);
            if let Some(err) = &model.load_err {
                ui.text(1, "This sky could not be built.", cx, fh * 0.72, 18.0, [0.70, 0.20, 0.24, 1.0], true);
                ui.text(1, err, cx, fh * 0.76, 15.0, [0.35, 0.30, 0.42, 1.0], true);
                ui.text(1, "Press Esc to go back to the title.", cx, fh * 0.82, 16.0, [0.18, 0.12, 0.28, 1.0], true);
            } else {
                let stage = LOAD_LINES[((model.time * 0.4) as usize) % LOAD_LINES.len()];
                let pct = (model.load_frac * 100.0).clamp(0.0, 100.0) as i32;
                ui.text(1, &format!("{stage}...  {pct}%"), cx, fh * 0.72, 18.0, [0.35, 0.30, 0.42, 1.0], true);
            }
        }
        Screen::Play => {
            draw_void_veil(ui, model, fw, fh);
            reticle(ui, fw * 0.5, fh * 0.5);
            if model.mine_prog > 0.0 {
                mining_ring(ui, fw * 0.5, fh * 0.5, model.mine_prog);
            }
            if !model.hide_hud {
                let tide_name = tide::atmosphere(model.time).name;
                let size = 50.0;
                let gap = 6.0;
                let total = 9.0 * size + 8.0 * gap;
                let hx = fw * 0.5 - total * 0.5;
                let hy = from_bottom(fh, 14.0, size);
                ui.rect(hx - 8.0, hy - 8.0, total + 16.0, size + 16.0, [0.2, 0.15, 0.3, 0.30]);
                for k in 0..9 {
                    let x = hx + k as f32 * (size + gap);
                    let sel = k == model.selected;
                    let y = hy - if sel { 4.0 } else { 0.0 };
                    ui.round_rect(x, y, size, size, 6.0, [1.0, 1.0, 1.0, if sel { 0.92 } else { 0.55 }]);
                    if sel {
                        ui.border(x, y, size, size, 2.0, peach);
                    }
                    if let Some(slot) = model.hotbar.get(k) {
                        if slot.count > 0 && slot.id != 0 {
                            let icon = size - 12.0;
                            let scale = if sel { 1.06 } else { 1.0 };
                            let s = icon * scale;
                            draw_item(ui, x + (size - s) * 0.5, y + 4.0 - (s - icon) * 0.5, s, slot.id, slot.count);
                        }
                    }
                    ui.text(1, &format!("{}", k + 1), x + 6.0, y + 16.0, 10.0, [0.3, 0.25, 0.4, 0.7], false);
                    let hover = Button { x, y, w: size, h: size }.hit(input.cursor[0], input.cursor[1]);
                    if hover {
                        if let Some(slot) = model.hotbar.get(k).filter(|s| s.count > 0 && s.id != 0) {
                            draw_role_tip(ui, input, slot);
                        }
                    }
                }
                if let Some(slot) = model.hotbar.get(model.selected).filter(|s| s.count > 0) {
                    let fade = (model.hotbar_label / 0.55).clamp(0.0, 1.0);
                    if fade > 0.02 {
                        let lab = if model.dev {
                            format!("{}  ·  endless", slot.label)
                        } else {
                            slot.label.clone()
                        };
                        ui.text(2, &lab, fw * 0.5, hy - 18.0, 14.0, [white[0], white[1], white[2], fade], true);
                    }
                }
                let by = from_bottom(fh, 14.0 + size + 46.0, 0.0);
                if model.dev {
                    draw_dev_overlay(ui, model, fw, by - 4.0);
                } else {
                    for k in 0..10 {
                        let x = hx + k as f32 * 20.0 + 8.0;
                        let v = ((model.health - k as f32 * 2.0) / 2.0).clamp(0.0, 1.0);
                        ui.hexagon(x, by, 8.0, [0.3, 0.2, 0.3, 0.45]);
                        if v > 0.0 {
                            ui.hexagon(x, by, 7.0 * (0.55 + 0.45 * v), [1.0, 0.42, 0.52, 1.0]);
                        }
                    }
                    for k in 0..10 {
                        let x = hx + total - k as f32 * 20.0 - 8.0;
                        let v = ((model.food - k as f32 * 2.0) / 2.0).clamp(0.0, 1.0);
                        ui.circle(x, by, 7.5, [0.3, 0.2, 0.3, 0.45]);
                        if v > 0.0 {
                            ui.circle(x, by, 6.5 * (0.55 + 0.45 * v), [1.0, 0.76, 0.40, 1.0]);
                        }
                    }
                }
                draw_tide_dial(ui, model, tide_name);
                if !model.tutorial {
                    draw_wayfinder(ui, model, fw);
                }
                if model.time < 40.0 && !model.show_debug {
                    let hint = "Hold left click: mine   ·   Right click: place / use   ·   E backpack   ·   J journal   ·   V / F5 camera";
                    let hy = from_bottom(fh, 156.0, 0.0);
                    let hw = ui.fonts.width(1, hint, 11.0) + 16.0;
                    ui.round_rect(8.0, hy - 16.0, hw, 22.0, 8.0, [0.12, 0.08, 0.18, 0.55]);
                    ui.text(1, hint, 16.0, hy, 11.0, [1.0, 1.0, 1.0, 0.92], false);
                }
                if model.toast_left > 0.0 && !model.toast_title.is_empty() {
                    let a = (model.toast_left / 0.6).clamp(0.0, 1.0);
                    let (tw, th) = toast_pill_size(ui, &model.toast_title, &model.toast_sub);
                    let tx = fw * 0.5 - tw * 0.5;
                    let ty = 78.0;
                    ui.round_rect(tx, ty, tw, th, 12.0, [0.99, 0.97, 0.94, 0.92 * a]);
                    ui.text(2, &model.toast_title, fw * 0.5, ty + 22.0, 16.0, [0.24, 0.22, 0.34, a], true);
                    if !model.toast_sub.is_empty() {
                        ui.text(1, &model.toast_sub, fw * 0.5, ty + 40.0, 12.0, [0.50, 0.47, 0.60, a], true);
                    }
                }
                if !model.look_hint.is_empty() {
                    ui.text(2, &model.look_hint, fw * 0.5, fh * 0.5 - 64.0, 13.0, [1.0, 0.92, 0.8, 1.0], true);
                }
                if let Some(biting) = model.biting {
                    ui.text(2, if biting { "A bite!  Right-click to reel" } else { "Waiting…  the bobber will dip" }, fw * 0.5, fh * 0.5 - 48.0, 14.0, white, true);
                }
                if let Some(line) = model.talk.as_deref() {
                    let tw = ui.fonts.width(2, line, 14.0).min(fw - 80.0) + 28.0;
                    let tx = fw * 0.5 - tw * 0.5;
                    let ty = fh * 0.5 - 110.0;
                    ui.round_rect(tx, ty, tw, 32.0, 10.0, [0.99, 0.97, 0.94, 0.92]);
                    ui.text(2, line, fw * 0.5, ty + 22.0, 14.0, ink, true);
                }
            }
            if let Some(cmd) = &model.command {
                ui.text(1, &format!("/{cmd}"), 32.0, fh - 80.0, 16.0, ink, false);
            }
        }
    }
    if model.show_debug {
        draw_debug(ui, model);
    }
}

fn hit(model: &UiModel, mx: f32, my: f32, fw: f32, fh: f32) -> Vec<UiAction> {
    let mut out = Vec::new();
    match model.screen {
        Screen::Title => {
            let buttons = title_buttons(fw, fh);
            if buttons[0].hit(mx, my) {
                out.push(UiAction::OpenSkies);
            } else if buttons[1].hit(mx, my) {
                out.push(UiAction::BeginTutorial);
            } else if buttons[2].hit(mx, my) {
                out.push(UiAction::OpenSettings);
            } else if buttons[3].hit(mx, my) {
                out.push(UiAction::OpenJournal { tab: 0 });
            } else if buttons[4].hit(mx, my) {
                out.push(UiAction::Quit);
            }
        }
        Screen::Skies => {
            if model.modal != 0 {
                out.extend(hit_sky_modal(mx, my, fw, fh, model.modal));
                return out;
            }
            let chrome = skies_chrome(fw, fh);
            let start = model.sky_scroll.max(0) as usize;
            let mut hit_sky = None;
            for (i, b) in chrome.rows.iter().enumerate() {
                if b.hit(mx, my) && start + i < model.listed.len() {
                    hit_sky = Some(start + i);
                }
            }
            if let Some(index) = hit_sky {
                out.push(UiAction::SelectSky(index));
            } else if chrome.actions[0].hit(mx, my) {
                out.push(UiAction::LoadSelected);
            } else if chrome.actions[1].hit(mx, my) {
                out.push(UiAction::OpenNewSky);
            } else if chrome.actions[2].hit(mx, my) {
                out.push(UiAction::OpenRename);
            } else if chrome.actions[3].hit(mx, my) {
                out.push(UiAction::OpenLetGo);
            } else if chrome.actions[4].hit(mx, my) {
                out.push(UiAction::ShowTitle);
            }
        }
        Screen::NewSky => {
            let (panel, dream, back) = newsky_chrome(fw, fh);
            let (name_b, seed_b, roll) = newsky_name_seed_roll(panel);
            let reset = Button { x: panel.x + panel.w - 148.0, y: panel.y + 18.0, w: 120.0, h: 32.0 };
            let mode_x = roll.x + roll.w + 16.0;
            if name_b.hit(mx, my) {
                out.push(UiAction::FocusName);
            } else if seed_b.hit(mx, my) {
                out.push(UiAction::FocusSeed);
            } else if roll.hit(mx, my) {
                out.push(UiAction::RollSeed);
            } else if reset.hit(mx, my) {
                out.push(UiAction::ResetShape);
            } else if (Button { x: mode_x, y: name_b.y, w: 104.0, h: 36.0 }).hit(mx, my) {
                out.push(UiAction::SetDreamer(false));
            } else if (Button { x: mode_x + 110.0, y: name_b.y, w: 104.0, h: 36.0 }).hit(mx, my) {
                out.push(UiAction::SetDreamer(true));
            } else if dream.hit(mx, my) {
                out.push(UiAction::Dream);
            } else if back.hit(mx, my) {
                out.push(UiAction::ShowSkies);
            } else if let Some(i) = world_sliders(panel).iter().position(|b| b.hit(mx, my)) {
                if let Some(value) = world_slider_value(fw, fh, mx, i) {
                    out.push(UiAction::GrabSlider(i));
                    out.push(UiAction::SliderSet(i, value));
                }
            }
        }
        Screen::Settings => {
            let (panel, done) = settings_chrome(fw, fh);
            if done.hit(mx, my) {
                out.push(UiAction::CloseMenu);
            } else {
                for (i, row) in settings_controls(panel).iter().enumerate() {
                    if row.hit(mx, my) {
                        if pref_toggle(i) {
                            out.push(UiAction::PrefToggle(i as u8));
                        } else if let Some(value) = pref_value_at(*row, mx, i) {
                            out.push(UiAction::GrabPref(i as u8));
                            out.push(UiAction::PrefSet(i as u8, value));
                        }
                        break;
                    }
                }
            }
        }
        Screen::Pause => {
            let b = rest_buttons(fw, fh);
            if b[0].hit(mx, my) {
                out.push(UiAction::Resume);
            } else if b[1].hit(mx, my) {
                out.push(UiAction::OpenJournal { tab: 0 });
            } else if b[2].hit(mx, my) {
                out.push(UiAction::OpenPath);
            } else if b[3].hit(mx, my) {
                out.push(UiAction::OpenSettings);
            } else if b[4].hit(mx, my) {
                out.push(UiAction::SaveAndLeave);
            }
        }
        Screen::Journal => {
            for (i, b) in journal_tabs(fw, fh).into_iter().enumerate() {
                if b.hit(mx, my) {
                    out.push(UiAction::SetTab(i));
                    return out;
                }
            }
            if journal_close(fw, fh).hit(mx, my) {
                out.push(UiAction::CloseMenu);
            }
        }
        Screen::Backpack | Screen::Kiln | Screen::Chest | Screen::Path => {}
        Screen::Admin => out.extend(hit_admin(model, mx, my, fw, fh)),
        _ => {}
    }
    out
}

pub fn from_bottom(fh: f32, bottom: f32, h: f32) -> f32 {
    fh - bottom - h
}

fn world_sliders(panel: Button) -> [Button; 12] {
    std::array::from_fn(|i| {
        let col = i % 2;
        let row = i / 2;
        Button {
            x: panel.x + 28.0 + col as f32 * (panel.w * 0.48),
            y: panel.y + 176.0 + row as f32 * 42.0,
            w: panel.w * 0.44,
            h: 34.0,
        }
    })
}

fn world_slider_value(fw: f32, fh: f32, mx: f32, index: usize) -> Option<i32> {
    let (panel, _, _) = newsky_chrome(fw, fh);
    let b = world_sliders(panel).get(index % 12).copied()?;
    let tx0 = b.x + b.w * 0.42;
    let tx1 = b.x + b.w - 46.0;
    let t = ((mx - tx0) / (tx1 - tx0).max(1.0)).clamp(0.0, 1.0);
    Some((t * 100.0).round() as i32)
}

fn text_field(ui: &mut Writer, b: Button, value: &str, placeholder: &str, focused: bool, time: f32) {
    ui.round_rect(b.x, b.y, b.w, b.h, 8.0, [1.0, 1.0, 1.0, 1.0]);
    if focused {
        ui.round_rect(b.x - 2.0, b.y - 2.0, b.w + 4.0, b.h + 4.0, 10.0, [0.98, 0.62, 0.52, 1.0]);
        ui.round_rect(b.x, b.y, b.w, b.h, 8.0, [1.0, 1.0, 1.0, 1.0]);
    }
    let shown_full = if value.is_empty() { placeholder } else { value };
    let col = if value.is_empty() { [0.62, 0.60, 0.70, 1.0] } else { [0.24, 0.22, 0.34, 1.0] };
    let max_w = (b.w - 20.0).max(8.0);
    let shown = fit_field_text(ui, shown_full, max_w);
    ui.text(1, shown, b.x + 10.0, b.y + 24.0, 15.0, col, false);
    if focused && !value.is_empty() && (time * 2.0) as i32 % 2 == 0 {
        let tw = ui.fonts.width(1, shown, 15.0);
        ui.rect(b.x + 12.0 + tw, b.y + 8.0, 2.0, b.h - 16.0, [0.98, 0.62, 0.52, 1.0]);
    }
}

/// Keep the tail of a long field value visible so rolled seeds and typed names stay readable.
fn fit_field_text<'a>(ui: &mut Writer, text: &'a str, max_w: f32) -> &'a str {
    if ui.fonts.width(1, text, 15.0) <= max_w {
        return text;
    }
    let mut start = 0;
    while start < text.len() {
        let rest = &text[start..];
        if ui.fonts.width(1, rest, 15.0) <= max_w {
            return rest;
        }
        start += text[start..].chars().next().map(|c| c.len_utf8()).unwrap_or(1);
    }
    ""
}

fn draw_sky_modal(ui: &mut Writer, model: &UiModel, input: &UiInput, fw: f32, fh: f32, ink: [f32; 4], muted: [f32; 4], _white: [f32; 4]) {
    ui.rect(0.0, 0.0, fw, fh, [0.16, 0.12, 0.24, 0.35]);
    let pw = 500.0;
    let ph = 210.0;
    let panel = Button { x: (fw - pw) * 0.5, y: (fh - ph) * 0.5, w: pw, h: ph };
    paper_panel(ui, panel);
    let bw = (pw - 72.0) / 2.0;
    let left = Button { x: panel.x + 30.0, y: panel.y + ph - 66.0, w: bw, h: 40.0 };
    let right = Button { x: left.x + bw + 12.0, y: left.y, w: bw, h: 40.0 };
    if model.modal == 1 {
        ui.text(0, "Rename Sky", panel.x + pw * 0.5, panel.y + 44.0, 22.0, ink, true);
        text_field(ui, Button { x: panel.x + 30.0, y: panel.y + 70.0, w: pw - 60.0, h: 40.0 }, &model.rename_text, "", true, model.time);
        pill(ui, left, "Save", true, input);
        pill(ui, right, "Cancel", false, input);
    } else {
        ui.text(0, "Let this sky go?", panel.x + pw * 0.5, panel.y + 48.0, 20.0, ink, true);
        ui.text(1, "This sky and everything you shaped in it will drift away for good.", panel.x + pw * 0.5, panel.y + 84.0, 12.0, muted, true);
        pill(ui, left, "Let it go", true, input);
        pill(ui, right, "Keep it", false, input);
    }
}

fn hit_sky_modal(mx: f32, my: f32, fw: f32, fh: f32, modal: u8) -> Vec<UiAction> {
    let pw = 500.0;
    let ph = 210.0;
    let panel = Button { x: (fw - pw) * 0.5, y: (fh - ph) * 0.5, w: pw, h: ph };
    let bw = (pw - 72.0) / 2.0;
    let left = Button { x: panel.x + 30.0, y: panel.y + ph - 66.0, w: bw, h: 40.0 };
    let right = Button { x: left.x + bw + 12.0, y: left.y, w: bw, h: 40.0 };
    let mut out = Vec::new();
    if left.hit(mx, my) {
        out.push(if modal == 1 { UiAction::CommitRename } else { UiAction::ConfirmLetGo });
    } else if right.hit(mx, my) {
        out.push(UiAction::CancelModal);
    }
    out
}

pub fn ui_scale(_fw: f32, _fh: f32) -> f32 {
    // `present` already sizes the layout viewport with `interface_scale`.
    1.0
}

pub fn title_buttons(fw: f32, fh: f32) -> [Button; 5] {
    let s = ui_scale(fw, fh);
    let bw = 268.0 * s;
    let bh = 44.0 * s;
    let gap = 54.0 * s;
    let x = (fw - bw) * 0.5;
    // Keep Leave above the tagline. The tagline sits ~20px up and its glyphs rise another ~16.
    // The tagline baseline sits 36px up; its glyphs rise about 16 and descend a little.
    let min_leave = 72.0 * s;
    let mut y0 = fh * 0.34;
    if y0 - 4.0 * gap < min_leave {
        y0 = min_leave + 4.0 * gap;
    }
    std::array::from_fn(|i| {
        let bottom = y0 - i as f32 * gap;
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

/// Name, seed, and Roll sit on one row. The seed field is wide enough for `word-word-NNNN`.
fn newsky_name_seed_roll(panel: Button) -> (Button, Button, Button) {
    let name_b = Button { x: panel.x + 28.0, y: panel.y + 96.0, w: panel.w * 0.24, h: 36.0 };
    let seed_b = Button { x: name_b.x + name_b.w + 12.0, y: name_b.y, w: panel.w * 0.30, h: 36.0 };
    let roll = Button { x: seed_b.x + seed_b.w + 8.0, y: name_b.y, w: 72.0, h: 36.0 };
    (name_b, seed_b, roll)
}

fn settings_chrome(fw: f32, fh: f32) -> (Button, Button) {
    let pw = (860.0_f32).min(fw - 30.0);
    let ph = (640.0_f32).min(fh - 24.0);
    let px = (fw - pw) * 0.5;
    let py = (fh - ph) * 0.5;
    let done = Button { x: fw * 0.5 - 110.0, y: from_bottom(fh, py + 22.0, 40.0), w: 220.0, h: 40.0 };
    (Button { x: px, y: from_bottom(fh, py, ph), w: pw, h: ph }, done)
}

pub(crate) fn pill(ui: &mut Writer, b: Button, label: &str, primary: bool, input: &UiInput) {
    let hover = b.hit(input.cursor[0], input.cursor[1]);
    let pressed = hover && input.left_down;
    let lift = if hover && !pressed { -2.0 } else { 0.0 };
    let radius = b.h * 0.5;
    let fill = if primary {
        if hover { [1.0, 0.72, 0.60, 1.0] } else { [0.98, 0.62, 0.52, 1.0] }
    } else if hover {
        [1.0, 1.0, 1.0, 0.98]
    } else {
        [0.99, 0.97, 0.95, 0.96]
    };
    let ink = if primary { [1.0, 1.0, 1.0, 1.0] } else { [0.24, 0.22, 0.34, 1.0] };
    ui.round_rect(b.x, b.y + 3.0, b.w, b.h, radius, [0.30, 0.24, 0.40, 0.18]);
    if hover && !primary {
        ui.round_rect(b.x - 2.0, b.y + lift - 2.0, b.w + 4.0, b.h + 4.0, radius + 2.0, [0.98, 0.62, 0.52, 1.0]);
    }
    ui.round_rect(b.x, b.y + lift, b.w, b.h, radius, fill);
    ui.text(2, label, b.x + b.w * 0.5, b.y + lift + b.h * 0.68, 14.0, ink, true);
}

pub(crate) fn draw_item(ui: &mut Writer, x: f32, y: f32, size: f32, id: u16, count: i32) {
    use tidewake_core::craft;
    use tidewake_core::materials;
    let col = if (id as usize) < materials::N {
        let m = &materials::MATS[id as usize];
        [m.top[0], m.top[1], m.top[2], 1.0]
    } else {
        let pal = [
            [0.95, 0.55, 0.35, 1.0],
            [0.45, 0.72, 0.95, 1.0],
            [0.55, 0.78, 0.42, 1.0],
            [0.95, 0.82, 0.40, 1.0],
            [0.86, 0.55, 0.86, 1.0],
            [0.70, 0.55, 0.38, 1.0],
        ];
        pal[(id as usize) % pal.len()]
    };
    let cx = x + size * 0.5;
    let cy = y + size * 0.42;
    ui.round_rect(x + 1.5, y + 2.5, size - 1.0, size - 1.0, 5.0, [0.16, 0.10, 0.12, 0.28]);
    ui.border(x, y, size, size, 1.0, [0.28, 0.18, 0.14, 0.55]);
    if id > 0 && ((id as usize) < materials::N || (craft::ITEM_LO..=craft::item_hi()).contains(&id)) {
        ui.spots.push(IconSpot { id: id as u32, x, y, w: size, h: size });
    } else if craft::food_of(id) > 0 {
        ui.circle(cx, cy, size * 0.32, col);
        ui.circle(cx - size * 0.08, cy - size * 0.08, size * 0.08, [1.0, 1.0, 1.0, 0.45]);
    } else if (274..=294).contains(&id) || id == 311 || id == 294 {
        ui.line(x + size * 0.28, y + size * 0.72, x + size * 0.72, y + size * 0.26, (size * 0.12).max(2.0), [0.62, 0.42, 0.26, 1.0]);
        ui.hexagon(x + size * 0.70, y + size * 0.28, size * 0.18, col);
    } else {
        ui.hexagon(cx, cy, size * 0.34, [0.15, 0.10, 0.2, 0.35]);
        ui.hexagon(cx, cy, size * 0.28, col);
    }
    if count > 1 {
        let label = format!("{count}");
        let tw = ui.fonts.width(2, &label, 11.0);
        let bx = x + size - tw - 5.0;
        let by = y + size - 14.0;
        ui.rect_front(bx, by, tw + 6.0, 13.0, [0.12, 0.08, 0.14, 0.72]);
        ui.text_front(2, &label, bx + 3.0, by + 11.0, 11.0, [1.0, 1.0, 1.0, 1.0], false);
    }
}

pub(crate) fn role_tag(id: u16) -> String {
    use tidewake_core::craft;
    use tidewake_core::materials::{self, id as bid};
    let food = craft::food_of(id);
    if food > 0 {
        return format!("Food · +{food} hunger");
    }
    if let Some(fuel) = craft::fuel_of(id) {
        let smelts = (fuel / craft::SMELT_TIME).round().max(1.0) as i32;
        return format!("Fuel · smelts {smelts}");
    }
    if (id as usize) < materials::N {
        let m = materials::get(id as u8);
        if id as u8 == bid::UPDRAFT_BEACON {
            return "Traversal · lifts 96 layers".into();
        }
        if m.emit >= 0.45
            || matches!(
                id as u8,
                bid::LANTERN | bid::GLOWSTICK | bid::LUMEN_LAMP | bid::EMBER_LAMP | bid::AETHER_LAMP | bid::VERDIGRIS_LAMP | bid::CRYSTAL | bid::LUMEN_SHARD
            )
        {
            return "Light · wards Gloomlings".into();
        }
        if m.kind == materials::KIND_WATER {
            return "Water · swim and fill".into();
        }
        return "Block · place".into();
    }
    match craft::kind_of(id).as_str() {
        "tool" | "hoe" => "Tool · work the land".into(),
        "rod" => "Tool · fish".into(),
        "seed" => "Seed · plant".into(),
        "pail" => "Pail · carry water".into(),
        _ if craft::name_of(id).to_ascii_lowercase().ends_with("dye") => "Dye · tint a block".into(),
        _ => "Item · craft".into(),
    }
}

pub(crate) fn draw_role_tip(ui: &mut Writer, input: &UiInput, slot: &UiSlot) {
    let extra = if slot.max_uses > 0 { format!("  ({}/{} uses left)", slot.uses.max(0), slot.max_uses) } else { String::new() };
    let tag = role_tag(slot.id);
    let line1 = format!("{}{extra}", slot.label);
    let tw = ui.fonts.width(2, &line1, 12.0).max(ui.fonts.width(1, &tag, 11.0)) + 16.0;
    let tx = input.cursor[0] + 14.0;
    let ty = (input.cursor[1] - 42.0).max(8.0);
    // Front layer sits above item icons, so F7 admin slots cannot cover the tip.
    ui.round_rect_front(tx, ty, tw, 38.0, 6.0, [0.24, 0.20, 0.34, 0.95]);
    ui.text_front(2, &line1, tx + 8.0, ty + 16.0, 12.0, [1.0, 1.0, 1.0, 1.0], false);
    ui.text_front(1, &tag, tx + 8.0, ty + 32.0, 11.0, [0.92, 0.86, 0.78, 1.0], false);
}

/// Toast pill size with generous horizontal padding so the leading glyph never clips.
pub(crate) fn toast_pill_size(ui: &mut Writer, title: &str, sub: &str) -> (f32, f32) {
    let title_w = ui.fonts.width(2, title, 16.0);
    let sub_w = if sub.is_empty() { 0.0 } else { ui.fonts.width(1, sub, 12.0) };
    let ink = ui.fonts.ink_left(2, title, 16.0).min(0.0).abs();
    let tw = title_w.max(sub_w) + 56.0 + ink * 2.0;
    let th = if sub.is_empty() { 36.0 } else { 54.0 };
    (tw, th)
}

fn draw_void_veil(ui: &mut Writer, model: &UiModel, fw: f32, fh: f32) {
    let a = tidewake_core::rescue::veil_alpha(model.void_rescue_veil);
    if a <= 0.01 {
        return;
    }
    let dusk = tide::dusk_amount(tide::phase_of(model.time));
    let mist = if dusk < 0.5 {
        [0.98, 0.90, 0.78, 0.18 + 0.52 * a]
    } else {
        [0.62, 0.48, 0.78, 0.20 + 0.50 * a]
    };
    ui.rect(0.0, 0.0, fw, fh, mist);
    let cx = fw * 0.5;
    let cy = fh * 0.52;
    let reach = fw.max(fh) * 0.62;
    for i in 0..14 {
        let ang = i as f32 * std::f32::consts::TAU / 14.0 + model.time * 0.35;
        let inner = 28.0 + 18.0 * a;
        let outer = inner + reach * (0.35 + 0.45 * a);
        let x0 = cx + ang.cos() * inner;
        let y0 = cy + ang.sin() * inner * 0.72;
        let x1 = cx + ang.cos() * outer;
        let y1 = cy + ang.sin() * outer * 0.72 - 36.0 * a;
        let streak = if dusk < 0.5 {
            [1.0, 0.96, 0.88, 0.10 + 0.28 * a]
        } else {
            [0.86, 0.78, 1.0, 0.10 + 0.26 * a]
        };
        ui.line(x0, y0, x1, y1, 2.0 + 3.0 * a, streak);
    }
    let part = (1.0 - a).clamp(0.0, 1.0);
    if part > 0.02 && a < 0.98 {
        ui.circle(cx, cy, 40.0 + 220.0 * part, [mist[0], mist[1], mist[2], 0.10 * a]);
    }
}

fn draw_tide_dial(ui: &mut Writer, model: &UiModel, tide_name: &str) {
    let dx = 44.0;
    let dy = 44.0;
    let phase = tide::phase_of(model.time);
    let dusk = tide::dusk_amount(phase);
    ui.circle(dx, dy, 26.0, [0.2, 0.15, 0.3, 0.30]);
    ui.circle(dx, dy, 22.0, if dusk < 0.5 { [0.98, 0.88, 0.62, 1.0] } else { [0.62, 0.58, 0.92, 1.0] });
    let a = phase * std::f32::consts::TAU + std::f32::consts::FRAC_PI_2;
    ui.circle(dx + a.cos() * 15.0, dy + a.sin() * 15.0, 4.5, [1.0, 1.0, 1.0, 1.0]);
    ui.text(2, tide_name, dx + 36.0, dy + 4.0, 14.0, [1.0, 1.0, 1.0, 1.0], false);
    let word = if model.spires == 1 { "spire" } else { "spires" };
    ui.text(1, &format!("glimmer {}   ·   {} {word} awake", model.glimmer, model.spires), dx + 36.0, dy + 22.0, 12.0, [1.0, 1.0, 1.0, 0.88], false);
    if !model.gifts.is_empty() {
        ui.text(1, &model.gifts, dx - 8.0, dy + 48.0, 12.0, [1.0, 0.95, 0.85, 0.92], false);
    }
}

fn draw_wayfinder(ui: &mut Writer, model: &UiModel, fw: f32) {
    let ww = 380.0;
    let wh = 26.0;
    let wx = fw * 0.5 - ww * 0.5;
    let wy = 12.0;
    ui.round_rect(wx, wy, ww, wh, wh * 0.5, [0.2, 0.15, 0.3, 0.38]);
    for k in -6..=6 {
        let tx = fw * 0.5 + k as f32 * ww / 14.0;
        let h = if k == 0 { 12.0 } else { 8.0 };
        ui.rect(tx - 0.7, wy + 9.0, 1.4, h, [1.0, 1.0, 1.0, if k == 0 { 0.85 } else { 0.35 }]);
    }
    let mut nearest: Option<&Bearing> = None;
    for mark in &model.bearings {
        let t = (mark.rel / 90.0).clamp(-1.0, 1.0);
        let gx = fw * 0.5 + t * (ww * 0.5 - 14.0);
        let gy = wy + wh * 0.5;
        let col = match mark.kind {
            1 => [0.85, 0.78, 1.0, 1.0],
            2 => [1.0, 0.84, 0.45, 1.0],
            _ => [0.72, 0.66, 0.95, 1.0],
        };
        let pulse = if mark.kind == 0 { 1.0 + 0.12 * (model.time * 3.0).sin() } else { 1.0 };
        ui.hexagon(gx, gy, 8.0 * pulse, col);
        if mark.rel.abs() > 90.0 {
            let chev = if mark.rel < 0.0 { "<" } else { ">" };
            let ox = if mark.rel < 0.0 { -14.0 } else { 14.0 };
            ui.text(2, chev, gx + ox, gy + 5.0, 14.0, [1.0, 1.0, 1.0, 0.95], true);
        }
        if mark.kind == 0 && nearest.map(|n| mark.meters < n.meters).unwrap_or(true) {
            nearest = Some(mark);
        }
    }
    let caption = if let Some(mark) = nearest {
        format!("sleeping spire  ·  {:.0} m", mark.meters)
    } else if model.bearings.iter().any(|b| b.kind == 1) {
        "no sleeping spire nearby: wander on".to_string()
    } else {
        "sleeping spires wait past the next island".to_string()
    };
    ui.text(1, &caption, fw * 0.5, wy + wh + 16.0, 12.0, [1.0, 1.0, 1.0, 0.9], true);
}

fn mining_ring(ui: &mut Writer, cx: f32, cy: f32, prog: f32) {
    let f = prog.clamp(0.0, 1.0);
    let n = 18;
    for k in 0..n {
        let a = std::f32::consts::FRAC_PI_2 - (k as f32) / (n as f32) * std::f32::consts::TAU;
        let on = (k as f32) / (n as f32) < f;
        let col = if on { [1.0, 1.0, 1.0, 0.95] } else { [1.0, 1.0, 1.0, 0.25] };
        ui.circle(cx + a.cos() * 16.0, cy + a.sin() * 16.0, 2.2, col);
    }
}

fn reticle(ui: &mut Writer, cx: f32, cy: f32) {
    let r = 7.0;
    let mut pts = [(0.0, 0.0); 6];
    for i in 0..6 {
        let a = i as f32 * std::f32::consts::FRAC_PI_3 - std::f32::consts::FRAC_PI_6;
        pts[i] = (cx + a.cos() * r, cy + a.sin() * r);
    }
    let col = [1.0, 1.0, 1.0, 0.85];
    for i in 0..6 {
        let (x0, y0) = pts[i];
        let (x1, y1) = pts[(i + 1) % 6];
        ui.line(x0, y0, x1, y1, 1.6, col);
    }
    ui.circle(cx, cy, 1.5, [1.0, 1.0, 1.0, 0.95]);
}

fn paper_panel(ui: &mut Writer, b: Button) {
    ui.round_rect(b.x, b.y + 6.0, b.w, b.h, 12.0, [0.15, 0.10, 0.25, 0.18]);
    ui.round_rect(b.x, b.y, b.w, b.h, 12.0, [0.99, 0.97, 0.94, 0.96]);
}

fn journal_body(tab: usize) -> Vec<String> {
    match tab {
        1 => vec![
            "Press E for the backpack. The 2x2 grid is on the left, the recipe book on the right.".into(),
            "Shift-click moves a stack. Right-click splits a stack or places one.".into(),
            "Heartwood becomes Planks. Planks become Sticks and a Tinker Bench.".into(),
            "Right-click a placed bench for the 3x3 grid. Click a recipe to fill it.".into(),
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
            "1-9 / wheel — hotbar     E — backpack     J or Tab — journal".into(),
            "Q — drop     P — the Path     T — tidecall once learned".into(),
            "F1 hide HUD    F3 details    F4 dev mode    F5 camera".into(),
            "F4 on:  F fly    N noclip    [ ] fly speed    F7 admin panel".into(),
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

fn journal_panel(fw: f32, fh: f32) -> Button {
    let w = (920.0_f32).min(fw - 30.0);
    let h = (600.0_f32).min(fh - 30.0);
    Button { x: (fw - w) * 0.5, y: from_bottom(fh, (fh - h) * 0.5, h), w, h }
}

fn journal_tabs(fw: f32, fh: f32) -> [Button; 5] {
    let panel = journal_panel(fw, fh);
    std::array::from_fn(|i| {
        let tw = 104.0;
        Button {
            x: panel.x + panel.w - 30.0 - (5 - i) as f32 * (tw + 8.0),
            y: panel.y + 22.0,
            w: tw,
            h: 36.0,
        }
    })
}

fn journal_close(fw: f32, fh: f32) -> Button {
    let panel = journal_panel(fw, fh);
    Button { x: panel.x + panel.w - 170.0, y: panel.y + panel.h - 60.0, w: 140.0, h: 38.0 }
}

fn settings_controls(panel: Button) -> [Button; 17] {
    let cw = (panel.w - 78.0) / 2.0;
    let rh = 32.0;
    let gap = 6.0;
    std::array::from_fn(|i| {
        let col = i % 2;
        let row = i / 2;
        Button {
            x: panel.x + 26.0 + col as f32 * (cw + 26.0),
            y: panel.y + 62.0 + row as f32 * (rh + gap),
            w: cw,
            h: rh,
        }
    })
}

fn pref_toggle(i: usize) -> bool {
    matches!(i, 3 | 8 | 9 | 10 | 11 | 12 | 13 | 14 | 16)
}

fn pref_name(i: usize) -> &'static str {
    [
        "Detail distance", "Far distance", "Look speed", "Invert look", "Music", "Sounds", "Interface size", "Frame limit",
        "Fullscreen", "VSync", "Cloud sea", "Gentle head bob", "Floating motes", "Friendly creatures", "Gloomlings at dusk", "Field of view",
        "Shadows",
    ][i]
}

fn pref_on(p: &PlayPrefs, i: usize) -> bool {
    match i {
        3 => p.invert_y,
        8 => p.fullscreen,
        9 => p.vsync,
        10 => p.clouds,
        11 => p.head_bob,
        12 => p.motes,
        13 => p.creatures,
        14 => p.dusk_critters,
        16 => p.shadows,
        _ => false,
    }
}

fn pref_range(i: usize) -> (i32, i32) {
    match i {
        0 => (3, 45),
        1 => (3, 45),
        2 => (20, 300),
        4 | 5 => (0, 100),
        6 => (0, 4),
        7 => (0, 5),
        15 => (50, 110),
        _ => (0, 1),
    }
}

fn pref_slider(p: &PlayPrefs, i: usize) -> (i32, String) {
    match i {
        0 => (p.view_distance, format!("{} chunks", p.view_distance)),
        1 => (p.far_distance, if p.far_distance > p.view_distance { format!("{} chunks", p.far_distance) } else { "off".into() }),
        2 => (p.sensitivity, format!("{}%", p.sensitivity)),
        4 => (p.music, format!("{}%", p.music)),
        5 => (p.sounds, format!("{}%", p.sounds)),
        6 => (p.ui_scale, ["auto", "small", "medium", "large", "huge"][p.ui_scale.clamp(0, 4) as usize].into()),
        7 => {
            let choices = [30, 60, 90, 120, 144, 0];
            let idx = choices.iter().position(|v| *v == p.fps_limit).unwrap_or(1) as i32;
            let shown = if p.fps_limit == 0 { "none".into() } else { format!("{} fps", p.fps_limit) };
            (idx, shown)
        }
        15 => (p.fov, format!("{}°", p.fov)),
        _ => (0, String::new()),
    }
}

fn pref_value_at(row: Button, mx: f32, i: usize) -> Option<i32> {
    let (lo, hi) = pref_range(i);
    let tx0 = row.x + row.w * 0.46;
    let tx1 = row.x + row.w - 8.0;
    let t = ((mx - tx0) / (tx1 - tx0).max(1.0)).clamp(0.0, 1.0);
    Some(lo + (t * (hi - lo) as f32).round() as i32)
}

fn toggle_row(ui: &mut Writer, b: Button, label: &str, on: bool, hot: bool) {
    ui.round_rect(b.x, b.y, b.w, b.h, 8.0, if hot { [1.0, 1.0, 1.0, 0.98] } else { [1.0, 1.0, 1.0, 0.86] });
    ui.text(1, label, b.x + 10.0, b.y + 22.0, 13.0, [0.24, 0.22, 0.34, 1.0], false);
    let kw = 36.0;
    let kh = 18.0;
    let kx = b.x + b.w - kw - 8.0;
    let ky = b.y + (b.h - kh) * 0.5;
    ui.round_rect(kx, ky, kw, kh, kh * 0.5, if on { [0.98, 0.62, 0.52, 1.0] } else { [0.82, 0.80, 0.88, 1.0] });
    let knob = if on { kx + kw - kh * 0.5 } else { kx + kh * 0.5 };
    ui.circle(knob, ky + kh * 0.5, kh * 0.5 - 2.0, [1.0, 1.0, 1.0, 1.0]);
}

const DEV_CONTROLS: &str = "DEV MODE  ·  F fly  ·  N noclip  ·  [ ] speed  ·  F5 camera  ·  F7 admin panel";

const ADMIN_HELP: &[(&str, &str)] = &[
    ("/tp spawn  ·  /tp spire", "waking spot, or the nearest sleeping spire"),
    ("/tp x z  ·  /tp x y z", "go to a spot"),
    ("/speed n", "flying speed (default 13; /speed resets)"),
    ("/fly  ·  /noclip", "toggle flying / passing through walls"),
    ("/tide light|dusk", "set the tide"),
    ("/heal  ·  /feed", "full health / full food"),
    ("/give item [count]", "e.g. /give glass 64"),
    ("/help", "open this panel"),
];

fn draw_dev_overlay(ui: &mut Writer, model: &UiModel, fw: f32, by: f32) {
    ui.text(2, DEV_CONTROLS, fw * 0.5, by, 12.0, [1.0, 0.90, 0.60, 1.0], true);
    let mut flags = Vec::new();
    if model.drifting {
        flags.push(format!("flying {:.0}", model.fly_speed));
    } else {
        flags.push(format!("speed {:.0}", model.fly_speed));
    }
    if model.noclip {
        flags.push("noclip".into());
    }
    flags.push(format!("{:.0} fps", model.shown_fps));
    flags.push(format!("q {}  r {}  layer {}", model.cell[0], model.cell[1], model.cell[2]));
    flags.push(format!("chunk {} {}", model.chunk[0], model.chunk[1]));
    if !model.biome.is_empty() {
        flags.push(model.biome.clone());
    }
    ui.text(1, &flags.join("  ·  "), fw * 0.5, by + 18.0, 11.0, [1.0, 1.0, 1.0, 0.88], true);
}

fn draw_debug(ui: &mut Writer, model: &UiModel) {
    let [x, y, z] = model.eye;
    let gpu = if model.gpu_label.is_empty() { "GPU pending" } else { model.gpu_label.as_str() };
    let lines = [
        format!("{}   {:.0} fps   {:.2} ms", model.version, model.shown_fps, model.frame_ms),
        gpu.to_string(),
        format!("position  x {x:.2}   y {y:.2}   z {z:.2}"),
        format!("cell  q {}  r {}  layer {}   chunk {} {}", model.cell[0], model.cell[1], model.cell[2], model.chunk[0], model.chunk[1]),
        format!("realm  {}   fly {:.0}{}", model.biome, model.fly_speed, if model.dev { "   DEV" } else { "" }),
        format!("columns {}   sections {}   draws {}", model.loaded_columns, model.visible_sections, model.draw_calls),
        format!(
            "drain {:.2}  beacons {:.2}  remesh {:.2}  prepare {:.2}",
            model.phase_ms[0], model.phase_ms[1], model.phase_ms[2], model.phase_ms[3]
        ),
        format!(
            "opaque {:.2}  trans {:.2}  clouds {:.2}  ui {:.2}  present {:.2}",
            model.phase_ms[4], model.phase_ms[5], model.phase_ms[6], model.phase_ms[7], model.phase_ms[8]
        ),
    ];
    let mut top = 72.0;
    for ln in &lines {
        let tw = ui.fonts.width(1, ln, 12.0) + 16.0;
        ui.round_rect(10.0, top, tw, 20.0, 6.0, [0.15, 0.10, 0.25, 0.55]);
        ui.text(1, ln, 18.0, top + 15.0, 12.0, [1.0, 1.0, 1.0, 1.0], false);
        top += 24.0;
    }
}

fn admin_panel(fw: f32, fh: f32) -> Button {
    let w = 1100.0_f32.min(fw - 20.0);
    let h = 640.0_f32.min(fh - 20.0);
    Button { x: (fw - w) * 0.5, y: (fh - h) * 0.5, w, h }
}

fn admin_buttons(panel: Button) -> Vec<(Button, String, String)> {
    let labels = [
        ("fly", "Flying"),
        ("noclip", "Noclip"),
        ("speed-", "Speed -"),
        ("speed+", "Speed +"),
        ("tide-light", "Lighttide"),
        ("tide-dusk", "Dusktide"),
        ("weather", "Rain"),
        ("heal", "Heal + feed"),
        ("killmobs", "Clear creatures"),
        ("mobs", "Gloomlings"),
        ("spawn-woolhop", "Spawn woolhop"),
        ("spawn-pebblebeak", "Spawn pebblebeak"),
        ("spawn-mossback", "Spawn mossback"),
        ("spawn-gloomling", "Spawn gloomling"),
        ("tp-spire", "Go to spire"),
        ("pos", "Set pos1 / pos2"),
        ("undo", "Undo last fill"),
        ("clearinv", "Empty backpack"),
    ];
    let bw = 150.0;
    let bh = 32.0;
    let x0 = panel.x + 430.0;
    let y0 = panel.y + 78.0;
    labels
        .iter()
        .enumerate()
        .map(|(i, (cmd, label))| {
            let col = i % 2;
            let row = i / 2;
            let b = Button {
                x: x0 + col as f32 * (bw + 8.0),
                y: y0 + row as f32 * (bh + 8.0),
                w: bw,
                h: bh,
            };
            (b, (*cmd).into(), (*label).into())
        })
        .collect()
}

fn admin_close(panel: Button) -> Button {
    Button { x: panel.x + panel.w - 150.0, y: panel.y + panel.h - 50.0, w: 124.0, h: 34.0 }
}

fn admin_item_area(panel: Button) -> Button {
    Button { x: panel.x + 760.0, y: panel.y + 70.0, w: panel.w - 786.0, h: panel.h - 130.0 }
}

fn admin_item_at(panel: Button, scroll: i32, mx: f32, my: f32, n: usize) -> Option<usize> {
    let area = admin_item_area(panel);
    if !area.hit(mx, my) {
        return None;
    }
    let size = 36.0;
    let gap = 4.0;
    let cols = ((area.w + gap) / (size + gap)).floor().max(1.0) as usize;
    let col = ((mx - area.x) / (size + gap)).floor() as usize;
    let row = ((my - area.y) / (size + gap)).floor() as i32 + scroll;
    if col >= cols || row < 0 {
        return None;
    }
    let index = row as usize * cols + col;
    (index < n).then_some(index)
}

fn draw_admin(ui: &mut Writer, model: &UiModel, input: &UiInput, fw: f32, fh: f32, ink: [f32; 4], muted: [f32; 4], white: [f32; 4], peach: [f32; 4]) {
    ui.rect(0.0, 0.0, fw, fh, [0.20, 0.16, 0.32, 0.40]);
    let panel = admin_panel(fw, fh);
    paper_panel(ui, panel);
    ui.text(0, "Admin panel", panel.x + 26.0, panel.y + 40.0, 26.0, ink, false);
    ui.round_rect(panel.x + 230.0, panel.y + 18.0, 140.0, 30.0, 14.0, if model.dev { peach } else { [0.85, 0.82, 0.90, 1.0] });
    ui.text(2, if model.dev { "Dev mode ON" } else { "Dev mode OFF" }, panel.x + 300.0, panel.y + 38.0, 12.0, white, true);
    ui.text(1, "F4 toggles dev mode  ·  F7 closes this panel  ·  / types a command", panel.x + 384.0, panel.y + 38.0, 12.0, muted, false);
    ui.text(2, "Commands", panel.x + 26.0, panel.y + 78.0, 14.0, ink, false);
    for (i, (cmd, how)) in ADMIN_HELP.iter().enumerate() {
        let y = panel.y + 104.0 + i as f32 * 36.0;
        ui.text(2, cmd, panel.x + 26.0, y, 12.0, ink, false);
        ui.text(1, how, panel.x + 26.0, y + 16.0, 11.0, muted, false);
    }
    for (b, cmd, label) in admin_buttons(panel) {
        let shown = match cmd.as_str() {
            "fly" => format!("Flying: {}", if model.drifting { "on" } else { "off" }),
            "noclip" => format!("Noclip: {}", if model.noclip { "on" } else { "off" }),
            "speed-" | "speed+" => format!("{label} ({:.0})", model.fly_speed),
            "weather" => {
                if model.raining { "Clear skies".into() } else { "Rain".into() }
            }
            "mobs" => format!("Gloomlings: {}", if model.dusk_critters { "on" } else { "off" }),
            "pos" => {
                if model.pos_next_is_2 { "Set pos2".into() } else { "Set pos1".into() }
            }
            _ => label,
        };
        pill(ui, b, &shown, false, input);
    }
    let area = admin_item_area(panel);
    ui.round_rect(area.x - 8.0, area.y - 8.0, area.w + 16.0, area.h + 16.0, 12.0, [0.97, 0.95, 0.98, 1.0]);
    ui.text(2, "Every item  ·  click for a stack", area.x, panel.y + 58.0, 12.0, ink, false);
    let size = 36.0;
    let gap = 4.0;
    let cols = ((area.w + gap) / (size + gap)).floor().max(1.0) as usize;
    let rows = ((area.h + gap) / (size + gap)).floor().max(1.0) as i32;
    let start = model.admin_scroll.max(0) as usize * cols;
    for (i, (id, name)) in model.admin_items.iter().enumerate().skip(start) {
        let local = i - start;
        let col = local % cols;
        let row = local / cols;
        if row as i32 >= rows {
            break;
        }
        let x = area.x + col as f32 * (size + gap);
        let y = area.y + row as f32 * (size + gap);
        let hot = Button { x, y, w: size, h: size }.hit(input.cursor[0], input.cursor[1]);
        ui.round_rect(x, y, size, size, 6.0, if hot { [1.0, 0.97, 0.92, 1.0] } else { [0.93, 0.91, 0.96, 1.0] });
        draw_item(ui, x + 4.0, y + 4.0, size - 8.0, *id, 1);
        if hot {
            ui.text(1, name, area.x, area.y + area.h + 18.0, 12.0, ink, false);
            let slot = UiSlot::of(*id, name.clone(), 1);
            draw_role_tip(ui, input, &slot);
        }
    }
    pill(ui, admin_close(panel), "Close", true, input);
}

fn hit_admin(model: &UiModel, mx: f32, my: f32, fw: f32, fh: f32) -> Vec<UiAction> {
    let mut out = Vec::new();
    let panel = admin_panel(fw, fh);
    if admin_close(panel).hit(mx, my) {
        out.push(UiAction::CloseAdmin);
        return out;
    }
    if (Button { x: panel.x + 230.0, y: panel.y + 18.0, w: 140.0, h: 30.0 }).hit(mx, my) {
        out.push(UiAction::AdminCmd("dev".into()));
        return out;
    }
    for (b, cmd, _) in admin_buttons(panel) {
        if b.hit(mx, my) {
            out.push(UiAction::AdminCmd(cmd));
            return out;
        }
    }
    if let Some(i) = admin_item_at(panel, model.admin_scroll, mx, my, model.admin_items.len()) {
        if let Some((id, _)) = model.admin_items.get(i) {
            out.push(UiAction::AdminGive(*id));
        }
    }
    out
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

pub fn to_logical(physical: f64, scale: f64) -> f32 {
    (physical / scale.max(0.5)) as f32
}

#[cfg(test)]
mod tests {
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

    #[test]
    fn play_and_its_overlays_are_the_world() {
        assert!(Screen::Play.is_world());
        assert!(Screen::Pause.is_world());
        assert!(Screen::Journal.is_world());
        assert!(Screen::Backpack.is_world());
        assert!(Screen::Kiln.is_world());
        assert!(Screen::Chest.is_world());
        assert!(Screen::Path.is_world());
        assert!(Screen::Admin.is_world());
        assert!(Screen::Loading.is_world());
        assert!(!Screen::Title.is_world());
        assert!(!Screen::Skies.is_world());
        assert!(!Screen::NewSky.is_world());
        assert!(!Screen::Settings.is_world());
    }

    #[test]
    fn settings_sliders_reach_view_distance_45() {
        assert_eq!(pref_range(0), (3, 45));
        assert_eq!(pref_range(1), (3, 45));
        let mut prefs = PlayPrefs::default();
        prefs.view_distance = 45;
        prefs.far_distance = 45;
        let (view, shown) = pref_slider(&prefs, 0);
        assert_eq!(view, 45);
        assert_eq!(shown, "45 chunks");
    }

    #[test]
    fn shadows_toggle_defaults_off_and_sits_on_the_settings_grid() {
        assert!(!PlayPrefs::default().shadows);
        assert!(pref_toggle(16));
        assert_eq!(pref_name(16), "Shadows");
        assert!(!pref_on(&PlayPrefs::default(), 16));
        let panel = Button { x: 0.0, y: 0.0, w: 860.0, h: 640.0 };
        let rows = settings_controls(panel);
        assert_eq!(rows.len(), 17);
        assert!(rows[16].y > rows[15].y);
        assert!((rows[16].x - rows[14].x).abs() < 0.1);
    }

    #[test]
    fn updraft_beacon_has_a_traversal_role_tooltip() {
        assert_eq!(role_tag(tidewake_core::materials::id::UPDRAFT_BEACON as u16), "Traversal · lifts 96 layers");
        assert_eq!(tidewake_core::craft::name_of(252), "Updraft Beacon");
    }

    #[test]
    fn void_rescue_toast_keeps_the_leading_t_inside_the_pill() {
        let mut fonts = crate::Fonts::load();
        let mut verts = Vec::new();
        let mut icons = Vec::new();
        let mut spots = Vec::new();
        let mut front = Vec::new();
        let mut ui = crate::Writer {
            fonts: &mut fonts,
            verts: &mut verts,
            icons: &mut icons,
            spots: &mut spots,
            front: &mut front,
            w: 1280.0,
            h: 720.0,
        };
        let title = "The cloud sea carried you back.";
        let (tw, _) = toast_pill_size(&mut ui, title, "");
        let text_w = ui.fonts.width(2, title, 16.0);
        let ink = ui.fonts.ink_left(2, title, 16.0);
        let pill_left = 640.0 - tw * 0.5;
        let text_left = 640.0 - text_w * 0.5 + ink.min(0.0);
        assert!(
            text_left >= pill_left + 20.0,
            "leading T ink {text_left} sits too close to pill left {pill_left}"
        );
        assert!(tw >= text_w + 48.0, "toast pad {tw} vs text {text_w}");
        let g = ui.fonts.glyph(2, 'T', 16.0);
        assert!(g.w > 4.0 && g.advance > 4.0, "bold T glyph missing");
    }

    #[test]
    fn admin_item_hover_draws_the_role_tooltip_on_the_front_layer() {
        let mut fonts = crate::Fonts::load();
        let items = tidewake_core::craft::admin_items();
        let beacon = items.iter().position(|(id, _)| *id == 252).expect("updraft beacon in admin grid");
        let mut model = blank_model();
        model.screen = Screen::Admin;
        model.admin_items = items;
        model.dev = true;
        let panel = admin_panel(1280.0, 720.0);
        let area = admin_item_area(panel);
        let cols = ((area.w + 4.0) / 40.0).floor().max(1.0) as usize;
        model.admin_scroll = (beacon / cols) as i32;
        let mut input = UiInput::default();
        input.fw = 1280.0;
        input.fh = 720.0;
        let size = 36.0;
        let gap = 4.0;
        let col = beacon % cols;
        input.cursor = [
            area.x + col as f32 * (size + gap) + 8.0,
            area.y + 8.0,
        ];
        let frame = present(&model, &input, &mut fonts);
        assert!(
            frame.front_verts.len() > 30,
            "admin hover tooltip should land on the front layer, got {}",
            frame.front_verts.len()
        );
        assert_eq!(role_tag(252), "Traversal · lifts 96 layers");
    }

    fn blank_model() -> UiModel {
        UiModel {
            screen: Screen::Play,
            time: 0.0,
            listed: Vec::new(),
            seed_text: String::new(),
            slider: 0,
            settings: Settings::default(),
            look_sens: 100.0,
            invert_y: false,
            music_on: true,
            sky_name: String::new(),
            play_minutes: 0,
            health: 20.0,
            food: 20.0,
            selected: 0,
            hotbar: Vec::new(),
            tutorial: false,
            load_frac: 1.0,
            load_err: None,
            hide_hud: false,
            show_debug: false,
            shown_fps: 60.0,
            eye: [0.0, 12.0, 0.0],
            glimmer: 0,
            panel: None,
            talk: None,
            biting: None,
            command: None,
            journal_tab: 0,
            version: "2.1",
            spires: 0,
            gifts: String::new(),
            bearings: Vec::new(),
            sky_title: String::new(),
            focus_name: false,
            dreamer_pick: false,
            drag_slider: None,
            sky_sel: None,
            sky_scroll: 0,
            modal: 0,
            rename_text: String::new(),
            sky_info: Vec::new(),
            prefs: PlayPrefs::default(),
            drag_pref: None,
            toast_title: String::new(),
            toast_sub: String::new(),
            toast_left: 0.0,
            bag: Vec::new(),
            held: None,
            grid: Vec::new(),
            craft_n: 2,
            output: UiSlot::empty(),
            recipes: Vec::new(),
            recipe_scroll: 0,
            chest: Vec::new(),
            kiln_in: UiSlot::empty(),
            kiln_fuel: UiSlot::empty(),
            kiln_out: UiSlot::empty(),
            kiln_burn: 0.0,
            kiln_prog: 0.0,
            kiln_hint: String::new(),
            path_sel: 0,
            path_scroll: 0.0,
            path: Vec::new(),
            achieved: Vec::new(),
            look_hint: String::new(),
            dev: false,
            drifting: false,
            noclip: false,
            fly_speed: 20.0,
            cell: [0, 0, 0],
            chunk: [0, 0],
            biome: String::new(),
            admin_items: Vec::new(),
            admin_scroll: 0,
            raining: false,
            dusk_critters: true,
            pos_next_is_2: false,
            mine_prog: 0.0,
            hotbar_label: 0.0,
            void_rescue_veil: 0.0,
            gpu_label: String::new(),
            frame_ms: 0.0,
            loaded_columns: 0,
            visible_sections: 0,
            draw_calls: 0,
            phase_ms: [0.0; 9],
        }
    }

    #[test]
    fn void_rescue_veil_alpha_is_clamped_for_the_hud() {
        assert_eq!(tidewake_core::rescue::veil_alpha(-1.0), 0.0);
        assert_eq!(tidewake_core::rescue::veil_alpha(2.5), 1.0);
        assert!((tidewake_core::rescue::veil_alpha(0.4) - 0.4).abs() < 1e-6);
    }

    #[test]
    fn the_tagline_clears_the_leave_button() {
        let (fw, fh) = (1280.0, 720.0);
        let leave = title_buttons(fw, fh)[4];
        let tag_top = from_bottom(fh, 36.0, 0.0) - 16.0;
        assert!(tag_top + 0.5 >= leave.y + leave.h, "tag {tag_top} overlaps leave {}", leave.y + leave.h);
    }
}
