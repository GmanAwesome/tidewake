//! Per-species movement AI for Tidewake creatures.
//!
//! Each of the thirteen kinds runs its own state machine. Decisions are
//! deterministic from `(mob.id, tick)`. Ground bodies share cliff-probing and
//! hex-corner unstuck; fliers keep a soft clearance above loaded island tops.

use crate::config::{CLOUD_SEA, HEX, LAYER, SQ3};
use crate::hex::{cell_at, hex_distance, DIRS};
use crate::materials::{self, id};
use crate::mobs::Mob;
use crate::player::Cells;

pub mod control;
pub mod persona;

pub use persona::{Fidget, Persona, Quirk};

/// Held duskberries. Matches `craft::BERRIES`.
pub const ITEM_BERRIES: u16 = 266;
/// Held skywheat grain. Matches `craft::WHEAT`.
pub const ITEM_WHEAT: u16 = 315;
/// Held glimmer motes.
pub const ITEM_GLIMMER: u16 = 263;

const HEX_STEP: f64 = HEX * SQ3;
const TAU: f32 = std::f32::consts::TAU;
const HEX60: f32 = std::f32::consts::FRAC_PI_3;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Species {
    Woolhop,
    Pebblebeak,
    Mossback,
    Mossturtle,
    Crystalbeetle,
    Islekit,
    Gloomling,
    Brute,
    Skywhale,
    Cloudray,
    Skyjelly,
    Fairy,
    Guide,
}

impl Species {
    pub fn from_kind(kind: &str) -> Self {
        match kind {
            "woolhop" => Self::Woolhop,
            "pebblebeak" => Self::Pebblebeak,
            "mossback" => Self::Mossback,
            "mossturtle" => Self::Mossturtle,
            "crystalbeetle" => Self::Crystalbeetle,
            "islekit" => Self::Islekit,
            "gloomling" => Self::Gloomling,
            "brute" => Self::Brute,
            "skywhale" => Self::Skywhale,
            "cloudray" => Self::Cloudray,
            "skyjelly" => Self::Skyjelly,
            "fairy" => Self::Fairy,
            "guide" => Self::Guide,
            _ => Self::Woolhop,
        }
    }

