//! Minecraft-style goal selector with MOVE / LOOK / JUMP mutex flags.
//!
//! A running goal keeps its slot until a higher-priority goal with overlapping
//! flags can start. Re-evaluation happens every ~10 ticks, staggered per mob.

use crate::mobs::Mob;
use crate::player::Cells;

use super::nav::{self};
use super::species;
use super::{
    dest_not_toward_player, enter, face, player_dist, rng, set_dest, yaw_toward, BehaviorState, Drive,
    HerdMate, MobSense, Species,
};
use super::nav::{in_water, nearest_dry, nearest_shelter, under_shelter, water_at};

pub const MOVE: u8 = 1;
pub const LOOK: u8 = 2;
pub const JUMP: u8 = 4;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GoalId {
    Float,
    Panic,
    AvoidCliff,
    Tempt,
    Swim,
    Shelter,
    Social,
    Rest,
    Flock,
    Wander,
    LookAtPlayer,
    RandomLook,
    Idle,
    Species,
}

pub trait Goal {
    fn id(&self) -> GoalId;
    fn priority(&self) -> i32;
    fn flags(&self) -> u8;
    fn can_start(&self, mob: &Mob, sense: &MobSense, herd: &[HerdMate]) -> bool;
    fn can_continue(&self, mob: &Mob, sense: &MobSense, herd: &[HerdMate]) -> bool;
    fn start(&self, mob: &mut Mob, sense: &MobSense);
    fn tick<W: Cells + ?Sized>(
        &self,
        mob: &mut Mob,
        dt: f32,
        world: &W,
        sense: &MobSense,
        herd: &[HerdMate],
    ) -> Drive;
    fn stop(&self, mob: &mut Mob);
}

struct FloatGoal;
struct PanicGoal;
struct AvoidCliffGoal;
struct TemptGoal;
struct SwimGoal;
struct ShelterGoal;
struct SocialGoal;
struct RestGoal;
struct FlockGoal;
struct WanderGoal;
struct LookAtPlayerGoal;
struct RandomLookGoal;
struct IdleGoal;
struct SpeciesGoal;

fn nocturnal(species: Species) -> bool {
    matches!(species, Species::Islekit | Species::Gloomling | Species::Fairy)
}

fn wants_sleep(mob: &Mob, sense: &MobSense) -> bool {
    if mob.species.hostile() || mob.species == Species::Guide {
        return false;
    }
    if mob.rest_cd > 0.0 || mob.panic > 0.0 {
        return false;
    }
    if nocturnal(mob.species) {
        sense.dusk < 0.28
    } else {
        sense.dusk > 0.72
    }
}

fn startled(mob: &Mob, sense: &MobSense) -> bool {
    mob.panic > 0.0
        || sense.sprinting
        || (sense.player_speed > 4.6 && player_dist(mob, sense) < 7.0)
        || player_dist(mob, sense) < 3.5
}

impl Goal for FloatGoal {
    fn id(&self) -> GoalId { GoalId::Float }
    fn priority(&self) -> i32 { 0 }
    fn flags(&self) -> u8 { MOVE | JUMP }
    fn can_start(&self, mob: &Mob, _sense: &MobSense, _herd: &[HerdMate]) -> bool {
        mob.species.ground() && mob.y < mob.home.1 - 1.6 && !mob.on_ground
    }
    fn can_continue(&self, mob: &Mob, sense: &MobSense, herd: &[HerdMate]) -> bool {
        self.can_start(mob, sense, herd)
    }
    fn start(&self, mob: &mut Mob, _sense: &MobSense) {
        enter(mob, BehaviorState::Hop, 0.4);
    }
    fn tick<W: Cells + ?Sized>(&self, mob: &mut Mob, _dt: f32, _world: &W, _sense: &MobSense, _herd: &[HerdMate]) -> Drive {
        let mut drive = Drive::ground(mob.desired_yaw, mob.species.params().cruise_speed * 0.4);
        if mob.on_ground {
            drive.vertical = super::Vertical::Launch(mob.species.params().hop_vy.max(3.2));
        }
        drive
    }
    fn stop(&self, _mob: &mut Mob) {}
}

