//! fairy movement.

use crate::mobs::Mob;
use crate::player::Cells;

use super::super::*;
use super::super::nav::Interest;

pub(crate) fn fairy<W: Cells + ?Sized>(mob: &mut Mob, dt: f32, world: &W, sense: &MobSense) -> Drive {
    let p = mob.species.params();
    mob.wing_phase = mob.t * 18.0;
    // Orbit a nearby flower or lantern, otherwise home. Never the player.
    let (hx, hy, hz) = if let Some((fx, fz)) = committed_interest(world, mob, Interest::FlowerOrLantern) {
        (fx, mob.home.1, fz)
    } else {
        mob.home
    };
    let t = mob.t as f64 + mob.persona.anim_phase as f64;
    let rad = 1.15 + mob.persona.wander_radius as f64 * 0.06;
    let hand = mob.persona.handedness as f64;
    let tx = hx + rad * (t * 1.7).sin();
    let tz = hz + hand * rad * (t * 1.7).sin() * (t * 1.7).cos();
    let yaw = yaw_toward(mob.x, mob.z, tx, tz);
    let dist_t = (mob.x - tx).hypot(mob.z - tz);
    if sense.dusk > 0.62 {
        let (hx, _, hz) = mob.home;
        if (mob.x - hx).hypot(mob.z - hz) > 0.8 {
            enter(mob, BehaviorState::Cruise, 1.0);
            let yaw = yaw_toward(mob.x, mob.z, hx, hz);
            return Drive {
                yaw,
                look: yaw,
                speed: p.cruise_speed,
                vertical: Vertical::Fly { target_y: mob.home.1 + 0.7, gain: 2.0, steer: 5.0 },
                freeze: false,
            };
        }
        enter(mob, BehaviorState::Sit, 1.4);
    } else if committed_interest(world, mob, Interest::FlowerOrLantern).is_some() {
        enter(mob, BehaviorState::Orbit, 0.8);
    } else {
        enter(mob, BehaviorState::Circle, 0.8);
    }
    let bob = hy + 0.55 + (mob.t * 2.6 + mob.seed * 8.0).sin() as f64 * 0.28
        + if sense.dusk > 0.35 { 0.15 } else { 0.0 };
    let _ = dt;
    Drive {
        yaw,
        look: yaw,
        speed: p.cruise_speed * (dist_t / 0.9).clamp(0.2, 1.0) as f32,
        vertical: Vertical::Fly { target_y: bob, gain: 2.4, steer: 6.0 },
        freeze: false,
    }
}

