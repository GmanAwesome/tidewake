//! Which columns to load, and the jobs a worker pool runs.

use crate::config::{CHUNK, CHUNK_SPAN};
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

/// Full-detail radius. Python `vd * CHUNK_SPAN` (8 chunks → 192).
pub fn detail_radius(view_chunks: i32) -> f64 {
    view_chunks.max(1) as f64 * CHUNK_SPAN
}

/// Far-terrain radius. Python `far * CHUNK_SPAN` (16 chunks → 384).
pub fn lod_radius(far_chunks: i32) -> f64 {
    far_chunks.max(1) as f64 * CHUNK_SPAN
}

/// Fog ends just inside the farther of the detail and far radii (`* 0.98`).
pub fn fog_end(view_chunks: i32, far_chunks: i32) -> f32 {
    (detail_radius(view_chunks).max(lod_radius(far_chunks)) * 0.98) as f32
}

/// Load every column whose centre sits inside the far radius.
pub fn load_radius(far_chunks: i32) -> f64 {
    lod_radius(far_chunks)
}

/// Keep a margin past the far radius so a boundary step does not reload.
/// Python's detail keep is `R + CHUNK_SPAN * (1 + UNLOAD_MARGIN)` with margin 1.5.
pub fn keep_radius(far_chunks: i32) -> f64 {
    lod_radius(far_chunks) + CHUNK_SPAN * (1.0 + 1.5)
}

pub fn columns_in_view(cq: i32, cr: i32, cam_x: f64, cam_z: f64, view_chunks: i32, far_chunks: i32) -> Vec<(i32, i32)> {
    let reach = far_chunks.max(view_chunks).max(1) + 2;
    let limit = load_radius(far_chunks);
    let mut want = Vec::new();
    for a in (cq - reach)..=(cq + reach) {
        for b in (cr - reach)..=(cr + reach) {
            if column_distance(a, b, cam_x, cam_z) <= limit {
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

/// Past the detail radius the column is a far mesh. Inside it, full blocks.
pub fn is_lod(cq: i32, cr: i32, cam_x: f64, cam_z: f64, view_chunks: i32) -> bool {
    column_distance(cq, cr, cam_x, cam_z) > detail_radius(view_chunks)
}

/// Uniform slots for every loaded column at the given radii. Four sections and
/// three passes each, plus the unload margin, so view 45 cannot exhaust the pool.
pub fn section_slot_budget(view_chunks: i32, far_chunks: i32) -> u32 {
    let far = far_chunks.max(view_chunks).max(1);
    let (x, z) = center(CHUNK as i64 / 2, CHUNK as i64 / 2);
    let n = columns_in_view(0, 0, x, z, view_chunks.max(1), far).len() as f64;
    let cols = (n * 1.45).ceil() as u32;
    (cols.saturating_mul(16)).max(16384)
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
/// `sky_span` is one byte per padded column: bit 0 opaque roof above the 18-layer
/// window, bit 1 leaf above that window, bit 2 opaque floor below it. Python
/// `mesher.py` sees the whole column (`LAYERS` tall), so a sky-tier island many
/// sections up still darkens the land beneath it.
pub struct PaddedSnapshot {
    pub key: SectionKey,
    pub blocks: Box<[u8; 18 * 18 * 18]>,
    pub realm: [u8; 256],
    pub version: u64,
    pub edit: u64,
    pub sky_span: [u8; 18 * 18],
}

/// Index into `PaddedSnapshot::sky_span` for padded local `(lx, lz)` in `-1..17`.
pub fn sky_span_index(lx: i32, lz: i32) -> usize {
    ((lz + 1) * 18 + (lx + 1)) as usize
}

#[derive(Clone, Copy, Debug)]
pub struct MeshJob {
    pub key: SectionKey,
    pub version: u64,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{FAR_DISTANCE, VIEW_DISTANCE};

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
        let want = columns_in_view(0, 0, x, z, VIEW_DISTANCE, FAR_DISTANCE);
        assert!(!want.is_empty());
        assert_eq!(want[0], (0, 0));
        assert!(want.iter().any(|(a, b)| column_distance(*a, *b, x, z) > detail_radius(VIEW_DISTANCE)));
        assert!(want.iter().all(|(a, b)| column_distance(*a, *b, x, z) <= lod_radius(FAR_DISTANCE) + 1e-6));
    }

    #[test]
    fn default_radii_match_python_view_and_fog() {
        assert!((detail_radius(8) - 192.0).abs() < 1e-9);
        assert!((lod_radius(16) - 384.0).abs() < 1e-9);
        assert!((fog_end(8, 16) as f64 - 384.0 * 0.98).abs() < 1e-4);
        assert!(keep_radius(16) > load_radius(16));
    }

    #[test]
    fn default_disk_is_hundreds_of_columns() {
        let (x, z) = center(0, 0);
        let n = columns_in_view(0, 0, x, z, VIEW_DISTANCE, FAR_DISTANCE).len();
        assert!(n > 500 && n < 900, "default columns {n}");
    }

    #[test]
    fn view_distance_45_streams_and_budgets_without_overflow() {
        let (x, z) = center(CHUNK as i64 / 2, CHUNK as i64 / 2);
        let n = columns_in_view(0, 0, x, z, 45, 45).len();
        assert!(n > 4000 && n < 9000, "view 45 columns {n}");
        assert!((detail_radius(45) - 45.0 * CHUNK_SPAN).abs() < 1e-9);
        assert!((lod_radius(45) - 45.0 * CHUNK_SPAN).abs() < 1e-9);
        let fog = fog_end(45, 45);
        assert!(fog > fog_end(20, 24), "fog {fog} should grow with view 45");
        assert!(fog.is_finite() && fog > 1000.0);
        let slots = section_slot_budget(45, 45);
        assert!(slots >= 16384);
        assert!(slots as usize > n * 3, "slots {slots} for {n} columns");
        assert!(keep_radius(45) > load_radius(45));
        let wide = columns_in_view(0, 0, x, z, 45, 45);
        assert_eq!(wide[0], (0, 0));
    }
}