impl Goal for PanicGoal {
    fn id(&self) -> GoalId { GoalId::Panic }
    fn priority(&self) -> i32 { 1 }
    fn flags(&self) -> u8 { MOVE | LOOK | JUMP }
    fn can_start(&self, mob: &Mob, sense: &MobSense, herd: &[HerdMate]) -> bool {
        if mob.species == Species::Guide {
            return false;
        }
        if sense.peaceful && mob.panic <= 0.0 {
            return false;
        }
        if mob.species == Species::Mossback && mob.panic <= 0.0 {
            return false;
        }
        let dist = player_dist(mob, sense);
        let shy = mob.species.params().shy as f64 * (1.25 - mob.persona.boldness as f64 * 0.5);
        let rushed = sense.sprinting || sense.player_speed > 4.6;
        let friend = herd.iter().any(|m| m.fleeing && m.species == mob.species && (m.x - mob.x).hypot(m.z - mob.z) < 8.0);
        mob.panic > 0.0 || friend || (!sense.peaceful && shy > 0.1 && dist < shy && rushed)
    }
    fn can_continue(&self, mob: &Mob, sense: &MobSense, herd: &[HerdMate]) -> bool {
        (mob.behavior_state == BehaviorState::Flee && mob.state_timer > 0.0) || self.can_start(mob, sense, herd)
    }
    fn start(&self, mob: &mut Mob, _sense: &MobSense) {
        let dur = if mob.panic > 2.0 { mob.panic.clamp(3.0, 5.0) } else { 3.0 + rng(mob, 1) * 2.0 };
        enter(mob, BehaviorState::Flee, dur);
        mob.panic = mob.panic.max(dur);
        mob.panic_yaw = rng(mob, 71) * std::f32::consts::TAU;
        mob.panic_turn = 0.45 + rng(mob, 72) * 0.4;
        face(mob, mob.panic_yaw);
        let (fx, fz) = super::facing(mob.panic_yaw);
        set_dest(mob, mob.x + fx * 5.0, mob.z + fz * 5.0);
        mob.rest_cd = mob.rest_cd.max(2.0);
    }
    fn tick<W: Cells + ?Sized>(&self, mob: &mut Mob, _dt: f32, _world: &W, _sense: &MobSense, herd: &[HerdMate]) -> Drive {
        if mob.panic_turn <= 0.0 {
            mob.panic_yaw = rng(mob, 73) * std::f32::consts::TAU;
            mob.panic_turn = 0.5 + rng(mob, 74) * 0.55;
            face(mob, mob.panic_yaw);
            let (fx, fz) = super::facing(mob.panic_yaw);
            set_dest(mob, mob.x + fx * 4.5, mob.z + fz * 4.5);
        }
        for mate in herd {
            if mate.id != mob.id && mate.species == mob.species && (mate.x - mob.x).hypot(mate.z - mob.z) < 8.0 {
                // Nearby friends pick up a short scare through the herd snapshot on the next tick.
            }
        }
        let mut drive = Drive::ground(mob.panic_yaw, mob.species.params().flee_speed);
        if matches!(mob.species, Species::Woolhop | Species::Islekit | Species::Pebblebeak)
            && !mob.startle_hopped
            && mob.on_ground
        {
            drive.vertical = super::Vertical::Launch(mob.species.params().hop_vy.max(3.0));
            mob.startle_hopped = true;
            mob.hop_cd = 5.0;
        }
        drive
    }
    fn stop(&self, mob: &mut Mob) {
        if mob.behavior_state == BehaviorState::Flee {
            enter(mob, BehaviorState::Idle, 0.6);
        }
        mob.dest = None;
        mob.startle_hopped = false;
        mob.rest_cd = mob.rest_cd.max(1.5);
    }
}

impl Goal for AvoidCliffGoal {
    fn id(&self) -> GoalId { GoalId::AvoidCliff }
    fn priority(&self) -> i32 { 2 }
    fn flags(&self) -> u8 { MOVE }
    fn can_start(&self, mob: &Mob, _sense: &MobSense, _herd: &[HerdMate]) -> bool {
        mob.species.ground() && mob.cliff_hold > 0.0
    }
    fn can_continue(&self, mob: &Mob, sense: &MobSense, herd: &[HerdMate]) -> bool {
        self.can_start(mob, sense, herd)
    }
    fn start(&self, _mob: &mut Mob, _sense: &MobSense) {}
    fn tick<W: Cells + ?Sized>(&self, mob: &mut Mob, _dt: f32, _world: &W, _sense: &MobSense, _herd: &[HerdMate]) -> Drive {
        Drive::ground(mob.cliff_heading, mob.species.params().cruise_speed * 0.55)
    }
    fn stop(&self, _mob: &mut Mob) {}
}

impl Goal for TemptGoal {
    fn id(&self) -> GoalId { GoalId::Tempt }
    fn priority(&self) -> i32 { 3 }
    fn flags(&self) -> u8 { MOVE | LOOK }
    fn can_start(&self, mob: &Mob, sense: &MobSense, _herd: &[HerdMate]) -> bool {
        mob.species == Species::Woolhop
            && mob.persona.follows_player
            && sense.holds_treat()
            && player_dist(mob, sense) < 9.0
    }
    fn can_continue(&self, mob: &Mob, sense: &MobSense, herd: &[HerdMate]) -> bool {
        self.can_start(mob, sense, herd)
    }
    fn start(&self, mob: &mut Mob, sense: &MobSense) {
        enter(mob, BehaviorState::Cruise, 0.8);
        set_dest(mob, sense.px, sense.pz);
    }
    fn tick<W: Cells + ?Sized>(&self, mob: &mut Mob, _dt: f32, _world: &W, sense: &MobSense, _herd: &[HerdMate]) -> Drive {
        let dist = player_dist(mob, sense);
        let look = yaw_toward(mob.x, mob.z, sense.px, sense.pz);
        if dist > 1.6 {
            set_dest(mob, sense.px, sense.pz);
            Drive::ground(look, mob.species.params().cruise_speed * 1.1).with_look(look)
        } else {
            mob.dest = None;
            enter(mob, BehaviorState::Graze, 0.8);
            Drive::ground(look, 0.0).with_look(look)
        }
    }
    fn stop(&self, mob: &mut Mob) {
        mob.dest = None;
    }
}

