//! guide movement.

use crate::mobs::Mob;

use super::super::*;

pub(crate) fn guide(mob: &mut Mob, _dt: f32, sense: &MobSense) -> Drive {
    let dist = player_dist(mob, sense);
    mob.behavior_state = BehaviorState::Idle;
    let mut look = mob.desired_yaw;
    if dist < 6.0 {
        look = yaw_toward(mob.x, mob.z, sense.px, sense.pz);
        face(mob, look);
    }
    Drive { yaw: mob.desired_yaw, look, speed: 0.0, vertical: Vertical::Hold, freeze: true }
}

