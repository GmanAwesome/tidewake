//! Loop-proof void-fall rescue.
//!
//! Remembers the last few safe grounded spots and, when the wanderer falls
//! through the bottom of the world, puts them back without fall damage or
//! item loss.
//!
//! Trigger, in every mode (walking, F4 walking, flight, noclip, Dreamer):
//! feet y below [`RESCUE_Y`], or a non-finite position.

use serde::{Deserialize, Serialize};

use crate::config::{CLOUD_SEA, LAYER, LAYERS};
use crate::hex::{cell_at, center, chunk_of, spiral};
use crate::materials::{self, id};
use crate::player::Cells;

pub const SAFE_RING: usize = 5;
/// How far below the feet a mid-fall save looks for solid ground.
pub const FALL_SAVE_DROP_M: f64 = 14.0;
pub const SLOW_FALL_SECS: f32 = 1.5;
pub const IMMUNE_SECS: f32 = 1.5;
pub const MOVE_SUPPRESS_SECS: f32 = 0.4;
/// Cloud-sea rescue plane. Every mode is rescued when feet y is below this.
pub const RESCUE_Y: f64 = CLOUD_SEA as f64 * LAYER - 2.0;
/// Interior cells have at least this many solid hex neighbours.
pub const INTERIOR_NEIGHBORS: i32 = 5;
/// Minimum supported neighbours for a cell to count as standable at all.
pub const MIN_SAFE_NEIGHBORS: i32 = 3;

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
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

    pub fn is_empty(&self) -> bool {
        self.spots.iter().all(|s| s.is_none())
    }

    pub fn saved_spots(&self) -> Vec<SafeSpot> {
        self.newest_first()
    }

    pub fn restore(&mut self, spots: &[SafeSpot]) {
        self.clear();
        for spot in spots.iter().rev() {
            self.push(*spot);
        }
    }

    pub fn seed_pose(&mut self, x: f64, y: f64, z: f64) {
        let (q, r) = cell_at(x, z);
        self.push(SafeSpot { x, y, z, q, r });
    }

    fn push(&mut self, spot: SafeSpot) {
        if self.newest_first().first().copied() == Some(spot) {
            return;
        }
        self.spots[self.next] = Some(spot);
        self.next = (self.next + 1) % SAFE_RING;
    }

    /// Record a safe grounded cell as soon as the wanderer enters it.
    pub fn note<W: Cells + ?Sized>(
        &mut self,
        world: &W,
        x: f64,
        y: f64,
        z: f64,
        on_ground: bool,
    ) {
        if !on_ground {
            self.last_cell = None;
            return;
        }
        let (q, r) = cell_at(x, z);
        let feet = (y / LAYER).floor() as i32;
        let cell = (q, r, feet);
        if self.last_cell == Some(cell) {
            return;
        }
        self.last_cell = Some(cell);
        if !is_safe_spot(world, q, r, y) {
            return;
        }
        let (cx, cz) = center(q, r);
        self.push(SafeSpot { x: cx, y, z: cz, q, r });
    }
}

/// Result of picking a rescue destination.
#[derive(Clone, Debug, PartialEq)]
pub enum RescueChoice {
    /// Columns around this cell still need to stream in.
    Wait { q: i64, r: i64 },
    Place { x: f64, y: f64, z: f64, pad: bool },
}

pub fn hard_backstop(x: f64, y: f64, z: f64) -> bool {
    !x.is_finite() || !y.is_finite() || !z.is_finite() || y < RESCUE_Y
}

pub fn below_cloud_sea(y: f64) -> bool {
    y < RESCUE_Y
}

/// True when loaded columns under the feet have no solid support within `drop_m`.
pub fn nothing_solid_within<W: Cells + ?Sized>(world: &W, x: f64, y: f64, z: f64, drop_m: f64) -> bool {
    let (q, r) = cell_at(x, z);
    if !world.column_loaded(q, r) {
        return false;
    }
    let top = (y / LAYER).floor() as i32;
    let bottom = ((y - drop_m) / LAYER).floor() as i32;
    for ly in (bottom..=top).rev() {
        if ly < 0 {
            break;
        }
        let idn = world.get(q, r, ly);
        if materials::is_solid(idn) && idn != id::WATER {
            let solid_top = support_top_of(idn, ly);
            if solid_top <= y + 0.05 && y - solid_top <= drop_m {
                return false;
            }
        }
    }
    true
}

