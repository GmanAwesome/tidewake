//! mossback movement.

use crate::mobs::Mob;
use crate::player::Cells;

use super::super::*;

pub(crate) fn mossback<W: Cells + ?Sized>(mob: &mut Mob, _dt: f32, world: &W, sense: &MobSense) -> Drive {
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
    if sense.dusk < 0.3 && on_graze(world, mob) && mob.behavior_state != BehaviorState::Bask && rng(mob, 90) < 0.01 {
        enter(mob, BehaviorState::Bask, 5.0 + rng(mob, 91) * 4.0);
    }
    if near_tree(world, mob) && mob.behavior_state == BehaviorState::Idle && rng(mob, 92) < 0.02 {
        enter(mob, BehaviorState::Sit, 1.6);
        mob.squash = 0.92;
    }
    match mob.behavior_state {
        BehaviorState::Bask | BehaviorState::Sit => {
            if mob.state_timer <= 0.0 {
                enter(mob, BehaviorState::Idle, 1.2);
            }
            Drive::ground(mob.desired_yaw, 0.0).with_look(look)
        }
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

