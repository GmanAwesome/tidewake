//! guide movement.

use crate::mobs::Mob;
use crate::player::Cells;

use super::super::*;

pub(crate) fn guide<W: Cells + ?Sized>(
    mob: &mut Mob,
    dt: f32,
    world: &W,
    sense: &MobSense,
    herd: &[HerdMate],
) -> Drive {
    let dist = player_dist(mob, sense);
    let mut look = mob.desired_yaw;
    if dist < 6.0 {
        look = yaw_toward(mob.x, mob.z, sense.px, sense.pz);
        face(mob, look);
    }
    let (hx, _, hz) = mob.home;
    if sense.dusk > 0.62 {
        let home_d = (mob.x - hx).hypot(mob.z - hz);
        if home_d > 1.6 {
            set_dest(mob, hx, hz);
            enter(mob, BehaviorState::Cruise, 1.4);
            return Drive::ground(yaw_toward(mob.x, mob.z, hx, hz), 0.85).with_look(look);
        }
        enter(mob, BehaviorState::Sit, 2.4);
        mob.dest = None;
        return Drive::ground(mob.desired_yaw, 0.0).with_look(look);
    }
    if let Some(mate) = herd.iter().find(|m| m.id != mob.id && m.species == Species::Guide && (m.x - mob.x).hypot(m.z - mob.z) < 7.0) {
        if mob.social_cd <= 0.0 && rng(mob, 98) < 0.03 {
            enter(mob, BehaviorState::Social, 2.0);
            set_dest(mob, mate.x, mate.z);
            mob.social_cd = 6.0;
            return Drive::ground(yaw_toward(mob.x, mob.z, mate.x, mate.z), 0.7).with_look(look);
        }
    }
    if near_flower(world, mob.x, mob.y, mob.z) && mob.state_timer <= 0.0 && rng(mob, 99) < 0.4 {
        enter(mob, BehaviorState::Perch, 1.8);
        return Drive::ground(mob.desired_yaw, 0.0).with_look(look);
    }
    if mob.state_timer <= 0.0 {
        if rng(mob, 100) < 0.45 {
            enter(mob, BehaviorState::Idle, 1.2 + rng(mob, 101));
            mob.dest = None;
        } else {
            enter(mob, BehaviorState::Cruise, 1.6);
            let ang = rng(mob, 102) * TAU;
            let reach = 1.4 + rng(mob, 103) as f64 * 3.2;
            let tx = hx + ang.sin() as f64 * reach;
            let tz = hz - ang.cos() as f64 * reach;
            let (tx, tz) = dest_not_toward_player(mob, sense, tx, tz);
            set_dest(mob, tx, tz);
            face(mob, yaw_toward(mob.x, mob.z, tx, tz));
        }
    }
    let speed = if matches!(mob.behavior_state, BehaviorState::Idle | BehaviorState::Sit) { 0.0 } else { 0.75 };
    let _ = dt;
    Drive::ground(mob.desired_yaw, speed).with_look(look)
}
