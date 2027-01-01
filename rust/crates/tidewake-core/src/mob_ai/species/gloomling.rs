//! gloomling movement.

use crate::mobs::Mob;
use crate::player::Cells;

use super::super::*;

pub(crate) fn gloomling<W: Cells + ?Sized>(mob: &mut Mob, dt: f32, world: &W, sense: &MobSense) -> Drive {
    let p = mob.species.params();
    if !mob.practice && (sense.dusk < 0.25 || sense.peaceful) {
        mob.fade -= dt * 0.6;
        if mob.fade <= 0.0 {
            mob.alive = false;
        }
    }
    if mob.practice {
        mob.fade = 1.0;
    }
    let dist = player_dist(mob, sense);
    if near_light(world, mob) {
        enter(mob, BehaviorState::Idle, 0.5);
        let pace = wrap_yaw(mob.desired_yaw + (mob.t * 0.7 + mob.seed * 4.0).sin() * 0.35);
        let look = wrap_yaw(pace + (mob.t * 1.4).sin() * 0.4);
        return Drive::ground(pace, p.cruise_speed * 0.25).with_look(look);
    }
    if (dist >= p.notice as f64 || sense.peaceful)
        && sense.dusk > 0.4
        && mob.state_timer <= 0.0
        && mob.behavior_state != BehaviorState::Shelter
        && rng(mob, 105) < 0.35
    {
        enter(mob, BehaviorState::Shelter, 1.6);
        face(mob, rng(mob, 108) * TAU);
        return Drive::ground(mob.desired_yaw, 0.0);
    }
    if dist < p.notice as f64 && !sense.peaceful {
        let flank = flank_point(mob, sense, 2.8);
        if dist < 2.4 {
            enter(mob, BehaviorState::Dart, 0.38);
            let lunge = yaw_toward(mob.x, mob.z, sense.px, sense.pz);
            return Drive::ground(lunge, p.cruise_speed * 1.25);
        }
        enter(mob, BehaviorState::Stalk, 0.6);
        let weave = yaw_toward(mob.x, mob.z, flank.0, flank.1)
            + (mob.t * 0.85 + mob.seed * 4.0).sin() * 0.28;
        return Drive::ground(weave, p.cruise_speed);
    }
    if mob.state_timer <= 0.0 {
        let next = if rng(mob, 106) < 0.22 {
            BehaviorState::Idle
        } else if rng(mob, 109) < 0.2 {
            BehaviorState::Sit
        } else {
            BehaviorState::Cruise
        };
        enter(mob, next, 2.0 + rng(mob, 25) * 2.0);
        face(mob, rng(mob, 26) * TAU);
        roll_on_enter(mob, 27);
        tether_yaw(mob);
    }
    let mut speed = if mob.ai_roll < 0.5 { p.cruise_speed * 0.4 } else { 0.0 };
    if mob.practice {
        speed *= 0.35;
    }
    Drive::ground(mob.desired_yaw, speed)
}