    pub fn kind_str(self) -> &'static str {
        match self {
            Self::Woolhop => "woolhop",
            Self::Pebblebeak => "pebblebeak",
            Self::Mossback => "mossback",
            Self::Mossturtle => "mossturtle",
            Self::Crystalbeetle => "crystalbeetle",
            Self::Islekit => "islekit",
            Self::Gloomling => "gloomling",
            Self::Brute => "brute",
            Self::Skywhale => "skywhale",
            Self::Cloudray => "cloudray",
            Self::Skyjelly => "skyjelly",
            Self::Fairy => "fairy",
            Self::Guide => "guide",
        }
    }

    pub fn flying(self) -> bool {
        matches!(self, Self::Skywhale | Self::Cloudray | Self::Skyjelly | Self::Fairy)
    }

    pub fn ground(self) -> bool {
        !self.flying() && self != Self::Guide
    }

    pub fn params(self) -> AiParams {
        params(self)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum BehaviorState {
    Idle,
    Graze,
    Hop,
    Perch,
    Dart,
    Circle,
    Stalk,
    Windup,
    Charge,
    Recover,
    ShellHide,
    Flock,
    Flee,
    Orbit,
    Cruise,
    Pulse,
}

#[derive(Clone, Copy, Debug)]
pub struct AiParams {
    pub cruise_speed: f32,
    pub flee_speed: f32,
    pub turn_rate: f32,
    pub hop_vy: f64,
    pub cliff_probe: f64,
    pub cliff_drop: f64,
    pub shy: f32,
    pub notice: f32,
}

const fn params(species: Species) -> AiParams {
    match species {
        Species::Woolhop => AiParams {
            cruise_speed: 1.6, flee_speed: 3.4, turn_rate: 6.0, hop_vy: 3.5,
            cliff_probe: 1.8, cliff_drop: 2.2, shy: 5.0, notice: 10.0,
        },
        Species::Pebblebeak => AiParams {
            cruise_speed: 1.9, flee_speed: 3.6, turn_rate: 10.0, hop_vy: 3.2,
            cliff_probe: 1.6, cliff_drop: 2.0, shy: 6.0, notice: 9.0,
        },
        Species::Mossback => AiParams {
            cruise_speed: 0.8, flee_speed: 0.8, turn_rate: 2.2, hop_vy: 0.0,
            cliff_probe: 1.7, cliff_drop: 2.4, shy: 0.0, notice: 12.0,
        },
        Species::Mossturtle => AiParams {
            cruise_speed: 0.55, flee_speed: 0.55, turn_rate: 2.0, hop_vy: 0.0,
            cliff_probe: 1.6, cliff_drop: 2.4, shy: 5.5, notice: 8.0,
        },
        Species::Crystalbeetle => AiParams {
            cruise_speed: 2.4, flee_speed: 4.2, turn_rate: 14.0, hop_vy: 0.0,
            cliff_probe: 1.5, cliff_drop: 2.0, shy: 4.5, notice: 7.0,
        },
        Species::Islekit => AiParams {
            cruise_speed: 2.2, flee_speed: 4.0, turn_rate: 8.0, hop_vy: 4.4,
            cliff_probe: 1.8, cliff_drop: 2.2, shy: 8.0, notice: 12.0,
        },
        Species::Gloomling => AiParams {
            cruise_speed: 2.9, flee_speed: 2.9, turn_rate: 7.0, hop_vy: 0.0,
            cliff_probe: 1.8, cliff_drop: 2.2, shy: 0.0, notice: 18.0,
        },
        Species::Brute => AiParams {
            cruise_speed: 2.2, flee_speed: 2.2, turn_rate: 3.4, hop_vy: 0.0,
            cliff_probe: 2.0, cliff_drop: 2.6, shy: 0.0, notice: 18.0,
        },
        Species::Skywhale => AiParams {
            cruise_speed: 0.55, flee_speed: 0.55, turn_rate: 0.7, hop_vy: 0.0,
            cliff_probe: 0.0, cliff_drop: 0.0, shy: 0.0, notice: 40.0,
        },
        Species::Cloudray => AiParams {
            cruise_speed: 0.95, flee_speed: 0.95, turn_rate: 1.6, hop_vy: 0.0,
            cliff_probe: 0.0, cliff_drop: 0.0, shy: 0.0, notice: 30.0,
        },
        Species::Skyjelly => AiParams {
            cruise_speed: 0.65, flee_speed: 0.65, turn_rate: 1.4, hop_vy: 0.0,
            cliff_probe: 0.0, cliff_drop: 0.0, shy: 0.0, notice: 16.0,
        },
        Species::Fairy => AiParams {
            cruise_speed: 1.35, flee_speed: 1.8, turn_rate: 8.0, hop_vy: 0.0,
            cliff_probe: 0.0, cliff_drop: 0.0, shy: 0.0, notice: 10.0,
        },
        Species::Guide => AiParams {
            cruise_speed: 0.0, flee_speed: 0.0, turn_rate: 3.0, hop_vy: 0.0,
            cliff_probe: 0.0, cliff_drop: 0.0, shy: 0.0, notice: 6.0,
        },
    }
}

/// Player and world cues the brain is allowed to see this tick.
#[derive(Clone, Copy, Debug)]
pub struct MobSense {
    pub px: f64,
    pub py: f64,
    pub pz: f64,
    pub player_speed: f32,
    pub crouching: bool,
    pub sprinting: bool,
    pub held: u16,
    pub dusk: f32,
    pub peaceful: bool,
}

impl MobSense {
    pub fn at(px: f64, py: f64, pz: f64, dusk: f32, peaceful: bool) -> Self {
        Self {
            px, py, pz,
            player_speed: 0.0,
            crouching: false,
            sprinting: false,
            held: 0,
            dusk,
            peaceful,
        }
    }

    pub fn holds_treat(self) -> bool {
        self.held == ITEM_BERRIES || self.held == ITEM_WHEAT
    }

    pub fn holds_glimmer(self) -> bool {
        self.held == ITEM_GLIMMER
    }
}

/// Nearby creature snapshot used for herds, flocks, and chain-scatter.
#[derive(Clone, Copy, Debug)]
pub struct HerdMate {
    pub id: u64,
    pub species: Species,
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub fleeing: bool,
}

#[derive(Clone, Copy, Debug)]
pub enum Vertical {
    Ground,
    Launch(f64),
    Glide { vy: f64 },
    Fly { target_y: f64, gain: f64, steer: f64 },
    Pulse { vy: f64 },
    Hold,
}

#[derive(Clone, Copy, Debug)]
pub struct Drive {
    pub yaw: f32,
    pub look: f32,
    pub speed: f32,
    pub vertical: Vertical,
    pub freeze: bool,
}

impl Drive {
    fn ground(yaw: f32, speed: f32) -> Self {
        Self { yaw, look: yaw, speed, vertical: Vertical::Ground, freeze: false }
    }

    fn with_look(mut self, look: f32) -> Self {
        self.look = look;
        self
    }
}

/// Deterministic 0..1 sample from `(id, tick, salt)`.
pub fn rand01(id: u64, tick: u32, salt: u32) -> f32 {
    rand_seeded(0, id, tick, salt)
}

/// Same mixer as [`rand01`], with the sky seed folded in.
pub fn rand_seeded(world_seed: u64, id: u64, tick: u32, salt: u32) -> f32 {
    let mut z = world_seed.wrapping_mul(0xD6E8_FEB8_6659_FD93)
        ^ id.wrapping_mul(0x9E37_79B9_7F4A_7C15)
        ^ (tick as u64).wrapping_mul(0xBF58_476D_1CE4_E5B9)
        ^ (salt as u64).wrapping_mul(0x94D0_49BB_1331_11EB);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^= z >> 31;
    ((z >> 40) as f32) / ((1u32 << 24) as f32)
}

fn rng(mob: &Mob, salt: u32) -> f32 {
    rand_seeded(mob.world_seed, mob.id, mob.tick, salt)
}

pub fn yaw_toward(from_x: f64, from_z: f64, to_x: f64, to_z: f64) -> f32 {
    (to_x - from_x).atan2(-(to_z - from_z)) as f32
}

pub fn wrap_yaw(yaw: f32) -> f32 {
    yaw.rem_euclid(TAU)
}

pub fn ang_delta(from: f32, to: f32) -> f32 {
    let mut d = wrap_yaw(to) - wrap_yaw(from);
    if d > std::f32::consts::PI {
        d -= TAU;
    } else if d < -std::f32::consts::PI {
        d += TAU;
    }
    d
}

pub fn turn_toward(yaw: f32, target: f32, rate: f32, dt: f32) -> f32 {
    let d = ang_delta(yaw, target);
    let max = (rate * dt).max(0.0);
    wrap_yaw(yaw + d.clamp(-max, max))
}

pub fn snap_hex_yaw(yaw: f32) -> f32 {
    wrap_yaw((yaw / HEX60).round() * HEX60)
}

pub fn facing(yaw: f32) -> (f64, f64) {
    (yaw.sin() as f64, -yaw.cos() as f64)
}

/// Advance one AI tick. Writes animation tells onto `mob` and returns the drive.
pub fn think<W: Cells + ?Sized>(
    mob: &mut Mob,
    dt: f32,
    world: &W,
    sense: &MobSense,
    herd: &[HerdMate],
) -> Drive {
    ensure_persona(mob);
    mob.tick = mob.tick.wrapping_add(1);
    mob.state_timer = (mob.state_timer - dt).max(0.0);
    decay_tells(mob, dt);
    tick_fidget(mob, dt);

    let mut drive = match mob.species {
        Species::Woolhop => woolhop(mob, dt, world, sense, herd),
        Species::Pebblebeak => pebblebeak(mob, dt, world, sense),
        Species::Mossback => mossback(mob, dt, world, sense),
        Species::Mossturtle => mossturtle(mob, dt, world, sense),
        Species::Crystalbeetle => crystalbeetle(mob, dt, world, sense),
        Species::Islekit => islekit(mob, dt, sense),
        Species::Gloomling => gloomling(mob, dt, world, sense),
        Species::Brute => brute(mob, dt, sense),
        Species::Skywhale => skywhale(mob, dt, world, sense),
        Species::Cloudray => cloudray(mob, dt, world, sense),
        Species::Skyjelly => skyjelly(mob, dt, world, sense, herd),
        Species::Fairy => fairy(mob, dt, world, sense),
        Species::Guide => guide(mob, dt, sense),
    };

    if mob.species.ground() && !drive.freeze {
        let cruise = drive.speed.max(mob.species.params().cruise_speed * 0.4);
        control::apply_controls(world, mob, &mut drive, cruise);
    }
    if mob.species.ground() && !drive.freeze && mob.on_ground {
        apply_ground_safeguards(mob, dt, world, &mut drive);
    }
    if mob.species.flying() {
        apply_flier_clearance(mob, world, &mut drive);
    }
    if !drive.freeze {
        drive.speed *= mob.persona.speed_mul;
    }
    paint_tells(mob, dt, &drive);
    apply_fidget_tells(mob, &mut drive);
    mob.desired_yaw = drive.yaw;
    mob.look_yaw = drive.look;
    drive
}

fn ensure_persona(mob: &mut Mob) {
    let want = persona::Persona::from_seed(mob.world_seed, mob.id, mob.species);
    if mob.persona.seed != want.seed {
        mob.persona = want;
        mob.seed = ((want.seed >> 40) as f32) / ((1u32 << 24) as f32);
        if mob.seed < 0.05 {
            mob.seed = 0.05;
        }
    }
}

fn tick_fidget(mob: &mut Mob, dt: f32) {
    mob.fidget_hold = (mob.fidget_hold - dt).max(0.0);
    if mob.fidget_hold <= 0.0 {
        mob.fidget = None;
    }
    let idle = matches!(
        mob.behavior_state,
        BehaviorState::Idle | BehaviorState::Graze | BehaviorState::Perch
    );
    if !idle {
        return;
    }
    mob.fidget_timer -= dt;
    if mob.fidget_timer <= 0.0 {
        let next = persona::pick_fidget(mob.species, mob.persona.seed, mob.tick, mob.fidget);
        mob.fidget = Some(next);
        mob.fidget_hold = 0.45 + rng(mob, 90) * 0.55;
        mob.fidget_timer = 2.0 + rng(mob, 91) * 4.0;
    }
}

fn apply_fidget_tells(mob: &mut Mob, drive: &mut Drive) {
    let Some(fidget) = mob.fidget else { return };
    if mob.fidget_hold <= 0.0 {
        return;
    }
    match fidget {
        persona::Fidget::HeadShake => {
            drive.look = wrap_yaw(mob.yaw + (mob.t * 14.0).sin() * 0.45);
        }
        persona::Fidget::LookAround => {
            drive.look = wrap_yaw(mob.yaw + (mob.t * 1.6 + mob.persona.anim_phase).sin() * 0.7);
        }
        persona::Fidget::Sniff => {
            mob.squash = 0.96;
        }
        persona::Fidget::Sit | persona::Fidget::Lie => {
            mob.squash = if matches!(fidget, persona::Fidget::Lie) { 0.78 } else { 0.88 };
        }
        persona::Fidget::EarFlick | persona::Fidget::TailSwish => {
            mob.wing_phase += 0.2;
        }
    }
}

fn decay_tells(mob: &mut Mob, dt: f32) {
    mob.squash += (1.0 - mob.squash) * (8.0 * dt).min(1.0);
    mob.tuck_amount += (0.0 - mob.tuck_amount) * (6.0 * dt).min(1.0);
    mob.bank_roll *= (1.0 - 2.4 * dt).max(0.0);
    mob.cliff_hold = (mob.cliff_hold - dt).max(0.0);
    mob.interest_hold = (mob.interest_hold - dt).max(0.0);
    mob.flock_hold = (mob.flock_hold - dt).max(0.0);
    mob.jump_cd = (mob.jump_cd - dt).max(0.0);
    mob.hop_cd = (mob.hop_cd - dt).max(0.0);
}

fn set_dest(mob: &mut Mob, x: f64, z: f64) {
    mob.dest = Some((x, z));
}

fn dest_along(mob: &Mob, yaw: f32, dist: f64) -> (f64, f64) {
    let (fx, fz) = facing(yaw);
    (mob.x + fx * dist, mob.z + fz * dist)
}

fn face(mob: &mut Mob, yaw: f32) {
    mob.desired_yaw = wrap_yaw(yaw);
}

fn roll_on_enter(mob: &mut Mob, salt: u32) -> f32 {
    let r = rng(mob, salt);
    mob.ai_roll = r;
    r
}

fn enter(mob: &mut Mob, state: BehaviorState, duration: f32) {
    mob.behavior_state = state;
    let scale = if matches!(state, BehaviorState::Idle | BehaviorState::Graze | BehaviorState::Perch) {
        mob.persona.idle_mul
    } else {
        1.0
    };
    mob.state_timer = (duration * scale).max(0.05);
    mob.think = mob.state_timer;
}

fn woolhop<W: Cells + ?Sized>(
    mob: &mut Mob,
    dt: f32,
    world: &W,
    sense: &MobSense,
    herd: &[HerdMate],
) -> Drive {
    let p = mob.species.params();
    let dist = player_dist(mob, sense);
    let spooked_friend = herd.iter().any(|m| {
        m.id != mob.id && m.species == Species::Woolhop && m.fleeing && (m.x - mob.x).hypot(m.z - mob.z) < 8.0
    });
    if (dist < p.shy as f64 && (sense.sprinting || sense.player_speed > 5.0)) || spooked_friend || mob.panic > 0.0 {
        if mob.behavior_state != BehaviorState::Flee {
            enter(mob, BehaviorState::Flee, 1.4 + rng(mob, 1) * 0.8);
            roll_on_enter(mob, 2);
            mob.panic = mob.panic.max(1.2);
            mob.startle_hopped = false;
        }
    }

    if mob.behavior_state == BehaviorState::Flee {
        let away = yaw_toward(sense.px, sense.pz, mob.x, mob.z)
            + (mob.ai_roll - 0.5) * 0.7;
        let (dx, dz) = dest_along(mob, away, 6.0);
        set_dest(mob, dx, dz);
        if mob.state_timer <= 0.0 {
            enter(mob, BehaviorState::Graze, 1.2);
            mob.startle_hopped = false;
        }
        let mut drive = Drive::ground(away, p.flee_speed);
        if !mob.startle_hopped && mob.on_ground {
            drive.vertical = Vertical::Launch(p.hop_vy);
            mob.startle_hopped = true;
            mob.hop_cd = 5.0;
        }
        return drive;
    }

    if sense.holds_treat() && dist < 9.0 {
        let toward = yaw_toward(mob.x, mob.z, sense.px, sense.pz);
        if dist > 1.6 {
            enter(mob, BehaviorState::Cruise, 0.6);
            set_dest(mob, sense.px, sense.pz);
            return Drive::ground(toward, p.cruise_speed * 1.15);
        }
        mob.dest = None;
        enter(mob, BehaviorState::Graze, 0.7);
        return Drive::ground(toward, 0.0).with_look(toward);
    }

    let herd_near = herd_centroid(mob, herd, Species::Woolhop, 11.0);
    if let Some((cx, cz, n)) = herd_near {
        if n >= 1 {
            if mob.flock_hold <= 0.0 {
                mob.flock_x = cx;
                mob.flock_z = cz;
                mob.flock_hold = 0.85;
            }
            let spread = (mob.x - mob.flock_x).hypot(mob.z - mob.flock_z);
            if spread > 4.5 && mob.behavior_state != BehaviorState::Flock {
                enter(mob, BehaviorState::Flock, 1.4);
            }
            if spread < 3.2 && mob.behavior_state == BehaviorState::Flock {
                enter(mob, BehaviorState::Graze, 1.6);
                mob.dest = None;
            }
            if mob.behavior_state == BehaviorState::Flock {
                set_dest(mob, mob.flock_x, mob.flock_z);
                if mob.state_timer <= 0.0 {
                    enter(mob, BehaviorState::Cruise, 1.2);
                }
                return Drive::ground(yaw_toward(mob.x, mob.z, mob.flock_x, mob.flock_z), p.cruise_speed);
            }
        }
    }

    let happy = sense.dusk < 0.35
        && on_graze(world, mob)
        && herd_near.map(|(_, _, n)| n >= 1).unwrap_or(false)
        && mob.hop_cd <= 0.0
        && mob.on_ground
        && matches!(mob.behavior_state, BehaviorState::Graze | BehaviorState::Idle);

    match mob.behavior_state {
        BehaviorState::Cruise | BehaviorState::Hop => {
            if mob.dest.is_none() || control::arrived(mob, mob.dest.unwrap()) || mob.state_timer <= 0.0 {
                let graze = on_graze(world, mob) && rng(mob, 3) < 0.55;
                if graze {
                    enter(mob, BehaviorState::Graze, 1.4 + rng(mob, 4) * 1.6);
                } else {
                    enter(mob, BehaviorState::Idle, 0.8 + rng(mob, 5) * 1.4);
                }
                mob.dest = None;
                Drive::ground(mob.desired_yaw, 0.0)
            } else {
                Drive::ground(mob.desired_yaw, p.cruise_speed)
            }
        }
        BehaviorState::Graze | BehaviorState::Idle => {
            if happy {
                mob.hop_cd = 5.0 + rng(mob, 42) * 3.0;
                let mut drive = Drive::ground(mob.desired_yaw, 0.0);
                drive.vertical = Vertical::Launch(p.hop_vy);
                return drive;
            }
            if mob.state_timer <= 0.0 {
                let turn = (rng(mob, 6) - 0.5) * 1.8;
                face(mob, mob.desired_yaw + turn);
                tether_yaw(mob);
                enter(mob, BehaviorState::Cruise, 1.6 + rng(mob, 43) * 1.8);
                let (dx, dz) = dest_along(mob, mob.desired_yaw, 2.4 + rng(mob, 44) as f64 * 2.2);
                set_dest(mob, dx, dz);
            }
            let _ = dt;
            Drive::ground(mob.desired_yaw, 0.0)
        }
        _ => {
            enter(mob, BehaviorState::Cruise, 1.8);
            let (dx, dz) = dest_along(mob, mob.desired_yaw, 3.0);
            set_dest(mob, dx, dz);
            Drive::ground(mob.desired_yaw, p.cruise_speed)
        }
    }
}

fn hop_drive(mob: &Mob, yaw: f32, speed: f32) -> Drive {
    let launch = if mob.on_ground {
        Some(mob.species.params().hop_vy)
    } else {
        None
    };
    Drive {
        yaw,
        look: yaw,
        speed,
        vertical: match launch {
            Some(vy) => Vertical::Launch(vy),
            None => Vertical::Ground,
        },
        freeze: false,
    }
}

fn pebblebeak<W: Cells + ?Sized>(mob: &mut Mob, dt: f32, world: &W, sense: &MobSense) -> Drive {
    let p = mob.species.params();
    let dist = player_dist(mob, sense);
    if sense.sprinting && dist < 6.5 && mob.behavior_state != BehaviorState::Flee {
        enter(mob, BehaviorState::Flee, 0.85);
        mob.panic = 0.9;
    }
    if mob.behavior_state == BehaviorState::Flee {
        let away = yaw_toward(sense.px, sense.pz, mob.x, mob.z);
        if mob.state_timer <= 0.0 {
            enter(mob, BehaviorState::Idle, 0.4);
        }
        return Drive {
            yaw: away,
            look: away,
            speed: p.flee_speed,
            vertical: Vertical::Glide { vy: if mob.y < mob.home.1 + 1.4 { 2.4 } else { -1.2 } },
            freeze: false,
        };
    }
    match mob.behavior_state {
        BehaviorState::Dart => {
            if mob.state_timer <= 0.0 {
                enter(mob, BehaviorState::Idle, 0.28);
            }
            Drive::ground(mob.desired_yaw, p.cruise_speed * 1.35)
        }
        BehaviorState::Graze => {
            let peck = ((mob.t * 14.0).sin()).max(0.0);
            mob.squash = 1.0 - 0.08 * peck;
            if mob.state_timer <= 0.0 {
                enter(mob, BehaviorState::Dart, 1.0 + rng(mob, 7) * 1.0);
                let turn = (rng(mob, 8) - 0.5) * 2.2;
                face(mob, mob.desired_yaw + turn);
                tether_yaw(mob);
            }
            Drive::ground(mob.desired_yaw, 0.0)
        }
        BehaviorState::Idle => {
            if mob.state_timer <= 0.0 {
                if on_graze(world, mob) || rng(mob, 9) < 0.6 {
                    enter(mob, BehaviorState::Graze, 0.7 + rng(mob, 10) * 0.4);
                } else {
                    enter(mob, BehaviorState::Dart, 1.0 + rng(mob, 11));
                }
            }
            Drive::ground(mob.desired_yaw, 0.0)
        }
        _ => {
            enter(mob, BehaviorState::Dart, 1.2);
            let _ = dt;
            Drive::ground(mob.desired_yaw, p.cruise_speed)
        }
    }
}

fn mossback<W: Cells + ?Sized>(mob: &mut Mob, _dt: f32, world: &W, sense: &MobSense) -> Drive {
    let p = mob.species.params();
    let dist = player_dist(mob, sense);
    let mut look = mob.desired_yaw;
    if dist < p.notice as f64 {
        look = yaw_toward(mob.x, mob.z, sense.px, sense.pz);
        if mob.behavior_state == BehaviorState::Idle || mob.behavior_state == BehaviorState::Graze {
            face(mob, look);
        }
    }
    let restful = on_moss_or_water(world, mob);
    match mob.behavior_state {
        BehaviorState::Graze | BehaviorState::Idle | BehaviorState::Perch => {
            if mob.state_timer <= 0.0 {
                enter(mob, BehaviorState::Cruise, 3.5 + rng(mob, 12) * 2.5);
                let turn = (rng(mob, 13) - 0.5) * 1.2;
                face(mob, mob.desired_yaw + turn);
                tether_yaw(mob);
            }
            Drive::ground(mob.desired_yaw, 0.0).with_look(look)
        }
        _ => {
            if mob.state_timer <= 0.0 {
                let pause = if restful { 5.0 } else { 2.8 } + rng(mob, 14) * 3.0;
                enter(mob, if restful { BehaviorState::Perch } else { BehaviorState::Idle }, pause);
            }
            Drive::ground(mob.desired_yaw, p.cruise_speed).with_look(look)
        }
    }
}

fn mossturtle<W: Cells + ?Sized>(mob: &mut Mob, dt: f32, world: &W, sense: &MobSense) -> Drive {
    let p = mob.species.params();
    let dist = player_dist(mob, sense);
    let startled = dist < p.shy as f64 && !sense.crouching && sense.player_speed > 1.2;
    let patient = sense.crouching && dist < 7.0;
    if startled {
        enter(mob, BehaviorState::ShellHide, 1.6);
    }
    if mob.behavior_state == BehaviorState::ShellHide {
        mob.tuck_amount += (1.0 - mob.tuck_amount) * (10.0 * dt).min(1.0);
        let leave = dist > 7.2 || (patient && dist > 2.4 && mob.state_timer <= 0.0);
        if leave {
            enter(mob, BehaviorState::Idle, 0.6);
        } else {
            if patient {
                mob.state_timer = mob.state_timer.max(0.4);
            }
            return Drive { yaw: mob.desired_yaw, look: mob.desired_yaw, speed: 0.0, vertical: Vertical::Hold, freeze: true };
        }
    }
    if let Some((tx, tz)) = committed_interest(world, mob, Interest::WaterOrBloom) {
        if mob.state_timer <= 0.0 || mob.behavior_state == BehaviorState::Idle {
            enter(mob, BehaviorState::Cruise, 2.4);
            face(mob, yaw_toward(mob.x, mob.z, tx, tz));
        }
        return Drive::ground(mob.desired_yaw, p.cruise_speed);
    }
    if mob.state_timer <= 0.0 {
        if rng(mob, 15) < 0.45 {
            enter(mob, BehaviorState::Idle, 2.2 + rng(mob, 16) * 2.0);
        } else {
            enter(mob, BehaviorState::Cruise, 2.0 + rng(mob, 17) * 2.0);
            let turn = (rng(mob, 18) - 0.5) * 1.4;
            face(mob, mob.desired_yaw + turn);
            tether_yaw(mob);
        }
    }
    let speed = if matches!(mob.behavior_state, BehaviorState::Idle | BehaviorState::Graze) { 0.0 } else { p.cruise_speed };
    Drive::ground(mob.desired_yaw, speed)
}

fn crystalbeetle<W: Cells + ?Sized>(mob: &mut Mob, dt: f32, world: &W, sense: &MobSense) -> Drive {
    let p = mob.species.params();
    let dist = player_dist(mob, sense);
    let shy = if sense.crouching { 2.1 } else { p.shy };
    if dist < shy as f64 && (sense.sprinting || sense.player_speed > 3.4 || !sense.crouching && dist < 2.6) {
        if mob.behavior_state != BehaviorState::Flee {
            enter(mob, BehaviorState::Flee, 0.9);
            roll_on_enter(mob, 20);
        }
    }
    if mob.behavior_state == BehaviorState::Flee {
        let zig = if mob.ai_roll < 0.5 { HEX60 } else { -HEX60 };
        let away = snap_hex_yaw(yaw_toward(sense.px, sense.pz, mob.x, mob.z) + zig);
        mob.wing_phase += dt * 22.0;
        if mob.state_timer <= 0.0 && dist > shy as f64 + 1.5 {
            enter(mob, BehaviorState::Idle, 0.35);
        }
        return Drive::ground(away, p.flee_speed);
    }
    let shine = near_crystal_or_ore(world, mob);
    match mob.behavior_state {
        BehaviorState::Idle | BehaviorState::Perch => {
            face(mob, snap_hex_yaw(mob.desired_yaw));
            if shine {
                mob.wing_phase += dt * 6.0;
            }
            if mob.state_timer <= 0.0 {
                enter(mob, BehaviorState::Dart, 0.35 + rng(mob, 19) * 0.45);
                let step = if rng(mob, 20) < 0.5 { HEX60 } else { -HEX60 };
                let turn = if rng(mob, 21) < 0.35 { 0.0 } else { step };
                face(mob, snap_hex_yaw(mob.desired_yaw + turn));
                tether_yaw(mob);
                face(mob, snap_hex_yaw(mob.desired_yaw));
            }
            Drive::ground(mob.desired_yaw, 0.0)
        }
        _ => {
            face(mob, snap_hex_yaw(mob.desired_yaw));
            mob.wing_phase += dt * 18.0;
            if mob.state_timer <= 0.0 {
                let pause = if shine { 0.9 } else { 0.28 } + rng(mob, 22) * 0.4;
                enter(mob, if shine { BehaviorState::Perch } else { BehaviorState::Idle }, pause);
            }
            Drive::ground(mob.desired_yaw, p.cruise_speed * 1.2)
        }
    }
}

fn islekit(mob: &mut Mob, dt: f32, sense: &MobSense) -> Drive {
    let p = mob.species.params();
    let dist = player_dist(mob, sense);
    let rushed = sense.sprinting || sense.player_speed > 5.2;
    if rushed && dist < p.shy as f64 {
        enter(mob, BehaviorState::Flee, 1.1);
    }
    if mob.behavior_state == BehaviorState::Flee {
        let away = yaw_toward(sense.px, sense.pz, mob.x, mob.z);
        let glance = yaw_toward(mob.x, mob.z, sense.px, sense.pz);
        if mob.state_timer <= 0.0 {
            enter(mob, BehaviorState::Circle, 1.4);
        }
        return hop_drive(mob, away, p.flee_speed).with_look(glance);
    }
    let calm = sense.crouching || sense.player_speed < 0.6;
    if dist < 11.0 {
        if calm && dist < 7.5 {
            if mob.behavior_state != BehaviorState::Dart && mob.behavior_state != BehaviorState::Circle {
                enter(mob, BehaviorState::Circle, 1.6);
            }
            if mob.behavior_state == BehaviorState::Circle && dist < 4.2 && mob.state_timer < 0.5 {
                enter(mob, BehaviorState::Dart, 0.45);
            }
            if mob.behavior_state == BehaviorState::Dart {
                let pounce = yaw_toward(mob.x, mob.z, sense.px, sense.pz);
                mob.squash = 0.82;
                if mob.state_timer <= 0.0 || dist < 1.3 {
                    enter(mob, BehaviorState::Circle, 1.2);
                }
                return hop_drive(mob, pounce, p.cruise_speed * 1.4);
            }
            let ring = orbit_yaw(mob, sense.px, sense.pz, 5.6, dt);
            return Drive::ground(ring, p.cruise_speed * 0.85);
        }
        // Curious ring: stay 4–8 m out, with hysteresis so the band does not chatter.
        if dist < 3.4 || (mob.orbit_mode == 3 && dist < 4.6) {
            mob.orbit_mode = 3;
            enter(mob, BehaviorState::Flee, 0.7);
            let away = yaw_toward(sense.px, sense.pz, mob.x, mob.z);
            return hop_drive(mob, away, p.flee_speed * 0.8);
        }
        if dist > 8.6 || (mob.orbit_mode == 2 && dist > 7.4) {
            mob.orbit_mode = 2;
            let toward = yaw_toward(mob.x, mob.z, sense.px, sense.pz);
            enter(mob, BehaviorState::Stalk, 0.8);
            return Drive::ground(toward, p.cruise_speed * 0.7);
        }
        mob.orbit_mode = 1;
        enter(mob, BehaviorState::Orbit, 1.0);
        let ring = orbit_yaw(mob, sense.px, sense.pz, 6.0, dt);
        return Drive::ground(ring, p.cruise_speed * 0.75);
    }
    if mob.state_timer <= 0.0 {
        enter(mob, BehaviorState::Idle, 0.6 + rng(mob, 23));
        let turn = (rng(mob, 24) - 0.5) * 1.6;
        face(mob, mob.desired_yaw + turn);
        tether_yaw(mob);
    }
    let speed = if mob.behavior_state == BehaviorState::Idle { 0.0 } else { p.cruise_speed * 0.6 };
    Drive::ground(mob.desired_yaw, speed)
}

fn gloomling<W: Cells + ?Sized>(mob: &mut Mob, dt: f32, world: &W, sense: &MobSense) -> Drive {
    let p = mob.species.params();
    if sense.dusk < 0.25 || sense.peaceful {
        mob.fade -= dt * 0.6;
        if mob.fade <= 0.0 {
            mob.alive = false;
        }
    }
    let dist = player_dist(mob, sense);
    if near_light(world, mob) {
        enter(mob, BehaviorState::Idle, 0.5);
        let pace = wrap_yaw(mob.desired_yaw + (mob.t * 0.7 + mob.seed * 4.0).sin() * 0.35);
        let look = wrap_yaw(pace + (mob.t * 1.4).sin() * 0.4);
        return Drive::ground(pace, p.cruise_speed * 0.25).with_look(look);
    }
    if dist < p.notice as f64 && !sense.peaceful {
        let flank = flank_point(mob, sense, 2.8);
        if dist < 2.4 {
            enter(mob, BehaviorState::Dart, 0.38);
            let lunge = yaw_toward(mob.x, mob.z, sense.px, sense.pz);
            return Drive::ground(lunge, p.cruise_speed * 1.25);
        }
        enter(mob, BehaviorState::Stalk, 0.6);
        let weave = yaw_toward(mob.x, mob.z, flank.0, flank.1)
            + (mob.t * 0.85 + mob.seed * 4.0).sin() * 0.28;
        return Drive::ground(weave, p.cruise_speed);
    }
    if mob.state_timer <= 0.0 {
        enter(mob, BehaviorState::Cruise, 2.0 + rng(mob, 25) * 2.0);
        face(mob, rng(mob, 26) * TAU);
        roll_on_enter(mob, 27);
        tether_yaw(mob);
    }
    let speed = if mob.ai_roll < 0.5 { p.cruise_speed * 0.4 } else { 0.0 };
    Drive::ground(mob.desired_yaw, speed)
}

fn brute(mob: &mut Mob, _dt: f32, sense: &MobSense) -> Drive {
    let p = mob.species.params();
    let dist = player_dist(mob, sense);
    match mob.behavior_state {
        BehaviorState::Windup => {
            mob.squash = 0.88;
            if mob.state_timer <= 0.0 {
                enter(mob, BehaviorState::Charge, 0.95);
                face(mob, yaw_toward(mob.x, mob.z, sense.px, sense.pz));
            }
            Drive::ground(mob.desired_yaw, 0.0)
        }
        BehaviorState::Charge => {
            if mob.state_timer <= 0.0 {
                enter(mob, BehaviorState::Recover, 0.7);
            }
            Drive::ground(mob.desired_yaw, p.cruise_speed * 2.15)
        }
        BehaviorState::Recover => {
            mob.squash = 0.92;
            if mob.state_timer <= 0.0 {
                enter(mob, BehaviorState::Stalk, 0.8);
            }
            Drive::ground(mob.desired_yaw, p.cruise_speed * 0.2)
        }
        _ => {
            if dist < p.notice as f64 && !sense.peaceful {
                let toward = yaw_toward(mob.x, mob.z, sense.px, sense.pz);
                if dist < 4.6 && ang_delta(mob.yaw, toward).abs() < 0.55 {
                    enter(mob, BehaviorState::Windup, 0.6);
                    return Drive::ground(toward, 0.0);
                }
                enter(mob, BehaviorState::Stalk, 0.5);
                return Drive::ground(toward, p.cruise_speed);
            }
            if mob.state_timer <= 0.0 {
                enter(mob, BehaviorState::Idle, 1.6 + rng(mob, 28) * 1.8);
                face(mob, rng(mob, 29) * TAU);
            }
            let speed = if mob.behavior_state == BehaviorState::Idle { 0.0 } else { p.cruise_speed * 0.4 };
            Drive::ground(mob.desired_yaw, speed)
        }
    }
}

fn skywhale<W: Cells + ?Sized>(mob: &mut Mob, dt: f32, world: &W, _sense: &MobSense) -> Drive {
    let p = mob.species.params();
    if mob.behavior_state != BehaviorState::Cruise && mob.behavior_state != BehaviorState::Circle {
        enter(mob, BehaviorState::Cruise, 8.0);
    }
    if mob.state_timer <= 0.0 {
        let breach = rng(mob, 30) < 0.22;
        enter(mob, if breach { BehaviorState::Circle } else { BehaviorState::Cruise }, 7.0 + rng(mob, 31) * 8.0);
        let turn = (rng(mob, 32) - 0.5) * 1.1;
        face(mob, mob.desired_yaw + turn);
        if breach {
            mob.cruise_y += 4.5;
        } else {
            mob.cruise_y = (CLOUD_SEA as f64 * LAYER + 8.0)
                .max(mob.cruise_y + (rng(mob, 33) as f64 - 0.5) * 4.0);
        }
    }
    let swell = (mob.t * 0.18).sin() as f64 * 1.4;
    let ridge = island_top(world, mob.x, mob.z).unwrap_or(CLOUD_SEA as f64 * LAYER);
    let mut target = mob.cruise_y + swell;
    if mob.behavior_state == BehaviorState::Circle {
        target = target.max(ridge + 3.2);
    }
    let _ = dt;
    mob.bank_roll = ((mob.t * 0.18).cos() * 0.12).clamp(-0.45, 0.45);
    mob.wing_phase = mob.t * 0.9;
    Drive {
        yaw: mob.desired_yaw,
        look: mob.desired_yaw,
        speed: p.cruise_speed,
        vertical: Vertical::Fly { target_y: target, gain: 0.25, steer: 1.1 },
        freeze: false,
    }
}

fn cloudray<W: Cells + ?Sized>(mob: &mut Mob, dt: f32, world: &W, _sense: &MobSense) -> Drive {
    let p = mob.species.params();
    if !matches!(mob.behavior_state, BehaviorState::Circle | BehaviorState::Cruise | BehaviorState::Orbit) {
        enter(mob, BehaviorState::Circle, 6.0);
    }
    let (hx, _, hz) = mob.home;
    let a = 6.5 + mob.persona.wander_radius as f64 * 0.28;
    let w = 0.42 + mob.persona.speed_mul as f64 * 0.12;
    let t = mob.t as f64 + mob.persona.anim_phase as f64;
    let hand = mob.persona.handedness as f64;
    // Figure-eight: x = a sin(wt), z = a sin(wt) cos(wt), mirrored by handedness.
    let tx = hx + a * (w * t).sin();
    let tz = hz + hand * a * (w * t).sin() * (w * t).cos();
    let want = yaw_toward(mob.x, mob.z, tx, tz);
    let yaw_rate = ang_delta(mob.yaw, want) / dt.max(1e-3);
    mob.bank_roll = (yaw_rate * 0.08).clamp(-0.7, 0.7);
    mob.wing_phase = mob.t * 1.8;
    if mob.state_timer <= 0.0 {
        let swoop = rng(mob, 34) < 0.5;
        enter(mob, if swoop { BehaviorState::Cruise } else { BehaviorState::Circle }, 3.5 + rng(mob, 35) * 3.0);
        let ridge = island_top(world, mob.x, mob.z).unwrap_or(mob.home.1);
        mob.cruise_y = if swoop { ridge + 2.4 } else { ridge + 8.0 + rng(mob, 36) as f64 * 4.0 };
    }
    let bob = (mob.t * 0.55).sin() as f64 * 0.8;
    Drive {
        yaw: want,
        look: want,
        speed: p.cruise_speed,
        vertical: Vertical::Fly { target_y: mob.cruise_y + bob, gain: 0.45, steer: 2.2 },
        freeze: false,
    }
}

fn skyjelly<W: Cells + ?Sized>(
    mob: &mut Mob,
    dt: f32,
    world: &W,
    sense: &MobSense,
    herd: &[HerdMate],
) -> Drive {
    let p = mob.species.params();
    mob.behavior_state = BehaviorState::Pulse;
    mob.pulse_phase = (mob.pulse_phase + dt * 1.35).rem_euclid(1.0);
    let surge = mob.pulse_phase < 0.28;
    let vy = if surge { 2.6 } else { -1.15 };
    let mut speed = p.cruise_speed;
    if let Some((cx, cz, n)) = herd_centroid(mob, herd, Species::Skyjelly, 14.0) {
        if n >= 1 {
            if mob.flock_hold <= 0.0 {
                mob.flock_x = cx;
                mob.flock_z = cz;
                mob.flock_hold = 1.1;
            }
            let toward = yaw_toward(mob.x, mob.z, mob.flock_x, mob.flock_z);
            face(mob, toward);
            let dist = (mob.x - mob.flock_x).hypot(mob.z - mob.flock_z);
            speed *= (dist / 2.4).clamp(0.12, 1.0) as f32;
        }
    } else if let Some((sx, sz)) = committed_interest(world, mob, Interest::Spire) {
        let toward = yaw_toward(mob.x, mob.z, sx, sz);
        face(mob, toward);
        let dist = (mob.x - sx).hypot(mob.z - sz);
        speed *= (dist / 2.0).clamp(0.15, 1.0) as f32;
    } else if mob.state_timer <= 0.0 {
        enter(mob, BehaviorState::Pulse, 2.0 + rng(mob, 37) * 2.0);
        face(mob, mob.desired_yaw + (rng(mob, 38) - 0.5) * 1.6);
        let (hx, _, hz) = mob.home;
        if (mob.x - hx).hypot(mob.z - hz) > 14.0 {
            face(mob, yaw_toward(mob.x, mob.z, hx, hz));
        }
    }
    if sense.dusk > 0.35 {
        mob.cruise_y = mob.home.1 + 0.4;
    }
    Drive {
        yaw: mob.desired_yaw,
        look: mob.desired_yaw,
        speed,
        vertical: Vertical::Pulse { vy },
        freeze: false,
    }
}

fn fairy<W: Cells + ?Sized>(mob: &mut Mob, dt: f32, world: &W, sense: &MobSense) -> Drive {
    let p = mob.species.params();
    mob.wing_phase = mob.t * 18.0;
    let dist = player_dist(mob, sense);
    let linger_bloom = dist < 8.0 && near_flower(world, sense.px, sense.py, sense.pz);
    if (sense.holds_glimmer() || linger_bloom) && dist < 9.0 {
        enter(mob, BehaviorState::Orbit, 1.2);
        let head_y = sense.py + 1.55;
        let ang = mob.t * 2.4 * mob.persona.gait_mul + mob.persona.anim_phase;
        let rad = 0.42 + mob.persona.curiosity as f64 * 0.28;
        let tx = sense.px + (ang.cos() as f64) * rad * mob.persona.handedness as f64;
        let tz = sense.pz + (ang.sin() as f64) * rad;
        let yaw = yaw_toward(mob.x, mob.z, tx, tz);
        let dist_t = (mob.x - tx).hypot(mob.z - tz);
        let speed = p.cruise_speed * 1.25 * (dist_t / 0.7).clamp(0.18, 1.0) as f32;
        return Drive {
            yaw,
            look: yaw,
            speed,
            vertical: Vertical::Fly { target_y: head_y, gain: 2.2, steer: 6.0 },
            freeze: false,
        };
    }
    let (hx, hy, hz) = if let Some((fx, fz)) = committed_interest(world, mob, Interest::FlowerOrLantern) {
        (fx, mob.home.1, fz)
    } else {
        mob.home
    };
    let t = mob.t as f64 + mob.persona.anim_phase as f64;
    let rad = 1.15 + mob.persona.wander_radius as f64 * 0.06;
    let hand = mob.persona.handedness as f64;
    let tx = hx + rad * (t * 1.7).sin();
    let tz = hz + hand * rad * (t * 1.7).sin() * (t * 1.7).cos();
    let yaw = yaw_toward(mob.x, mob.z, tx, tz);
    let dist_t = (mob.x - tx).hypot(mob.z - tz);
    enter(mob, BehaviorState::Circle, 0.8);
    let bob = hy + 0.55 + (mob.t * 2.6 + mob.seed * 8.0).sin() as f64 * 0.28
        + if sense.dusk > 0.35 { 0.15 } else { 0.0 };
    let _ = dt;
    Drive {
        yaw,
        look: yaw,
        speed: p.cruise_speed * (dist_t / 0.9).clamp(0.2, 1.0) as f32,
        vertical: Vertical::Fly { target_y: bob, gain: 2.4, steer: 6.0 },
        freeze: false,
    }
}

fn guide(mob: &mut Mob, _dt: f32, sense: &MobSense) -> Drive {
    let dist = player_dist(mob, sense);
    mob.behavior_state = BehaviorState::Idle;
    let mut look = mob.desired_yaw;
    if dist < 6.0 {
        look = yaw_toward(mob.x, mob.z, sense.px, sense.pz);
        face(mob, look);
    }
    Drive { yaw: mob.desired_yaw, look, speed: 0.0, vertical: Vertical::Hold, freeze: true }
}

fn apply_ground_safeguards<W: Cells + ?Sized>(mob: &mut Mob, dt: f32, world: &W, drive: &mut Drive) {
    let p = mob.species.params();
    if probe_unloaded(world, mob, drive.yaw, p.cliff_probe) {
        drive.freeze = true;
        drive.speed = 0.0;
        drive.look = drive.yaw;
        return;
    }
    let standing = support_y(world, mob.x, mob.z, mob.y + 0.4).is_some();
    if mob.cliff_hold > 0.0 {
        drive.yaw = mob.cliff_heading;
        drive.look = drive.yaw;
        drive.speed *= 0.55;
    } else if standing && drive.speed > 0.05 && cliff_ahead(world, mob, drive.yaw, p.cliff_probe, p.cliff_drop) {
        if let Some(safe) = safest_heading(world, mob, drive.yaw, p.cliff_probe, p.cliff_drop) {
            drive.yaw = safe;
            drive.look = safe;
            drive.speed *= 0.35;
            mob.cliff_heading = safe;
            mob.cliff_hold = 0.55 + rng(mob, 41) * 0.45;
            face(mob, safe);
        } else {
            drive.speed = 0.0;
        }
        mob.think = 0.6;
    }
    let moved = mob.vx.hypot(mob.vz);
    if drive.speed > 0.2 && moved < 0.08 && mob.on_ground {
        mob.stuck_timer += dt;
    } else {
        mob.stuck_timer = (mob.stuck_timer - dt * 1.5).max(0.0);
        if mob.stuck_timer <= 0.0 {
            mob.unstuck_sign = 0.0;
        }
    }
    if mob.stuck_timer > 0.32 {
        if mob.unstuck_sign == 0.0 {
            mob.unstuck_sign = if rng(mob, 40) < 0.5 { 1.0 } else { -1.0 };
        }
        drive.yaw = wrap_yaw(mob.desired_yaw + HEX60 * mob.unstuck_sign);
        drive.look = drive.yaw;
        face(mob, drive.yaw);
        drive.speed = drive.speed.max(mob.speed * 0.8);
        mob.stuck_timer = 0.0;
        mob.cliff_heading = drive.yaw;
        mob.cliff_hold = 0.6;
    }
}

fn probe_unloaded<W: Cells + ?Sized>(world: &W, mob: &Mob, yaw: f32, probe: f64) -> bool {
    let (fx, fz) = facing(yaw);
    for step in [probe, probe + HEX_STEP * 0.55] {
        let (q, r) = cell_at(mob.x + fx * step, mob.z + fz * step);
        if !world.column_loaded(q, r) {
            return true;
        }
    }
    false
}

fn safest_heading<W: Cells + ?Sized>(world: &W, mob: &Mob, current: f32, probe: f64, drop: f64) -> Option<f32> {
    let mut best: Option<(f32, f32)> = None;
    for i in 0..6 {
        let yaw = wrap_yaw(i as f32 * HEX60);
        if probe_unloaded(world, mob, yaw, probe) {
            continue;
        }
        if cliff_ahead(world, mob, yaw, probe, drop) {
            continue;
        }
        let score = ang_delta(current, yaw).cos();
        if best.map(|(_, s)| score > s).unwrap_or(true) {
            best = Some((yaw, score));
        }
    }
    best.map(|(yaw, _)| yaw)
}

fn apply_flier_clearance<W: Cells + ?Sized>(mob: &Mob, world: &W, drive: &mut Drive) {
    if let Some(top) = island_top(world, mob.x, mob.z) {
        let floor = top + match mob.species {
            Species::Skywhale => 3.4,
            Species::Cloudray => 2.4,
            Species::Skyjelly => 1.6,
            _ => 1.1,
        };
        if let Vertical::Fly { target_y, .. } = &mut drive.vertical {
            if *target_y < floor {
                *target_y = floor;
            }
        }
        if mob.y < floor {
            match &mut drive.vertical {
                Vertical::Fly { target_y, gain, .. } => {
                    *target_y = (*target_y).max(floor + 0.6);
                    *gain = (*gain).max(1.4);
                }
                Vertical::Pulse { vy } => {
                    *vy = vy.max(1.8);
                }
                _ => {}
            }
        }
    }
}

fn paint_tells(mob: &mut Mob, dt: f32, drive: &Drive) {
    match mob.species {
        Species::Woolhop => {
            if matches!(drive.vertical, Vertical::Launch(_)) {
                mob.squash = 0.72;
            } else if !mob.on_ground {
                mob.squash = if mob.vy > 0.4 { 1.18 } else { 1.06 };
            } else if mob.behavior_state == BehaviorState::Graze {
                mob.squash = 0.94;
            }
        }
        Species::Pebblebeak => {
            if drive.speed > 0.2 {
                mob.wing_phase += dt * 9.0;
            }
            if mob.behavior_state == BehaviorState::Flee || mob.behavior_state == BehaviorState::Dart {
                mob.wing_phase += dt * 16.0;
            }
        }
        Species::Mossturtle => {
            if mob.behavior_state == BehaviorState::ShellHide {
                mob.tuck_amount = mob.tuck_amount.max(0.85);
            }
        }
        Species::Islekit => {
            if mob.behavior_state == BehaviorState::Dart {
                mob.squash = 0.8;
            }
            mob.wing_phase += dt * if mob.behavior_state == BehaviorState::Flee { 14.0 } else { 8.0 };
        }
        Species::Crystalbeetle => {
            if mob.behavior_state == BehaviorState::Flee {
                mob.wing_phase += dt * 10.0;
            }
        }
        Species::Brute => {
            if mob.behavior_state == BehaviorState::Windup {
                mob.squash = 0.86;
                mob.wing_phase = 1.0;
            } else if mob.behavior_state == BehaviorState::Charge {
                mob.wing_phase = 0.4;
            } else {
                mob.wing_phase = 0.0;
            }
        }
        Species::Skywhale => {
            mob.wing_phase = mob.t * 0.9;
        }
        Species::Skyjelly => {
            // pulse_phase already advanced
        }
        Species::Fairy => {
            mob.wing_phase = mob.t * 22.0;
        }
        _ => {}
    }
}

fn player_dist(mob: &Mob, sense: &MobSense) -> f64 {
    (sense.px - mob.x).hypot(sense.pz - mob.z)
}

fn tether_yaw(mob: &mut Mob) {
    if let Some(tether) = mob.tether {
        let (hx, _, hz) = mob.home;
        if (mob.x - hx).hypot(mob.z - hz) > tether {
            face(mob, yaw_toward(mob.x, mob.z, hx, hz));
        }
    }
}

fn herd_centroid(mob: &Mob, herd: &[HerdMate], species: Species, radius: f64) -> Option<(f64, f64, usize)> {
    let mut x = 0.0;
    let mut z = 0.0;
    let mut n = 0usize;
    for mate in herd {
        if mate.id == mob.id || mate.species != species {
            continue;
        }
        if (mate.x - mob.x).hypot(mate.z - mob.z) <= radius {
            x += mate.x;
            z += mate.z;
            n += 1;
        }
    }
    if n == 0 {
        None
    } else {
        Some((x / n as f64, z / n as f64, n))
    }
}

fn orbit_yaw(mob: &mut Mob, px: f64, pz: f64, radius: f64, dt: f32) -> f32 {
    let dx = mob.x - px;
    let dz = mob.z - pz;
    let dist = dx.hypot(dz).max(0.2);
    if dist < radius - 0.85 {
        mob.orbit_mode = 3;
    } else if dist > radius + 0.85 {
        mob.orbit_mode = 2;
    } else if mob.orbit_mode != 2 && mob.orbit_mode != 3 {
        mob.orbit_mode = 1;
    } else if (dist - radius).abs() < 0.35 {
        mob.orbit_mode = 1;
    }
    let (tx, tz) = match mob.orbit_mode {
        3 => (mob.x + dx / dist, mob.z + dz / dist),
        2 => (px + dx / dist * radius, pz + dz / dist * radius),
        _ => {
            let side = mob.persona.handedness as f64;
            (-dz / dist * side, dx / dist * side)
        }
    };
    let _ = dt;
    if mob.orbit_mode == 1 {
        yaw_toward(mob.x, mob.z, mob.x + tx, mob.z + tz)
    } else {
        yaw_toward(mob.x, mob.z, tx, tz)
    }
}

fn flank_point(mob: &Mob, sense: &MobSense, side: f64) -> (f64, f64) {
    let dx = sense.px - mob.x;
    let dz = sense.pz - mob.z;
    let len = dx.hypot(dz).max(0.2);
    let sign = mob.persona.handedness as f64;
    (sense.px + (-dz / len) * side * sign, sense.pz + (dx / len) * side * sign)
}

fn cliff_ahead<W: Cells + ?Sized>(world: &W, mob: &Mob, yaw: f32, probe: f64, drop: f64) -> bool {
    let (fx, fz) = facing(yaw);
    let here = support_y(world, mob.x, mob.z, mob.y + 0.4).unwrap_or(mob.y);
    for step in [probe, probe + HEX_STEP * 0.55] {
        let x = mob.x + fx * step;
        let z = mob.z + fz * step;
        let (q, r) = cell_at(x, z);
        if !world.column_loaded(q, r) {
            return false;
        }
        match support_y(world, x, z, mob.y + 0.4) {
            Some(top) if here - top <= drop => {}
            _ => return true,
        }
    }
    false
}

pub(crate) fn support_y<W: Cells + ?Sized>(world: &W, x: f64, z: f64, from_y: f64) -> Option<f64> {
    let (q, r) = cell_at(x, z);
    if !world.column_loaded(q, r) {
        return None;
    }
    let ly = ((from_y - 1e-6) / LAYER).floor() as i32;
    let lo = (ly - 8).max(-1);
    // Only solids whose top is at or below the probe height. Overhead canopy is ignored.
    for k in (lo + 1..=ly).rev() {
        let idn = world.get(q, r, k);
        if idn == 0 || idn == id::WATER || !materials::is_solid(idn) {
            continue;
        }
        let h = if materials::get(idn).kind == materials::KIND_SLAB { 0.5 } else { 1.0 };
        let top = k as f64 * LAYER + h * LAYER;
        if top <= from_y + 0.04 {
            return Some(top);
        }
    }
    None
}

fn island_top<W: Cells + ?Sized>(world: &W, x: f64, z: f64) -> Option<f64> {
    let (q, r) = cell_at(x, z);
    if !world.column_loaded(q, r) {
        return None;
    }
    crate::mobs::column_top(world, q, r).map(|top| (top as f64 + 1.0) * LAYER)
}

fn on_graze<W: Cells + ?Sized>(world: &W, mob: &Mob) -> bool {
    let (q, r) = cell_at(mob.x, mob.z);
    let ly = (mob.y / LAYER).floor() as i32;
    let ground = world.get(q, r, ly - 1);
    let above = world.get(q, r, ly);
    matches!(ground, id::TURF | id::LOAM | id::MOSSROCK) || crate::mobs::flower_block(above) || crate::mobs::flower_block(ground)
}

fn on_moss_or_water<W: Cells + ?Sized>(world: &W, mob: &Mob) -> bool {
    let (q, r) = cell_at(mob.x, mob.z);
    let ly = (mob.y / LAYER).floor() as i32;
    if world.get(q, r, ly - 1) == id::MOSSROCK {
        return true;
    }
    for (dq, dr) in DIRS {
        let m = world.get(q + dq as i64, r + dr as i64, ly - 1);
        if m == id::WATER || m == id::MOSSROCK {
            return true;
        }
    }
    false
}

fn near_crystal_or_ore<W: Cells + ?Sized>(world: &W, mob: &Mob) -> bool {
    scan_near(world, mob, 2, |m| {
        matches!(
            m,
            id::CRYSTAL | id::STONE | id::EMBERITE_ORE | id::VERDIGRIS_ORE | id::SILVERINE_ORE | id::AETHERITE_ORE | id::MOSSROCK
        )
    })
}

fn near_light<W: Cells + ?Sized>(world: &W, mob: &Mob) -> bool {
    scan_near(world, mob, 3, |m| {
        matches!(m, id::LANTERN | id::GLOWSTICK | id::LUMEN_LAMP | id::GLOWCAP) || materials::get(m).emit >= 0.85
    })
}

fn near_flower<W: Cells + ?Sized>(world: &W, x: f64, y: f64, z: f64) -> bool {
    let (q, r) = cell_at(x, z);
    let ly = (y / LAYER).floor() as i32;
    for dq in -2..=2 {
        for dr in -2..=2 {
            for dy in -1..=2 {
                let m = world.get(q + dq, r + dr, ly + dy);
                if crate::mobs::flower_block(m) || m == id::WILDFLOWER || m == id::LANTERN {
                    return true;
                }
            }
        }
    }
    false
}

#[derive(Clone, Copy)]
enum Interest {
    WaterOrBloom,
    Spire,
    FlowerOrLantern,
}

fn committed_interest<W: Cells + ?Sized>(world: &W, mob: &mut Mob, want: Interest) -> Option<(f64, f64)> {
    if mob.interest_hold > 0.0 {
        return Some((mob.interest_x, mob.interest_z));
    }
    let found = nearest_interest(world, mob, want)?;
    mob.interest_x = found.0;
    mob.interest_z = found.1;
    mob.interest_hold = 1.4;
    Some(found)
}

fn nearest_interest<W: Cells + ?Sized>(world: &W, mob: &Mob, want: Interest) -> Option<(f64, f64)> {
    let (q, r) = cell_at(mob.x, mob.z);
    let ly = (mob.y / LAYER).floor() as i32;
    let mut best: Option<(i64, f64, f64)> = None;
    for rad in 0..=5 {
        for (cq, cr) in crate::hex::ring(q, r, rad) {
            if !world.column_loaded(cq, cr) {
                continue;
            }
            let mut hit = false;
            for dy in -2..=3 {
                let m = world.get(cq, cr, ly + dy);
                hit |= match want {
                    Interest::WaterOrBloom => m == id::WATER || crate::mobs::flower_block(m) || m == id::WILDFLOWER,
                    Interest::Spire => matches!(m, id::DORMANT_SPIRE | id::AWAKE_SPIRE),
                    Interest::FlowerOrLantern => {
                        crate::mobs::flower_block(m) || m == id::WILDFLOWER || m == id::LANTERN || m == id::GLOWSTICK
                    }
                };
            }
            if hit {
                let (cx, cz) = crate::hex::center(cq, cr);
                let d = hex_distance(q, r, cq, cr);
                if best.map(|(bd, _, _)| d < bd).unwrap_or(true) {
                    best = Some((d, cx, cz));
                }
            }
        }
        if best.is_some() {
            break;
        }
    }
    best.map(|(_, x, z)| (x, z))
}

fn scan_near<W: Cells + ?Sized, F: Fn(u8) -> bool>(world: &W, mob: &Mob, rad: i64, pred: F) -> bool {
    let (q, r) = cell_at(mob.x, mob.z);
    let ly = (mob.y / LAYER).floor() as i32;
    for dq in -rad..=rad {
        for dr in -rad..=rad {
            for dy in -1..=2 {
                if pred(world.get(q + dq, r + dr, ly + dy)) {
                    return true;
                }
            }
        }
    }
    false
}

/// Extra damage soak while a mossturtle is tucked.
pub fn damage_scale(mob: &Mob) -> f32 {
    if mob.species == Species::Mossturtle && mob.behavior_state == BehaviorState::ShellHide {
        0.25
    } else {
        1.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn thirteen_species_round_trip_kind_strings() {
        let kinds = [
            "woolhop", "pebblebeak", "mossback", "mossturtle", "crystalbeetle", "islekit",
            "gloomling", "brute", "skywhale", "cloudray", "skyjelly", "fairy", "guide",
        ];
        for kind in kinds {
            let s = Species::from_kind(kind);
            assert_eq!(s.kind_str(), kind);
        }
        assert!(Species::Skywhale.flying());
        assert!(Species::Woolhop.ground());
        assert!(!Species::Guide.ground());
    }

    #[test]
    fn rng_is_deterministic_for_id_and_tick() {
        let a = rand01(7, 12, 3);
        let b = rand01(7, 12, 3);
        let c = rand01(7, 13, 3);
        assert_eq!(a, b);
        assert_ne!(a, c);
        assert!((0.0..1.0).contains(&a));
    }

    #[test]
    fn hex_yaw_snaps_to_sixty_degrees() {
        let snapped = snap_hex_yaw(0.2);
        let step = HEX60;
        let k = (snapped / step).round();
        assert!((snapped - k * step).abs() < 1e-5);
    }
}
