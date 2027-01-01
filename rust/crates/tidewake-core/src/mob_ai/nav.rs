//! Ground probes, cliff headings, interest search, and herd geometry.

use crate::config::{HEX, LAYER, SQ3};
use crate::hex::{cell_at, hex_distance, DIRS};
use crate::materials::{self, id};
use crate::mobs::Mob;
use crate::player::Cells;

use super::{ang_delta, face, facing, rng, wrap_yaw, Drive, Species, Vertical};

const HEX_STEP: f64 = HEX * SQ3;
const HEX60: f32 = std::f32::consts::FRAC_PI_3;

pub(crate) fn apply_ground_safeguards<W: Cells + ?Sized>(mob: &mut Mob, dt: f32, world: &W, drive: &mut Drive) {
    let p = mob.species.params();
    if probe_unloaded(world, mob, drive.yaw, p.cliff_probe) {
        drive.freeze = true;
        drive.speed = 0.0;
        drive.look = drive.yaw;
        return;
    }
    let standing = support_y(world, mob.x, mob.z, mob.y + 0.4).is_some();
    if mob.cliff_hold > 0.0 {
        drive.yaw = mob.cliff_heading;
        drive.look = drive.yaw;
        drive.speed *= 0.55;
    } else if standing && drive.speed > 0.05 && cliff_ahead(world, mob, drive.yaw, p.cliff_probe, p.cliff_drop) {
        if let Some(safe) = safest_heading(world, mob, drive.yaw, p.cliff_probe, p.cliff_drop) {
            drive.yaw = safe;
            drive.look = safe;
            drive.speed *= 0.35;
            mob.cliff_heading = safe;
            mob.cliff_hold = 0.55 + rng(mob, 41) * 0.45;
            face(mob, safe);
        } else {
            drive.speed = 0.0;
        }
        mob.think = 0.6;
    }
    let moved = mob.vx.hypot(mob.vz);
    if drive.speed > 0.2 && moved < 0.08 && mob.on_ground {
        mob.stuck_timer += dt;
    } else {
        mob.stuck_timer = (mob.stuck_timer - dt * 1.5).max(0.0);
        if mob.stuck_timer <= 0.0 {
            mob.unstuck_sign = 0.0;
        }
    }
    if mob.stuck_timer > 0.32 {
        if mob.unstuck_sign == 0.0 {
            mob.unstuck_sign = if rng(mob, 40) < 0.5 { 1.0 } else { -1.0 };
        }
        drive.yaw = wrap_yaw(mob.desired_yaw + HEX60 * mob.unstuck_sign);
        drive.look = drive.yaw;
        face(mob, drive.yaw);
        drive.speed = drive.speed.max(mob.speed * 0.8);
        mob.stuck_timer = 0.0;
        mob.cliff_heading = drive.yaw;
        mob.cliff_hold = 0.6;
    }
}

pub(crate) fn probe_unloaded<W: Cells + ?Sized>(world: &W, mob: &Mob, yaw: f32, probe: f64) -> bool {
    let (fx, fz) = facing(yaw);
    for step in [probe, probe + HEX_STEP * 0.55] {
        let (q, r) = cell_at(mob.x + fx * step, mob.z + fz * step);
        if !world.column_loaded(q, r) {
            return true;
        }
    }
    false
}

pub(crate) fn safest_heading<W: Cells + ?Sized>(world: &W, mob: &Mob, current: f32, probe: f64, drop: f64) -> Option<f32> {
    let mut best: Option<(f32, f32)> = None;
    for i in 0..6 {
        let yaw = wrap_yaw(i as f32 * HEX60);
        if probe_unloaded(world, mob, yaw, probe) {
            continue;
        }
        if cliff_ahead(world, mob, yaw, probe, drop) {
            continue;
        }
        let score = ang_delta(current, yaw).cos();
        if best.map(|(_, s)| score > s).unwrap_or(true) {
            best = Some((yaw, score));
        }
    }
    best.map(|(yaw, _)| yaw)
}

