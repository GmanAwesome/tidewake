//! Loop-proof void-fall rescue.
//!
//! Remembers the last few safe grounded spots and, when the wanderer drops
//! through the cloud sea, puts them back without fall damage or item loss.

use crate::config::{CLOUD_SEA, LAYER, LAYERS};
use crate::hex::{cell_at, center, spiral};
use crate::materials::{self, id};
use crate::player::Cells;

pub const SAFE_RING: usize = 5;
pub const SAMPLE_EVERY: f32 = 0.5;
pub const HOLD_SECS: f32 = 0.3;
pub const SLOW_FALL_SECS: f32 = 1.5;
pub const IMMUNE_SECS: f32 = 1.5;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SafeSpot {
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub q: i64,
    pub r: i64,
}

#[derive(Clone, Debug)]
pub struct SafeRing {
    spots: [Option<SafeSpot>; SAFE_RING],
    next: usize,
    sample_t: f32,
    hold_t: f32,
    last_cell: Option<(i64, i64, i32)>,
}

impl Default for SafeRing {
    fn default() -> Self {
        Self::new()
    }
}

impl SafeRing {
    pub fn new() -> Self {
        Self {
            spots: [None; SAFE_RING],
            next: 0,
            sample_t: 0.0,
            hold_t: 0.0,
            last_cell: None,
        }
    }

    pub fn clear(&mut self) {
        *self = Self::new();
    }

    pub fn newest_first(&self) -> Vec<SafeSpot> {
        let mut out = Vec::new();
        for i in 0..SAFE_RING {
            let idx = (self.next + SAFE_RING - 1 - i) % SAFE_RING;
            if let Some(s) = self.spots[idx] {
                out.push(s);
            }
        }
        out
    }

    pub fn sample<W: Cells + ?Sized>(
        &mut self,
        world: &W,
        dt: f32,
        x: f64,
        y: f64,
        z: f64,
        on_ground: bool,
    ) {
        self.sample_t += dt;
        let (q, r) = cell_at(x, z);
        let feet = (y / LAYER).floor() as i32;
        let cell = (q, r, feet);
        if self.last_cell != Some(cell) {
            self.hold_t = 0.0;
            self.last_cell = Some(cell);
        } else {
            self.hold_t += dt;
        }
        if self.sample_t < SAMPLE_EVERY {
            return;
        }
        self.sample_t = 0.0;
        if !on_ground || self.hold_t < HOLD_SECS {
            return;
        }
        if !is_safe_spot(world, q, r, y) {
            return;
        }
        let (cx, cz) = center(q, r);
        let spot = SafeSpot { x: cx, y, z: cz, q, r };
        if self.newest_first().first().copied() == Some(spot) {
            return;
        }
        self.spots[self.next] = Some(spot);
        self.next = (self.next + 1) % SAFE_RING;
    }
}

pub fn is_safe_spot<W: Cells + ?Sized>(world: &W, q: i64, r: i64, feet_y: f64) -> bool {
    if !world.column_loaded(q, r) {
        return false;
    }
    let feet = (feet_y / LAYER).floor() as i32;
    let ground_y = feet - 1;
    if !(1..LAYERS - 2).contains(&ground_y) {
        return false;
    }
    let ground = world.get(q, r, ground_y);
    if !materials::is_solid(ground) || ground == id::WATER {
        return false;
    }
    if world.get(q, r, feet) == id::WATER {
        return false;
    }
    let head1 = world.get(q, r, feet);
    let head2 = world.get(q, r, feet + 1);
    if materials::is_solid(head1) || materials::is_solid(head2) {
        return false;
    }
    let mut solid_n = 0;
    for (dq, dr) in crate::hex::DIRS {
        let nq = q + dq as i64;
        let nr = r + dr as i64;
        if !world.column_loaded(nq, nr) {
            return false;
        }
        let below = world.get(nq, nr, ground_y);
        if materials::is_solid(below) && below != id::WATER {
            solid_n += 1;
        }
    }
    solid_n >= 3
}

fn still_safe<W: Cells + ?Sized>(world: &W, spot: SafeSpot) -> bool {
    world.column_loaded(spot.q, spot.r) && is_safe_spot(world, spot.q, spot.r, spot.y)
}

/// Pick a rescue pose. Never loops: at most the ring, a bounded spiral, then spawn.
pub fn choose_rescue<W: Cells + ?Sized>(
    world: &W,
    ring: &SafeRing,
    player: (f64, f64, f64),
    spawn: (f64, f64, f64),
) -> (f64, f64, f64, bool) {
    for spot in ring.newest_first() {
        if still_safe(world, spot) {
            return (spot.x, spot.y, spot.z, false);
        }
    }
    let (pq, pr) = cell_at(player.0, player.2);
    for (q, r) in spiral(pq, pr, 12) {
        if !world.column_loaded(q, r) {
            continue;
        }
        if let Some(top) = loaded_surface(world, q, r) {
            let y = (top as f64 + 1.0) * LAYER + 0.001;
            if is_safe_spot(world, q, r, y) {
                let (x, z) = center(q, r);
                return (x, y, z, false);
            }
        }
    }
    let (sq, sr) = cell_at(spawn.0, spawn.2);
    if world.column_loaded(sq, sr) {
        if let Some(top) = loaded_surface(world, sq, sr) {
            let y = (top as f64 + 1.0) * LAYER + 0.001;
            if is_safe_spot(world, sq, sr, y) {
                return (spawn.0, y.max(spawn.1), spawn.2, false);
            }
        }
    }
    (spawn.0, spawn.1, spawn.2, true)
}