impl Goal for SwimGoal {
    fn id(&self) -> GoalId { GoalId::Swim }
    fn priority(&self) -> i32 { 1 }
    fn flags(&self) -> u8 { MOVE | JUMP }
    fn can_start(&self, mob: &Mob, _sense: &MobSense, _herd: &[HerdMate]) -> bool {
        mob.species.ground() && mob.behavior_state == BehaviorState::Swim
    }
    fn can_continue(&self, mob: &Mob, sense: &MobSense, herd: &[HerdMate]) -> bool {
        self.can_start(mob, sense, herd)
    }
    fn start(&self, mob: &mut Mob, _sense: &MobSense) {
        enter(mob, BehaviorState::Swim, 2.4);
    }
    fn tick<W: Cells + ?Sized>(&self, mob: &mut Mob, _dt: f32, world: &W, _sense: &MobSense, _herd: &[HerdMate]) -> Drive {
        if !in_water(world, mob) {
            enter(mob, BehaviorState::Idle, 0.5);
            mob.dest = None;
            return Drive::ground(mob.desired_yaw, 0.0);
        }
        if let Some((dx, dz)) = nearest_dry(world, mob) {
            set_dest(mob, dx, dz);
            return Drive::ground(yaw_toward(mob.x, mob.z, dx, dz), mob.species.params().cruise_speed * 0.85);
        }
        Drive::ground(mob.desired_yaw, mob.species.params().cruise_speed * 0.4)
    }
    fn stop(&self, mob: &mut Mob) {
        mob.dest = None;
    }
}

impl Goal for ShelterGoal {
    fn id(&self) -> GoalId { GoalId::Shelter }
    fn priority(&self) -> i32 { 3 }
    fn flags(&self) -> u8 { MOVE }
    fn can_start(&self, mob: &Mob, sense: &MobSense, _herd: &[HerdMate]) -> bool {
        if mob.species.flying() || mob.species == Species::Guide || mob.shelter_cd > 0.0 || mob.panic > 0.0 {
            return false;
        }
        sense.raining || (sense.dusk > 0.55 && sense.dusk <= 0.78)
    }
    fn can_continue(&self, mob: &Mob, sense: &MobSense, herd: &[HerdMate]) -> bool {
        self.can_start(mob, sense, herd) && mob.dest.is_some()
    }
    fn start(&self, mob: &mut Mob, _sense: &MobSense) {
        enter(mob, BehaviorState::Shelter, 3.5);
        let (hx, _, hz) = mob.home;
        set_dest(mob, hx, hz);
    }
    fn tick<W: Cells + ?Sized>(&self, mob: &mut Mob, _dt: f32, world: &W, sense: &MobSense, _herd: &[HerdMate]) -> Drive {
        if sense.raining {
            if under_shelter(world, mob) {
                mob.dest = None;
                enter(mob, BehaviorState::Sit, 2.2);
                return Drive::ground(mob.desired_yaw, 0.0);
            }
            if let Some((sx, sz)) = nearest_shelter(world, mob) {
                set_dest(mob, sx, sz);
                return Drive::ground(yaw_toward(mob.x, mob.z, sx, sz), mob.species.params().cruise_speed);
            }
        }
        let (hx, _, hz) = mob.home;
        let home_d = (mob.x - hx).hypot(mob.z - hz);
        if sense.dusk > 0.55 && home_d > 2.4 {
            set_dest(mob, hx, hz);
            return Drive::ground(yaw_toward(mob.x, mob.z, hx, hz), mob.species.params().cruise_speed * 0.9);
        }
        mob.dest = None;
        Drive::ground(mob.desired_yaw, 0.0)
    }
    fn stop(&self, mob: &mut Mob) {
        mob.dest = None;
        mob.shelter_cd = 2.5;
    }
}