fn support_top_of(idn: u8, layer: i32) -> f64 {
    let bottom = layer as f64 * LAYER;
    if materials::get(idn).kind == materials::KIND_SLAB {
        bottom + LAYER * 0.5
    } else {
        bottom + LAYER
    }
}

fn support_under<W: Cells + ?Sized>(world: &W, q: i64, r: i64, feet_y: f64) -> Option<(i32, u8, f64)> {
    let ly = (feet_y / LAYER).floor() as i32;
    for k in (ly - 2..=ly).rev() {
        if k < 0 {
            continue;
        }
        let idn = world.get(q, r, k);
        if !materials::is_solid(idn) || idn == id::WATER {
            continue;
        }
        let top = support_top_of(idn, k);
        if feet_y + 0.04 >= top && feet_y <= top + 0.12 {
            return Some((k, idn, top));
        }
    }
    None
}

fn headroom_clear<W: Cells + ?Sized>(world: &W, q: i64, r: i64, ground: i32, ground_id: u8, feet_y: f64) -> bool {
    let stand = (feet_y / LAYER).floor() as i32;
    for ly in stand..=stand + 2 {
        let idn = world.get(q, r, ly);
        if ly == ground && materials::get(ground_id).kind == materials::KIND_SLAB {
            continue;
        }
        if materials::is_solid(idn) {
            return false;
        }
    }
    world.get(q, r, stand) != id::WATER
}

pub fn supported_neighbors<W: Cells + ?Sized>(world: &W, q: i64, r: i64, ground_y: i32) -> Option<i32> {
    let mut solid_n = 0;
    for (dq, dr) in crate::hex::DIRS {
        let nq = q + dq as i64;
        let nr = r + dr as i64;
        if !world.column_loaded(nq, nr) {
            return None;
        }
        let below = world.get(nq, nr, ground_y);
        if materials::is_solid(below) && below != id::WATER {
            solid_n += 1;
        }
    }
    Some(solid_n)
}

pub fn neighborhood_loaded<W: Cells + ?Sized>(world: &W, q: i64, r: i64) -> bool {
    if !world.column_loaded(q, r) {
        return false;
    }
    for (dq, dr) in crate::hex::DIRS {
        if !world.column_loaded(q + dq as i64, r + dr as i64) {
            return false;
        }
    }
    true
}

pub fn is_safe_spot<W: Cells + ?Sized>(world: &W, q: i64, r: i64, feet_y: f64) -> bool {
    safety(world, q, r, feet_y).is_some()
}

pub fn is_interior_spot<W: Cells + ?Sized>(world: &W, q: i64, r: i64, feet_y: f64) -> bool {
    safety(world, q, r, feet_y).is_some_and(|n| n >= INTERIOR_NEIGHBORS)
}

fn safety<W: Cells + ?Sized>(world: &W, q: i64, r: i64, feet_y: f64) -> Option<i32> {
    if !neighborhood_loaded(world, q, r) {
        return None;
    }
    if !(feet_y.is_finite() && feet_y > RESCUE_Y) {
        return None;
    }
    let (ground_y, ground_id, top) = support_under(world, q, r, feet_y)?;
    if !(1..LAYERS - 2).contains(&ground_y) {
        return None;
    }
    if top <= RESCUE_Y {
        return None;
    }
    if !headroom_clear(world, q, r, ground_y, ground_id, feet_y) {
        return None;
    }
    let n = supported_neighbors(world, q, r, ground_y)?;
    (n >= MIN_SAFE_NEIGHBORS).then_some(n)
}

fn still_safe<W: Cells + ?Sized>(world: &W, spot: SafeSpot) -> bool {
    neighborhood_loaded(world, spot.q, spot.r) && is_safe_spot(world, spot.q, spot.r, spot.y)
}