fn loaded_surface<W: Cells + ?Sized>(world: &W, q: i64, r: i64) -> Option<i32> {
    for y in (0..LAYERS).rev() {
        let idn = world.get(q, r, y);
        if materials::is_solid(idn) && idn != id::WATER {
            return Some(y);
        }
    }
    None
}

pub fn below_cloud_sea(y: f64) -> bool {
    y < CLOUD_SEA as f64 * LAYER - 2.0
}

/// Clamp a cloud-surge veil into 0..1. Values outside that range never reach the HUD.
pub fn veil_alpha(raw: f32) -> f32 {
    raw.clamp(0.0, 1.0)
}

/// How strongly the plunge veil should swell as the wanderer drops through the cloud sea.
/// 0 above the swell band, 1 at and below the rescue plane.
pub fn plunge_veil(y: f64) -> f32 {
    let sea = CLOUD_SEA as f64 * LAYER;
    let top = sea + 8.0;
    let bot = sea - 2.0;
    if y >= top {
        0.0
    } else if y <= bot {
        1.0
    } else {
        ((top - y) / (top - bot)) as f32
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    struct Grid {
        cells: HashMap<(i64, i64, i32), u8>,
        loaded: bool,
    }
    impl Cells for Grid {
        fn get(&self, q: i64, r: i64, y: i32) -> u8 {
            *self.cells.get(&(q, r, y)).unwrap_or(&0)
        }
        fn column_loaded(&self, _q: i64, _r: i64) -> bool {
            self.loaded
        }
    }

    fn pad() -> Grid {
        let mut cells = HashMap::new();
        for q in -3..=3 {
            for r in -3..=3 {
                cells.insert((q, r, 20), id::STONE);
            }
        }
        Grid { cells, loaded: true }
    }

    #[test]
    fn mined_out_safe_spot_falls_back_without_looping() {
        let mut world = pad();
        let mut ring = SafeRing::new();
        let y = 21.0 * LAYER + 0.001;
        for _ in 0..8 {
            ring.sample(&world, 0.5, 0.0, y, 0.0, true);
        }
        assert!(!ring.newest_first().is_empty());
        world.cells.insert((0, 0, 20), 0);
        let spawn = (8.0, y, 8.0);
        for q in -2..=2 {
            for r in -2..=2 {
                world.cells.insert((q + 6, r + 6, 20), id::STONE);
            }
        }
        let (x, yy, z, pad_needed) = choose_rescue(&world, &ring, (0.0, 2.0, 0.0), spawn);
        assert!(!pad_needed || (x, z) == (spawn.0, spawn.2));
        assert!(yy > 4.0);
        let _ = (x, z);
    }

    #[test]
    fn rescue_resets_are_the_caller_s_job_but_pose_is_finite() {
        let world = pad();
        let ring = SafeRing::new();
        let spawn = (0.0, 21.0 * LAYER + 0.001, 0.0);
        let pose = choose_rescue(&world, &ring, (0.0, 1.0, 0.0), spawn);
        assert!(pose.1.is_finite());
        assert!(below_cloud_sea(1.0));
        assert!(!below_cloud_sea(40.0));
    }

    #[test]
    fn void_rescue_veil_alpha_clamps_to_unit_range() {
        assert_eq!(veil_alpha(-0.4), 0.0);
        assert_eq!(veil_alpha(0.0), 0.0);
        assert!((veil_alpha(0.37) - 0.37).abs() < 1e-6);
        assert_eq!(veil_alpha(1.0), 1.0);
        assert_eq!(veil_alpha(1.8), 1.0);
        assert_eq!(plunge_veil(40.0), 0.0);
        assert!(plunge_veil(CLOUD_SEA as f64 * LAYER + 3.0) > 0.2);
        assert_eq!(plunge_veil(1.0), 1.0);
    }

    #[test]
    fn cliff_edges_and_water_are_not_recorded() {
        let mut cells = HashMap::new();
        cells.insert((0, 0, 20), id::STONE);
        let world = Grid { cells, loaded: true };
        let y = 21.0 * LAYER + 0.001;
        assert!(!is_safe_spot(&world, 0, 0, y), "lone pillar is a cliff edge");
        let mut water = pad();
        water.cells.insert((0, 0, 20), id::WATER);
        assert!(!is_safe_spot(&water, 0, 0, y));
    }
}
