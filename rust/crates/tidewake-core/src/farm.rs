//! Till, plant and harvest. Stages and yields match `farming.py`.

pub const HOE: u16 = 311;
pub const GRAIN_SEEDS: u16 = 312;
pub const ROOT_SEEDS: u16 = 313;
pub const BERRY_SEEDS: u16 = 314;
pub const WHEAT: u16 = 315;
pub const STAGES: u8 = 4;

pub fn plant_of(seed: u16) -> Option<u8> {
    use crate::materials::id;
    match seed {
        GRAIN_SEEDS => Some(id::SKYWHEAT),
        ROOT_SEEDS => Some(id::SWEETROOT_CROP),
        BERRY_SEEDS => Some(id::BERRY_CROP),
        _ => None,
    }
}

pub fn tillable(mat: u8) -> bool {
    use crate::materials::id;
    mat == id::TURF || mat == id::LOAM || crate::materials::id_named("packed_earth") == Some(mat) || crate::materials::id_named("heather") == Some(mat)
}

/// Seconds until the next growth try. Wet beds try twice as often, matching the sim.
pub fn grow_interval(wet: bool) -> f32 {
    if wet { 6.0 } else { 12.0 }
}

/// Drops for a crop at this stage. Ripe plants give produce and a seed.
pub fn harvest(mat: u8, meta: u8) -> Vec<(u16, u16)> {
    let Some((produce, n, seed)) = crop(mat) else { return Vec::new() };
    if meta >= STAGES - 1 {
        vec![(produce, n), (seed, 1)]
    } else {
        vec![(seed, 1)]
    }
}

fn crop(mat: u8) -> Option<(u16, u16, u16)> {
    use crate::materials::id;
    if mat == id::SKYWHEAT {
        Some((WHEAT, 2, GRAIN_SEEDS))
    } else if mat == id::SWEETROOT_CROP {
        Some((317, 1, ROOT_SEEDS))
    } else if mat == id::BERRY_CROP {
        Some((crate::craft::BERRIES, 2, BERRY_SEEDS))
    } else {
        None
    }
}

pub fn is_crop(mat: u8) -> bool {
    crop(mat).is_some()
}

/// Still water within two cells, on this level or the one below. Matches `farming.hydrated`.
pub fn hydrated<W: crate::player::Cells + ?Sized>(world: &W, q: i64, r: i64, y: i32) -> bool {
    use crate::hex::hex_distance;
    use crate::materials::id;
    for dq in -2..=2 {
        for dr in -2..=2 {
            if hex_distance(0, 0, dq, dr) > 2 {
                continue;
            }
            for dy in [0, -1] {
                if world.get(q + dq, r + dr, y + dy) == id::WATER {
                    return true;
                }
            }
        }
    }
    false
}

/// Python's random yield. `roll` is 0..1. Ripe plants give produce and a seed.
pub fn harvest_roll(mat: u8, meta: u8, roll: f32) -> Vec<(u16, u16)> {
    let Some((produce, _fixed, seed)) = crop(mat) else { return Vec::new() };
    let roll = roll.clamp(0.0, 0.999);
    let (lo, hi) = match produce {
        WHEAT => (1u16, 2u16),
        crate::craft::BERRIES => (2, 4),
        _ => (1, 2),
    };
    if meta >= STAGES - 1 {
        let span = (hi - lo + 1) as f32;
        let n = lo + (roll * span) as u16;
        let seeds = 1 + ((roll * 7.0).fract() * 2.0) as u16;
        vec![(produce, n.min(hi)), (seed, seeds.clamp(1, 2))]
    } else if roll < 0.5 {
        vec![(seed, 1)]
    } else {
        Vec::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::materials::id;

    #[test]
    fn ripe_wheat_yields_grain_and_a_seed() {
        let drops = harvest(id::SKYWHEAT, 3);
        assert!(drops.iter().any(|d| d.0 == WHEAT));
        assert!(drops.iter().any(|d| d.0 == GRAIN_SEEDS));
        assert!(harvest(id::SKYWHEAT, 1).iter().all(|d| d.0 == GRAIN_SEEDS));
    }
}
