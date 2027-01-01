//! Creature behaviour from `entities.py`.
//!
//! Ground animals walk, shy away, and step up. Fliers cruise. Gloomlings fade
//! when the tide is light and fall away below the cloud sea.
//!
//! Each creature has a stable `id` so interpolation and despawn never mix two
//! bodies, and a tracked `chunk` so physics can freeze when neighbours unload.

use std::collections::HashMap;
use std::ops::{Deref, DerefMut};

use crate::config::{CLOUD_SEA, LAYER, LAYERS};
use crate::hex::{self, cell_at, center, chunk_of};
use crate::materials::{self, id};
use crate::mob_ai::{self, BehaviorState, Drive, HerdMate, Species, Vertical};
use crate::player::Cells;

pub use crate::mob_ai::{damage_scale, MobSense};

pub const FLYING: &[&str] = &["skywhale", "fairy", "skyjelly", "cloudray"];
/// Local cap of grounded passive animals around the wanderer.
pub const GROUND_CAP: usize = 12;
/// Hard cap on living creatures, including fliers and dusk hostiles.
pub const GLOBAL_CAP: usize = 32;
const DESPAWN_M: f64 = 70.0;
const WHALE_DESPAWN_M: f64 = 140.0;

#[derive(Clone)]
pub struct Mob {
    pub id: u64,
    pub chunk: (i32, i32),
    pub kind: &'static str,
    pub species: Species,
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub yaw: f32,
    /// Heading the AI wants. Body `yaw` turns toward this at the species turn rate.
    pub desired_yaw: f32,
    /// World yaw the head should ease toward. Clamped against body yaw at ±70°.
    pub look_yaw: f32,
    pub vx: f64,
    pub vy: f64,
    pub vz: f64,
    pub hp: f32,
    pub max_hp: f32,
    pub speed: f32,
    pub radius: f32,
    pub height: f32,
    pub scale: f32,
    pub hostile: bool,
    pub think: f32,
    pub walking: bool,
    pub on_ground: bool,
    pub t: f32,
    pub fade: f32,
    pub panic: f32,
    /// Remaining red hurt flash, seconds.
    pub hurt: f32,
    /// Remaining hit immunity, seconds.
    pub invuln: f32,
    /// Seconds into the death tip-over. 0 while living.
    pub death_t: f32,
    /// Set when the death animation finishes so the game can spawn drops once.
    pub drops_ready: bool,
    pub seed: f32,
    pub home: (f64, f64, f64),
    pub cruise_y: f64,
    pub tether: Option<f64>,
    pub tut_id: Option<usize>,
    pub alive: bool,
    pub name: Option<&'static str>,
    pub line: Option<&'static str>,
    pub behavior_state: BehaviorState,
    pub state_timer: f32,
    pub bank_roll: f32,
    pub squash: f32,
    pub head_yaw_offset: f32,
    pub wing_phase: f32,
    pub tuck_amount: f32,
    pub pulse_phase: f32,
    pub tick: u32,
    pub stuck_timer: f32,
    /// Remaining seconds the cliff-avoid heading is committed.
    pub cliff_hold: f32,
    pub cliff_heading: f32,
    /// +1 / -1 once a stuck episode begins; 0 when free.
    pub unstuck_sign: f32,
    /// Scratch rolled once on state entry (flee weave, zig side, idle coin).
    pub ai_roll: f32,
    pub interest_x: f64,
    pub interest_z: f64,
    pub interest_hold: f32,
    pub flock_x: f64,
    pub flock_z: f64,
    pub flock_hold: f32,
    /// Islekit orbit: 0 unset, 1 hold ring, 2 close in, 3 back out.
    pub orbit_mode: u8,
    pub world_seed: u64,
    /// Optional MoveControl destination in world xz.
    pub dest: Option<(f64, f64)>,
    pub jump_cd: f32,
    pub hop_cd: f32,
    /// True after the single startle hop of this scare.
    pub startle_hopped: bool,
    pub persona: crate::mob_ai::Persona,
    pub fidget: Option<crate::mob_ai::Fidget>,
    pub fidget_timer: f32,
    pub fidget_hold: f32,
    pub goal_move: Option<crate::mob_ai::goals::GoalId>,
    pub goal_look: Option<crate::mob_ai::goals::GoalId>,
    pub rest_cd: f32,
    pub social_cd: f32,
    pub shelter_cd: f32,
    pub panic_yaw: f32,
    pub panic_turn: f32,
    /// Lesson-only practice gloomling: stays visible in the fenced pen.
    pub practice: bool,
}

/// Interpolated pose the renderer reads. Animation phases travel with xyz so
/// hops and pulses never jitter against `prev_mobs → render_mobs`.
#[derive(Clone, Copy, Debug)]
pub struct MobPose {
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub yaw: f32,
    pub t: f32,
    pub squash: f32,
    pub bank_roll: f32,
    pub head_yaw_offset: f32,
    pub wing_phase: f32,
    pub tuck_amount: f32,
    pub pulse_phase: f32,
    pub state_timer: f32,
    pub behavior_state: BehaviorState,
    pub walking: bool,
    pub size_mul: f32,
    pub tint_value: f32,
    pub tint_hue: f32,
    pub gait_mul: f32,
    pub bob_mul: f32,
    pub anim_phase: f32,
    pub hurt: f32,
    pub death_t: f32,
    pub fade: f32,
}

impl MobPose {
    fn from_mob(mob: &Mob) -> Self {
        Self {
            x: mob.x, y: mob.y, z: mob.z, yaw: mob.yaw, t: mob.t,
            squash: mob.squash, bank_roll: mob.bank_roll, head_yaw_offset: mob.head_yaw_offset,
            wing_phase: mob.wing_phase, tuck_amount: mob.tuck_amount, pulse_phase: mob.pulse_phase,
            state_timer: mob.state_timer, behavior_state: mob.behavior_state, walking: mob.walking,
            size_mul: mob.persona.size_mul, tint_value: mob.persona.tint_value, tint_hue: mob.persona.tint_hue,
            gait_mul: mob.persona.gait_mul, bob_mul: mob.persona.bob_mul, anim_phase: mob.persona.anim_phase,
            hurt: mob.hurt, death_t: mob.death_t, fade: mob.fade,
        }
    }

    fn lerp(a: Self, b: Self, alpha: f64) -> Self {
        let t = alpha as f32;
        Self {
            x: a.x + (b.x - a.x) * alpha,
            y: a.y + (b.y - a.y) * alpha,
            z: a.z + (b.z - a.z) * alpha,
            yaw: a.yaw + mob_ai::ang_delta(a.yaw, b.yaw) * t,
            t: a.t + (b.t - a.t) * t,
            squash: a.squash + (b.squash - a.squash) * t,
            bank_roll: a.bank_roll + (b.bank_roll - a.bank_roll) * t,
            head_yaw_offset: a.head_yaw_offset + (b.head_yaw_offset - a.head_yaw_offset) * t,
            wing_phase: a.wing_phase + (b.wing_phase - a.wing_phase) * t,
            tuck_amount: a.tuck_amount + (b.tuck_amount - a.tuck_amount) * t,
            pulse_phase: lerp_phase(a.pulse_phase, b.pulse_phase, t),
            state_timer: a.state_timer + (b.state_timer - a.state_timer) * t,
            behavior_state: b.behavior_state,
            walking: b.walking,
            size_mul: b.size_mul, tint_value: b.tint_value, tint_hue: b.tint_hue,
            gait_mul: b.gait_mul, bob_mul: b.bob_mul, anim_phase: b.anim_phase,
            hurt: a.hurt + (b.hurt - a.hurt) * t,
            death_t: a.death_t + (b.death_t - a.death_t) * t,
            fade: a.fade + (b.fade - a.fade) * t,
        }
    }
}

fn lerp_phase(a: f32, b: f32, t: f32) -> f32 {
    let mut d = b - a;
    if d > 0.5 {
        d -= 1.0;
    } else if d < -0.5 {
        d += 1.0;
    }
    (a + d * t).rem_euclid(1.0)
}

pub fn kind_stats(kind: &str) -> (f32, f32, f32, f32, bool) {
    match kind {
        "woolhop" => (8.0, 1.6, 0.45, 1.05, false),
        "pebblebeak" => (4.0, 1.9, 0.25, 0.80, false),
        "mossback" => (14.0, 0.8, 0.55, 0.56, false),
        "gloomling" => (10.0, 2.9, 0.40, 0.84, true),
        "brute" => (26.0, 2.2, 0.65, 1.40, true),
        "skywhale" => (40.0, 0.55, 2.20, 1.60, false),
        "fairy" => (2.0, 1.35, 0.16, 0.28, false),
        "skyjelly" => (6.0, 0.65, 0.48, 0.72, false),
        "cloudray" => (10.0, 0.95, 0.85, 0.36, false),
        "mossturtle" => (16.0, 0.55, 0.62, 0.64, false),
        "crystalbeetle" => (5.0, 2.4, 0.22, 0.28, false),
        "islekit" => (4.0, 2.2, 0.22, 0.42, false),
        "guide" => (20.0, 0.0, 0.4, 1.66, false),
        _ => (6.0, 1.0, 0.4, 1.0, false),
    }
}

fn scale_of(kind: &str) -> f32 {
    match kind {
        "brute" => 1.7,
        "skywhale" => 3.4,
        "mossturtle" => 1.25,
        "skyjelly" => 1.35,
        "cloudray" => 2.1,
        _ => 1.0,
    }
}