impl Goal for SocialGoal {
    fn id(&self) -> GoalId { GoalId::Social }
    fn priority(&self) -> i32 { 3 }
    fn flags(&self) -> u8 { MOVE | LOOK }
    fn can_start(&self, mob: &Mob, sense: &MobSense, herd: &[HerdMate]) -> bool {
        if mob.social_cd > 0.0 || mob.panic > 0.0 || mob.species.hostile() || mob.species.flying() {
            return false;
        }
        if mob.persona.sociability < 0.22 {
            return false;
        }
        let _ = sense;
        herd.iter().any(|m| {
            m.id != mob.id && m.species == mob.species && (m.x - mob.x).hypot(m.z - mob.z) < 4.2
        }) && rng(mob, 75) < 0.08 + mob.persona.sociability * 0.06
    }
    fn can_continue(&self, mob: &Mob, _sense: &MobSense, herd: &[HerdMate]) -> bool {
        mob.behavior_state == BehaviorState::Social && mob.state_timer > 0.0 && herd.iter().any(|m| {
            m.id != mob.id && m.species == mob.species && (m.x - mob.x).hypot(m.z - mob.z) < 6.0
        })
    }
    fn start(&self, mob: &mut Mob, _sense: &MobSense) {
        enter(mob, BehaviorState::Social, 2.2 + rng(mob, 76) * 1.6);
        mob.ai_roll = rng(mob, 77);
    }
    fn tick<W: Cells + ?Sized>(&self, mob: &mut Mob, _dt: f32, _world: &W, _sense: &MobSense, herd: &[HerdMate]) -> Drive {
        let Some(mate) = herd.iter().filter(|m| m.id != mob.id && m.species == mob.species)
            .min_by(|a, b| (a.x - mob.x).hypot(a.z - mob.z).partial_cmp(&(b.x - mob.x).hypot(b.z - mob.z)).unwrap())
        else {
            return Drive::ground(mob.desired_yaw, 0.0);
        };
        let look = yaw_toward(mob.x, mob.z, mate.x, mate.z);
        let dist = (mate.x - mob.x).hypot(mate.z - mob.z);
        if mob.ai_roll < 0.45 {
            // Sniff / nuzzle, then step apart.
            if dist > 1.3 {
                set_dest(mob, mate.x, mate.z);
                Drive::ground(look, mob.species.params().cruise_speed * 0.7).with_look(look)
            } else {
                mob.dest = None;
                Drive::ground(mob.desired_yaw, 0.0).with_look(look)
            }
        } else if mob.ai_roll < 0.75 {
            // Short head-butt bump.
            set_dest(mob, mate.x, mate.z);
            Drive::ground(look, mob.species.params().cruise_speed * 1.05).with_look(look)
        } else {
            // Play chase, then the timer ends and they separate.
            set_dest(mob, mate.x, mate.z);
            Drive::ground(look, mob.species.params().cruise_speed * 1.2).with_look(look)
        }
    }
    fn stop(&self, mob: &mut Mob) {
        mob.dest = None;
        mob.social_cd = 4.0 + rng(mob, 78) * 5.0;
        let away = mob.desired_yaw + std::f32::consts::PI * 0.6 * mob.persona.handedness;
        let (fx, fz) = super::facing(away);
        set_dest(mob, mob.x + fx * 2.2, mob.z + fz * 2.2);
    }
}

impl Goal for RestGoal {
    fn id(&self) -> GoalId { GoalId::Rest }
    fn priority(&self) -> i32 { 3 }
    fn flags(&self) -> u8 { MOVE | LOOK }
    fn can_start(&self, mob: &Mob, sense: &MobSense, herd: &[HerdMate]) -> bool {
        let _ = herd;
        wants_sleep(mob, sense) && !startled(mob, sense)
    }
    fn can_continue(&self, mob: &Mob, sense: &MobSense, herd: &[HerdMate]) -> bool {
        let _ = herd;
        matches!(mob.behavior_state, BehaviorState::Sleep | BehaviorState::Sit | BehaviorState::Bask)
            && wants_sleep(mob, sense)
            && !startled(mob, sense)
    }
    fn start(&self, mob: &mut Mob, _sense: &MobSense) {
        let lie = matches!(mob.species, Species::Woolhop | Species::Islekit | Species::Mossback | Species::Mossturtle);
        enter(mob, if lie { BehaviorState::Sleep } else { BehaviorState::Sit }, 8.0 + rng(mob, 79) * 10.0);
        mob.dest = None;
    }
    fn tick<W: Cells + ?Sized>(&self, mob: &mut Mob, _dt: f32, world: &W, sense: &MobSense, herd: &[HerdMate]) -> Drive {
        let group = herd.iter().any(|m| m.id != mob.id && m.species == mob.species && (m.x - mob.x).hypot(m.z - mob.z) < 5.0);
        if mob.species == Species::Woolhop && group && mob.behavior_state != BehaviorState::Sleep {
            enter(mob, BehaviorState::Sleep, 7.0);
        }
        if mob.species == Species::Mossback && sense.dusk < 0.35 && nav::on_graze(world, mob) {
            enter(mob, BehaviorState::Bask, 6.0);
        }
        if mob.state_timer <= 0.0 {
            mob.rest_cd = 3.0 + rng(mob, 80) * 4.0;
        }
        Drive::ground(mob.desired_yaw, 0.0)
    }
    fn stop(&self, mob: &mut Mob) {
        mob.rest_cd = mob.rest_cd.max(2.0);
        enter(mob, BehaviorState::Idle, 0.6);
    }
}

