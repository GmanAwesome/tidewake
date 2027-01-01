//! cloudray movement.

use crate::mobs::Mob;
use crate::player::Cells;

use super::super::*;

pub(crate) fn cloudray<W: Cells + ?Sized>(mob: &mut Mob, dt: f32, world: &W, _sense: &MobSense, herd: &[HerdMate]) -> Drive {
    let p = mob.species.params();
    if !matches!(mob.behavior_state, BehaviorState::Circle | BehaviorState::Cruise | BehaviorState::Orbit | BehaviorState::Dart | BehaviorState::Sit) {
        enter(mob, BehaviorState::Circle, 6.0);
    }
    let (hx, _, hz) = mob.home;
    let a = 6.5 + mob.persona.wander_radius as f64 * 0.28;
    let w = 0.42 + mob.persona.speed_mul as f64 * 0.12;
    let t = mob.t as f64 + mob.persona.anim_phase as f64;
    let hand = mob.persona.handedness as f64;
    // Figure-eight: x = a sin(wt), z = a sin(wt) cos(wt), mirrored by handedness.
    let tx = hx + a * (w * t).sin();
    let tz = hz + hand * a * (w * t).sin() * (w * t).cos();
    let want = yaw_toward(mob.x, mob.z, tx, tz);
    let yaw_rate = ang_delta(mob.yaw, want) / dt.max(1e-3);
    mob.bank_roll = (yaw_rate * 0.08).clamp(-0.7, 0.7);
    mob.wing_phase = mob.t * 1.8;
    if mob.state_timer <= 0.0 {
        let roll = rng(mob, 34);
        let pair = herd.iter().any(|m| m.id != mob.id && m.species == Species::Cloudray && (m.x - mob.x).hypot(m.z - mob.z) < 16.0);
        let next = if pair {
            BehaviorState::Orbit
        } else if roll < 0.34 {
            BehaviorState::Dart
        } else if roll < 0.67 {
            BehaviorState::Cruise
        } else {
            BehaviorState::Circle
        };
        enter(mob, next, 3.5 + rng(mob, 35) * 3.0);
        let swoop = matches!(mob.behavior_state, BehaviorState::Dart);
        let ridge = island_top(world, mob.x, mob.z).unwrap_or(mob.home.1);
        mob.cruise_y = if swoop { ridge + 2.4 } else { ridge + 8.0 + rng(mob, 36) as f64 * 4.0 };
        mob.cruise_y = mob.cruise_y.min(crate::config::FLIGHT_CEILING - 4.0);
    }
    let bob = (mob.t * 0.55).sin() as f64 * 0.8;
    Drive {
        yaw: want,
        look: want,
        speed: p.cruise_speed,
        vertical: Vertical::Fly { target_y: mob.cruise_y + bob, gain: 0.45, steer: 2.2 },
        freeze: false,
    }
}