fn pose_on_surface<W: Cells + ?Sized>(world: &W, q: i64, r: i64, ground_y: i32) -> (f64, f64, f64) {
    let idn = world.get(q, r, ground_y);
    let y = support_top_of(idn, ground_y) + 0.001;
    let (x, z) = center(q, r);
    (x, y, z)
}

/// Highest safe standing pose in a column, preferring interior support.
fn best_surface_in_column<W: Cells + ?Sized>(world: &W, q: i64, r: i64, interior_only: bool) -> Option<(f64, f64, f64, i32)> {
    if !world.column_loaded(q, r) {
        return None;
    }
    for ground in (1..LAYERS - 2).rev() {
        let idn = world.get(q, r, ground);
        if !materials::is_solid(idn) || idn == id::WATER {
            continue;
        }
        let (x, y, z) = pose_on_surface(world, q, r, ground);
        let Some(n) = safety(world, q, r, y) else {
            continue;
        };
        if interior_only && n < INTERIOR_NEIGHBORS {
            continue;
        }
        return Some((x, y, z, n));
    }
    None
}

fn pick_ring<W: Cells + ?Sized>(world: &W, ring: &SafeRing, interior_only: bool) -> Option<RescueChoice> {
    for spot in ring.newest_first() {
        if !neighborhood_loaded(world, spot.q, spot.r) {
            return Some(RescueChoice::Wait { q: spot.q, r: spot.r });
        }
        if !still_safe(world, spot) {
            continue;
        }
        if interior_only && !is_interior_spot(world, spot.q, spot.r, spot.y) {
            continue;
        }
        return Some(RescueChoice::Place {
            x: spot.x,
            y: spot.y,
            z: spot.z,
            pad: false,
        });
    }
    None
}

fn pick_spiral<W: Cells + ?Sized>(world: &W, pq: i64, pr: i64, interior_only: bool) -> Option<(f64, f64, f64)> {
    for (q, r) in spiral(pq, pr, 12) {
        if !world.column_loaded(q, r) {
            continue;
        }
        if let Some((x, y, z, _)) = best_surface_in_column(world, q, r, interior_only) {
            return Some((x, y, z));
        }
    }
    None
}

/// Pick a rescue pose. Never loops: ring, bounded spiral, spawn, then a pad.
pub fn choose_rescue<W: Cells + ?Sized>(
    world: &W,
    ring: &SafeRing,
    player: (f64, f64, f64),
    spawn: (f64, f64, f64),
) -> RescueChoice {
    if let Some(choice) = pick_ring(world, ring, true) {
        return choice;
    }
    if let Some(choice) = pick_ring(world, ring, false) {
        return choice;
    }
    let (pq, pr) = if player.0.is_finite() && player.2.is_finite() {
        cell_at(player.0, player.2)
    } else {
        cell_at(spawn.0, spawn.2)
    };
    if let Some((x, y, z)) = pick_spiral(world, pq, pr, true) {
        return RescueChoice::Place { x, y, z, pad: false };
    }
    if let Some((x, y, z)) = pick_spiral(world, pq, pr, false) {
        return RescueChoice::Place { x, y, z, pad: false };
    }
    let (sq, sr) = cell_at(spawn.0, spawn.2);
    if !neighborhood_loaded(world, sq, sr) {
        return RescueChoice::Wait { q: sq, r: sr };
    }
    if let Some((x, y, z, _)) = best_surface_in_column(world, sq, sr, true) {
        return RescueChoice::Place { x, y, z, pad: false };
    }
    if let Some((x, y, z, _)) = best_surface_in_column(world, sq, sr, false) {
        return RescueChoice::Place { x, y, z, pad: false };
    }
    let y = spawn.1.max(RESCUE_Y + LAYER);
    RescueChoice::Place {
        x: spawn.0,
        y,
        z: spawn.2,
        pad: true,
    }
}