impl Goal for FlockGoal {
    fn id(&self) -> GoalId { GoalId::Flock }
    fn priority(&self) -> i32 { 4 }
    fn flags(&self) -> u8 { MOVE }
    fn can_start(&self, mob: &Mob, sense: &MobSense, herd: &[HerdMate]) -> bool {
        if mob.persona.sociability < 0.28 {
            return false;
        }
        if !matches!(mob.species, Species::Woolhop | Species::Skyjelly | Species::Pebblebeak) {
            return false;
        }
        let radius = 8.0 + mob.persona.sociability as f64 * 6.0;
        let dusk_bunch = sense.dusk > 0.45;
        herd.iter().any(|m| {
            m.id != mob.id && m.species == mob.species && (m.x - mob.x).hypot(m.z - mob.z) < radius
                && (dusk_bunch || (m.x - mob.x).hypot(m.z - mob.z) > 3.0)
        })
    }
    fn can_continue(&self, mob: &Mob, sense: &MobSense, herd: &[HerdMate]) -> bool {
        self.can_start(mob, sense, herd) && mob.behavior_state != BehaviorState::Flee
    }
    fn start(&self, mob: &mut Mob, _sense: &MobSense) {
        enter(mob, BehaviorState::Flock, 1.6);
    }
    fn tick<W: Cells + ?Sized>(&self, mob: &mut Mob, _dt: f32, _world: &W, sense: &MobSense, herd: &[HerdMate]) -> Drive {
        let leader = herd.iter().filter(|m| m.species == mob.species).min_by_key(|m| m.id);
        let scared = herd.iter().any(|m| m.species == mob.species && m.fleeing);
        if scared {
            mob.panic = mob.panic.max(0.8);
        }
        if let Some(lead) = leader {
            if lead.id != mob.id {
                let follow = 2.0 + (mob.id % 4) as f64 + mob.persona.sociability as f64;
                let dx = mob.x - lead.x;
                let dz = mob.z - lead.z;
                let dist = dx.hypot(dz).max(0.2);
                let tx = lead.x + dx / dist * follow;
                let tz = lead.z + dz / dist * follow;
                if mob.flock_hold <= 0.0 {
                    mob.flock_x = tx;
                    mob.flock_z = tz;
                    mob.flock_hold = 0.9;
                }
                let (fx, fz) = dest_not_toward_player(mob, sense, mob.flock_x, mob.flock_z);
                set_dest(mob, fx, fz);
                let speed = if sense.dusk > 0.7 { mob.species.params().cruise_speed * 1.15 } else { mob.species.params().cruise_speed };
                return Drive::ground(yaw_toward(mob.x, mob.z, mob.flock_x, mob.flock_z), speed);
            }
        }
        Drive::ground(mob.desired_yaw, 0.0)
    }
    fn stop(&self, mob: &mut Mob) {
        mob.dest = None;
    }
}

impl Goal for WanderGoal {
    fn id(&self) -> GoalId { GoalId::Wander }
    fn priority(&self) -> i32 { 5 }
    fn flags(&self) -> u8 { MOVE }
    fn can_start(&self, mob: &Mob, sense: &MobSense, _herd: &[HerdMate]) -> bool {
        if matches!(mob.species, Species::Guide | Species::Skywhale | Species::Cloudray | Species::Fairy | Species::Skyjelly) {
            return false;
        }
        if mob.dest.is_some() {
            return true;
        }
        let chance = (1.0 / 120.0) * (0.6 + mob.persona.curiosity);
        let tide_rush = sense.dusk > 0.75;
        let roll = rng(mob, 50);
        roll < if tide_rush { chance * 1.8 } else { chance } || mob.state_timer <= 0.0
    }
    fn can_continue(&self, mob: &Mob, _sense: &MobSense, _herd: &[HerdMate]) -> bool {
        mob.dest.is_some() && mob.behavior_state != BehaviorState::Flee
    }
    fn start(&self, mob: &mut Mob, _sense: &MobSense) {
        enter(mob, BehaviorState::Cruise, 2.0 + rng(mob, 51) * 2.0);
        let radius = mob.persona.wander_radius as f64;
        let ang = rng(mob, 52) * std::f32::consts::TAU;
        let roll = rng(mob, 53);
        let dist = if roll < 0.45 {
            1.1 + rng(mob, 81) as f64 * 1.8
        } else if roll < 0.88 {
            2.4 + rng(mob, 82) as f64 * radius * 0.55
        } else {
            6.0 + rng(mob, 83) as f64 * radius
        };
        let (hx, _, hz) = mob.home;
        let tx = hx + ang.sin() as f64 * dist;
        let tz = hz - ang.cos() as f64 * dist;
        let (tx, tz) = dest_not_toward_player(mob, _sense, tx, tz);
        set_dest(mob, tx, tz);
        face(mob, yaw_toward(mob.x, mob.z, tx, tz));
    }
    fn tick<W: Cells + ?Sized>(&self, mob: &mut Mob, _dt: f32, world: &W, sense: &MobSense, _herd: &[HerdMate]) -> Drive {
        if sense.dusk < 0.22 && nav::on_graze(world, mob) && matches!(mob.species, Species::Woolhop | Species::Mossback) {
            // Morning graze: pause instead of roaming.
            if rng(mob, 54) < 0.02 {
                mob.dest = None;
                enter(mob, BehaviorState::Graze, 1.8);
                return Drive::ground(mob.desired_yaw, 0.0);
            }
        }
        if sense.dusk > 0.28 && sense.dusk < 0.48 && rng(mob, 55) < 0.015 {
            mob.dest = None;
            enter(mob, BehaviorState::Idle, 2.4 * mob.persona.idle_mul);
            return Drive::ground(mob.desired_yaw, 0.0);
        }
        if rng(mob, 84) < 0.012 {
            mob.dest = None;
            enter(mob, BehaviorState::Idle, 0.8 + rng(mob, 85) * 1.1);
            return Drive::ground(mob.desired_yaw, 0.0);
        }
        if let Some((tx, tz)) = mob.dest {
            if water_at(world, tx, tz, mob.y) {
                mob.dest = None;
                return Drive::ground(mob.desired_yaw, 0.0);
            }
        }
        let speed = if sense.dusk > 0.75 {
            mob.species.params().cruise_speed * 1.2
        } else {
            mob.species.params().cruise_speed
        };
        Drive::ground(mob.desired_yaw, speed)
    }
    fn stop(&self, mob: &mut Mob) {
        mob.dest = None;
    }
}

