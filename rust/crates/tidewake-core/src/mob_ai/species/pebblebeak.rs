//! pebblebeak movement.

use crate::mobs::Mob;
use crate::player::Cells;

use super::super::*;

pub(crate) fn pebblebeak<W: Cells + ?Sized>(mob: &mut Mob, dt: f32, world: &W, sense: &MobSense) -> Drive {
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
        BehaviorState::Idle | BehaviorState::Sit => {
            if mob.state_timer <= 0.0 {
                if rng(mob, 88) < 0.18 {
                    enter(mob, BehaviorState::Sit, 1.4 + rng(mob, 89));
                    mob.squash = 0.9;
                } else if on_graze(world, mob) || rng(mob, 9) < 0.6 {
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