pub(crate) fn apply_flier_clearance<W: Cells + ?Sized>(mob: &Mob, world: &W, drive: &mut Drive) {
    if let Some(top) = island_top(world, mob.x, mob.z) {
        let floor = top + match mob.species {
            Species::Skywhale => 3.4,
            Species::Cloudray => 2.4,
            Species::Skyjelly => 1.6,
            _ => 1.1,
        };
        if let Vertical::Fly { target_y, .. } = &mut drive.vertical {
            if *target_y < floor {
                *target_y = floor;
            }
        }
        if mob.y < floor {
            match &mut drive.vertical {
                Vertical::Fly { target_y, gain, .. } => {
                    *target_y = (*target_y).max(floor + 0.6);
                    *gain = (*gain).max(1.4);
                }
                Vertical::Pulse { vy } => {
                    *vy = vy.max(1.8);
                }
                _ => {}
            }
        }
    }
}

pub(crate) fn cliff_ahead<W: Cells + ?Sized>(world: &W, mob: &Mob, yaw: f32, probe: f64, drop: f64) -> bool {
    let (fx, fz) = facing(yaw);
    let here = support_y(world, mob.x, mob.z, mob.y + 0.4).unwrap_or(mob.y);
    for step in [probe, probe + HEX_STEP * 0.55] {
        let x = mob.x + fx * step;
        let z = mob.z + fz * step;
        let (q, r) = cell_at(x, z);
        if !world.column_loaded(q, r) {
            return false;
        }
        match support_y(world, x, z, mob.y + 0.4) {
            Some(top) if here - top <= drop => {}
            _ => return true,
        }
    }
    false
}

pub(crate) fn support_y<W: Cells + ?Sized>(world: &W, x: f64, z: f64, from_y: f64) -> Option<f64> {
    let (q, r) = cell_at(x, z);
    if !world.column_loaded(q, r) {
        return None;
    }
    let ly = ((from_y - 1e-6) / LAYER).floor() as i32;
    let lo = (ly - 8).max(-1);
    // Only solids whose top is at or below the probe height. Overhead canopy is ignored.
    for k in (lo + 1..=ly).rev() {
        let idn = world.get(q, r, k);
        if idn == 0 || idn == id::WATER || !materials::is_solid(idn) {
            continue;
        }
        let h = if materials::get(idn).kind == materials::KIND_SLAB { 0.5 } else { 1.0 };
        let top = k as f64 * LAYER + h * LAYER;
        if top <= from_y + 0.04 {
            return Some(top);
        }
    }
    None
}

pub(crate) fn island_top<W: Cells + ?Sized>(world: &W, x: f64, z: f64) -> Option<f64> {
    let (q, r) = cell_at(x, z);
    if !world.column_loaded(q, r) {
        return None;
    }
    crate::mobs::column_top(world, q, r).map(|top| (top as f64 + 1.0) * LAYER)
}

pub(crate) fn on_graze<W: Cells + ?Sized>(world: &W, mob: &Mob) -> bool {
    let (q, r) = cell_at(mob.x, mob.z);
    let ly = (mob.y / LAYER).floor() as i32;
    let ground = world.get(q, r, ly - 1);
    let above = world.get(q, r, ly);
    matches!(ground, id::TURF | id::LOAM | id::MOSSROCK) || crate::mobs::flower_block(above) || crate::mobs::flower_block(ground)
}

pub(crate) fn on_moss_or_water<W: Cells + ?Sized>(world: &W, mob: &Mob) -> bool {
    let (q, r) = cell_at(mob.x, mob.z);
    let ly = (mob.y / LAYER).floor() as i32;
    if world.get(q, r, ly - 1) == id::MOSSROCK {
        return true;
    }
    for (dq, dr) in DIRS {
        let m = world.get(q + dq as i64, r + dr as i64, ly - 1);
        if m == id::WATER || m == id::MOSSROCK {
            return true;
        }
    }
    false
}

