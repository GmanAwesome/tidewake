//! islekit movement.

use crate::mobs::Mob;

use super::super::*;

pub(crate) fn islekit(mob: &mut Mob, dt: f32, sense: &MobSense) -> Drive {
    let p = mob.species.params();
    let dist = player_dist(mob, sense);
    let rushed = sense.sprinting || sense.player_speed > 5.2;
    if rushed && dist < p.shy as f64 {
        enter(mob, BehaviorState::Flee, 1.1);
    }
    if mob.behavior_state == BehaviorState::Flee {
        let away = yaw_toward(sense.px, sense.pz, mob.x, mob.z);
        let glance = yaw_toward(mob.x, mob.z, sense.px, sense.pz);
        if mob.state_timer <= 0.0 {
            enter(mob, BehaviorState::Circle, 1.4);
        }
        return hop_drive(mob, away, p.flee_speed).with_look(glance);
    }
    let calm = sense.crouching || sense.player_speed < 0.6;
    if dist < 11.0 {
        if calm && dist < 7.5 {
            if mob.behavior_state != BehaviorState::Dart && mob.behavior_state != BehaviorState::Circle {
                enter(mob, BehaviorState::Circle, 1.6);
            }
            if mob.behavior_state == BehaviorState::Circle && dist < 4.2 && mob.state_timer < 0.5 {
                enter(mob, BehaviorState::Dart, 0.45);
            }
            if mob.behavior_state == BehaviorState::Dart {
                let pounce = yaw_toward(mob.x, mob.z, sense.px, sense.pz);
                mob.squash = 0.82;
                if mob.state_timer <= 0.0 || dist < 1.3 {
                    enter(mob, BehaviorState::Circle, 1.2);
                }
                return hop_drive(mob, pounce, p.cruise_speed * 1.4);
            }
            let ring = orbit_yaw(mob, sense.px, sense.pz, 5.6, dt);
            return Drive::ground(ring, p.cruise_speed * 0.85);
        }
        // Curious ring: stay 4–8 m out, with hysteresis so the band does not chatter.
        if dist < 3.4 || (mob.orbit_mode == 3 && dist < 4.6) {
            mob.orbit_mode = 3;
            enter(mob, BehaviorState::Flee, 0.7);
            let away = yaw_toward(sense.px, sense.pz, mob.x, mob.z);
            return hop_drive(mob, away, p.flee_speed * 0.8);
        }
        if dist > 8.6 || (mob.orbit_mode == 2 && dist > 7.4) {
            mob.orbit_mode = 2;
            let toward = yaw_toward(mob.x, mob.z, sense.px, sense.pz);
            enter(mob, BehaviorState::Stalk, 0.8);
            return Drive::ground(toward, p.cruise_speed * 0.7);
        }
        mob.orbit_mode = 1;
        enter(mob, BehaviorState::Orbit, 1.0);
        let ring = orbit_yaw(mob, sense.px, sense.pz, 6.0, dt);
        return Drive::ground(ring, p.cruise_speed * 0.75);
    }
    if mob.state_timer <= 0.0 {
        enter(mob, BehaviorState::Idle, 0.6 + rng(mob, 23));
        let turn = (rng(mob, 24) - 0.5) * 1.6;
        face(mob, mob.desired_yaw + turn);
        tether_yaw(mob);
    }
    let speed = if mob.behavior_state == BehaviorState::Idle { 0.0 } else { p.cruise_speed * 0.6 };
    Drive::ground(mob.desired_yaw, speed)
}

