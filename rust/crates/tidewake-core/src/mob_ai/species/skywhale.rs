//! skywhale movement.

use crate::config::{CLOUD_SEA, FLIGHT_CEILING, LAYER};
use crate::mobs::Mob;
use crate::player::Cells;

use super::super::*;

pub(crate) fn skywhale<W: Cells + ?Sized>(mob: &mut Mob, dt: f32, world: &W, _sense: &MobSense, herd: &[HerdMate]) -> Drive {
    let p = mob.species.params();
    if mob.behavior_state != BehaviorState::Cruise && mob.behavior_state != BehaviorState::Circle && mob.behavior_state != BehaviorState::Orbit {
        enter(mob, BehaviorState::Cruise, 8.0);
    }
    if let Some(mate) = herd.iter().find(|m| m.id != mob.id && m.species == Species::Skywhale) {
        let d = (mate.x - mob.x).hypot(mate.z - mob.z);
        if d > 10.0 && d < 36.0 {
            face(mob, yaw_toward(mob.x, mob.z, mate.x, mate.z));
            mob.behavior_state = BehaviorState::Orbit;
        }
    }
    if mob.state_timer <= 0.0 {
        let roll = rng(mob, 30);
        let next = if roll < 0.18 {
            BehaviorState::Circle
        } else if roll < 0.32 {
            BehaviorState::Dart
        } else {
            BehaviorState::Cruise
        };
        enter(mob, next, 7.0 + rng(mob, 31) * 8.0);
        let turn = (rng(mob, 32) - 0.5) * 1.1;
        face(mob, mob.desired_yaw + turn);
        if mob.behavior_state == BehaviorState::Circle {
            mob.cruise_y = (mob.cruise_y + 4.5).min(FLIGHT_CEILING - 6.0);
        } else if mob.behavior_state == BehaviorState::Dart {
            mob.cruise_y = (mob.cruise_y - 3.2).max(CLOUD_SEA as f64 * LAYER + 5.0);
        } else {
            mob.cruise_y = (CLOUD_SEA as f64 * LAYER + 8.0)
                .max(mob.cruise_y + (rng(mob, 33) as f64 - 0.5) * 4.0)
                .min(FLIGHT_CEILING - 6.0);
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

