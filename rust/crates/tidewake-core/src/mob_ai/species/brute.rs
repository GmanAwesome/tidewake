//! brute movement.

use crate::mobs::Mob;

use super::super::*;

pub(crate) fn brute(mob: &mut Mob, _dt: f32, sense: &MobSense) -> Drive {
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
                    enter(mob, BehaviorState::Windup, 0.85);
                    mob.squash = 0.84;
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

