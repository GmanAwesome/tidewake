//! islekit movement.

use crate::mobs::Mob;
use crate::player::Cells;

use super::super::*;

pub(crate) fn islekit<W: Cells + ?Sized>(mob: &mut Mob, dt: f32, world: &W, sense: &MobSense) -> Drive {
    let p = mob.species.params();
    let dist = player_dist(mob, sense);
    let rushed = sense.sprinting || sense.player_speed > 5.2;
    if (rushed && dist < p.shy as f64) || dist < 3.4 {
        if mob.behavior_state != BehaviorState::Flee {
            enter(mob, BehaviorState::Flee, 1.1);
        }
    }
    if mob.behavior_state == BehaviorState::Flee {
        let away = yaw_toward(sense.px, sense.pz, mob.x, mob.z);
        let glance = yaw_toward(mob.x, mob.z, sense.px, sense.pz);
        if mob.state_timer <= 0.0 {
            enter(mob, BehaviorState::Idle, 0.8);
        }
        return hop_drive(mob, away, p.flee_speed).with_look(glance);
    }
    // Day sleep is owned by RestGoal. Here: petal pounce, crouch walk, zoomies, watch.
    if mob.behavior_state == BehaviorState::Dart {
        if mob.state_timer <= 0.0 {
            enter(mob, BehaviorState::Idle, 0.7);
        }
        return hop_drive(mob, mob.desired_yaw, p.cruise_speed * 1.45);
    }
    if let Some((fx, fz)) = committed_interest(world, mob, crate::mob_ai::nav::Interest::FlowerOrLantern) {
        let d = (mob.x - fx).hypot(mob.z - fz);
        if d < 5.5 && d > 1.1 && rng(mob, 94) < 0.04 {
            enter(mob, BehaviorState::Dart, 0.5);
            face(mob, yaw_toward(mob.x, mob.z, fx, fz));
            set_dest(mob, fx, fz);
            return hop_drive(mob, mob.desired_yaw, p.cruise_speed * 1.5);
        }
    }
    if rng(mob, 95) < 0.008 && mob.behavior_state != BehaviorState::Cruise {
        enter(mob, BehaviorState::Dart, 0.9);
        let turn = (rng(mob, 96) - 0.5) * 2.0;
        face(mob, mob.desired_yaw + turn);
        return hop_drive(mob, mob.desired_yaw, p.flee_speed * 0.85);
    }
    if dist < 11.0 {
        let glance = yaw_toward(mob.x, mob.z, sense.px, sense.pz);
        if mob.behavior_state != BehaviorState::Idle && mob.behavior_state != BehaviorState::Cruise && mob.behavior_state != BehaviorState::Stalk {
            enter(mob, BehaviorState::Idle, 1.4 + rng(mob, 23));
        }
        if mob.behavior_state == BehaviorState::Idle {
            if mob.state_timer <= 0.0 {
                let crouch = rng(mob, 97) < 0.4;
                enter(mob, if crouch { BehaviorState::Stalk } else { BehaviorState::Cruise }, 1.2 + rng(mob, 24));
                let turn = (rng(mob, 25) - 0.5) * 1.8;
                face(mob, mob.desired_yaw + turn);
                tether_yaw(mob);
                let (dx, dz) = dest_along(mob, mob.desired_yaw, 2.4 + rng(mob, 26) as f64 * 2.0);
                let (dx, dz) = dest_not_toward_player(mob, sense, dx, dz);
                set_dest(mob, dx, dz);
            }
            return Drive::ground(mob.desired_yaw, 0.0).with_look(glance);
        }
        if mob.dest.is_none() || mob.state_timer <= 0.0 {
            enter(mob, BehaviorState::Idle, 0.9 + rng(mob, 27));
            mob.dest = None;
            return Drive::ground(mob.desired_yaw, 0.0).with_look(glance);
        }
        let speed = if mob.behavior_state == BehaviorState::Stalk { p.cruise_speed * 0.35 } else { p.cruise_speed * 0.55 };
        return Drive::ground(mob.desired_yaw, speed).with_look(glance);
    }
    if mob.state_timer <= 0.0 {
        enter(mob, BehaviorState::Idle, 0.6 + rng(mob, 23));
        let turn = (rng(mob, 24) - 0.5) * 1.6;
        face(mob, mob.desired_yaw + turn);
        tether_yaw(mob);
    }
    let speed = if mob.behavior_state == BehaviorState::Idle { 0.0 } else { p.cruise_speed * 0.6 };
    let _ = dt;
    Drive::ground(mob.desired_yaw, speed)
}