pub(crate) fn near_crystal_or_ore<W: Cells + ?Sized>(world: &W, mob: &Mob) -> bool {
    scan_near(world, mob, 2, |m| {
        matches!(
            m,
            id::CRYSTAL | id::STONE | id::EMBERITE_ORE | id::VERDIGRIS_ORE | id::SILVERINE_ORE | id::AETHERITE_ORE | id::MOSSROCK
        )
    })
}

pub(crate) fn near_light<W: Cells + ?Sized>(world: &W, mob: &Mob) -> bool {
    scan_near(world, mob, 3, |m| {
        matches!(m, id::LANTERN | id::GLOWSTICK | id::LUMEN_LAMP | id::GLOWCAP) || materials::get(m).emit >= 0.85
    })
}

pub(crate) fn near_flower<W: Cells + ?Sized>(world: &W, x: f64, y: f64, z: f64) -> bool {
    let (q, r) = cell_at(x, z);
    let ly = (y / LAYER).floor() as i32;
    for dq in -2..=2 {
        for dr in -2..=2 {
            for dy in -1..=2 {
                let m = world.get(q + dq, r + dr, ly + dy);
                if crate::mobs::flower_block(m) || m == id::WILDFLOWER || m == id::LANTERN {
                    return true;
                }
            }
        }
    }
    false
}

#[derive(Clone, Copy)]
pub(crate) enum Interest {
    WaterOrBloom,
    Spire,
    FlowerOrLantern,
}

pub(crate) fn committed_interest<W: Cells + ?Sized>(world: &W, mob: &mut Mob, want: Interest) -> Option<(f64, f64)> {
    if mob.interest_hold > 0.0 {
        return Some((mob.interest_x, mob.interest_z));
    }
    let found = nearest_interest(world, mob, want)?;
    mob.interest_x = found.0;
    mob.interest_z = found.1;
    mob.interest_hold = 1.4;
    Some(found)
}

pub(crate) fn nearest_interest<W: Cells + ?Sized>(world: &W, mob: &Mob, want: Interest) -> Option<(f64, f64)> {
    let (q, r) = cell_at(mob.x, mob.z);
    let ly = (mob.y / LAYER).floor() as i32;
    let mut best: Option<(i64, f64, f64)> = None;
    for rad in 0..=5 {
        for (cq, cr) in crate::hex::ring(q, r, rad) {
            if !world.column_loaded(cq, cr) {
                continue;
            }
            let mut hit = false;
            for dy in -2..=3 {
                let m = world.get(cq, cr, ly + dy);
                hit |= match want {
                    Interest::WaterOrBloom => m == id::WATER || crate::mobs::flower_block(m) || m == id::WILDFLOWER,
                    Interest::Spire => matches!(m, id::DORMANT_SPIRE | id::AWAKE_SPIRE),
                    Interest::FlowerOrLantern => {
                        crate::mobs::flower_block(m) || m == id::WILDFLOWER || m == id::LANTERN || m == id::GLOWSTICK
                    }
                };
            }
            if hit {
                let (cx, cz) = crate::hex::center(cq, cr);
                let d = hex_distance(q, r, cq, cr);
                if best.map(|(bd, _, _)| d < bd).unwrap_or(true) {
                    best = Some((d, cx, cz));
                }
            }
        }
        if best.is_some() {
            break;
        }
    }
    best.map(|(_, x, z)| (x, z))
}

pub(crate) fn in_water<W: Cells + ?Sized>(world: &W, mob: &Mob) -> bool {
    let (q, r) = cell_at(mob.x, mob.z);
    let ly = (mob.y / LAYER).floor() as i32;
    world.get(q, r, ly) == id::WATER || world.get(q, r, ly - 1) == id::WATER
}

pub(crate) fn near_tree<W: Cells + ?Sized>(world: &W, mob: &Mob) -> bool {
    scan_near(world, mob, 3, |m| {
        matches!(
            m,
            id::HEARTWOOD | id::CEDAR_HEARTWOOD | id::PALE_HEARTWOOD | id::DARK_HEARTWOOD
                | id::CANOPY | id::BLOSSOM_CANOPY | id::AUTUMN_CANOPY | id::FROST_CANOPY
                | id::VIOLET_CANOPY | id::GOLDEN_CANOPY
        )
    })
}