impl Mob {
    pub fn new(kind: &'static str, x: f64, y: f64, z: f64, yaw: f32) -> Self {
        let (hp, speed, radius, height, hostile) = kind_stats(kind);
        let (q, r) = cell_at(x, z);
        let species = Species::from_kind(kind);
        Self {
            id: 0,
            chunk: chunk_of(q, r),
            kind, species, x, y, z, yaw, desired_yaw: yaw, look_yaw: yaw,
            vx: 0.0, vy: 0.0, vz: 0.0, hp, max_hp: hp, speed, radius, height,
            scale: scale_of(kind), hostile, think: 0.4, walking: false, on_ground: true,
            t: 0.0, fade: 1.0, panic: 0.0, hurt: 0.0, invuln: 0.0, death_t: 0.0, drops_ready: false,
            seed: 0.37, home: (x, y, z), cruise_y: y,
            tether: None, tut_id: None, alive: true, name: None, line: None,
            behavior_state: BehaviorState::Idle, state_timer: 0.4,
            bank_roll: 0.0, squash: 1.0, head_yaw_offset: 0.0, wing_phase: 0.0,
            tuck_amount: 0.0, pulse_phase: 0.0, tick: 0, stuck_timer: 0.0,
            cliff_hold: 0.0, cliff_heading: yaw, unstuck_sign: 0.0, ai_roll: 0.5,
            interest_x: x, interest_z: z, interest_hold: 0.0,
            flock_x: x, flock_z: z, flock_hold: 0.0, orbit_mode: 0, world_seed: 0,
            dest: None, jump_cd: 0.0, hop_cd: 1.5, startle_hopped: false,
            persona: crate::mob_ai::Persona::from_seed(0, 0, species),
            fidget: None, fidget_timer: 2.0, fidget_hold: 0.0,
            goal_move: None, goal_look: None,
            rest_cd: 0.0, social_cd: 0.0, shelter_cd: 0.0,
            panic_yaw: yaw, panic_turn: 0.0,
            practice: false,
        }
    }

    /// True while the body can still be struck.
    pub fn hittable(&self) -> bool {
        self.alive && self.hp > 0.0 && self.name.is_none() && self.kind != "guide"
    }

    /// True after hp hits 0 and before the body is removed.
    pub fn dying(&self) -> bool {
        self.alive && self.hp <= 0.0
    }

    /// Apply a hit: soak shell-hide, start a 3–5 s panic, and drop at 0 hp.
    pub fn hurt(&mut self, amount: f32) {
        if !self.alive || self.hp <= 0.0 {
            return;
        }
        self.apply_damage(amount);
        if self.hp > 0.0 {
            self.start_panic();
        }
    }

    /// Player strike: damage, red flash, knockback, half-second immunity, panic.
    pub fn hurt_from(&mut self, amount: f32, from_x: f64, from_z: f64) {
        if !self.hittable() || self.invuln > 0.0 {
            return;
        }
        self.apply_damage(amount);
        self.hurt = crate::combat::HURT_FLASH;
        self.invuln = crate::combat::INVULN_SECS;
        let dx = self.x - from_x;
        let dz = self.z - from_z;
        let d = dx.hypot(dz).max(1e-4);
        self.vx += dx / d * 5.0;
        self.vz += dz / d * 5.0;
        self.vy = 4.5;
        if self.hp > 0.0 {
            self.start_panic();
        }
    }

    fn apply_damage(&mut self, amount: f32) {
        self.hp -= amount * mob_ai::damage_scale(self);
        if self.hp <= 0.0 {
            self.hp = 0.0;
            self.death_t = 0.0;
            self.drops_ready = false;
            self.vx *= 0.35;
            self.vz *= 0.35;
        }
    }

    fn start_panic(&mut self) {
        if self.hostile {
            return;
        }
        let span = 3.0 + crate::mob_ai::rand_seeded(self.world_seed, self.id, self.tick, 70) * 2.0;
        self.panic = self.panic.max(span);
        self.behavior_state = BehaviorState::Flee;
        self.state_timer = span;
        if self.species == Species::Mossturtle {
            self.behavior_state = BehaviorState::ShellHide;
            self.state_timer = 1.8;
        }
    }

    /// Advance the tip-over. Marks `drops_ready` on the last frame.
    pub fn tick_death(&mut self, dt: f32) {
        if self.hp > 0.0 {
            return;
        }
        self.death_t += dt;
        let u = (self.death_t / crate::combat::DEATH_SECS).clamp(0.0, 1.0);
        self.bank_roll = u * 1.35;
        self.fade = (1.0 - u).max(0.0);
        self.hurt = self.hurt.max(0.12);
        if self.death_t >= crate::combat::DEATH_SECS {
            self.alive = false;
            self.drops_ready = true;
        }
    }

    pub fn refresh_chunk(&mut self) {
        let (q, r) = cell_at(self.x, self.z);
        self.chunk = chunk_of(q, r);
    }

    pub fn is_flying(&self) -> bool {
        FLYING.contains(&self.kind)
    }

    pub fn damage_scale(&self) -> f32 {
        mob_ai::damage_scale(self)
    }

    pub fn despawn_range(&self) -> f64 {
        if self.kind == "skywhale" { WHALE_DESPAWN_M } else { DESPAWN_M }
    }

    pub fn guide(name: &'static str, line: &'static str, x: f64, y: f64, z: f64) -> Self {
        let mut mob = Self::new("guide", x, y, z, 0.0);
        mob.name = Some(name);
        mob.line = Some(line);
        mob
    }

    pub fn update<W: Cells + ?Sized>(&mut self, dt: f32, world: &W, px: f64, py: f64, pz: f64, dusk: f32, peaceful: bool) {
        self.update_with(dt, world, &MobSense::at(px, py, pz, dusk, peaceful), &[]);
    }

    pub fn update_with<W: Cells + ?Sized>(&mut self, dt: f32, world: &W, sense: &MobSense, herd: &[HerdMate]) {
        if !self.alive {
            return;
        }
        self.refresh_chunk();
        if !neighbors_loaded(world, self.chunk) {
            // Unloaded columns read as air. Freeze until the 3×3 is in memory.
            return;
        }
        self.hurt = (self.hurt - dt).max(0.0);
        self.invuln = (self.invuln - dt).max(0.0);
        if self.hp <= 0.0 {
            self.tick_death(dt);
            return;
        }
        self.t += dt;
        self.think -= dt;
        self.panic = (self.panic - dt).max(0.0);
        let drive = mob_ai::think(self, dt, world, sense, herd);
        if !self.alive {
            return;
        }
        self.desired_yaw = drive.yaw;
        self.look_yaw = drive.look;
        if self.species.flying() {
            self.apply_fly(dt, world, drive);
            self.unstuck(world);
            self.refresh_chunk();
            return;
        }
        self.apply_ground(dt, world, drive);
        self.unstuck(world);
        self.refresh_chunk();
        if self.y < CLOUD_SEA as f64 * LAYER - 4.0 {
            self.alive = false;
        }
    }

    fn unstuck<W: Cells + ?Sized>(&mut self, world: &W) {
        if !blocked(world, self, self.x, self.y, self.z) {
            return;
        }
        for _ in 0..8 {
            self.y += LAYER;
            if !blocked(world, self, self.x, self.y, self.z) {
                self.vy = 0.0;
                self.on_ground = !self.is_flying();
                return;
            }
        }
    }

    fn turn_rate(&self) -> f32 {
        self.species.params().turn_rate * self.persona.turn_mul
    }

    fn steer_body(&mut self, dt: f32, desired: f32, look: f32) {
        let rate = self.turn_rate().max(0.05);
        self.yaw = mob_ai::turn_toward(self.yaw, desired, rate, dt);
        let head_world = mob_ai::wrap_yaw(self.yaw + self.head_yaw_offset);
        let next_head = mob_ai::turn_toward(head_world, look, rate * 3.0, dt);
        let limit = 70.0f32.to_radians();
        self.head_yaw_offset = mob_ai::ang_delta(self.yaw, next_head).clamp(-limit, limit);
        self.look_yaw = look;
        self.desired_yaw = desired;
    }

    fn apply_ground<W: Cells + ?Sized>(&mut self, dt: f32, world: &W, drive: Drive) {
        self.steer_body(dt, drive.yaw, drive.look);
        if drive.freeze {
            self.vx = 0.0;
            self.vz = 0.0;
            self.vy = 0.0;
            self.walking = false;
            self.step(world, dt);
            return;
        }
        let (fx, fz) = mob_ai::facing(self.yaw);
        // Grounded walking eases off while turning. Airborne climbs keep most of
        // the commanded speed so a late yaw correction cannot stall the landing.
        let align = if self.on_ground {
            mob_ai::ang_delta(self.yaw, drive.yaw).cos().max(0.0)
        } else {
            mob_ai::ang_delta(self.yaw, drive.yaw).cos().max(0.55)
        };
        let want = drive.speed * align;
        let k = (8.0 * dt as f64).min(1.0);
        self.vx += (fx * want as f64 - self.vx) * k;
        self.vz += (fz * want as f64 - self.vz) * k;
        self.walking = want > 0.05;
        match drive.vertical {
            Vertical::Launch(vy) if self.on_ground => {
                self.vy = vy;
                self.on_ground = false;
            }
            Vertical::Glide { vy } => {
                self.vy = vy;
                self.on_ground = false;
            }
            Vertical::Hold => {
                self.vy = 0.0;
            }
            _ => {
                if !self.on_ground {
                    self.vy = (self.vy - 24.0 * dt as f64).max(-30.0);
                } else {
                    self.vy = self.vy.min(0.0);
                }
            }
        }
        if matches!(drive.vertical, Vertical::Glide { .. }) {
            self.x += self.vx * dt as f64;
            self.y += self.vy * dt as f64;
            self.z += self.vz * dt as f64;
            if let Some(top) = support_top(world, cell_at(self.x, self.z).0, cell_at(self.x, self.z).1, self.y + 0.2) {
                if self.y <= top + 0.02 && self.vy <= 0.0 {
                    self.y = top + 0.001;
                    self.vy = 0.0;
                    self.on_ground = true;
                }
            }
        } else {
            self.step(world, dt);
        }
    }

