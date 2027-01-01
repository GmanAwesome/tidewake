//! woolhop movement.

use crate::mobs::Mob;
use crate::player::Cells;

use super::super::*;

pub(crate) fn woolhop<W: Cells + ?Sized>(
    mob: &mut Mob,
    dt: f32,
    world: &W,
    sense: &MobSense,
    herd: &[HerdMate],
) -> Drive {
    let p = mob.species.params();
    let dist = player_dist(mob, sense);
    let spooked_friend = herd.iter().any(|m| {
        m.id != mob.id && m.species == Species::Woolhop && m.fleeing && (m.x - mob.x).hypot(m.z - mob.z) < 8.0
    });
    if (dist < p.shy as f64 && (sense.sprinting || sense.player_speed > 5.0)) || spooked_friend || mob.panic > 0.0 {
        if mob.behavior_state != BehaviorState::Flee {
            enter(mob, BehaviorState::Flee, 1.4 + rng(mob, 1) * 0.8);
            roll_on_enter(mob, 2);
            mob.panic = mob.panic.max(1.2);
            mob.startle_hopped = false;
        }
    }

    if mob.behavior_state == BehaviorState::Flee {
        let away = if mob.panic > 2.0 {
            if mob.panic_turn <= 0.0 {
                mob.panic_yaw = rng(mob, 86) * TAU;
                mob.panic_turn = 0.55;
            }
            mob.panic_yaw
        } else {
            yaw_toward(sense.px, sense.pz, mob.x, mob.z) + (mob.ai_roll - 0.5) * 0.7
        };
        let (dx, dz) = dest_along(mob, away, 6.0);
        set_dest(mob, dx, dz);
        if mob.state_timer <= 0.0 {
            enter(mob, BehaviorState::Graze, 1.2);
            mob.startle_hopped = false;
        }
        let mut drive = Drive::ground(away, p.flee_speed);
        if !mob.startle_hopped && mob.on_ground {
            drive.vertical = Vertical::Launch(p.hop_vy);
            mob.startle_hopped = true;
            mob.hop_cd = 5.0;
        }
        return drive;
    }

    if mob.persona.follows_player {
        if let Some(drive) = follower_tick(mob, sense, dist, p.cruise_speed) {
            return drive;
        }
    }

    if mob.persona.follows_player && sense.holds_treat() && dist < 9.0 {
        let toward = yaw_toward(mob.x, mob.z, sense.px, sense.pz);
        if dist > 1.6 {
            enter(mob, BehaviorState::Cruise, 0.6);
            set_dest(mob, sense.px, sense.pz);
            return Drive::ground(toward, p.cruise_speed * 1.15);
        }
        mob.dest = None;
        enter(mob, BehaviorState::Graze, 0.7);
        return Drive::ground(toward, 0.0).with_look(toward);
    }

    if sense.raining && mob.behavior_state != BehaviorState::Flee && rng(mob, 87) < 0.01 {
        enter(mob, BehaviorState::Sit, 0.7);
        mob.wing_phase += 1.4;
        return Drive::ground(mob.desired_yaw, 0.0);
    }
    if !sense.raining && mob.fidget == Some(crate::mob_ai::Fidget::HeadShake) && mob.behavior_state == BehaviorState::Idle {
        mob.wing_phase += 0.8;
    }

    let herd_near = herd_centroid(mob, herd, Species::Woolhop, 11.0);
    if let Some((cx, cz, n)) = herd_near {
        if n >= 1 && mob.persona.sociability > 0.42 {
            if mob.flock_hold <= 0.0 {
                mob.flock_x = cx;
                mob.flock_z = cz;
                mob.flock_hold = 0.85;
            }
            let spread = (mob.x - mob.flock_x).hypot(mob.z - mob.flock_z);
            if spread > 4.5 && mob.behavior_state != BehaviorState::Flock {
                enter(mob, BehaviorState::Flock, 1.4);
            }
            if spread < 3.2 && mob.behavior_state == BehaviorState::Flock {
                enter(mob, BehaviorState::Graze, 1.6);
                mob.dest = None;
            }
            if mob.behavior_state == BehaviorState::Flock {
                let (fx, fz) = dest_not_toward_player(mob, sense, mob.flock_x, mob.flock_z);
                set_dest(mob, fx, fz);
                if mob.state_timer <= 0.0 {
                    enter(mob, BehaviorState::Cruise, 1.2);
                }
                return Drive::ground(yaw_toward(mob.x, mob.z, mob.flock_x, mob.flock_z), p.cruise_speed);
            }
        }
    }

    let happy = sense.dusk < 0.35
        && on_graze(world, mob)
        && herd_near.map(|(_, _, n)| n >= 1).unwrap_or(false)
        && mob.hop_cd <= 0.0
        && mob.on_ground
        && matches!(mob.behavior_state, BehaviorState::Graze | BehaviorState::Idle);

    match mob.behavior_state {
        BehaviorState::Cruise | BehaviorState::Hop => {
            if mob.dest.is_none() || control::arrived(mob, mob.dest.unwrap()) || mob.state_timer <= 0.0 {
                let graze = on_graze(world, mob) && rng(mob, 3) < 0.55;
                let grazer = matches!(mob.persona.quirk, crate::mob_ai::Quirk::Grazer);
                let wander = matches!(mob.persona.quirk, crate::mob_ai::Quirk::Wanderer);
                if graze || grazer {
                    enter(mob, BehaviorState::Graze, if grazer { 3.2 } else { 1.4 } + rng(mob, 4) * 1.6);
                } else {
                    enter(mob, BehaviorState::Idle, if wander { 0.35 } else { 1.1 } + rng(mob, 5) * 1.2);
                }
                mob.dest = None;
                Drive::ground(mob.desired_yaw, 0.0)
            } else {
                Drive::ground(mob.desired_yaw, p.cruise_speed)
            }
        }
        BehaviorState::Graze | BehaviorState::Idle => {
            if happy {
                mob.hop_cd = 5.0 + rng(mob, 42) * 3.0;
                let mut drive = Drive::ground(mob.desired_yaw, 0.0);
                drive.vertical = Vertical::Launch(p.hop_vy);
                return drive;
            }
            if mob.state_timer <= 0.0 {
                let turn = (rng(mob, 6) - 0.5) * 1.8;
                face(mob, mob.desired_yaw + turn);
                tether_yaw(mob);
                let wander = matches!(mob.persona.quirk, crate::mob_ai::Quirk::Wanderer);
                let grazer = matches!(mob.persona.quirk, crate::mob_ai::Quirk::Grazer);
                let cruise = if wander { 2.8 } else if grazer { 0.9 } else { 1.6 } + rng(mob, 43) * 1.2;
                enter(mob, BehaviorState::Cruise, cruise);
                let reach = if wander { 5.5 } else { 1.6 } + mob.persona.wander_radius as f64 * 0.25;
                let (dx, dz) = dest_along(mob, mob.desired_yaw, reach + rng(mob, 44) as f64 * 1.4);
                let (dx, dz) = dest_not_toward_player(mob, sense, dx, dz);
                set_dest(mob, dx, dz);
            }
            let _ = dt;
            Drive::ground(mob.desired_yaw, 0.0)
        }
        _ => {
            enter(mob, BehaviorState::Cruise, 1.8);
            let (dx, dz) = dest_along(mob, mob.desired_yaw, 3.0);
            let (dx, dz) = dest_not_toward_player(mob, sense, dx, dz);
            set_dest(mob, dx, dz);
            Drive::ground(mob.desired_yaw, p.cruise_speed)
        }
    }
}