impl Goal for LookAtPlayerGoal {
    fn id(&self) -> GoalId { GoalId::LookAtPlayer }
    fn priority(&self) -> i32 { 6 }
    fn flags(&self) -> u8 { LOOK }
    fn can_start(&self, mob: &Mob, sense: &MobSense, _herd: &[HerdMate]) -> bool {
        let range = 4.0 + mob.persona.curiosity as f64 * (mob.species.params().notice as f64);
        player_dist(mob, sense) < range
    }
    fn can_continue(&self, mob: &Mob, sense: &MobSense, herd: &[HerdMate]) -> bool {
        self.can_start(mob, sense, herd)
    }
    fn start(&self, _mob: &mut Mob, _sense: &MobSense) {}
    fn tick<W: Cells + ?Sized>(&self, mob: &mut Mob, _dt: f32, _world: &W, sense: &MobSense, _herd: &[HerdMate]) -> Drive {
        let look = yaw_toward(mob.x, mob.z, sense.px, sense.pz);
        Drive::ground(mob.desired_yaw, 0.0).with_look(look)
    }
    fn stop(&self, _mob: &mut Mob) {}
}

impl Goal for RandomLookGoal {
    fn id(&self) -> GoalId { GoalId::RandomLook }
    fn priority(&self) -> i32 { 7 }
    fn flags(&self) -> u8 { LOOK }
    fn can_start(&self, mob: &Mob, _sense: &MobSense, _herd: &[HerdMate]) -> bool {
        rng(mob, 56) < 0.04
    }
    fn can_continue(&self, mob: &Mob, _sense: &MobSense, _herd: &[HerdMate]) -> bool {
        mob.state_timer > 0.0 && mob.behavior_state == BehaviorState::Idle
    }
    fn start(&self, mob: &mut Mob, _sense: &MobSense) {
        enter(mob, BehaviorState::Idle, 1.2);
        mob.look_yaw = super::wrap_yaw(mob.yaw + (rng(mob, 57) - 0.5) * 1.4);
    }
    fn tick<W: Cells + ?Sized>(&self, mob: &mut Mob, _dt: f32, _world: &W, _sense: &MobSense, _herd: &[HerdMate]) -> Drive {
        Drive::ground(mob.desired_yaw, 0.0).with_look(mob.look_yaw)
    }
    fn stop(&self, _mob: &mut Mob) {}
}

impl Goal for IdleGoal {
    fn id(&self) -> GoalId { GoalId::Idle }
    fn priority(&self) -> i32 { 8 }
    fn flags(&self) -> u8 { MOVE | LOOK }
    fn can_start(&self, _mob: &Mob, _sense: &MobSense, _herd: &[HerdMate]) -> bool { true }
    fn can_continue(&self, mob: &Mob, _sense: &MobSense, _herd: &[HerdMate]) -> bool {
        mob.state_timer > 0.0
    }
    fn start(&self, mob: &mut Mob, _sense: &MobSense) {
        if !matches!(mob.behavior_state, BehaviorState::Graze | BehaviorState::Idle | BehaviorState::Perch) {
            enter(mob, BehaviorState::Idle, 1.0 + rng(mob, 58) * 1.5);
        }
    }
    fn tick<W: Cells + ?Sized>(&self, mob: &mut Mob, _dt: f32, _world: &W, _sense: &MobSense, _herd: &[HerdMate]) -> Drive {
        Drive::ground(mob.desired_yaw, 0.0)
    }
    fn stop(&self, _mob: &mut Mob) {}
}

impl Goal for SpeciesGoal {
    fn id(&self) -> GoalId { GoalId::Species }
    fn priority(&self) -> i32 { 4 }
    fn flags(&self) -> u8 { MOVE | LOOK | JUMP }
    fn can_start(&self, _mob: &Mob, _sense: &MobSense, _herd: &[HerdMate]) -> bool { true }
    fn can_continue(&self, _mob: &Mob, _sense: &MobSense, _herd: &[HerdMate]) -> bool { true }
    fn start(&self, _mob: &mut Mob, _sense: &MobSense) {}
    fn tick<W: Cells + ?Sized>(&self, mob: &mut Mob, dt: f32, world: &W, sense: &MobSense, herd: &[HerdMate]) -> Drive {
        species::tick(mob, dt, world, sense, herd)
    }
    fn stop(&self, _mob: &mut Mob) {}
}

fn overlaps(a: u8, b: u8) -> bool {
    a & b != 0
}