    fn apply_fly<W: Cells + ?Sized>(&mut self, dt: f32, world: &W, drive: Drive) {
        self.steer_body(dt, drive.yaw, drive.look);
        let (fx, fz) = mob_ai::facing(self.yaw);
        let align = mob_ai::ang_delta(self.yaw, drive.yaw).cos().max(0.0) as f64;
        let want = drive.speed as f64 * align;
        let steer = match drive.vertical {
            Vertical::Fly { steer, .. } => steer,
            Vertical::Pulse { .. } => 2.0,
            _ => 2.4,
        };
        let k = (steer * dt as f64).min(1.0);
        self.vx += (fx * want - self.vx) * k;
        self.vz += (fz * want - self.vz) * k;
        match drive.vertical {
            Vertical::Fly { target_y, gain, steer } => {
                self.vy += ((target_y - self.y) * gain - self.vy) * (steer.max(1.6) * dt as f64).min(1.0);
            }
            Vertical::Pulse { vy } => {
                self.vy += (vy - self.vy) * (6.0 * dt as f64).min(1.0);
            }
            Vertical::Hold => {
                self.vy *= 0.8;
            }
            _ => {}
        }
        self.x += self.vx * dt as f64;
        self.y += self.vy * dt as f64;
        self.z += self.vz * dt as f64;
        self.walking = true;
        self.on_ground = false;
        let floor = CLOUD_SEA as f64 * LAYER + if self.kind == "skywhale" { 4.0 } else if self.kind == "cloudray" { 3.0 } else { 2.0 };
        if self.y < floor {
            self.vy = self.vy.abs() + 0.5;
            self.y = floor;
        }
        if blocked(world, self, self.x, self.y, self.z) {
            self.vy = self.vy.max(1.8);
            self.push_out_of_solid(world);
        }
        if self.y < CLOUD_SEA as f64 * LAYER - 2.0 {
            self.alive = false;
        }
    }

    fn push_out_of_solid<W: Cells + ?Sized>(&mut self, world: &W) {
        let step = (self.radius * self.scale) as f64 * 0.55 + 0.12;
        let mut best: Option<(f64, f64, f64)> = None;
        for i in 0..8 {
            let yaw = i as f32 * std::f32::consts::FRAC_PI_4;
            let (fx, fz) = mob_ai::facing(yaw);
            let nx = self.x + fx * step;
            let nz = self.z + fz * step;
            if !blocked(world, self, nx, self.y, nz) {
                let score = fx * self.vx + fz * self.vz;
                if best.map(|(_, _, s)| score > s).unwrap_or(true) {
                    best = Some((nx, nz, score));
                }
            }
        }
        if let Some((nx, nz, _)) = best {
            self.x = nx;
            self.z = nz;
        } else if !blocked(world, self, self.x, self.y + step, self.z) {
            self.y += step;
        }
    }

    fn step<W: Cells + ?Sized>(&mut self, world: &W, dt: f32) {
        let nx = self.x + self.vx * dt as f64;
        let nz = self.z + self.vz * dt as f64;
        if !blocked(world, self, nx, self.y, nz) {
            self.x = nx;
            self.z = nz;
        } else {
            // Slide along the free axis instead of stopping dead against a wall.
            let slide_x = !blocked(world, self, nx, self.y, self.z);
            let slide_z = !blocked(world, self, self.x, self.y, nz);
            if slide_x {
                self.x = nx;
                self.vz *= 0.35;
            } else if slide_z {
                self.z = nz;
                self.vx *= 0.35;
            } else if self.on_ground {
                self.think = 0.0;
            }
        }
        let ny = self.y + self.vy * dt as f64;
        let (q, r) = cell_at(self.x, self.z);
        // Probe just under the feet so a body already sitting on a floor stays there.
        let under = support_top(world, q, r, self.y + 0.08);
        if self.vy <= 0.0 && blocked(world, self, self.x, ny, self.z) {
            let mut top = support_top(world, q, r, self.y.max(ny) + 0.2);
            if top.is_none() {
                top = Some((ny / LAYER).floor() * LAYER + LAYER);
            }
            if let Some(t) = top {
                self.y = t + 0.001;
            }
            if blocked(world, self, self.x, self.y, self.z) {
                if let Some(t2) = support_top(world, q, r, self.y + LAYER * 1.5) {
                    self.y = t2 + 0.001;
                }
            }
            self.vy = 0.0;
            self.on_ground = true;
        } else if self.vy <= 0.0 && under.is_some_and(|u| (self.y - u) <= 0.10 && (ny - u) <= 0.10) {
            self.y = under.unwrap() + 0.001;
            self.vy = 0.0;
            self.on_ground = true;
        } else if self.vy > 0.0 && blocked(world, self, self.x, ny + 0.05, self.z) {
            self.vy = 0.0;
            self.on_ground = false;
        } else {
            self.y = ny;
            self.on_ground = false;
        }
    }
}

fn cell_span(idn: u8, ly: i32) -> Option<(f64, f64)> {
    if idn == 0 || idn == id::WATER || !materials::is_solid(idn) {
        return None;
    }
    let y0 = ly as f64 * LAYER;
    let h = if materials::get(idn).kind == materials::KIND_SLAB { 0.5 } else { 1.0 };
    Some((y0, y0 + h * LAYER))
}

fn support_top<W: Cells + ?Sized>(world: &W, q: i64, r: i64, y: f64) -> Option<f64> {
    let ly = ((y - 1e-6) / LAYER).floor() as i32;
    let lo = (ly - 3).max(-1);
    for k in (lo + 1..=ly).rev() {
        let Some((_, top)) = cell_span(world.get(q, r, k), k) else { continue };
        let bottom = k as f64 * LAYER;
        if top <= y + 0.02 || (bottom < y && y <= top + 0.001) {
            return Some(top);
        }
    }
    None
}

fn overlaps_radius<W: Cells + ?Sized>(world: &W, x: f64, y0: f64, y1: f64, z: f64, radius: f64) -> bool {
    let (q, r) = cell_at(x, z);
    for (dq, dr) in [(0, 0)].into_iter().chain(hex::DIRS) {
        let cq = q + dq as i64;
        let cr = r + dr as i64;
        let (cx, cz) = center(cq, cr);
        if hex::hex_sdf(x - cx, z - cz) < radius {
            if overlaps_solid(world, cq, cr, y0, y1) {
                return true;
            }
        }
    }
    false
}

fn overlaps_solid<W: Cells + ?Sized>(world: &W, q: i64, r: i64, y0: f64, y1: f64) -> bool {
    let ly0 = (y0 / LAYER).floor() as i32;
    let ly1 = ((y1 - 1e-9) / LAYER).floor() as i32;
    for ly in ly0..=ly1 {
        if let Some((bottom, top)) = cell_span(world.get(q, r, ly), ly) {
            if bottom < y1 && top > y0 {
                return true;
            }
        }
    }
    false
}

fn blocked<W: Cells + ?Sized>(world: &W, mob: &Mob, x: f64, y: f64, z: f64) -> bool {
    let h = (mob.height * mob.scale) as f64;
    let rad = (mob.radius * mob.scale) as f64;
    overlaps_radius(world, x, y + 0.05, y + h - 0.05, z, rad)
}

/// Highest solid layer in a loaded column, matching Python `world.column_top`.
pub fn column_top<W: Cells + ?Sized>(world: &W, q: i64, r: i64) -> Option<i32> {
    if !world.column_loaded(q, r) {
        return None;
    }
    for y in (0..LAYERS).rev() {
        let m = world.get(q, r, y);
        if m != 0 && materials::is_solid(m) {
            return Some(y);
        }
    }
    None
}

/// Standing spot on a loaded column. Python `entities.spawn_spot`.
pub fn spawn_spot<W: Cells + ?Sized>(world: &W, x: f64, z: f64) -> Option<(f64, f64, f64, u8)> {
    let (q, r) = cell_at(x, z);
    if !world.column_loaded(q, r) {
        return None;
    }
    let top = column_top(world, q, r)?;
    if top < CLOUD_SEA + 2 {
        return None;
    }
    let m = world.get(q, r, top);
    if m == 0 || !materials::is_solid(m) || materials::get(m).kind != materials::KIND_FULL {
        return None;
    }
    let above = world.get(q, r, top + 1);
    if above != 0 && above != id::PETALS {
        return None;
    }
    if world.get(q, r, top + 2) != 0 {
        return None;
    }
    let (cx, cz) = center(q, r);
    Some((cx, (top as f64 + 1.0) * LAYER + 0.001, cz, m))
}

pub fn ground_material_ok(mat: u8) -> bool {
    matches!(mat, id::TURF | id::SNOW | id::SAND | id::LOAM | id::MOSSROCK)
}

pub fn passive_realms(kind: &str) -> &'static [u8] {
    match kind {
        "woolhop" => &[0, 1, 5, 3, 7, 8, 9, 10, 14],
        "pebblebeak" => &[0, 2, 6, 1, 4, 11, 12],
        "mossback" | "mossturtle" => &[5, 4, 3, 7, 9, 12, 15],
        "crystalbeetle" => &[1, 4, 8, 11, 13, 14],
        "islekit" => &[0, 1, 3, 5, 8, 9, 10, 14],
        _ => &[],
    }
}

pub fn flower_block(mat: u8) -> bool {
    matches!(mat, id::BLOOM | id::PETALS | id::BERRY_BUSH | id::SPROUT | id::SKYWHEAT | id::BERRY_CROP)
}

/// The mob's chunk and its eight neighbours must be loaded before physics runs.
pub fn neighbors_loaded<W: Cells + ?Sized>(world: &W, chunk: (i32, i32)) -> bool {
    for dq in -1..=1 {
        for dr in -1..=1 {
            let q = (chunk.0 + dq) as i64 * crate::config::CHUNK as i64;
            let r = (chunk.1 + dr) as i64 * crate::config::CHUNK as i64;
            if !world.column_loaded(q, r) {
                return false;
            }
        }
    }
    true
}

