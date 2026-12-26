//! Natural wind geysers and craftable updraft beacons.
//!
//! Columns are deterministic from the sky seed so Wave 2 can attach wind-mote
//! particles to the same positions the simulation uses for lift.

use crate::columns::Generator;
use crate::config::{HIGH_SKY_HI, LAYER, LAYERS, LOWLAND_LO};
use crate::hex::{cell_at, center};
use crate::materials::id;
use crate::noise::{hash_ints, rand01};
use crate::player::Cells;

/// Horizontal radius of a lift column, in world metres.
pub const COLUMN_RADIUS: f64 = 1.35;
/// Beacon lift height in layers above the placed block.
pub const BEACON_LIFT_LAYERS: i32 = 96;
/// Target upward speed inside a thermal, in m/s.
pub const LIFT_SPEED: f64 = 7.4;

const GEYSER_PERIOD: i64 = 56;

/// One rising column Wave 2 can draw.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct UpdraftColumn {
    pub q: i64,
    pub r: i64,
    pub y0: i32,
    pub y1: i32,
    pub beacon: bool,
}

/// Deterministic geyser for a coarse cell, if this region rolled one.
pub fn geyser_at(gen: &Generator, gq: i64, gr: i64) -> Option<UpdraftColumn> {
    let hsh = hash_ints(gen.h, &[gq, gr, 1201]);
    if (hsh & 0xFFFF) as f64 / 65536.0 >= 0.55 {
        return None;
    }
    let q = gq * GEYSER_PERIOD + 8 + ((hsh >> 16) % (GEYSER_PERIOD as u64 - 16)) as i64;
    let r = gr * GEYSER_PERIOD + 8 + ((hsh >> 32) % (GEYSER_PERIOD as u64 - 16)) as i64;
    let col = gen.sample(q, r);
    let y0 = if col.land { col.top.max(LOWLAND_LO) } else { LOWLAND_LO + 8 };
    let rise = 90 + ((hsh >> 48) % 80) as i32;
    let y1 = (y0 + rise).min(HIGH_SKY_HI).min(LAYERS - 2);
    if y1 <= y0 + 20 {
        return None;
    }
    Some(UpdraftColumn { q, r, y0, y1, beacon: false })
}

/// Geysers whose column can touch the given hex neighbourhood.
pub fn geysers_near(gen: &Generator, q: i64, r: i64) -> Vec<UpdraftColumn> {
    let gq0 = q.div_euclid(GEYSER_PERIOD);
    let gr0 = r.div_euclid(GEYSER_PERIOD);
    let mut out = Vec::new();
    for a in (gq0 - 1)..=(gq0 + 1) {
        for b in (gr0 - 1)..=(gr0 + 1) {
            if let Some(g) = geyser_at(gen, a, b) {
                out.push(g);
            }
        }
    }
    out
}

pub fn beacon_column(q: i64, r: i64, y: i32) -> UpdraftColumn {
    UpdraftColumn {
        q,
        r,
        y0: y,
        y1: (y + BEACON_LIFT_LAYERS).min(LAYERS - 1),
        beacon: true,
    }
}

fn in_column(x: f64, y: f64, z: f64, col: UpdraftColumn) -> bool {
    let (cx, cz) = center(col.q, col.r);
    let dx = x - cx;
    let dz = z - cz;
    if dx * dx + dz * dz > COLUMN_RADIUS * COLUMN_RADIUS {
        return false;
    }
    let layer = (y / LAYER).floor() as i32;
    layer >= col.y0 && layer <= col.y1
}

/// Lift acceleration to apply this frame. Zero when the wanderer is outside every column.
pub fn lift_at<W: Cells + ?Sized>(
    gen: &Generator,
    world: &W,
    beacons: &[UpdraftColumn],
    x: f64,
    y: f64,
    z: f64,
) -> f64 {
    let (q, r) = cell_at(x, z);
    for g in geysers_near(gen, q, r) {
        if in_column(x, y, z, g) {
            return LIFT_SPEED;
        }
    }
    for b in beacons {
        if in_column(x, y, z, *b) {
            return LIFT_SPEED;
        }
    }
    // Fallback scan of nearby loaded cells so a beacon still lifts even if the
    // caller has not rebuilt the beacon list this frame.
    for dq in -2..=2 {
        for dr in -2..=2 {
            for dy in -2..=2 {
                let yy = ((y / LAYER).floor() as i32 + dy).clamp(0, LAYERS - 1);
                if world.get(q + dq, r + dr, yy) == id::UPDRAFT_BEACON {
                    let col = beacon_column(q + dq, r + dr, yy);
                    if in_column(x, y, z, col) {
                        return LIFT_SPEED;
                    }
                }
            }
        }
    }
    let _ = rand01(q, r, gen.h);
    0.0
}

/// Active geyser columns around a world position, plus placed beacons.
pub fn active_columns(gen: &Generator, x: f64, z: f64, beacons: &[UpdraftColumn]) -> Vec<UpdraftColumn> {
    let (q, r) = cell_at(x, z);
    let mut out = geysers_in_view(gen, q, r, 3);
    out.extend_from_slice(beacons);
    out
}

/// Geysers in a coarse neighbourhood. `rings` 1 matches `geysers_near`; larger rings
/// let Wave 2 draw skyways from farther away.
pub fn geysers_in_view(gen: &Generator, q: i64, r: i64, rings: i64) -> Vec<UpdraftColumn> {
    let gq0 = q.div_euclid(GEYSER_PERIOD);
    let gr0 = r.div_euclid(GEYSER_PERIOD);
    let span = rings.max(1);
    let mut out = Vec::new();
    for a in (gq0 - span)..=(gq0 + span) {
        for b in (gr0 - span)..=(gr0 + span) {
            if let Some(g) = geyser_at(gen, a, b) {
                out.push(g);
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::Settings;

    struct Air;
    impl Cells for Air {
        fn get(&self, _q: i64, _r: i64, _y: i32) -> u8 {
            0
        }
    }

    struct BeaconWorld;
    impl Cells for BeaconWorld {
        fn get(&self, q: i64, r: i64, y: i32) -> u8 {
            if q == 0 && r == 0 && y == 40 {
                id::UPDRAFT_BEACON
            } else {
                0
            }
        }
    }

    #[test]
    fn geyser_columns_are_deterministic_and_tall() {
        let g = Generator::new(7, Settings::default());
        let mut found = 0;
        for a in -4..4 {
            for b in -4..4 {
                let first = geyser_at(&g, a, b);
                let second = geyser_at(&g, a, b);
                assert_eq!(first, second);
                if let Some(col) = first {
                    found += 1;
                    assert!(col.y1 - col.y0 >= 20);
                    assert!(col.y1 < LAYERS);
                }
            }
        }
        assert!(found > 0, "seed 7 should roll at least one geyser nearby");
    }

    #[test]
    fn beacon_block_projects_a_lift_zone() {
        assert_eq!(id::UPDRAFT_BEACON, 252);
        let g = Generator::new(7, Settings::default());
        let (x, z) = center(0, 0);
        let y = 42.0 * LAYER;
        let beacons = [beacon_column(0, 0, 40)];
        let lift = lift_at(&g, &BeaconWorld, &beacons, x, y, z);
        assert!(lift > 0.0, "standing above a beacon should lift");
        let far = lift_at(&g, &Air, &[], x + 40.0, y, z);
        assert_eq!(far, 0.0);
        let col = beacon_column(0, 0, 40);
        assert_eq!(col.y1 - col.y0, BEACON_LIFT_LAYERS);
        assert!(col.beacon);
    }
}