/// Rare follower woolhops trail now and then, hold 2.5–5 m, then lose interest.
fn follower_tick(mob: &mut Mob, sense: &MobSense, dist: f64, cruise: f32) -> Option<Drive> {
    let look = yaw_toward(mob.x, mob.z, sense.px, sense.pz);
    if dist > 13.5 {
        mob.interest_hold = 0.0;
        return None;
    }
    if mob.interest_hold <= 0.0 {
        let ready = mob.tick % 47 == (mob.id % 47) as u32;
        if dist < 11.0 && dist > 2.2 && ready && rng(mob, 61) < 0.18 {
            mob.interest_hold = 6.5 + rng(mob, 62) * 4.0;
        } else {
            return None;
        }
    }
    if dist > 5.0 {
        let dx = mob.x - sense.px;
        let dz = mob.z - sense.pz;
        let len = dx.hypot(dz).max(0.2);
        let hold = 3.6;
        let tx = sense.px + dx / len * hold;
        let tz = sense.pz + dz / len * hold;
        enter(mob, BehaviorState::Cruise, 0.7);
        set_dest(mob, tx, tz);
        Some(Drive::ground(look, cruise * 0.95).with_look(look))
    } else if dist < 2.5 {
        mob.dest = None;
        enter(mob, BehaviorState::Idle, 0.6);
        Some(Drive::ground(mob.desired_yaw, 0.0).with_look(look))
    } else {
        mob.dest = None;
        if mob.behavior_state != BehaviorState::Graze {
            enter(mob, BehaviorState::Graze, 1.1);
        }
        Some(Drive::ground(mob.desired_yaw, 0.0).with_look(look))
    }
}

