//! Tidewake 2.1. Fly a generated v6 sky: hex islands, fog, near and far meshes.
//!
//! Release builds on Windows are a windowed app: double-clicking Tidewake.exe
//! does not open a console. Panics are written to tidewake-error.log.

#![cfg_attr(all(not(debug_assertions), target_os = "windows"), windows_subsystem = "windows")]

mod figure;
mod game;
mod play;
mod music;
mod pool;
mod sfx;

use game::Game;

use std::sync::Arc;
use std::time::Instant;

use tidewake_core::config::{LAYER, VERSION};
use tidewake_core::tide;
use winit::application::ApplicationHandler;
use winit::dpi::LogicalSize;
use winit::event::{DeviceEvent, ElementState, MouseButton, MouseScrollDelta, WindowEvent};
use winit::event_loop::{ActiveEventLoop, EventLoop};
use winit::keyboard::{KeyCode, PhysicalKey};
use winit::window::{CursorGrabMode, Fullscreen, Window, WindowId};

use tidewake_render::{Atmosphere, RenderWorld};
use tidewake_ui::Screen;
struct App {

    window: Option<Arc<Window>>,
    gpu: Option<RenderWorld>,
    game: Option<Game>,
    frames: u32,
    frame_limit: Option<u32>,
    applied_vsync: Option<bool>,
    last_draw: Instant,
}

