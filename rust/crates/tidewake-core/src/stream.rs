//! Which columns to load, and the jobs a worker pool runs.

use crate::config::{CHUNK, LOD_DISTANCE, VIEW_DISTANCE};
use crate::hex::{self, center};

/// Hex neighbours, including the two diagonals `(1, -1)` and `(-1, 1)`.
pub fn neighbor_dirs() -> [(i32, i32); 6] {
    let mut out = [(0, 0); 6];
    for (i, (dq, dr)) in hex::DIRS.iter().enumerate() {
        out[i] = (*dq, *dr);
    }
    out
}

pub fn shift_local(origin: i32, local: i32) -> (i32, i32) {
    let q = origin as i64 * CHUNK as i64 + local as i64;
    ((q.div_euclid(CHUNK as i64)) as i32, (q.rem_euclid(CHUNK as i64)) as i32)
}

/// Chunk columns whose border cell was edited, including diagonal seams.
pub fn dirty_neighbors(cq: i32, cr: i32, lq: i32, lr: i32) -> Vec<(i32, i32)> {
    let mut out = Vec::new();
    for (dq, dr) in neighbor_dirs() {
        let nq = lq + dq;
        let nr = lr + dr;
        if (0..CHUNK).contains(&nq) && (0..CHUNK).contains(&nr) {
            continue;
        }
        let (ncq, _) = shift_local(cq, nq);
        let (ncr, _) = shift_local(cr, nr);
        let key = (ncq, ncr);
        if !out.contains(&key) {
            out.push(key);
        }
    }
    out
}

/// World-space distance from the camera to a column's centre. Not axial Chebyshev.
pub fn column_distance(cq: i32, cr: i32, cam_x: f64, cam_z: f64) -> f64 {
    let q0 = cq as i64 * CHUNK as i64;
    let r0 = cr as i64 * CHUNK as i64;
    let (x, z) = center(q0 + CHUNK as i64 / 2, r0 + CHUNK as i64 / 2);
    let dx = x - cam_x;
    let dz = z - cam_z;
    (dx * dx + dz * dz).sqrt()
}

fn band(extra: f64) -> f64 {
    (VIEW_DISTANCE as f64 + extra) * CHUNK as f64 * 1.5
}

/// Load inside this radius. Keep already-loaded columns out to `keep_radius`
/// so a player standing on a boundary does not load and unload every frame.
pub fn load_radius() -> f64 {
    band(0.6)
}

pub fn keep_radius() -> f64 {
    band(2.2)
}

pub fn columns_in_view(cq: i32, cr: i32, cam_x: f64, cam_z: f64) -> Vec<(i32, i32)> {
    let reach = VIEW_DISTANCE;
    let mut want = Vec::new();
    for a in (cq - reach - 1)..=(cq + reach + 1) {
        for b in (cr - reach - 1)..=(cr + reach + 1) {
            if column_distance(a, b, cam_x, cam_z) <= load_radius() {
                want.push((a, b));
            }
        }
    }
    want.sort_by(|a, b| {
        column_distance(a.0, a.1, cam_x, cam_z)
            .partial_cmp(&column_distance(b.0, b.1, cam_x, cam_z))
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    want
}

pub fn is_lod(cq: i32, cr: i32, cam_x: f64, cam_z: f64) -> bool {
    column_distance(cq, cr, cam_x, cam_z) >= LOD_DISTANCE as f64 * CHUNK as f64 * 1.5
}

#[derive(Clone, Copy, Debug)]
pub struct GenJob {
    pub cq: i32,
    pub cr: i32,
    pub version: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct SectionKey {
    pub cq: i32,
    pub cr: i32,
    pub sy: i32,
    /// 0 near, 1 far. Near and far meshes must not share a slot.
    pub lod: u8,
}

/// One section plus a one-cell border: 18×18×18. The worker meshes this, not a cloned column.
/// `realm` is the column's 16×16 realm map, carried alongside the blocks.
pub struct PaddedSnapshot {
    pub key: SectionKey,
    pub blocks: Box<[u8; 18 * 18 * 18]>,
    pub realm: [u8; 256],
    pub version: u64,
    pub edit: u64,
}

#[derive(Clone, Copy, Debug)]
pub struct MeshJob {
    pub key: SectionKey,
    pub version: u64,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_corner_edit_dirties_the_diagonal_neighbour() {
        let dirty = dirty_neighbors(3, 4, 0, 0);
        assert!(dirty.contains(&(2, 4)), "(-1, 0) and (-1, 1) {dirty:?}");
        assert!(dirty.contains(&(3, 3)), "(0, -1) and (1, -1) {dirty:?}");
        assert!(dirty_neighbors(3, 4, 8, 8).is_empty(), "an interior cell stays inside");
    }

    #[test]
    fn nearer_columns_sort_first() {
        let (x, z) = center(CHUNK as i64 / 2, CHUNK as i64 / 2);
        let want = columns_in_view(0, 0, x, z);
        assert!(!want.is_empty());
        assert_eq!(want[0], (0, 0));
        assert!(want.len() > 1);
        let far = column_distance(VIEW_DISTANCE, 0, x, z);
        let near = column_distance(0, 0, x, z);
        assert!(near < far);
    }
}
