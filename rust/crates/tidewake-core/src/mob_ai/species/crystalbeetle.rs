//! crystalbeetle movement.

use crate::mobs::Mob;
use crate::player::Cells;

use super::super::*;

pub(crate) fn crystalbeetle<W: Cells + ?Sized>(mob: &mut Mob, dt: f32, world: &W, sense: &MobSense) -> Drive {
    let p = mob.species.params();
    let dist = player_dist(mob, sense);
    let shy = if sense.crouching { 2.1 } else { p.shy };
    if dist < shy as f64 && (sense.sprinting || sense.player_speed > 3.4 || !sense.crouching && dist < 2.6) {
        if mob.behavior_state != BehaviorState::Flee {
            enter(mob, BehaviorState::Flee, 0.9);
            roll_on_enter(mob, 20);
        }
    }
    if mob.behavior_state == BehaviorState::Flee {
        let zig = if mob.ai_roll < 0.5 { HEX60 } else { -HEX60 };
        let away = snap_hex_yaw(yaw_toward(sense.px, sense.pz, mob.x, mob.z) + zig);
        mob.wing_phase += dt * 22.0;
        if mob.state_timer <= 0.0 && dist > shy as f64 + 1.5 {
            enter(mob, BehaviorState::Idle, 0.35);
        }
        return Drive::ground(away, p.flee_speed);
    }
    let shine = near_crystal_or_ore(world, mob);
    match mob.behavior_state {
        BehaviorState::Idle | BehaviorState::Perch | BehaviorState::Sit => {
            if shine {
                mob.wing_phase += dt * 6.0;
            } else {
                mob.wing_phase += dt * 3.0;
            }
            if mob.state_timer <= 0.0 {
                if near_crystal_or_ore(world, mob) && rng(mob, 93) < 0.35 {
                    enter(mob, BehaviorState::Sit, 0.8);
                } else {
                    enter(mob, BehaviorState::Dart, 0.70 + rng(mob, 19) * 0.45);
                    let step = if mob.persona.handedness < 0.0 { -HEX60 } else { HEX60 };
                    let turn = if rng(mob, 21) < 0.35 { 0.0 } else { step };
                    face(mob, snap_hex_yaw(mob.desired_yaw + turn));
                    tether_yaw(mob);
                }
            }
            Drive::ground(mob.desired_yaw, 0.0)
        }
        _ => {
            mob.wing_phase += dt * 18.0;
            if mob.state_timer <= 0.0 {
                let pause = if shine { 0.9 } else { 0.55 } + rng(mob, 22) * 0.4;
                enter(mob, if shine { BehaviorState::Perch } else { BehaviorState::Idle }, pause);
            }
            Drive::ground(mob.desired_yaw, p.cruise_speed * 1.2)
        }
    }
}

