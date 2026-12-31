//! Minecraft-style movement, look, and jump controllers.
//!
//! AI writes a destination. MoveControl turns and walks toward it, LookControl
//! aims the head, and JumpControl hops only for a single-layer step-up.

use crate::config::LAYER;
use crate::hex::cell_at;
use crate::mobs::Mob;
use crate::player::Cells;

use super::nav::support_y;
use super::{facing, yaw_toward, Drive, Vertical};

const ARRIVE_M: f64 = 0.55;
const STEP_PROBE: f64 = 0.95;

/// Turn toward `dest` and slow on arrival. Returns desired yaw and speed.
pub fn move_control(mob: &Mob, dest: (f64, f64), cruise: f32) -> (f32, f32) {
    let dist = (dest.0 - mob.x).hypot(dest.1 - mob.z);
    let yaw = yaw_toward(mob.x, mob.z, dest.0, dest.1);
    if dist <= ARRIVE_M {
        (yaw, 0.0)
    } else {
        let slow = ((dist - ARRIVE_M) / 1.4).clamp(0.25, 1.0) as f32;
        (yaw, cruise * slow)
    }
}

pub fn arrived(mob: &Mob, dest: (f64, f64)) -> bool {
    (dest.0 - mob.x).hypot(dest.1 - mob.z) <= ARRIVE_M
}

/// Head look defaults to the move heading unless a look target is already set.
pub fn look_control(drive: &mut Drive, look: f32) {
    drive.look = look;
}

/// Jump only when the next cell along `yaw` is exactly one layer higher.
pub fn jump_control<W: Cells + ?Sized>(world: &W, mob: &Mob, yaw: f32) -> Option<f64> {
    if !mob.on_ground || mob.jump_cd > 0.0 {
        return None;
    }
    let hop_vy = mob.species.params().hop_vy;
    if hop_vy < 0.1 {
        return None;
    }
    let here = support_y(world, mob.x, mob.z, mob.y + 0.4)?;
    let (fx, fz) = facing(yaw);
    let nx = mob.x + fx * STEP_PROBE;
    let nz = mob.z + fz * STEP_PROBE;
    let (q, r) = cell_at(nx, nz);
    if !world.column_loaded(q, r) {
        return None;
    }
    let ahead = support_y(world, nx, nz, mob.y + LAYER + 0.4)?;
    let rise = ahead - here;
    // One layer is 0.85 m. Allow a slab-sized window around that step.
    if rise > LAYER * 0.55 && rise < LAYER * 1.35 {
        Some(hop_vy)
    } else {
        None
    }
}

/// Apply destination steering and a step-up jump onto an existing drive.
pub fn apply_controls<W: Cells + ?Sized>(world: &W, mob: &mut Mob, drive: &mut Drive, cruise: f32) {
    if drive.freeze {
        return;
    }
    if let Some(dest) = mob.dest {
        let (yaw, speed) = move_control(mob, dest, cruise.max(drive.speed));
        drive.yaw = yaw;
        drive.speed = speed;
        if arrived(mob, dest) {
            mob.dest = None;
        }
        look_control(drive, yaw);
    }
    if mob.species.ground() {
        if let Some(vy) = jump_control(world, mob, drive.yaw) {
            drive.vertical = Vertical::Launch(vy);
            mob.jump_cd = 0.55;
        }
    }
}
