//! skywhale movement.

use crate::config::{CLOUD_SEA, LAYER};
use crate::mobs::Mob;
use crate::player::Cells;

use super::super::*;

pub(crate) fn skywhale<W: Cells + ?Sized>(mob: &mut Mob, dt: f32, world: &W, _sense: &MobSense) -> Drive {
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