/// Chunk keys that must be present before a wait cell can be validated.
pub fn pin_chunks_around(q: i64, r: i64) -> Vec<(i32, i32)> {
    let (cq, cr) = chunk_of(q, r);
    let mut out = Vec::with_capacity(9);
    for dq in -1..=1 {
        for dr in -1..=1 {
            out.push((cq + dq, cr + dr));
        }
    }
    out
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

    fn fill_disk(cells: &mut HashMap<(i64, i64, i32), u8>, cq: i64, cr: i64, y: i32, rad: i64) {
        for q in (cq - rad)..=(cq + rad) {
            for r in (cr - rad)..=(cr + rad) {
                if crate::hex::hex_distance(q, r, cq, cr) <= rad {
                    cells.insert((q, r, y), id::STONE);
                }
            }
        }
    }

    #[test]
    fn mined_out_safe_spot_falls_back_without_looping() {
        let mut world = pad();
        let mut ring = SafeRing::new();
        let y = 21.0 * LAYER + 0.001;
        ring.note(&world, 0.0, y, 0.0, true);
        assert!(!ring.newest_first().is_empty());
        world.cells.insert((0, 0, 20), 0);
        let spawn = (8.0, y, 8.0);
        fill_disk(&mut world.cells, 6, 6, 20, 3);
        match choose_rescue(&world, &ring, (0.0, 2.0, 0.0), spawn) {
            RescueChoice::Place { y: yy, pad, .. } => {
                assert!(!pad);
                assert!(yy > 4.0);
            }
            RescueChoice::Wait { .. } => panic!("loaded world should not wait"),
        }
    }

    #[test]
    fn rescue_resets_are_the_caller_s_job_but_pose_is_finite() {
        let world = pad();
        let ring = SafeRing::new();
        let spawn = (0.0, 21.0 * LAYER + 0.001, 0.0);
        match choose_rescue(&world, &ring, (0.0, 1.0, 0.0), spawn) {
            RescueChoice::Place { y, .. } => assert!(y.is_finite()),
            RescueChoice::Wait { .. } => panic!("loaded"),
        }
        assert!(below_cloud_sea(1.0));
        assert!(!below_cloud_sea(40.0));
        assert!(hard_backstop(0.0, f64::NAN, 0.0));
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

    #[test]
    fn recording_needs_no_dwell_and_slabs_count() {
        let world = pad();
        let mut ring = SafeRing::new();
        let y = 21.0 * LAYER + 0.001;
        ring.note(&world, 0.0, y, 0.0, true);
        assert_eq!(ring.newest_first().len(), 1);

        let mut cells = HashMap::new();
        fill_disk(&mut cells, 0, 0, 20, 3);
        for q in -3..=3 {
            for r in -3..=3 {
                if crate::hex::hex_distance(q, r, 0, 0) <= 3 {
                    cells.insert((q, r, 20), id::STONE_SLAB);
                }
            }
        }
        let slabs = Grid { cells, loaded: true };
        let slab_y = 20.0 * LAYER + LAYER * 0.5 + 0.002;
        assert!(is_safe_spot(&slabs, 0, 0, slab_y), "standing on a slab is safe");
        let mut slab_ring = SafeRing::new();
        slab_ring.note(&slabs, 0.0, slab_y, 0.0, true);
        assert!(!slab_ring.is_empty());
    }

    #[test]
    fn spots_at_or_below_the_rescue_plane_are_rejected() {
        let mut cells = HashMap::new();
        fill_disk(&mut cells, 0, 0, 4, 3);
        let world = Grid { cells, loaded: true };
        let y = 5.0 * LAYER + 0.001;
        assert!(y < RESCUE_Y + 1.0);
        assert!(!is_safe_spot(&world, 0, 0, y));
    }

    #[test]
    fn interior_cells_are_preferred_over_edges() {
        let mut cells = HashMap::new();
        fill_disk(&mut cells, 0, 0, 20, 3);
        let world = Grid { cells, loaded: true };
        let y = 21.0 * LAYER + 0.001;
        assert!(is_interior_spot(&world, 0, 0, y));
        // Rim of a radius-3 disk has fewer than 5 supported neighbours.
        assert!(!is_interior_spot(&world, 3, 0, y));

        let mut ring = SafeRing::new();
        let (ex, ez) = center(3, 0);
        ring.note(&world, 0.0, y, 0.0, true);
        ring.note(&world, ex, y, ez, true);
        match choose_rescue(&world, &ring, (ex, 2.0, ez), (0.0, y, 0.0)) {
            RescueChoice::Place { x, z, pad, .. } => {
                assert!(!pad);
                let (q, r) = cell_at(x, z);
                assert_eq!((q, r), (0, 0), "rescue prefers the interior cell");
            }
            RescueChoice::Wait { .. } => panic!("loaded"),
        }
    }

    #[test]
    fn column_search_uses_a_lower_surface_when_the_top_is_unsafe() {
        let mut cells = HashMap::new();
        fill_disk(&mut cells, 0, 0, 20, 3);
        // A lone pillar on top of the island is not a safe landing.
        cells.insert((0, 0, 40), id::STONE);
        let world = Grid { cells, loaded: true };
        let spawn = (0.0, 21.0 * LAYER + 0.001, 0.0);
        match choose_rescue(&world, &SafeRing::new(), (0.0, 2.0, 0.0), spawn) {
            RescueChoice::Place { y, pad, .. } => {
                assert!(!pad);
                assert!(y < 30.0 * LAYER, "should land on the island, not the pillar, y={y}");
                assert!(y > 20.0 * LAYER);
            }
            RescueChoice::Wait { .. } => panic!("loaded"),
        }
    }

    #[test]
    fn unloaded_target_asks_to_wait() {
        let world = Grid { cells: HashMap::new(), loaded: false };
        let mut ring = SafeRing::new();
        ring.seed_pose(0.0, 21.0 * LAYER, 0.0);
        match choose_rescue(&world, &ring, (0.0, 2.0, 0.0), (0.0, 21.0 * LAYER, 0.0)) {
            RescueChoice::Wait { q, r } => assert_eq!((q, r), (0, 0)),
            RescueChoice::Place { .. } => panic!("unloaded columns must wait"),
        }
    }

    #[test]
    fn rescue_triggers_only_below_the_cloud_sea_or_non_finite() {
        assert!(!hard_backstop(0.0, RESCUE_Y, 0.0));
        assert!(!hard_backstop(0.0, RESCUE_Y + 0.01, 0.0));
        assert!(!hard_backstop(0.0, 40.0, 0.0));
        assert!(hard_backstop(0.0, RESCUE_Y - 0.01, 0.0));
        assert!(hard_backstop(f64::NAN, 40.0, 0.0));
        assert!(hard_backstop(0.0, f64::INFINITY, 0.0));
        assert!(hard_backstop(0.0, 40.0, f64::NEG_INFINITY));
        let world = pad();
        assert!(!nothing_solid_within(&world, 0.0, 21.0 * LAYER + 0.01, 0.0, FALL_SAVE_DROP_M));
        assert!(nothing_solid_within(&world, 0.0, 21.0 * LAYER + 20.0, 0.0, FALL_SAVE_DROP_M));
    }

    #[test]
    fn high_altitude_safe_spot_and_rescue_still_work() {
        let mut cells = HashMap::new();
        fill_disk(&mut cells, 0, 0, 990, 3);
        let world = Grid { cells, loaded: true };
        let y = 991.0 * LAYER + 0.001;
        assert!(is_safe_spot(&world, 0, 0, y), "crown island at layer 990 should be standable");
        assert!(is_interior_spot(&world, 0, 0, y));
        assert!((1..LAYERS - 2).contains(&990));
        let mut ring = SafeRing::new();
        ring.note(&world, 0.0, y, 0.0, true);
        assert!(!ring.is_empty());
        match choose_rescue(&world, &ring, (0.0, 2.0, 0.0), (0.0, y, 0.0)) {
            RescueChoice::Place { y: yy, pad, .. } => {
                assert!(!pad);
                assert!(yy > 990.0 * LAYER, "rescued onto the high island, y {yy}");
            }
            RescueChoice::Wait { .. } => panic!("loaded high island should not wait"),
        }
        let top = LAYERS - 3;
        let mut edge = HashMap::new();
        fill_disk(&mut edge, 0, 0, top, 3);
        let world = Grid { cells: edge, loaded: true };
        let feet = (top as f64 + 1.0) * LAYER + 0.001;
        assert!(is_safe_spot(&world, 0, 0, feet), "ground at LAYERS-3 stays inside 1..LAYERS-2");
    }
}
