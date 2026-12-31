//! skyjelly movement.

use crate::mobs::Mob;
use crate::player::Cells;

use super::super::*;
use super::super::nav::Interest;

pub(crate) fn skyjelly<W: Cells + ?Sized>(
    mob: &mut Mob,
    dt: f32,
    world: &W,
    sense: &MobSense,
    herd: &[HerdMate],
) -> Drive {
    let p = mob.species.params();
    mob.behavior_state = BehaviorState::Pulse;
    mob.pulse_phase = (mob.pulse_phase + dt * 1.35).rem_euclid(1.0);
    let surge = mob.pulse_phase < 0.28;
    let vy = if surge { 2.6 } else { -1.15 };
    let mut speed = p.cruise_speed;
    if let Some((cx, cz, n)) = herd_centroid(mob, herd, Species::Skyjelly, 14.0) {
        if n >= 1 {
            if mob.flock_hold <= 0.0 {
                mob.flock_x = cx;
                mob.flock_z = cz;
                mob.flock_hold = 1.1;
            }
            let toward = yaw_toward(mob.x, mob.z, mob.flock_x, mob.flock_z);
            face(mob, toward);
            let dist = (mob.x - mob.flock_x).hypot(mob.z - mob.flock_z);
            speed *= (dist / 2.4).clamp(0.12, 1.0) as f32;
        }
    } else if let Some((sx, sz)) = committed_interest(world, mob, Interest::Spire) {
        let toward = yaw_toward(mob.x, mob.z, sx, sz);
        face(mob, toward);
        let dist = (mob.x - sx).hypot(mob.z - sz);
        speed *= (dist / 2.0).clamp(0.15, 1.0) as f32;
    } else if mob.state_timer <= 0.0 {
        enter(mob, BehaviorState::Pulse, 2.0 + rng(mob, 37) * 2.0);
        face(mob, mob.desired_yaw + (rng(mob, 38) - 0.5) * 1.6);
        let (hx, _, hz) = mob.home;
        if (mob.x - hx).hypot(mob.z - hz) > 14.0 {
            face(mob, yaw_toward(mob.x, mob.z, hx, hz));
        }
    }
    if sense.dusk > 0.35 {
        mob.cruise_y = mob.home.1 + 0.4;
    }
    Drive {
        yaw: mob.desired_yaw,
        look: mob.desired_yaw,
        speed,
        vertical: Vertical::Pulse { vy },
        freeze: false,
    }
}

