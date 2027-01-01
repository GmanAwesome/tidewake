//! islekit movement.

use crate::mobs::Mob;

use super::super::*;

pub(crate) fn islekit(mob: &mut Mob, dt: f32, sense: &MobSense) -> Drive {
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
    // Watch from where it stands, then potter off. Never orbit or close on the player.
    if dist < 11.0 {
        let glance = yaw_toward(mob.x, mob.z, sense.px, sense.pz);
        if mob.behavior_state != BehaviorState::Idle && mob.behavior_state != BehaviorState::Cruise {
            enter(mob, BehaviorState::Idle, 1.4 + rng(mob, 23));
        }
        if mob.behavior_state == BehaviorState::Idle {
            if mob.state_timer <= 0.0 {
                enter(mob, BehaviorState::Cruise, 1.2 + rng(mob, 24));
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
        return Drive::ground(mob.desired_yaw, p.cruise_speed * 0.55).with_look(glance);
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
