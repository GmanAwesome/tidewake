//! fairy movement.

use crate::mobs::Mob;
use crate::player::Cells;

use super::super::*;
use super::super::nav::Interest;

pub(crate) fn fairy<W: Cells + ?Sized>(mob: &mut Mob, dt: f32, world: &W, sense: &MobSense) -> Drive {
    let p = mob.species.params();
    mob.wing_phase = mob.t * 18.0;
    let dist = player_dist(mob, sense);
    let linger_bloom = dist < 8.0 && near_flower(world, sense.px, sense.py, sense.pz);
    if (sense.holds_glimmer() || linger_bloom) && dist < 9.0 {
        enter(mob, BehaviorState::Orbit, 1.2);
        let head_y = sense.py + 1.55;
        let ang = mob.t * 2.4 * mob.persona.gait_mul + mob.persona.anim_phase;
        let rad = 0.42 + mob.persona.curiosity as f64 * 0.28;
        let tx = sense.px + (ang.cos() as f64) * rad * mob.persona.handedness as f64;
        let tz = sense.pz + (ang.sin() as f64) * rad;
        let yaw = yaw_toward(mob.x, mob.z, tx, tz);
        let dist_t = (mob.x - tx).hypot(mob.z - tz);
        let speed = p.cruise_speed * 1.25 * (dist_t / 0.7).clamp(0.18, 1.0) as f32;
        return Drive {
            yaw,
            look: yaw,
            speed,
            vertical: Vertical::Fly { target_y: head_y, gain: 2.2, steer: 6.0 },
            freeze: false,
        };
    }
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
    enter(mob, BehaviorState::Circle, 0.8);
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