impl App {
    fn new() -> Self {
        let frame_limit = std::env::var("TIDEWAKE_FRAMES").ok().and_then(|s| s.parse().ok());
        Self { window: None, gpu: None, game: None, frames: 0, frame_limit, applied_vsync: None, last_draw: Instant::now() }
    }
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
        match RenderWorld::new(Arc::clone(&window)) {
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
                    let dy = match delta {
                        MouseScrollDelta::LineDelta(_, y) => y,
                        MouseScrollDelta::PixelDelta(p) => p.y as f32 / 40.0,
                    };
                    if game.screen == Screen::Play {
                        if dy.abs() > 0.01 {
                            let step: i32 = if dy > 0.0 { -1 } else { 1 };
                            let n = game.save.selected as i32;
                            game.save.selected = (n + step).rem_euclid(9) as usize;
                        }
                    } else {
                        game.wheel += dy;
                    }
                }
            }
            WindowEvent::MouseInput { state, button, .. } => {
                if let Some(game) = self.game.as_mut() {
                    if button == MouseButton::Left {
                        game.mouse_left = state == ElementState::Pressed;
                    }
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
                    } else if button == MouseButton::Left && state == ElementState::Pressed {
                        game.clicked = true;
                    } else if button == MouseButton::Right && state == ElementState::Pressed {
                        game.right_clicked = true;
                    }
                    if button == MouseButton::Left && state == ElementState::Released {
                        game.released = true;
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
                        game.ui_in.text.push_str(text);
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
                                game.ui_in.arrows[0] = true;
                            }
                        }
                        KeyCode::ArrowDown => {
                            if game.screen == Screen::Play {
                                game.keys.s = down;
                            } else if down && (game.screen == Screen::NewSky || game.screen == Screen::Settings) {
                                game.ui_in.arrows[1] = true;
                            }
                        }
                        KeyCode::ArrowLeft => {
                            if game.screen == Screen::Play {
                                game.keys.a = down;
                            } else if down && (game.screen == Screen::NewSky || game.screen == Screen::Settings) {
                                game.ui_in.arrows[2] = true;
                            }
                        }
                        KeyCode::ArrowRight => {
                            if game.screen == Screen::Play {
                                game.keys.d = down;
                            } else if down && (game.screen == Screen::NewSky || game.screen == Screen::Settings) {
                                game.ui_in.arrows[3] = true;
                            }
                        }
                        KeyCode::F1 if down && game.screen == Screen::Play => game.hide_hud = !game.hide_hud,
                        KeyCode::F3 if down && game.screen == Screen::Play => game.show_debug = !game.show_debug,
                        KeyCode::F4 if down && game.screen == Screen::Play => game.dev = !game.dev,
                        KeyCode::KeyF if down && game.screen == Screen::Play && game.dev => {
                            game.player.drifting = !game.player.drifting;
                        }
                        KeyCode::F5 if down && game.screen == Screen::Play => game.cycle_view(),
                        KeyCode::KeyV if down && game.screen == Screen::Play && game.panel.is_some() => game.withdraw_panel(),
                        KeyCode::KeyV if down && game.screen == Screen::Play => game.cycle_view(),
                        KeyCode::Enter | KeyCode::NumpadEnter if down && game.screen == Screen::NewSky => game.ui_in.enter = true,
                        KeyCode::Enter | KeyCode::NumpadEnter if down && game.command.is_some() => game.run_command(),
                        KeyCode::Backspace if down && game.screen == Screen::NewSky && game.command.is_none() => game.ui_in.backspace = true,
                        KeyCode::Backspace if down => { if let Some(cmd) = game.command.as_mut() { cmd.pop(); } }
                        KeyCode::KeyR if down && game.screen == Screen::Play => { game.try_eat(); }
                        KeyCode::KeyJ | KeyCode::Tab if down && (game.screen == Screen::Play || game.screen == Screen::Pause) => {
                            game.menu_from = game.screen;
                            game.journal_tab = 0;
                            game.screen = Screen::Journal;
                            game.wants_cursor = true;
                        }
                        KeyCode::KeyP if down && (game.screen == Screen::Play || game.screen == Screen::Pause || game.screen == Screen::Path) => {
                            game.open_path();
                        }
                        KeyCode::KeyQ if down && game.screen == Screen::Play => game.drop_held(game.keys.fast),
                        KeyCode::Slash if down && game.screen == Screen::Play => game.command = Some(String::new()),
                        KeyCode::KeyT if down && game.screen == Screen::Play => game.call_tide(),
                        KeyCode::KeyE if down && game.screen == Screen::Play => game.open_craft(2),
                        KeyCode::KeyE if down && game.container_open() => game.close_container(),
                        KeyCode::KeyF if down && game.screen == Screen::Play => game.deposit_held(),
                        KeyCode::KeyG if down && game.screen == Screen::Play => game.buy_gift(),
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
                            if game.container_open() || game.screen == Screen::Journal || game.screen == Screen::Settings && game.menu_from == Screen::Pause {
                                if game.container_open() {
                                    game.close_container();
                                } else {
                                    game.screen = game.menu_from;
                                }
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
                if let Some(game) = self.game.as_ref() {
                    let lim = game.prefs.fps_limit;
                    if lim > 0 {
                        let frame = 1.0 / lim as f32;
                        let elapsed = self.last_draw.elapsed().as_secs_f32();
                        if elapsed + 0.001 < frame {
                            std::thread::sleep(std::time::Duration::from_secs_f32(frame - elapsed));
                        }
                    }
                }
                self.last_draw = Instant::now();
                let (pixels, shown_fps, gen_ms, cam_y, fps_n, quit) = {
                    let Some(game) = self.game.as_mut() else { return };
                    let Some(world) = self.gpu.as_mut() else { return };
                    let now = Instant::now();
                    let dt = (now - game.last).as_secs_f32().clamp(0.0, 0.05);
                    game.last = now;
                    game.step(world, dt);
                    let pixels = if game.fonts.dirty { Some(game.fonts.pixels.clone()) } else { None };
                    (pixels, game.shown_fps, game.gen_ms, game.cam.y, game.fps_n, game.quit)
                };
                if quit {
                    event_loop.exit();
                    return;
                }
                let release = self.game.as_ref().is_some_and(|g| g.wants_cursor);
                if release {
                    let _ = window.set_cursor_grab(CursorGrabMode::None);
                    window.set_cursor_visible(true);
                    if let Some(game) = self.game.as_mut() {
                        game.grabbed = false;
                        game.wants_cursor = false;
                    }
                }
                let vsync = self.game.as_ref().map(|g| g.prefs.vsync);
                if let Some(on) = vsync {
                    if self.applied_vsync != Some(on) {
                        if let Some(gpu) = self.gpu.as_mut() {
                            gpu.set_vsync(on);
                        }
                        self.applied_vsync = Some(on);
                    }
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
                let (cloud_cpu, mob_cpu) = {
                    let game = self.game.as_ref().unwrap();
                    let backdrop = matches!(
                        game.screen,
                        Screen::Play | Screen::Pause | Screen::Title | Screen::Skies | Screen::NewSky | Screen::Settings
                    );
                    if backdrop {
                        let (cx, cy, cz, _, _) = game.view_cam();
                        let cloud = if game.prefs.clouds {
                            tidewake_mesh::cloud_sea(game.time, [cx, cy, cz])
                        } else {
                            tidewake_mesh::CpuMesh { verts: Vec::new(), idx: Vec::new() }
                        };
                        let mut mobs = tidewake_mesh::CpuMesh { verts: Vec::new(), idx: Vec::new() };
                        for mob in game.mobs.iter().filter(|m| m.alive) {
                            let walking = mob.vx.abs() + mob.vz.abs() > 0.1;
                            let body = figure::mob_mesh(mob.kind, mob.name, mob.t, walking);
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
                let mut dynamic = tidewake_mesh::CpuMesh { verts: Vec::new(), idx: Vec::new() };
                if let Some(cpu) = figure_cpu {
                    dynamic.verts.extend(cpu.verts);
                    dynamic.idx.extend(cpu.idx);
                }
                if let Some(cpu) = cloud_cpu {
                    let base = dynamic.verts.len() as u32;
                    dynamic.verts.extend(cpu.verts);
                    dynamic.idx.extend(cpu.idx.into_iter().map(|i| i + base));
                }
                if let Some(cpu) = mob_cpu {
                    let base = dynamic.verts.len() as u32;
                    dynamic.verts.extend(cpu.verts);
                    dynamic.idx.extend(cpu.idx.into_iter().map(|i| i + base));
                }
                let (lw, lh) = game::logical_size(&window);
                let (ui, front, icons) = self.game.as_mut().unwrap().ui(lw, lh);
                self.gpu.as_mut().unwrap().set_front(&front);
                let clouds = self.game.as_ref().unwrap().prefs.clouds;
                let icon_scale = window.scale_factor() as f32;
                let screen = self.game.as_ref().unwrap().screen;
                let playing = !matches!(screen, Screen::Title | Screen::Skies | Screen::NewSky | Screen::Settings)
                    || self.game.as_ref().unwrap().menu_world;
                let playing = playing && screen != Screen::Loading;
                let atmo = tide::atmosphere(self.game.as_ref().unwrap().time);
                let sky = Atmosphere {
                    zenith: atmo.zenith,
                    horizon: atmo.horizon,
                    sun_dir: atmo.sun,
                    sun_color: atmo.sun,
                    fog: atmo.horizon,
                    cloud_top: atmo.cloud,
                    cloud_deep: atmo.deep,
                    time: self.game.as_ref().unwrap().time,
                };
                let (cam, vp, inv_vp) = self.game.as_ref().unwrap().camera(self.gpu.as_ref().unwrap().aspect());
                let n = self.game.as_ref().unwrap().chunks.len();
                let world = self.gpu.as_mut().unwrap();
                world.set_sky(sky);
                world.set_clouds(clouds);
                for icon in &icons {
                    world.draw_icon(icon.id, icon.x * icon_scale, icon.y * icon_scale, icon.w * icon_scale, icon.h * icon_scale);
                }
                if playing {
                    world.set_entities(&dynamic.verts, &dynamic.idx);
                } else {
                    world.set_entities(&[], &[]);
                }
                let tris = if playing { world.triangle_count() } else { 0 };
                let ui_quads = ui.len() / 6;
                let clear = if screen == Screen::Loading {
                    wgpu::Color { r: 0.95, g: 0.88, b: 0.86, a: 1.0 }
                } else if playing {
                    wgpu::Color { r: atmo.horizon[0] as f64, g: atmo.horizon[1] as f64, b: atmo.horizon[2] as f64, a: 1.0 }
                } else {
                    wgpu::Color { r: 0.55, g: 0.62, b: 0.78, a: 1.0 }
                };
                let shot = std::env::var("TIDEWAKE_SHOT").ok();
                let take = shot.is_some() && self.frame_limit.is_some_and(|lim| self.frames + 1 >= lim);
                let rendered = if take {
                    match world.frame_rgba(cam, vp, inv_vp, &ui, clear) {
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
                } else if playing {
                    world.frame(cam, vp, inv_vp, &ui, clear)
                } else {
                    world.frame_ui(&ui, clear)
                };
                if let Err(err) = rendered {
                    log::error!("render failed: {err}");
                    event_loop.exit();
                    return;
                }
                let fullscreen = self.game.as_ref().is_some_and(|g| g.prefs.fullscreen);
                let now_full = window.fullscreen().is_some();
                if fullscreen != now_full {
                    window.set_fullscreen(if fullscreen { Some(Fullscreen::Borderless(None)) } else { None });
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