pub(crate) fn under_shelter<W: Cells + ?Sized>(world: &W, mob: &Mob) -> bool {
    let (q, r) = cell_at(mob.x, mob.z);
    let ly = (mob.y / LAYER).floor() as i32;
    for dy in 2..=4 {
        let m = world.get(q, r, ly + dy);
        if materials::is_solid(m) || matches!(m, id::CANOPY | id::BLOSSOM_CANOPY | id::AUTUMN_CANOPY | id::FROST_CANOPY | id::VIOLET_CANOPY | id::GOLDEN_CANOPY) {
            return true;
        }
    }
    near_tree(world, mob) && {
        for dy in 2..=5 {
            if world.get(q, r, ly + dy) != 0 {
                return true;
            }
        }
        false
    }
}

pub(crate) fn nearest_shelter<W: Cells + ?Sized>(world: &W, mob: &Mob) -> Option<(f64, f64)> {
    let (q, r) = cell_at(mob.x, mob.z);
    let ly = (mob.y / LAYER).floor() as i32;
    let mut best: Option<(i64, f64, f64)> = None;
    for rad in 0..=6 {
        for (cq, cr) in crate::hex::ring(q, r, rad) {
            if !world.column_loaded(cq, cr) {
                continue;
            }
            let mut hit = false;
            for dy in 1..=5 {
                let m = world.get(cq, cr, ly + dy);
                hit |= materials::is_solid(m)
                    || matches!(
                        m,
                        id::CANOPY | id::BLOSSOM_CANOPY | id::AUTUMN_CANOPY | id::FROST_CANOPY
                            | id::VIOLET_CANOPY | id::GOLDEN_CANOPY | id::HEARTWOOD
                    );
            }
            if hit {
                let (cx, cz) = crate::hex::center(cq, cr);
                let d = hex_distance(q, r, cq, cr);
                if best.map(|(bd, _, _)| d < bd).unwrap_or(true) {
                    best = Some((d, cx, cz));
                }
            }
        }
        if best.is_some() {
            break;
        }
    }
    best.map(|(_, x, z)| (x, z))
}

pub(crate) fn nearest_dry<W: Cells + ?Sized>(world: &W, mob: &Mob) -> Option<(f64, f64)> {
    let (q, r) = cell_at(mob.x, mob.z);
    for rad in 1..=6 {
        for (cq, cr) in crate::hex::ring(q, r, rad) {
            if !world.column_loaded(cq, cr) {
                continue;
            }
            let (cx, cz) = crate::hex::center(cq, cr);
            if let Some(top) = support_y(world, cx, cz, mob.y + 1.2) {
                let ly = (top / LAYER).floor() as i32;
                if world.get(cq, cr, ly) != id::WATER && world.get(cq, cr, ly + 1) != id::WATER {
                    return Some((cx, cz));
                }
            }
        }
    }
    None
}

pub(crate) fn water_at<W: Cells + ?Sized>(world: &W, x: f64, z: f64, y: f64) -> bool {
    let (q, r) = cell_at(x, z);
    let ly = (y / LAYER).floor() as i32;
    world.get(q, r, ly) == id::WATER || world.get(q, r, ly - 1) == id::WATER
}

pub(crate) fn scan_near<W: Cells + ?Sized, F: Fn(u8) -> bool>(world: &W, mob: &Mob, rad: i64, pred: F) -> bool {
    let (q, r) = cell_at(mob.x, mob.z);
    let ly = (mob.y / LAYER).floor() as i32;
    for dq in -rad..=rad {
        for dr in -rad..=rad {
            for dy in -1..=2 {
                if pred(world.get(q + dq, r + dr, ly + dy)) {
                    return true;
                }
            }
        }
    }
    false
}