const ALL: [GoalId; 14] = [
    GoalId::Float,
    GoalId::Panic,
    GoalId::Swim,
    GoalId::AvoidCliff,
    GoalId::Tempt,
    GoalId::Rest,
    GoalId::Shelter,
    GoalId::Social,
    GoalId::Species,
    GoalId::Flock,
    GoalId::Wander,
    GoalId::LookAtPlayer,
    GoalId::RandomLook,
    GoalId::Idle,
];

fn priority(id: GoalId) -> i32 {
    match id {
        GoalId::Float => 0,
        GoalId::Panic | GoalId::Swim => 1,
        GoalId::AvoidCliff => 2,
        GoalId::Tempt | GoalId::Shelter | GoalId::Social | GoalId::Rest => 3,
        GoalId::Species | GoalId::Flock => 4,
        GoalId::Wander => 5,
        GoalId::LookAtPlayer => 6,
        GoalId::RandomLook => 7,
        GoalId::Idle => 8,
    }
}

fn flags(id: GoalId) -> u8 {
    match id {
        GoalId::Float | GoalId::Swim => MOVE | JUMP,
        GoalId::Panic => MOVE | LOOK | JUMP,
        GoalId::AvoidCliff | GoalId::Flock | GoalId::Wander | GoalId::Shelter => MOVE,
        GoalId::Tempt | GoalId::Social | GoalId::Rest => MOVE | LOOK,
        GoalId::LookAtPlayer | GoalId::RandomLook => LOOK,
        GoalId::Idle | GoalId::Species => MOVE | LOOK | JUMP,
    }
}

fn can_start(id: GoalId, mob: &Mob, sense: &MobSense, herd: &[HerdMate]) -> bool {
    match id {
        GoalId::Float => FloatGoal.can_start(mob, sense, herd),
        GoalId::Panic => PanicGoal.can_start(mob, sense, herd),
        GoalId::Swim => SwimGoal.can_start(mob, sense, herd),
        GoalId::AvoidCliff => AvoidCliffGoal.can_start(mob, sense, herd),
        GoalId::Tempt => TemptGoal.can_start(mob, sense, herd),
        GoalId::Shelter => ShelterGoal.can_start(mob, sense, herd),
        GoalId::Social => SocialGoal.can_start(mob, sense, herd),
        GoalId::Rest => RestGoal.can_start(mob, sense, herd),
        GoalId::Flock => FlockGoal.can_start(mob, sense, herd),
        GoalId::Wander => WanderGoal.can_start(mob, sense, herd),
        GoalId::LookAtPlayer => LookAtPlayerGoal.can_start(mob, sense, herd),
        GoalId::RandomLook => RandomLookGoal.can_start(mob, sense, herd),
        GoalId::Idle => IdleGoal.can_start(mob, sense, herd),
        GoalId::Species => SpeciesGoal.can_start(mob, sense, herd),
    }
}

fn can_continue(id: GoalId, mob: &Mob, sense: &MobSense, herd: &[HerdMate]) -> bool {
    match id {
        GoalId::Float => FloatGoal.can_continue(mob, sense, herd),
        GoalId::Panic => PanicGoal.can_continue(mob, sense, herd),
        GoalId::Swim => SwimGoal.can_continue(mob, sense, herd),
        GoalId::AvoidCliff => AvoidCliffGoal.can_continue(mob, sense, herd),
        GoalId::Tempt => TemptGoal.can_continue(mob, sense, herd),
        GoalId::Shelter => ShelterGoal.can_continue(mob, sense, herd),
        GoalId::Social => SocialGoal.can_continue(mob, sense, herd),
        GoalId::Rest => RestGoal.can_continue(mob, sense, herd),
        GoalId::Flock => FlockGoal.can_continue(mob, sense, herd),
        GoalId::Wander => WanderGoal.can_continue(mob, sense, herd),
        GoalId::LookAtPlayer => LookAtPlayerGoal.can_continue(mob, sense, herd),
        GoalId::RandomLook => RandomLookGoal.can_continue(mob, sense, herd),
        GoalId::Idle => IdleGoal.can_continue(mob, sense, herd),
        GoalId::Species => SpeciesGoal.can_continue(mob, sense, herd),
    }
}

fn start(id: GoalId, mob: &mut Mob, sense: &MobSense) {
    match id {
        GoalId::Float => FloatGoal.start(mob, sense),
        GoalId::Panic => PanicGoal.start(mob, sense),
        GoalId::Swim => SwimGoal.start(mob, sense),
        GoalId::AvoidCliff => AvoidCliffGoal.start(mob, sense),
        GoalId::Tempt => TemptGoal.start(mob, sense),
        GoalId::Shelter => ShelterGoal.start(mob, sense),
        GoalId::Social => SocialGoal.start(mob, sense),
        GoalId::Rest => RestGoal.start(mob, sense),
        GoalId::Flock => FlockGoal.start(mob, sense),
        GoalId::Wander => WanderGoal.start(mob, sense),
        GoalId::LookAtPlayer => LookAtPlayerGoal.start(mob, sense),
        GoalId::RandomLook => RandomLookGoal.start(mob, sense),
        GoalId::Idle => IdleGoal.start(mob, sense),
        GoalId::Species => SpeciesGoal.start(mob, sense),
    }
}