pub fn should_despawn<W: Cells + ?Sized>(mob: &Mob, world: &W, px: f64, pz: f64) -> bool {
    if !mob.alive {
        return true;
    }
    if mob.hp <= 0.0 {
        return false;
    }
    if mob.y < CLOUD_SEA as f64 * LAYER - 4.0 {
        return true;
    }
    let (q, r) = cell_at(mob.x, mob.z);
    if !world.column_loaded(q, r) {
        return true;
    }
    (mob.x - px).hypot(mob.z - pz) >= mob.despawn_range()
}

/// Draw range. Python culls at 60 m with a view check; sky life stays visible farther.
pub fn draw_range(kind: &str) -> f64 {
    match kind {
        "skywhale" => 140.0,
        "skyjelly" | "cloudray" => 90.0,
        _ => 60.0,
    }
}

pub fn in_view(dx: f64, dz: f64, fx: f64, fz: f64, range: f64) -> bool {
    let d = dx.hypot(dz);
    if d >= range {
        return false;
    }
    d < 4.0 || (dx * fx + dz * fz) > -0.3 * d
}

/// Soft push so overlapping bodies ease apart without teleporting through walls.
fn separate_mobs<W: Cells + ?Sized>(mobs: &mut [Mob], world: &W, dt: f32) {
    let n = mobs.len();
    if n < 2 {
        return;
    }
    let mut push = vec![(0.0f64, 0.0f64); n];
    for i in 0..n {
        if !mobs[i].alive || mobs[i].hp <= 0.0 {
            continue;
        }
        for j in (i + 1)..n {
            if !mobs[j].alive || mobs[j].hp <= 0.0 {
                continue;
            }
            let dx = mobs[j].x - mobs[i].x;
            let dz = mobs[j].z - mobs[i].z;
            let dist = dx.hypot(dz);
            let min = ((mobs[i].radius * mobs[i].scale) + (mobs[j].radius * mobs[j].scale)) as f64 * 0.92;
            if dist >= min {
                continue;
            }
            let (nx, nz) = if dist < 1e-4 {
                let yaw = (mobs[i].id.wrapping_mul(31) ^ mobs[j].id) as f32 * 0.17;
                let (fx, fz) = mob_ai::facing(yaw);
                (fx, fz)
            } else {
                (dx / dist, dz / dist)
            };
            let overlap = (min - dist.max(1e-4)) * 0.5;
            push[i].0 -= nx * overlap;
            push[i].1 -= nz * overlap;
            push[j].0 += nx * overlap;
            push[j].1 += nz * overlap;
        }
    }
    let k = (10.0 * dt as f64).min(1.0);
    for i in 0..n {
        if !mobs[i].alive || mobs[i].hp <= 0.0 {
            continue;
        }
        let nx = mobs[i].x + push[i].0 * k;
        let nz = mobs[i].z + push[i].1 * k;
        if !blocked(world, &mobs[i], nx, mobs[i].y, nz) {
            mobs[i].x = nx;
            mobs[i].z = nz;
        }
    }
}

/// Living creatures keyed by stable id. Interpolation looks up previous poses by id.
#[derive(Default)]
pub struct MobStore {
    mobs: Vec<Mob>,
    next_id: u64,
    prev: HashMap<u64, MobPose>,
    render: HashMap<u64, MobPose>,
    pub world_seed: u64,
}

impl Deref for MobStore {
    type Target = [Mob];
    fn deref(&self) -> &[Mob] {
        &self.mobs
    }
}

impl DerefMut for MobStore {
    fn deref_mut(&mut self) -> &mut [Mob] {
        &mut self.mobs
    }
}

impl MobStore {
    pub fn new() -> Self {
        Self { next_id: 1, ..Self::default() }
    }

