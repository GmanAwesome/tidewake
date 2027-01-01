//! Per-species movement AI for Tidewake creatures.
//!
//! Each of the thirteen kinds runs its own state machine. Decisions are
//! deterministic from `(mob.id, tick)`. Ground bodies share cliff-probing and
//! hex-corner unstuck; fliers keep a soft clearance above loaded island tops.

use crate::mobs::Mob;
use crate::player::Cells;

pub mod control;
pub mod goals;
pub mod nav;
pub mod persona;
pub mod species;

pub use persona::{Fidget, Persona, Quirk};

/// Held duskberries. Matches `craft::BERRIES`.
pub const ITEM_BERRIES: u16 = 266;
/// Held skywheat grain. Matches `craft::WHEAT`.
pub const ITEM_WHEAT: u16 = 315;
/// Held glimmer motes.
pub const ITEM_GLIMMER: u16 = 263;

pub(crate) const TAU: f32 = std::f32::consts::TAU;
pub(crate) const HEX60: f32 = std::f32::consts::FRAC_PI_3;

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

    pub fn hostile(self) -> bool {
        matches!(self, Self::Gloomling | Self::Brute)
    }

    pub fn params(self) -> AiParams {
        params(self)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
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
    Sleep,
    Sit,
    Shelter,
    Social,
    Bask,
    Swim,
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
    pub raining: bool,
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
            raining: false,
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
    pub(crate) fn ground(yaw: f32, speed: f32) -> Self {
        Self { yaw, look: yaw, speed, vertical: Vertical::Ground, freeze: false }
    }

    pub(crate) fn with_look(mut self, look: f32) -> Self {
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

pub(crate) fn rng(mob: &Mob, salt: u32) -> f32 {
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

    if mob.species.ground() && nav::in_water(world, mob) {
        enter(mob, BehaviorState::Swim, 1.2);
    }
    let mut drive = goals::select_and_tick(mob, dt, world, sense, herd);

    if mob.species.ground() && !drive.freeze {
        let cruise = drive.speed.max(mob.species.params().cruise_speed * 0.4);
        control::apply_controls(world, mob, &mut drive, cruise);
    }
    if mob.species.ground() && !drive.freeze && mob.on_ground {
        nav::apply_ground_safeguards(mob, dt, world, &mut drive);
    }
    if mob.species.flying() {
        nav::apply_flier_clearance(mob, world, &mut drive);
    }
    if !drive.freeze {
        drive.speed *= mob.persona.speed_mul;
    }
    paint_tells(mob, dt, &drive);
    apply_fidget_tells(mob, &mut drive);
    hold_if_closing_on_player(mob, sense, &mut drive);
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

pub(crate) fn decay_tells(mob: &mut Mob, dt: f32) {
    mob.squash += (1.0 - mob.squash) * (8.0 * dt).min(1.0);
    mob.tuck_amount += (0.0 - mob.tuck_amount) * (6.0 * dt).min(1.0);
    mob.bank_roll *= (1.0 - 2.4 * dt).max(0.0);
    mob.cliff_hold = (mob.cliff_hold - dt).max(0.0);
    mob.interest_hold = (mob.interest_hold - dt).max(0.0);
    mob.flock_hold = (mob.flock_hold - dt).max(0.0);
    mob.jump_cd = (mob.jump_cd - dt).max(0.0);
    mob.hop_cd = (mob.hop_cd - dt).max(0.0);
    mob.rest_cd = (mob.rest_cd - dt).max(0.0);
    mob.social_cd = (mob.social_cd - dt).max(0.0);
    mob.shelter_cd = (mob.shelter_cd - dt).max(0.0);
    mob.panic_turn = (mob.panic_turn - dt).max(0.0);
}

pub(crate) fn set_dest(mob: &mut Mob, x: f64, z: f64) {
    mob.dest = Some((x, z));
}

pub(crate) fn dest_along(mob: &Mob, yaw: f32, dist: f64) -> (f64, f64) {
    let (fx, fz) = facing(yaw);
    (mob.x + fx * dist, mob.z + fz * dist)
}

pub(crate) fn face(mob: &mut Mob, yaw: f32) {
    mob.desired_yaw = wrap_yaw(yaw);
}

pub(crate) fn roll_on_enter(mob: &mut Mob, salt: u32) -> f32 {
    let r = rng(mob, salt);
    mob.ai_roll = r;
    r
}

pub(crate) fn enter(mob: &mut Mob, state: BehaviorState, duration: f32) {
    mob.behavior_state = state;
    let scale = if matches!(state, BehaviorState::Idle | BehaviorState::Graze | BehaviorState::Perch) {
        mob.persona.idle_mul
    } else {
        1.0
    };
    mob.state_timer = (duration * scale).max(0.05);
    mob.think = mob.state_timer;
}

pub(crate) fn hop_drive(mob: &Mob, yaw: f32, speed: f32) -> Drive {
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


pub(crate) fn paint_tells(mob: &mut Mob, dt: f32, drive: &Drive) {
    match mob.species {
        Species::Woolhop => {
            if matches!(drive.vertical, Vertical::Launch(_)) {
                mob.squash = 0.72;
            } else if !mob.on_ground {
                mob.squash = if mob.vy > 0.4 { 1.18 } else { 1.06 };
            } else if mob.behavior_state == BehaviorState::Graze {
                mob.squash = 0.94;
            } else if matches!(mob.behavior_state, BehaviorState::Sleep | BehaviorState::Sit) {
                mob.squash = 0.78;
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
    if mob.species != Species::Woolhop
        && matches!(mob.behavior_state, BehaviorState::Sleep | BehaviorState::Sit | BehaviorState::Bask)
    {
        mob.squash = if mob.behavior_state == BehaviorState::Sleep { 0.80 } else { 0.90 };
    }
}

pub(crate) fn player_dist(mob: &Mob, sense: &MobSense) -> f64 {
    (sense.px - mob.x).hypot(sense.pz - mob.z)
}

/// True when this individual is allowed to close distance on the player.
pub(crate) fn may_approach_player(mob: &Mob) -> bool {
    mob.species.hostile() || (mob.species == Species::Woolhop && mob.persona.follows_player)
}

/// If `(tx, tz)` is closer to the player than the mob is now, mirror it away.
pub(crate) fn dest_not_toward_player(mob: &Mob, sense: &MobSense, tx: f64, tz: f64) -> (f64, f64) {
    if may_approach_player(mob) {
        return (tx, tz);
    }
    let now = player_dist(mob, sense);
    if now > 14.0 {
        return (tx, tz);
    }
    let next = (sense.px - tx).hypot(sense.pz - tz);
    if next + 0.12 >= now {
        return (tx, tz);
    }
    let dx = mob.x - sense.px;
    let dz = mob.z - sense.pz;
    let len = dx.hypot(dz).max(0.2);
    let reach = (tx - mob.x).hypot(tz - mob.z).max(1.2);
    (mob.x + dx / len * reach, mob.z + dz / len * reach)
}

/// Drop speed when a non-follower heading would walk toward a nearby player.
pub(crate) fn hold_if_closing_on_player(mob: &Mob, sense: &MobSense, drive: &mut Drive) {
    if may_approach_player(mob) || drive.speed <= 0.05 || drive.freeze {
        return;
    }
    let now = player_dist(mob, sense);
    if now > 14.0 || now < 0.4 {
        return;
    }
    let (fx, fz) = facing(drive.yaw);
    let step = 0.45;
    let next = (sense.px - (mob.x + fx * step)).hypot(sense.pz - (mob.z + fz * step));
    if next + 0.03 < now {
        drive.speed = 0.0;
    }
}

pub(crate) fn tether_yaw(mob: &mut Mob) {
    if let Some(tether) = mob.tether {
        let (hx, _, hz) = mob.home;
        if (mob.x - hx).hypot(mob.z - hz) > tether {
            face(mob, yaw_toward(mob.x, mob.z, hx, hz));
        }
    }
}

pub(crate) fn herd_centroid(mob: &Mob, herd: &[HerdMate], species: Species, radius: f64) -> Option<(f64, f64, usize)> {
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

pub(crate) fn flank_point(mob: &Mob, sense: &MobSense, side: f64) -> (f64, f64) {
    let dx = sense.px - mob.x;
    let dz = sense.pz - mob.z;
    let len = dx.hypot(dz).max(0.2);
    let sign = mob.persona.handedness as f64;
    (sense.px + (-dz / len) * side * sign, sense.pz + (dx / len) * side * sign)
}


pub(crate) use nav::{
    committed_interest, in_water, island_top, near_crystal_or_ore, near_flower, near_light,
    near_tree, on_graze,
    on_moss_or_water,
};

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
        assert!(!Species::Guide.flying());
        assert!(Species::Gloomling.hostile());
        assert!(Species::Brute.hostile());
        assert!(!Species::Woolhop.hostile());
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