fn stop(id: GoalId, mob: &mut Mob) {
    match id {
        GoalId::Float => FloatGoal.stop(mob),
        GoalId::Panic => PanicGoal.stop(mob),
        GoalId::Swim => SwimGoal.stop(mob),
        GoalId::AvoidCliff => AvoidCliffGoal.stop(mob),
        GoalId::Tempt => TemptGoal.stop(mob),
        GoalId::Shelter => ShelterGoal.stop(mob),
        GoalId::Social => SocialGoal.stop(mob),
        GoalId::Rest => RestGoal.stop(mob),
        GoalId::Flock => FlockGoal.stop(mob),
        GoalId::Wander => WanderGoal.stop(mob),
        GoalId::LookAtPlayer => LookAtPlayerGoal.stop(mob),
        GoalId::RandomLook => RandomLookGoal.stop(mob),
        GoalId::Idle => IdleGoal.stop(mob),
        GoalId::Species => SpeciesGoal.stop(mob),
    }
}

fn tick_goal<W: Cells + ?Sized>(
    id: GoalId,
    mob: &mut Mob,
    dt: f32,
    world: &W,
    sense: &MobSense,
    herd: &[HerdMate],
) -> Drive {
    match id {
        GoalId::Float => FloatGoal.tick(mob, dt, world, sense, herd),
        GoalId::Panic => PanicGoal.tick(mob, dt, world, sense, herd),
        GoalId::AvoidCliff => AvoidCliffGoal.tick(mob, dt, world, sense, herd),
        GoalId::Tempt => TemptGoal.tick(mob, dt, world, sense, herd),
        GoalId::Swim => SwimGoal.tick(mob, dt, world, sense, herd),
        GoalId::Shelter => ShelterGoal.tick(mob, dt, world, sense, herd),
        GoalId::Social => SocialGoal.tick(mob, dt, world, sense, herd),
        GoalId::Rest => RestGoal.tick(mob, dt, world, sense, herd),
        GoalId::Flock => FlockGoal.tick(mob, dt, world, sense, herd),
        GoalId::Wander => WanderGoal.tick(mob, dt, world, sense, herd),
        GoalId::LookAtPlayer => LookAtPlayerGoal.tick(mob, dt, world, sense, herd),
        GoalId::RandomLook => RandomLookGoal.tick(mob, dt, world, sense, herd),
        GoalId::Idle => IdleGoal.tick(mob, dt, world, sense, herd),
        GoalId::Species => SpeciesGoal.tick(mob, dt, world, sense, herd),
    }
}

/// Pick active goals and produce this tick's drive.
pub fn select_and_tick<W: Cells + ?Sized>(
    mob: &mut Mob,
    dt: f32,
    world: &W,
    sense: &MobSense,
    herd: &[HerdMate],
) -> Drive {
    let offset = (mob.id % 10) as u32;
    let reeval = mob.tick.wrapping_add(offset) % 10 == 0 || mob.goal_move.is_none();

    if reeval {
        consider(mob, sense, herd, MOVE | JUMP, true);
        consider(mob, sense, herd, LOOK, false);
    } else {
        if let Some(id) = mob.goal_move {
            if !can_continue(id, mob, sense, herd) {
                stop(id, mob);
                mob.goal_move = None;
            }
        }
        if let Some(id) = mob.goal_look {
            if !can_continue(id, mob, sense, herd) {
                stop(id, mob);
                mob.goal_look = None;
            }
        }
        if mob.goal_move.is_none() {
            consider(mob, sense, herd, MOVE | JUMP, true);
        }
        if mob.goal_look.is_none() {
            consider(mob, sense, herd, LOOK, false);
        }
    }

    let mut drive = if let Some(id) = mob.goal_move {
        tick_goal(id, mob, dt, world, sense, herd)
    } else {
        species::tick(mob, dt, world, sense, herd)
    };

    if let Some(id) = mob.goal_look {
        if mob.goal_move != Some(id) {
            let look_drive = tick_goal(id, mob, dt, world, sense, herd);
            drive.look = look_drive.look;
        }
    }
    drive
}

fn consider(mob: &mut Mob, sense: &MobSense, herd: &[HerdMate], mask: u8, movement: bool) {
    let current = if movement { mob.goal_move } else { mob.goal_look };
    let current_pri = current.map(priority).unwrap_or(99);
    let mut best: Option<GoalId> = None;
    for id in ALL {
        if !overlaps(flags(id), mask) {
            continue;
        }
        if current == Some(id) {
            continue;
        }
        if priority(id) >= current_pri {
            continue;
        }
        if can_start(id, mob, sense, herd) {
            if best.map(|b| priority(id) < priority(b)).unwrap_or(true) {
                best = Some(id);
            }
        }
    }
    if let Some(id) = best {
        if let Some(old) = current {
            stop(old, mob);
        }
        start(id, mob, sense);
        if movement {
            mob.goal_move = Some(id);
        } else {
            mob.goal_look = Some(id);
        }
    } else if current.is_none() && movement {
        start(GoalId::Species, mob, sense);
        mob.goal_move = Some(GoalId::Species);
    }
}