    pub fn iter_mut(&mut self) -> std::slice::IterMut<'_, Mob> {
        self.mobs.iter_mut()
    }

    pub fn push(&mut self, mut mob: Mob) -> u64 {
        if self.next_id == 0 {
            self.next_id = 1;
        }
        if mob.id == 0 {
            mob.id = self.next_id;
            self.next_id = self.next_id.wrapping_add(1).max(1);
        } else {
            self.next_id = self.next_id.max(mob.id.wrapping_add(1).max(1));
        }
        mob.refresh_chunk();
        mob.world_seed = self.world_seed;
        mob.persona = crate::mob_ai::Persona::from_seed(self.world_seed, mob.id, mob.species);
        mob.seed = (mob.persona.seed as f32 / u64::MAX as f32).clamp(0.05, 0.95);
        mob.yaw = crate::mob_ai::Persona::spawn_yaw(self.world_seed, mob.id);
        mob.desired_yaw = mob.yaw;
        mob.look_yaw = mob.yaw;
        let idle = crate::mob_ai::Persona::spawn_idle(self.world_seed, mob.id) * mob.persona.idle_mul;
        mob.state_timer = idle;
        mob.think = idle;
        mob.fidget_timer = 2.0 + idle;
        let id = mob.id;
        self.mobs.push(mob);
        id
    }

    pub fn retain<F: FnMut(&Mob) -> bool>(&mut self, mut keep: F) {
        self.mobs.retain(|m| keep(m));
        self.prev.retain(|id, _| self.mobs.iter().any(|m| m.id == *id));
        self.render.retain(|id, _| self.mobs.iter().any(|m| m.id == *id));
    }

    pub fn clear(&mut self) {
        self.mobs.clear();
        self.prev.clear();
        self.render.clear();
    }

    pub fn snapshot_prev(&mut self) {
        self.prev.clear();
        for mob in &self.mobs {
            self.prev.insert(mob.id, MobPose::from_mob(mob));
        }
    }

    pub fn interpolate(&mut self, alpha: f64) {
        self.render.clear();
        for mob in &self.mobs {
            let now = MobPose::from_mob(mob);
            let pose = if let Some(prev) = self.prev.get(&mob.id) {
                MobPose::lerp(*prev, now, alpha)
            } else {
                now
            };
            self.render.insert(mob.id, pose);
        }
    }

    pub fn draw_pos(&self, id: u64) -> (f64, f64, f64) {
        self.render.get(&id).map(|p| (p.x, p.y, p.z)).or_else(|| {
            self.mobs.iter().find(|m| m.id == id).map(|m| (m.x, m.y, m.z))
        }).unwrap_or((0.0, 0.0, 0.0))
    }

    pub fn draw_pose(&self, id: u64) -> MobPose {
        self.render.get(&id).copied().or_else(|| {
            self.mobs.iter().find(|m| m.id == id).map(MobPose::from_mob)
        }).unwrap_or(MobPose {
            x: 0.0, y: 0.0, z: 0.0, yaw: 0.0, t: 0.0, squash: 1.0, bank_roll: 0.0,
            head_yaw_offset: 0.0, wing_phase: 0.0, tuck_amount: 0.0, pulse_phase: 0.0,
            state_timer: 0.0, behavior_state: BehaviorState::Idle, walking: false,
            size_mul: 1.0, tint_value: 0.0, tint_hue: 0.0, gait_mul: 1.0, bob_mul: 1.0, anim_phase: 0.0,
            hurt: 0.0, death_t: 0.0, fade: 1.0,
        })
    }

    /// Tick every living body with herd snapshots so woolhops and skyjellies
    /// can cohere without mixing interpolation ids.
    pub fn update_all<W: Cells + ?Sized>(&mut self, dt: f32, world: &W, sense: &MobSense) {
        let herd: Vec<HerdMate> = self.mobs.iter().filter(|m| m.alive && m.hp > 0.0).map(|m| HerdMate {
            id: m.id,
            species: m.species,
            x: m.x,
            y: m.y,
            z: m.z,
            fleeing: m.hp > 0.0 && (m.behavior_state == BehaviorState::Flee || m.panic > 0.0),
        }).collect();
        for mob in &mut self.mobs {
            if mob.world_seed != self.world_seed {
                mob.world_seed = self.world_seed;
                mob.persona = crate::mob_ai::Persona::from_seed(self.world_seed, mob.id, mob.species);
            }
            mob.update_with(dt, world, sense, &herd);
        }
        separate_mobs(&mut self.mobs, world, dt);
    }

    pub fn ground_passive_count(&self) -> usize {
        self.mobs.iter().filter(|m| m.alive && m.hp > 0.0 && !m.hostile && !m.is_flying() && m.name.is_none()).count()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Empty;
    impl Cells for Empty {
        fn get(&self, _q: i64, _r: i64, _y: i32) -> u8 {
            0
        }
    }

    #[test]
    fn gloomlings_fade_in_the_light_and_woolhops_stay_gentle() {
        let mut m = Mob::new("gloomling", 0.0, 40.0, 0.0, 0.0);
        m.update(1.0, &Empty, 0.0, 40.0, 0.0, 0.0, false);
        assert!(m.fade < 0.5, "{}", m.fade);
        assert!(m.alive);
        m.update(1.0, &Empty, 0.0, 40.0, 0.0, 0.0, false);
        assert!(!m.alive);
        let (hp, speed, _, _, hostile) = kind_stats("woolhop");
        assert!(!hostile && hp == 8.0 && (speed - 1.6).abs() < 1e-3);
        let mut hop = Mob::new("islekit", 0.0, 40.0, 0.0, 0.0);
        hop.update(0.2, &Empty, 1.0, 40.0, 0.0, 0.0, false);
        assert!(hop.walking, "an islekit bolts when you stand inside its shy radius");
    }

    #[test]
    fn woolhop_walks_and_can_still_leave_the_ground() {
        let world = Floor;
        let surface = 48.0 * LAYER;
        let mut m = Mob::new("woolhop", 0.0, surface + 0.001, 0.0, 0.0);
        m.id = 11;
        m.on_ground = true;
        m.behavior_state = BehaviorState::Cruise;
        m.state_timer = 1.6;
        m.dest = Some((3.0, 0.0));
        let mut walked = false;
        for _ in 0..40 {
            m.update(1.0 / 60.0, &world, 80.0, surface, 80.0, 0.0, true);
            if m.walking {
                walked = true;
            }
        }
        assert!(walked, "woolhop never walked");
        // A startle hop still leaves the turf, with a smaller apex than the old bound.
        m.behavior_state = BehaviorState::Idle;
        m.panic = 1.2;
        m.startle_hopped = false;
        let mut peak: f64 = m.y;
        let mut left = false;
        for _ in 0..40 {
            m.update(1.0 / 60.0, &world, 1.0, surface, 0.0, 0.0, true);
            peak = peak.max(m.y);
            if !m.on_ground {
                left = true;
            }
        }
        assert!(left, "startled woolhop never left the turf");
        assert!(peak > surface + 0.18, "hop apex {peak} vs surface {surface}");
        assert!(peak < surface + 0.45, "startle hop too tall: {peak}");
    }

    #[test]
    fn mossturtle_shell_hides_when_you_rush_close() {
        let world = Floor;
        let surface = 48.0 * LAYER;
        let mut m = Mob::new("mossturtle", 0.0, surface + 0.001, 0.0, 0.0);
        m.id = 4;
        m.on_ground = true;
        let sense = MobSense {
            px: 1.4, py: surface, pz: 0.0, player_speed: 4.6, crouching: false,
            sprinting: false, held: 0, dusk: 0.0, peaceful: true, raining: false,
        };
        for _ in 0..20 {
            m.update_with(1.0 / 60.0, &world, &sense, &[]);
        }
        assert_eq!(m.behavior_state, BehaviorState::ShellHide);
        assert!(m.tuck_amount > 0.5, "tuck {}", m.tuck_amount);
        assert!(m.vx.hypot(m.vz) < 0.05);
        assert!((m.damage_scale() - 0.25).abs() < 1e-5);
        let x0 = m.x;
        for _ in 0..30 {
            m.update_with(1.0 / 60.0, &world, &sense, &[]);
        }
        assert!((m.x - x0).abs() < 1e-6, "shell-hide turtle moved");
    }

    #[test]
    fn brute_telegraphs_windup_then_charge_then_recover() {
        let world = Floor;
        let surface = 48.0 * LAYER;
        let mut m = Mob::new("brute", 0.0, surface + 0.001, 0.0, 0.0);
        m.id = 9;
        m.on_ground = true;
        m.yaw = 0.0;
        let mut seen_windup = false;
        let mut seen_charge = false;
        let mut seen_recover = false;
        for _ in 0..240 {
            m.update(1.0 / 60.0, &world, 0.0, surface, -3.2, 0.8, false);
            match m.behavior_state {
                BehaviorState::Windup => seen_windup = true,
                BehaviorState::Charge => {
                    assert!(seen_windup, "charge started before the windup telegraph");
                    seen_charge = true;
                }
                BehaviorState::Recover => {
                    assert!(seen_charge, "recover started before the charge");
                    seen_recover = true;
                }
                _ => {}
            }
            if seen_recover {
                break;
            }
        }
        assert!(seen_windup && seen_charge && seen_recover, "brute states windup={seen_windup} charge={seen_charge} recover={seen_recover}");
    }

    #[test]
    fn skyjelly_pulse_rises_then_sinks() {
        let world = Floor;
        let mut m = Mob::new("skyjelly", 0.0, 52.0, 0.0, 0.0);
        m.id = 5;
        m.on_ground = false;
        m.cruise_y = 52.0;
        m.home = (0.0, 52.0, 0.0);
        let mut max_y = m.y;
        let mut min_after_peak = m.y;
        let mut peaked = false;
        for i in 0..90 {
            let before = m.y;
            m.update(1.0 / 60.0, &world, 80.0, 48.0 * LAYER, 80.0, 0.6, true);
            if m.y > max_y {
                max_y = m.y;
            }
            if m.y + 1e-4 < before && max_y > 52.15 {
                peaked = true;
            }
            if peaked {
                min_after_peak = min_after_peak.min(m.y);
            }
            let _ = i;
        }
        assert!(max_y > 52.2, "jelly never surged, peak {max_y}");
        assert!(peaked && min_after_peak < max_y - 0.08, "jelly never drifted down from {max_y} to {min_after_peak}");
    }

    #[test]
    fn cloudray_banks_into_a_figure_eight() {
        let world = Floor;
        let mut m = Mob::new("cloudray", 0.0, 56.0, 0.0, 0.0);
        m.id = 6;
        m.on_ground = false;
        m.home = (0.0, 56.0, 0.0);
        m.cruise_y = 56.0;
        let mut max_bank: f32 = 0.0;
        for _ in 0..180 {
            m.update(1.0 / 60.0, &world, 80.0, 50.0, 80.0, 0.0, true);
            max_bank = max_bank.max(m.bank_roll.abs());
        }
        assert!(max_bank > 0.04, "cloudray never rolled into a turn, bank {max_bank}");
    }

    #[test]
    fn guide_faces_the_player_within_six_metres() {
        let world = Floor;
        let surface = 48.0 * LAYER;
        let mut m = Mob::guide("Willow", "Hello", 0.0, surface + 0.001, 0.0);
        m.id = 2;
        m.yaw = 0.0;
        for _ in 0..45 {
            m.update(1.0 / 30.0, &world, 3.0, surface, 0.0, 0.0, true);
        }
        let want = (3.0f64).atan2(-0.0) as f32;
        let err = mob_ai::ang_delta(m.yaw, want).abs();
        assert!(err < 0.25, "guide yaw {} wanted {want} err {err}", m.yaw);
        let x0 = m.x;
        assert!((m.x - x0).abs() < 1e-9);
        assert!((m.speed - 0.0).abs() < 1e-6);
    }

    #[test]
    fn cliff_probe_keeps_ground_mobs_on_the_island() {
        let world = Cliff;
        let surface = 46.0 * LAYER;
        let mut m = Mob::new("mossback", 0.0, surface + 0.001, 0.0, std::f32::consts::FRAC_PI_2);
        m.id = 8;
        m.on_ground = true;
        m.yaw = std::f32::consts::FRAC_PI_2;
        for _ in 0..360 {
            m.update(1.0 / 60.0, &world, 40.0, surface, 40.0, 0.0, true);
            assert!(m.alive, "mossback fell into the cloud sea at y {}", m.y);
            assert!(m.y > surface - 1.0, "mossback dropped off the 5-layer cliff to {}", m.y);
            let (q, _) = cell_at(m.x, m.z);
            assert!(q <= 1, "mossback walked off the island to q={q} x={}", m.x);
        }
    }

    #[test]
    fn same_id_and_tick_replay_the_same_states() {
        let world = Floor;
        let surface = 48.0 * LAYER;
        let mut a = Mob::new("pebblebeak", 0.0, surface + 0.001, 0.0, 0.3);
        let mut b = Mob::new("pebblebeak", 0.0, surface + 0.001, 0.0, 0.3);
        a.id = 21;
        b.id = 21;
        a.on_ground = true;
        b.on_ground = true;
        for _ in 0..90 {
            a.update(1.0 / 60.0, &world, 12.0, surface, 4.0, 0.2, true);
            b.update(1.0 / 60.0, &world, 12.0, surface, 4.0, 0.2, true);
            assert_eq!(a.tick, b.tick);
            assert_eq!(a.behavior_state, b.behavior_state);
            assert!((a.x - b.x).abs() < 1e-12 && (a.z - b.z).abs() < 1e-12 && (a.yaw - b.yaw).abs() < 1e-6);
        }
    }

    struct Floor;
    impl Cells for Floor {
        fn get(&self, _q: i64, _r: i64, y: i32) -> u8 {
            if (40..48).contains(&y) { id::STONE } else { 0 }
        }
    }

    struct SlabFloor;
    impl Cells for SlabFloor {
        fn get(&self, _q: i64, _r: i64, y: i32) -> u8 {
            if y == 47 { id::STONE } else if y == 48 { id::STONE_SLAB } else { 0 }
        }
    }

    #[test]
    fn grounded_mob_holds_a_steady_height() {
        let world = Floor;
        let surface = 48.0 * LAYER;
        let mut m = Mob::new("mossback", 0.0, surface + 0.02, 0.0, 0.0);
        m.id = 3;
        m.on_ground = true;
        m.vy = 0.0;
        m.behavior_state = BehaviorState::Perch;
        m.state_timer = 8.0;
        for _ in 0..20 {
            m.update(1.0 / 30.0, &world, 80.0, surface, 80.0, 0.0, true);
        }
        let rest = m.y;
        for _ in 0..60 {
            m.update(1.0 / 30.0, &world, 80.0, surface, 80.0, 0.0, true);
            assert!(m.on_ground, "mob left the ground at y {}", m.y);
            assert!((m.y - rest).abs() < 1e-6, "vertical jitter {} vs {}", m.y, rest);
        }
        assert!((m.y - (surface + 0.001)).abs() < 0.01, "rest y {}", m.y);
    }

    #[test]
    fn grounded_mob_rests_on_a_slab() {
        let world = SlabFloor;
        let slab_top = 48.0 * LAYER + 0.5 * LAYER;
        let mut m = Mob::new("mossback", 0.0, slab_top + 0.4, 0.0, 0.0);
        m.behavior_state = BehaviorState::Perch;
        m.state_timer = 8.0;
        m.on_ground = false;
        m.vy = -2.0;
        for _ in 0..40 {
            m.update(1.0 / 30.0, &world, 80.0, slab_top, 80.0, 0.0, true);
        }
        assert!(m.on_ground, "y {}", m.y);
        assert!((m.y - (slab_top + 0.001)).abs() < 0.02, "slab rest y {}", m.y);
    }

    #[test]
    fn interpolation_follows_id_when_a_neighbour_despawns() {
        let mut store = MobStore::new();
        let a = store.push(Mob::new("woolhop", 0.0, 40.0, 0.0, 0.0));
        let b = store.push(Mob::new("pebblebeak", 10.0, 40.0, 0.0, 0.0));
        store.snapshot_prev();
        store.iter_mut().find(|m| m.id == a).unwrap().x = 1.0;
        store.iter_mut().find(|m| m.id == b).unwrap().x = 12.0;
        store.retain(|m| m.id != a);
        store.interpolate(0.5);
        let (x, _, _) = store.draw_pos(b);
        assert!((x - 11.0).abs() < 1e-9, "surviving mob jumped to {x}, expected its own midpoint 11");
        assert!(store.iter().all(|m| m.id != a));
    }

    struct Land;
    impl Cells for Land {
        fn get(&self, _q: i64, _r: i64, y: i32) -> u8 {
            if y == 40 { id::TURF } else { 0 }
        }
    }

    #[test]
    fn spawn_spot_stands_on_the_column_centre() {
        let world = Land;
        let (cx, cz) = center(0, 0);
        let spot = spawn_spot(&world, cx + 0.2, cz - 0.1).expect("open turf");
        assert!((spot.0 - cx).abs() < 1e-9 && (spot.2 - cz).abs() < 1e-9);
        let want_y = 41.0 * LAYER + 0.001;
        assert!((spot.1 - want_y).abs() < 1e-9, "y {}", spot.1);
        assert_eq!(spot.3, id::TURF);
        assert!(spawn_spot(&Empty, 0.0, 0.0).is_none(), "air is not a standing spot");
    }

    struct Partial {
        loaded: (i32, i32),
    }
    impl Cells for Partial {
        fn get(&self, q: i64, r: i64, y: i32) -> u8 {
            if chunk_of(q, r) != self.loaded {
                return 0;
            }
            if y == 40 { id::STONE } else { 0 }
        }
        fn column_loaded(&self, q: i64, r: i64) -> bool {
            chunk_of(q, r) == self.loaded
        }
    }

    #[test]
    fn unloaded_neighbours_freeze_physics_instead_of_falling() {
        let world = Partial { loaded: (0, 0) };
        let surface = 41.0 * LAYER + 0.001;
        let mut m = Mob::new("woolhop", 0.0, surface, 0.0, 0.0);
        m.on_ground = true;
        let y0 = m.y;
        for _ in 0..30 {
            m.update(1.0 / 30.0, &world, 80.0, surface, 80.0, 0.0, true);
        }
        assert!((m.y - y0).abs() < 1e-9, "mob fell through unloaded columns to {}", m.y);
        assert!(m.alive);
    }

    #[test]
    fn despawn_when_the_chunk_unloads_or_the_body_is_far() {
        let world = Partial { loaded: (0, 0) };
        let near = Mob::new("woolhop", 0.0, 41.0 * LAYER, 0.0, 0.0);
        assert!(!should_despawn(&near, &world, 0.0, 0.0));
        let far = Mob::new("woolhop", 90.0, 41.0 * LAYER, 0.0, 0.0);
        // 90 m is past 70 m, and that column is also unloaded in Partial.
        assert!(should_despawn(&far, &world, 0.0, 0.0));
        let whale = Mob::new("skywhale", 90.0, 50.0, 0.0, 0.0);
        assert!(!should_despawn(&whale, &LandAlways, 0.0, 0.0), "whales stay out to 140 m");
        let unloaded = Mob::new("woolhop", 40.0, 41.0 * LAYER, 0.0, 0.0);
        assert!(should_despawn(&unloaded, &world, 0.0, 0.0), "chunk unload despawns");
    }

    struct LandAlways;
    impl Cells for LandAlways {
        fn get(&self, _q: i64, _r: i64, y: i32) -> u8 {
            if y == 40 { id::TURF } else { 0 }
        }
    }

    fn yaw_metrics(kind: &'static str, world: &impl Cells, x: f64, y: f64, z: f64, yaw: f32, secs: f32) -> (u32, f32) {
        let mut m = Mob::new(kind, x, y, z, yaw);
        m.id = 17;
        m.on_ground = true;
        m.world_seed = 99;
        m.persona = crate::mob_ai::Persona::from_seed(99, 17, m.species);
        let dt = 1.0 / 60.0;
        let steps = (secs / dt) as i32;
        let mut last_sign = 0i32;
        let mut last_flip_t = -10.0f32;
        let mut flips = 0u32;
        let mut max_rate = 0.0f32;
        let mut t = 0.0f32;
        let mut prev = m.yaw;
        for _ in 0..steps {
            m.update(dt, world, 80.0, y, 80.0, 0.15, true);
            let d = mob_ai::ang_delta(prev, m.yaw);
            max_rate = max_rate.max(d.abs() / dt);
            if d.abs() > 10.0f32.to_radians() {
                let sign = if d > 0.0 { 1 } else { -1 };
                if last_sign != 0 && sign != last_sign && t - last_flip_t <= 0.5 {
                    flips += 1;
                }
                last_sign = sign;
                last_flip_t = t;
            }
            prev = m.yaw;
            t += dt;
        }
        (flips, max_rate)
    }

    #[test]
    fn ground_mobs_do_not_shake_yaw_on_flat_or_cliff() {
        let floor = Floor;
        let cliff = Cliff;
        let surface = 48.0 * LAYER;
        let cliff_y = 46.0 * LAYER;
        for kind in ["woolhop", "pebblebeak", "mossback", "mossturtle", "crystalbeetle", "islekit", "gloomling", "brute"] {
            let species = Species::from_kind(kind);
            let persona = crate::mob_ai::Persona::from_seed(99, 17, species);
            let limit = species.params().turn_rate * persona.turn_mul + 0.05;
            let (flat_flips, flat_rate) = yaw_metrics(kind, &floor, 0.0, surface + 0.001, 0.0, 0.3, 10.0);
            let (cliff_flips, cliff_rate) = yaw_metrics(kind, &cliff, 0.0, cliff_y + 0.001, 0.0, std::f32::consts::FRAC_PI_2, 10.0);
            assert_eq!(flat_flips, 0, "{kind} flat yaw flips {flat_flips}");
            assert_eq!(cliff_flips, 0, "{kind} cliff yaw flips {cliff_flips}");
            assert!(flat_rate <= limit, "{kind} flat yaw rate {flat_rate} > {limit}");
            assert!(cliff_rate <= limit, "{kind} cliff yaw rate {cliff_rate} > {limit}");
        }
    }

    #[test]
    fn woolhop_wanders_with_few_hops_and_no_double_hop() {
        let world = Floor;
        let surface = 48.0 * LAYER;
        let mut hop = Mob::new("woolhop", 0.0, surface + 0.001, 0.0, 0.0);
        hop.id = 11;
        hop.on_ground = true;
        let mut jumps = 0u32;
        let mut was_ground = true;
        let mut double = 0u32;
        let mut since_land = 99.0f32;
        for _ in 0..600 {
            hop.update(1.0 / 60.0, &world, 80.0, surface, 80.0, 0.0, true);
            if was_ground && !hop.on_ground {
                jumps += 1;
                if since_land < 0.12 {
                    double += 1;
                }
            }
            if hop.on_ground {
                since_land += 1.0 / 60.0;
            } else {
                since_land = 0.0;
            }
            was_ground = hop.on_ground;
        }
        assert!(jumps as f32 / 10.0 < 0.3, "jumps/s {}", jumps as f32 / 10.0);
        assert_eq!(double, 0, "woolhop double-hopped on landing");
    }

    fn coeff_var(values: &[f32]) -> f32 {
        let n = values.len() as f32;
        let mean = values.iter().sum::<f32>() / n;
        if mean.abs() < 1e-6 {
            return 0.0;
        }
        let var = values.iter().map(|v| (v - mean) * (v - mean)).sum::<f32>() / n;
        var.sqrt() / mean.abs()
    }

    #[test]
    fn eight_woolhops_diverge_over_two_minutes() {
        let world = Floor;
        let surface = 48.0 * LAYER;
        let mut store = MobStore::new();
        store.world_seed = 42;
        for i in 0..8 {
            let mut m = Mob::new("woolhop", (i as f64) * 1.4, surface + 0.001, 0.0, 0.0);
            m.on_ground = true;
            store.push(m);
        }
        let dt = 1.0 / 20.0;
        let steps = (120.0 / dt) as i32;
        let mut speeds = vec![0.0f32; 8];
        let mut idle = vec![0.0f32; 8];
        let mut turns = vec![0.0f32; 8];
        let mut prev_yaw = vec![0.0f32; 8];
        for (i, mob) in store.iter().enumerate() {
            prev_yaw[i] = mob.yaw;
        }
        for _ in 0..steps {
            store.update_all(dt, &world, &MobSense::at(80.0, surface, 80.0, 0.1, true));
            for (i, mob) in store.iter().enumerate() {
                speeds[i] += mob.vx.hypot(mob.vz) as f32;
                if !mob.walking {
                    idle[i] += 1.0;
                }
                if mob_ai::ang_delta(prev_yaw[i], mob.yaw).abs() > 0.08 {
                    turns[i] += 1.0;
                }
                prev_yaw[i] = mob.yaw;
            }
        }
        for i in 0..8 {
            speeds[i] /= steps as f32;
            idle[i] /= steps as f32;
            turns[i] /= 120.0;
        }
        let cv_speed = coeff_var(&speeds);
        let cv_idle = coeff_var(&idle);
        let cv_turn = coeff_var(&turns);
        assert!(cv_speed >= 0.15, "speed CV {cv_speed} speeds {speeds:?}");
        assert!(cv_idle >= 0.15, "idle CV {cv_idle} idle {idle:?}");
        assert!(cv_turn >= 0.15, "turn CV {cv_turn} turns {turns:?}");
    }

    #[test]
    fn same_world_seed_replays_identically() {
        let world = Floor;
        let surface = 48.0 * LAYER;
        let run = || {
            let mut store = MobStore::new();
            store.world_seed = 7;
            for i in 0..3 {
                let mut m = Mob::new("pebblebeak", i as f64 * 2.0, surface + 0.001, 0.5, 0.2);
                m.on_ground = true;
                store.push(m);
            }
            let sense = MobSense::at(12.0, surface, 4.0, 0.2, true);
            for _ in 0..180 {
                store.update_all(1.0 / 60.0, &world, &sense);
            }
            store.iter().map(|m| (m.id, m.x, m.z, m.yaw, m.behavior_state, m.tick)).collect::<Vec<_>>()
        };
        assert_eq!(run(), run());
    }

    /// Island top at layer 45 (surface 46), then a 5-layer drop for q > 1.
    struct Cliff;
    impl Cells for Cliff {
        fn get(&self, q: i64, _r: i64, y: i32) -> u8 {
            if q <= 1 {
                if y == 45 { id::TURF } else { 0 }
            } else if y == 40 {
                id::TURF
            } else {
                0
            }
        }
    }

    /// Flat stone at layer 47 (surface 48), then a one-layer rise for q >= 2.
    struct OneStep;
    impl Cells for OneStep {
        fn get(&self, q: i64, _r: i64, y: i32) -> u8 {
            if (40..48).contains(&y) {
                id::STONE
            } else if y == 48 && q >= 2 {
                id::STONE
            } else {
                0
            }
        }
    }

    /// Same approach as [`OneStep`], but the wall is two layers tall.
    struct TwoWall;
    impl Cells for TwoWall {
        fn get(&self, q: i64, _r: i64, y: i32) -> u8 {
            if (40..48).contains(&y) {
                id::STONE
            } else if (y == 48 || y == 49) && q >= 2 {
                id::STONE
            } else {
                0
            }
        }
    }

    fn walk_toward_step(kind: &'static str, world: &impl Cells, secs: f32) -> (Mob, f64) {
        let surface = 48.0 * LAYER;
        let mut m = Mob::new(kind, 0.0, surface + 0.001, 0.0, std::f32::consts::FRAC_PI_2);
        m.id = 31;
        m.on_ground = true;
        m.yaw = std::f32::consts::FRAC_PI_2;
        m.desired_yaw = m.yaw;
        m.behavior_state = BehaviorState::Cruise;
        m.state_timer = secs + 1.0;
        m.dest = Some((6.0, 0.0));
        let dt = 1.0 / 60.0;
        let steps = (secs / dt) as i32;
        let mut peak = m.y;
        for _ in 0..steps {
            m.dest = Some((6.0, 0.0));
            m.update(dt, world, 80.0, surface, 80.0, 0.0, true);
            peak = peak.max(m.y);
        }
        (m, peak)
    }

    #[test]
    fn woolhop_climbs_a_one_layer_step() {
        let world = OneStep;
        let high = 49.0 * LAYER;
        let (m, _) = walk_toward_step("woolhop", &world, 5.0);
        assert!(m.on_ground, "woolhop still airborne at y {}", m.y);
        assert!(m.y > high - 0.05, "woolhop stayed below the step: y {} high {high}", m.y);
        assert!(m.x > 2.4, "woolhop never reached the ledge, x {}", m.x);
    }

    #[test]
    fn mossback_climbs_a_one_layer_step_without_hop_vy() {
        assert!(Species::from_kind("mossback").params().hop_vy < 0.1);
        let world = OneStep;
        let high = 49.0 * LAYER;
        let (m, _) = walk_toward_step("mossback", &world, 6.0);
        assert!(m.on_ground, "mossback still airborne at y {}", m.y);
        assert!(m.y > high - 0.05, "mossback stayed below the step: y {} high {high}", m.y);
        assert!(m.x > 2.4, "mossback never reached the ledge, x {}", m.x);
    }

    #[test]
    fn two_layer_wall_is_not_climbed() {
        let world = TwoWall;
        let low = 48.0 * LAYER;
        let (m, peak) = walk_toward_step("woolhop", &world, 5.0);
        assert!(peak < low + LAYER * 0.55, "woolhop jumped a two-layer wall, peak {peak}");
        assert!(m.y < low + 0.35, "woolhop climbed a two-layer wall to y {}", m.y);
        let (q, _) = cell_at(m.x, m.z);
        assert!(q < 2, "woolhop entered the two-layer wall at q={q} y={}", m.y);
    }

    fn first_id(world_seed: u64, species: Species, follower: bool) -> u64 {
        for id in 1..20_000 {
            let p = crate::mob_ai::Persona::from_seed(world_seed, id, species);
            if species != Species::Woolhop {
                assert!(!p.follows_player, "{species:?} id {id} rolled follower");
                return id;
            }
            if p.follows_player == follower {
                return id;
            }
        }
        panic!("no woolhop id with follows_player={follower}");
    }

    fn spawn_kind(kind: &'static str, id: u64, x: f64, y: f64, z: f64, seed: u64) -> Mob {
        let mut m = Mob::new(kind, x, y, z, 0.2);
        m.id = id;
        m.on_ground = !m.is_flying();
        m.world_seed = seed;
        m.persona = crate::mob_ai::Persona::from_seed(seed, id, m.species);
        m.home = (x, y, z);
        m.cruise_y = y;
        m
    }

    fn dist_xz(m: &Mob, px: f64, pz: f64) -> f64 {
        (m.x - px).hypot(m.z - pz)
    }

    #[test]
    fn follower_trait_is_rare_and_woolhop_only() {
        let seed = 42u64;
        let n = 10_000u64;
        let mut wool = 0u32;
        for id in 1..=n {
            if crate::mob_ai::Persona::from_seed(seed, id, Species::Woolhop).follows_player {
                wool += 1;
            }
            for kind in [
                "pebblebeak", "mossback", "mossturtle", "crystalbeetle", "islekit", "gloomling",
                "brute", "skywhale", "cloudray", "skyjelly", "fairy", "guide",
            ] {
                let s = Species::from_kind(kind);
                assert!(
                    !crate::mob_ai::Persona::from_seed(seed, id, s).follows_player,
                    "{kind} id {id} rolled follower"
                );
            }
        }
        let share = wool as f32 / n as f32;
        assert!((share - 0.05).abs() <= 0.01, "woolhop follower share {share} ({wool}/{n})");
        let again = crate::mob_ai::Persona::from_seed(seed, 17, Species::Woolhop);
        let replay = crate::mob_ai::Persona::from_seed(seed, 17, Species::Woolhop);
        assert_eq!(again.follows_player, replay.follows_player);
    }

    fn no_approach_run(kind: &'static str, id: u64, treat: bool) {
        let world = Floor;
        let surface = 48.0 * LAYER;
        let y = if matches!(kind, "skywhale" | "cloudray" | "skyjelly" | "fairy") {
            surface + 8.0
        } else {
            surface + 0.001
        };
        let mut m = spawn_kind(kind, id, 0.0, y, 0.0, 11);
        let px = 6.0;
        let pz = 0.0;
        let start = dist_xz(&m, px, pz);
        let mut sense = MobSense::at(px, surface, pz, 0.12, true);
        if treat {
            sense.held = crate::mob_ai::ITEM_BERRIES;
        }
        let dt = 1.0 / 20.0;
        let steps = (60.0 / dt) as i32;
        let mut min_d = start;
        let mut ang_acc = 0.0f64;
        let mut prev_ang = (m.z - pz).atan2(m.x - px);
        let mut dist_sum = 0.0;
        let mut dist_sq = 0.0;
        for _ in 0..steps {
            m.update_with(dt, &world, &sense, &[]);
            let d = dist_xz(&m, px, pz);
            min_d = min_d.min(d);
            dist_sum += d;
            dist_sq += d * d;
            let ang = (m.z - pz).atan2(m.x - px);
            let mut da = ang - prev_ang;
            if da > std::f64::consts::PI {
                da -= std::f64::consts::TAU;
            } else if da < -std::f64::consts::PI {
                da += std::f64::consts::TAU;
            }
            ang_acc += da.abs();
            prev_ang = ang;
        }
        let end = dist_xz(&m, px, pz);
        let mean = dist_sum / steps as f64;
        let var = (dist_sq / steps as f64 - mean * mean).max(0.0);
        let std = var.sqrt();
        assert!(
            end + 0.55 >= start,
            "{kind} id {id} treat={treat} ended closer: start {start:.2} end {end:.2} min {min_d:.2}"
        );
        assert!(
            min_d + 0.55 >= start || start < 2.6,
            "{kind} id {id} treat={treat} closed in: start {start:.2} min {min_d:.2}"
        );
        let circled = ang_acc > 4.0 * std::f64::consts::PI && std < 1.35 && mean > 3.0 && mean < 9.5;
        assert!(!circled, "{kind} id {id} circled the player (arc {ang_acc:.2} std {std:.2} mean {mean:.2})");
    }

    #[test]
    fn non_followers_never_approach_or_circle_the_player() {
        let seed = 11u64;
        let wool = first_id(seed, Species::Woolhop, false);
        no_approach_run("woolhop", wool, false);
        no_approach_run("woolhop", wool, true);
        for kind in [
            "pebblebeak", "mossback", "mossturtle", "crystalbeetle", "islekit", "skywhale",
            "cloudray", "skyjelly", "fairy", "guide",
        ] {
            let id = first_id(seed, Species::from_kind(kind), false);
            no_approach_run(kind, id, false);
            no_approach_run(kind, id, true);
        }
    }

    #[test]
    fn follower_woolhop_trails_then_loses_interest_when_player_leaves() {
        let world = Floor;
        let surface = 48.0 * LAYER;
        let seed = 11u64;
        let id = first_id(seed, Species::Woolhop, true);
        let mut m = spawn_kind("woolhop", id, 0.0, surface + 0.001, 0.0, seed);
        assert!(m.persona.follows_player);
        let mut px = 6.0;
        let pz = 0.0;
        let dt = 1.0 / 20.0;
        let mut held = false;
        let mut hold_ok = 0u32;
        for _ in 0..((45.0 / dt) as i32) {
            let sense = MobSense::at(px, surface, pz, 0.12, true);
            m.update_with(dt, &world, &sense, &[]);
            let d = dist_xz(&m, px, pz);
            if d <= 5.15 && d >= 2.35 {
                hold_ok += 1;
                held = true;
            }
        }
        assert!(held, "follower never reached the 2.5-5 m band, dist {}", dist_xz(&m, px, pz));
        assert!(hold_ok > 8, "follower did not hold the band, ticks {hold_ok}");
        px = 28.0;
        let leave = dist_xz(&m, px, pz);
        for _ in 0..((20.0 / dt) as i32) {
            let sense = MobSense::at(px, surface, pz, 0.12, true);
            m.update_with(dt, &world, &sense, &[]);
        }
        let after = dist_xz(&m, px, pz);
        assert!(
            after + 0.4 >= leave.min(12.0) || after > 10.0,
            "follower kept chasing after the player left: leave {leave:.2} after {after:.2}"
        );
        assert!(after > 8.0, "follower closed back in after the player moved far, dist {after:.2}");
    }

    struct Habitat;
    impl Cells for Habitat {
        fn get(&self, q: i64, r: i64, y: i32) -> u8 {
            if y == 47 {
                if q == 6 && r == 0 { id::WATER } else { id::TURF }
            } else if y == 48 && q == 6 && r == 0 {
                id::WATER
            } else if (q == -3 && r == 1) && (48..=51).contains(&y) {
                id::HEARTWOOD
            } else if (q == -3 && r == 1) && (y == 52 || y == 53) {
                id::CANOPY
            } else if y == 48 && q == 2 && r == 0 {
                id::BLOOM
            } else {
                0
            }
        }
    }

    fn fly_y(kind: &str, surface: f64) -> f64 {
        if matches!(kind, "skywhale" | "cloudray" | "skyjelly" | "fairy") { surface + 8.0 } else { surface + 0.001 }
    }

    #[test]
    fn each_species_shows_four_states_in_five_minutes() {
        let world = Habitat;
        let surface = 48.0 * LAYER;
        let kinds = [
            "woolhop", "pebblebeak", "mossback", "mossturtle", "crystalbeetle", "islekit",
            "gloomling", "brute", "skywhale", "cloudray", "skyjelly", "fairy", "guide",
        ];
        let dt = 1.0 / 10.0;
        let steps = (300.0 / dt) as i32;
        for (i, kind) in kinds.iter().enumerate() {
            let y = fly_y(kind, surface);
            let mut m = spawn_kind(kind, 20 + i as u64, 0.0, y, 0.0, 5);
            let mut seen = std::collections::BTreeSet::new();
            for s in 0..steps {
                let t = s as f32 * dt;
                let dusk = if *kind == "gloomling" {
                    if t < 150.0 { 0.48 } else { 0.88 }
                } else if t < 120.0 {
                    0.12
                } else if t < 180.0 {
                    0.62
                } else {
                    0.88
                };
                let peaceful = !matches!(*kind, "gloomling" | "brute");
                let (px, pz) = if matches!(*kind, "gloomling" | "brute") && t > 180.0 {
                    (12.0, 0.0)
                } else {
                    (40.0, 40.0)
                };
                let sense = MobSense {
                    px, py: surface, pz, player_speed: 0.0, crouching: false,
                    sprinting: false, held: 0, dusk, peaceful, raining: t > 200.0 && t < 230.0,
                };
                m.update_with(dt, &world, &sense, &[]);
                seen.insert(m.behavior_state);
            }
            assert!(
                seen.len() >= 4,
                "{kind} only showed {} states: {seen:?}",
                seen.len()
            );
        }
    }

    #[test]
    fn eight_woolhops_diverge_in_time_in_state() {
        let world = Habitat;
        let surface = 48.0 * LAYER;
        let mut store = MobStore::new();
        store.world_seed = 42;
        for i in 0..8 {
            let mut m = Mob::new("woolhop", (i as f64) * 1.5, surface + 0.001, 0.2, 0.0);
            m.on_ground = true;
            store.push(m);
        }
        let dt = 1.0 / 10.0;
        let steps = (180.0 / dt) as i32;
        let mut times = vec![std::collections::HashMap::<BehaviorState, f32>::new(); 8];
        for s in 0..steps {
            let dusk = if s < steps / 2 { 0.15 } else { 0.86 };
            store.update_all(dt, &world, &MobSense {
                px: 50.0, py: surface, pz: 50.0, player_speed: 0.0, crouching: false,
                sprinting: false, held: 0, dusk, peaceful: true, raining: false,
            });
            for (i, mob) in store.iter().enumerate() {
                *times[i].entry(mob.behavior_state).or_insert(0.0) += dt;
            }
        }
        let mut states = std::collections::BTreeSet::new();
        for row in &times {
            states.extend(row.keys().copied());
        }
        let mut best: f32 = 0.0;
        for st in states {
            let vals: Vec<f32> = times.iter().map(|row| *row.get(&st).unwrap_or(&0.0)).collect();
            let mean = vals.iter().sum::<f32>() / 8.0;
            if mean < 1.0 {
                continue;
            }
            best = best.max(coeff_var(&vals));
        }
        assert!(best >= 0.2, "time-in-state CV {best}");
    }

    #[test]
    fn panic_runs_in_changing_directions_for_three_to_five_seconds() {
        let world = Floor;
        let surface = 48.0 * LAYER;
        let mut m = spawn_kind("woolhop", 11, 0.0, surface + 0.001, 0.0, 3);
        m.hurt(1.0);
        assert!(m.panic >= 3.0 && m.panic <= 5.0, "panic duration {}", m.panic);
        let dt = 1.0 / 20.0;
        let mut headings = Vec::new();
        let mut t = 0.0f32;
        let mut last = m.desired_yaw;
        while m.panic > 0.05 && t < 6.0 {
            let sense = MobSense {
                px: 30.0, py: surface, pz: 30.0, player_speed: 0.0, crouching: false,
                sprinting: false, held: 0, dusk: 0.1, peaceful: false, raining: false,
            };
            m.update_with(dt, &world, &sense, &[]);
            if mob_ai::ang_delta(last, m.desired_yaw).abs() > 0.45 {
                headings.push(m.desired_yaw);
                last = m.desired_yaw;
            }
            t += dt;
        }
        assert!(t >= 2.8 && t <= 5.3, "panic lasted {t}s");
        assert!(headings.len() >= 2, "panic heading changes {}", headings.len());
    }

    #[test]
    fn sleep_follows_day_and_night() {
        let world = Habitat;
        let surface = 48.0 * LAYER;
        let dt = 1.0 / 10.0;
        let mut wool = spawn_kind("woolhop", first_id(11, Species::Woolhop, false), 0.0, surface + 0.001, 0.0, 11);
        let mut kit = spawn_kind("islekit", 8, 1.0, surface + 0.001, 0.0, 11);
        let mut wool_slept_night = false;
        let mut wool_slept_day = false;
        let mut kit_slept_day = false;
        let mut kit_slept_night = false;
        for _ in 0..80 {
            wool.update_with(dt, &world, &MobSense {
                px: 40.0, py: surface, pz: 40.0, player_speed: 0.0, crouching: false,
                sprinting: false, held: 0, dusk: 0.9, peaceful: true, raining: false,
            }, &[]);
            kit.update_with(dt, &world, &MobSense {
                px: 40.0, py: surface, pz: 40.0, player_speed: 0.0, crouching: false,
                sprinting: false, held: 0, dusk: 0.1, peaceful: true, raining: false,
            }, &[]);
            wool_slept_night |= wool.behavior_state == BehaviorState::Sleep;
            kit_slept_day |= kit.behavior_state == BehaviorState::Sleep;
        }
        wool.rest_cd = 0.0;
        kit.rest_cd = 0.0;
        for _ in 0..80 {
            wool.update_with(dt, &world, &MobSense {
                px: 40.0, py: surface, pz: 40.0, player_speed: 0.0, crouching: false,
                sprinting: false, held: 0, dusk: 0.1, peaceful: true, raining: false,
            }, &[]);
            kit.update_with(dt, &world, &MobSense {
                px: 40.0, py: surface, pz: 40.0, player_speed: 0.0, crouching: false,
                sprinting: false, held: 0, dusk: 0.9, peaceful: true, raining: false,
            }, &[]);
            wool_slept_day |= wool.behavior_state == BehaviorState::Sleep;
            kit_slept_night |= kit.behavior_state == BehaviorState::Sleep;
        }
        assert!(wool_slept_night, "diurnal woolhop never slept at Dusktide");
        assert!(!wool_slept_day, "diurnal woolhop slept at Lighttide");
        assert!(kit_slept_day, "nocturnal islekit never slept at Lighttide");
        assert!(!kit_slept_night, "nocturnal islekit slept at Dusktide");
        wool.behavior_state = BehaviorState::Sleep;
        wool.update_with(dt, &world, &MobSense {
            px: wool.x + 1.0, py: surface, pz: wool.z, player_speed: 5.0, crouching: false,
            sprinting: true, held: 0, dusk: 0.9, peaceful: true, raining: false,
        }, &[]);
        assert_ne!(wool.behavior_state, BehaviorState::Sleep, "startled woolhop stayed asleep");
    }

}
