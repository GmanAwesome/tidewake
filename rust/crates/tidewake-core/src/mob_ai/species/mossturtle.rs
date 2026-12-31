//! mossturtle movement.

use crate::mobs::Mob;
use crate::player::Cells;

use super::super::*;
use super::super::nav::Interest;

pub(crate) fn mossturtle<W: Cells + ?Sized>(mob: &mut Mob, dt: f32, world: &W, sense: &MobSense) -> Drive {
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

