//! Minecraft-style dropped items: physics, merging, magnet pickup, despawn.

use crate::config::{CLOUD_SEA, LAYER, LAYERS};
use crate::craft;
use crate::hex::{cell_at, center, DIRS};
use crate::materials;
use crate::player::Cells;
use crate::save::{SkySave, Slot};

pub const DROP_CAP: usize = 256;
pub const DESPAWN_SECS: f32 = 300.0;
pub const MINE_GRACE: f32 = 0.35;
pub const TOSS_GRACE: f32 = 0.75;
pub const MAGNET_RANGE: f64 = 2.2;
pub const COLLECT_RANGE: f64 = 0.6;
pub const MERGE_RANGE: f64 = 1.35;
pub const MERGE_EVERY_TICKS: u32 = 10;

#[derive(Clone, Debug)]
pub struct DroppedItem {
    pub id: u16,
    pub count: u16,
    pub uses: u16,
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub vx: f64,
    pub vy: f64,
    pub vz: f64,
    /// Seconds since spawn. Negative values are unused; grace lives in `pickup_at`.
    pub age: f32,
    pub pickup_at: f32,
    pub born: u64,
}

impl DroppedItem {
    pub fn bob(&self) -> f64 {
        (self.age as f64 * 2.4).sin() * 0.06
    }

    pub fn stack_count(&self) -> u16 {
        self.count
    }
}

#[derive(Clone, Debug, Default)]
pub struct DroppedItemStore {
    pub items: Vec<DroppedItem>,
    next_born: u64,
    ticks: u32,
    full_toast: bool,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct PickupReport {
    pub collected: u16,
    pub last_pitch: f32,
    pub backpack_full: bool,
}

impl DroppedItemStore {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn clear(&mut self) {
        self.items.clear();
        self.full_toast = false;
        self.ticks = 0;
    }

    pub fn len(&self) -> usize {
        self.items.len()
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    fn evict_if_needed(&mut self) {
        while self.items.len() >= DROP_CAP {
            if self.items.is_empty() {
                break;
            }
            let oldest = self
                .items
                .iter()
                .enumerate()
                .min_by_key(|(_, d)| d.born)
                .map(|(i, _)| i)
                .unwrap_or(0);
            self.items.remove(oldest);
        }
    }

    pub fn spawn_mined<W: Cells + ?Sized>(
        &mut self,
        world: &W,
        q: i64,
        r: i64,
        y: i32,
        id: u16,
        count: u16,
        uses: u16,
        player: (f64, f64, f64),
        salt: u32,
    ) {
        if id == 0 || count == 0 {
            return;
        }
        self.evict_if_needed();
        let (cx, cz) = center(q, r);
        let mut x = cx;
        let mut z = cz;
        let mut yy = (y as f64 + 0.35) * LAYER;
        push_out_of_solid(world, &mut x, &mut yy, &mut z);
        let px = player.0 - x;
        let pz = player.2 - z;
        let plen = (px * px + pz * pz).sqrt().max(1e-4);
        let side = ((salt % 9) as f64 - 4.0) * 0.08;
        self.next_born = self.next_born.wrapping_add(1);
        self.items.push(DroppedItem {
            id,
            count,
            uses,
            x,
            y: yy,
            z,
            vx: px / plen * 0.85 + side,
            vy: 4.5,
            vz: pz / plen * 0.85 - side * 0.4,
            age: 0.0,
            pickup_at: MINE_GRACE,
            born: self.next_born,
        });
    }

    /// Spawn a mined drop at an already resolved world pose.
    pub fn spawn_mined_at(
        &mut self,
        x: f64,
        y: f64,
        z: f64,
        id: u16,
        count: u16,
        uses: u16,
        player: (f64, f64, f64),
        salt: u32,
    ) {
        if id == 0 || count == 0 {
            return;
        }
        self.evict_if_needed();
        let px = player.0 - x;
        let pz = player.2 - z;
        let plen = (px * px + pz * pz).sqrt().max(1e-4);
        let side = ((salt % 9) as f64 - 4.0) * 0.08;
        self.next_born = self.next_born.wrapping_add(1);
        self.items.push(DroppedItem {
            id,
            count,
            uses,
            x,
            y,
            z,
            vx: px / plen * 0.85 + side,
            vy: 4.5,
            vz: pz / plen * 0.85 - side * 0.4,
            age: 0.0,
            pickup_at: MINE_GRACE,
            born: self.next_born,
        });
    }

    pub fn spawn_toss(&mut self, slot: Slot, x: f64, y: f64, z: f64, vx: f64, vy: f64, vz: f64) {
        if slot.is_empty() {
            return;
        }
        self.evict_if_needed();
        self.next_born = self.next_born.wrapping_add(1);
        self.items.push(DroppedItem {
            id: slot.id,
            count: slot.count,
            uses: slot.uses,
            x,
            y,
            z,
            vx,
            vy,
            vz,
            age: 0.0,
            pickup_at: TOSS_GRACE,
            born: self.next_born,
        });
    }

    pub fn tick<W: Cells + ?Sized>(
        &mut self,
        world: &W,
        dt: f32,
        player: (f64, f64, f64),
        save: &mut SkySave,
    ) -> PickupReport {
        self.ticks = self.ticks.wrapping_add(1);
        let cloud = CLOUD_SEA as f64 * LAYER;
        let mut report = PickupReport { last_pitch: 0.7, ..PickupReport::default() };
        let mut keep = Vec::with_capacity(self.items.len());
        let mut collected_n = 0u16;
        for mut drop in self.items.drain(..) {
            drop.age += dt;
            if drop.age >= DESPAWN_SECS {
                continue;
            }
            let (cq, cr) = cell_at(drop.x, drop.z);
            if !world.column_loaded(cq, cr) {
                keep.push(drop);
                continue;
            }
            drop.vy -= 20.0 * dt as f64;
            drop.x += drop.vx * dt as f64;
            drop.y += drop.vy * dt as f64;
            drop.z += drop.vz * dt as f64;
            resolve_ground(world, &mut drop);
            if drop.y < cloud {
                continue;
            }
            let room = save.has_room(drop.id, drop.uses);
            let dx = drop.x - player.0;
            let dy = drop.y - (player.1 + 0.9);
            let dz = drop.z - player.2;
            let dist = (dx * dx + dy * dy + dz * dz).sqrt();
            if drop.age >= drop.pickup_at && dist < MAGNET_RANGE {
                if room {
                    let pull = (1.0 - dist / MAGNET_RANGE).clamp(0.15, 1.0) * 9.0 * dt as f64;
                    drop.x -= dx / dist.max(1e-4) * pull;
                    drop.y -= dy / dist.max(1e-4) * pull;
                    drop.z -= dz / dist.max(1e-4) * pull;
                } else {
                    report.backpack_full = true;
                }
            }
            let dist2 = {
                let dx = drop.x - player.0;
                let dy = drop.y - (player.1 + 0.9);
                let dz = drop.z - player.2;
                (dx * dx + dy * dy + dz * dz).sqrt()
            };
            if drop.age >= drop.pickup_at && dist2 < COLLECT_RANGE && room {
                let left = save.give_stack(Slot::carried(drop.id, drop.count, drop.uses));
                if left == 0 {
                    collected_n = collected_n.saturating_add(1);
                    report.last_pitch = 0.72 + (collected_n as f32 * 0.08).min(0.7);
                    continue;
                }
                drop.count = left;
            }
            keep.push(drop);
        }
        self.items = keep;
        if self.ticks % MERGE_EVERY_TICKS == 0 {
            self.merge_stacks();
        }
        report.collected = collected_n;
        if report.backpack_full {
            if self.full_toast {
                report.backpack_full = false;
            } else {
                self.full_toast = true;
            }
        } else {
            self.full_toast = false;
        }
        report
    }

    pub fn merge_stacks(&mut self) {
        let mut i = 0;
        while i < self.items.len() {
            let mut j = i + 1;
            while j < self.items.len() {
                let same = self.items[i].id == self.items[j].id && self.items[i].uses == self.items[j].uses;
                let dx = self.items[i].x - self.items[j].x;
                let dy = self.items[i].y - self.items[j].y;
                let dz = self.items[i].z - self.items[j].z;
                let dist = (dx * dx + dy * dy + dz * dz).sqrt();
                let mx = craft::stack_of(self.items[i].id);
                if same && dist <= MERGE_RANGE && self.items[i].count < mx && !craft::is_tool(self.items[i].id) {
                    let room = mx - self.items[i].count;
                    let take = room.min(self.items[j].count);
                    self.items[i].count += take;
                    self.items[j].count -= take;
                    if self.items[j].count == 0 {
                        self.items.remove(j);
                        continue;
                    }
                }
                j += 1;
            }
            i += 1;
        }
    }
}

fn solid_at<W: Cells + ?Sized>(world: &W, x: f64, y: f64, z: f64) -> bool {
    let (q, r) = cell_at(x, z);
    let ly = (y / LAYER).floor() as i32;
    if !(0..LAYERS).contains(&ly) {
        return ly < 0;
    }
    materials::is_solid(world.get(q, r, ly))
}

fn push_out_of_solid<W: Cells + ?Sized>(world: &W, x: &mut f64, y: &mut f64, z: &mut f64) {
    if !solid_at(world, *x, *y, *z) {
        return;
    }
    let (q, r) = cell_at(*x, *z);
    for (dq, dr) in DIRS {
        let (cx, cz) = center(q + dq as i64, r + dr as i64);
        if !solid_at(world, cx, *y, cz) {
            *x = cx;
            *z = cz;
            return;
        }
    }
    *y += LAYER;
}

fn resolve_ground<W: Cells + ?Sized>(world: &W, drop: &mut DroppedItem) {
    let (q, r) = cell_at(drop.x, drop.z);
    if !world.column_loaded(q, r) {
        return;
    }
    let mut floor = None;
    let start = ((drop.y / LAYER).floor() as i32 + 2).clamp(0, LAYERS - 1);
    for y in (0..=start).rev() {
        if materials::is_solid(world.get(q, r, y)) {
            floor = Some(y);
            break;
        }
    }
    if let Some(fy) = floor {
        let stand = (fy as f64 + 1.0) * LAYER + 0.04;
        if drop.y < stand {
            drop.y = stand;
            if drop.vy < 0.0 {
                drop.vy = -drop.vy * 0.28;
                if drop.vy < 0.6 {
                    drop.vy = 0.0;
                }
            }
            drop.vx *= 0.45;
            drop.vz *= 0.45;
        }
    }
    if solid_at(world, drop.x, drop.y, drop.z) {
        push_out_of_solid(world, &mut drop.x, &mut drop.y, &mut drop.z);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::materials::id;
    use crate::save::SkySave;

    struct Floor;
    impl Cells for Floor {
        fn get(&self, _q: i64, _r: i64, y: i32) -> u8 {
            if y == 40 { id::STONE } else { 0 }
        }
        fn column_loaded(&self, _q: i64, _r: i64) -> bool {
            true
        }
    }

    struct Unloaded;
    impl Cells for Unloaded {
        fn get(&self, _q: i64, _r: i64, y: i32) -> u8 {
            if y == 40 { id::STONE } else { 0 }
        }
        fn column_loaded(&self, _q: i64, _r: i64) -> bool {
            false
        }
    }

    fn save_with_room() -> SkySave {
        let mut s = SkySave::fresh("t", 1, false, 0.0, 12.0, 0.0);
        s.ensure_inv();
        s
    }

    fn fill_inventory(save: &mut SkySave) {
        save.ensure_inv();
        for slot in save.hotbar.iter_mut().chain(save.bag.iter_mut()) {
            *slot = Slot::stack(1, 64);
        }
    }

    #[test]
    fn drops_land_on_hex_ground_and_bounce() {
        let mut store = DroppedItemStore::new();
        let world = Floor;
        store.spawn_mined(&world, 0, 0, 41, 2, 1, 0, (0.2, 42.0, 0.0), 3);
        assert_eq!(store.len(), 1);
        let mut save = save_with_room();
        for _ in 0..40 {
            store.tick(&world, 1.0 / 30.0, (8.0, 42.0, 8.0), &mut save);
        }
        let y = store.items[0].y;
        let stand = 41.0 * LAYER;
        assert!(y >= stand - 0.02, "landed y {y}");
        assert!(y < stand + 0.4, "landed y {y}");
    }

    #[test]
    fn identical_stacks_merge_within_range() {
        let mut store = DroppedItemStore::new();
        store.items.push(DroppedItem {
            id: 2, count: 10, uses: 0, x: 0.0, y: 10.0, z: 0.0,
            vx: 0.0, vy: 0.0, vz: 0.0, age: 1.0, pickup_at: 99.0, born: 1,
        });
        store.items.push(DroppedItem {
            id: 2, count: 8, uses: 0, x: 0.4, y: 10.0, z: 0.1,
            vx: 0.0, vy: 0.0, vz: 0.0, age: 1.0, pickup_at: 99.0, born: 2,
        });
        store.merge_stacks();
        assert_eq!(store.len(), 1);
        assert_eq!(store.items[0].count, 18);
    }

    #[test]
    fn mined_drops_wait_out_the_grace_delay() {
        let mut store = DroppedItemStore::new();
        let world = Floor;
        store.spawn_mined(&world, 0, 0, 41, 2, 1, 0, (0.0, 42.0, 0.0), 1);
        store.items[0].x = 0.0;
        store.items[0].y = 41.0 * LAYER + 0.9;
        store.items[0].z = 0.0;
        store.items[0].vx = 0.0;
        store.items[0].vy = 0.0;
        store.items[0].vz = 0.0;
        store.items[0].age = 0.10;
        let mut save = save_with_room();
        store.tick(&world, 0.05, (0.0, 41.0 * LAYER, 0.0), &mut save);
        assert_eq!(store.len(), 1, "still inside 0.35 s grace");
        store.items[0].age = 0.40;
        store.items[0].x = 0.0;
        store.items[0].y = 41.0 * LAYER + 0.9;
        store.items[0].z = 0.0;
        store.tick(&world, 0.02, (0.0, 41.0 * LAYER, 0.0), &mut save);
        assert!(store.is_empty(), "picked up after grace");
        assert!(save.count_item(2) >= 1);
    }

    #[test]
    fn full_inventory_disables_magnet_pickup() {
        let mut store = DroppedItemStore::new();
        let world = Floor;
        store.spawn_mined(&world, 0, 0, 41, 2, 1, 0, (0.0, 42.0, 0.0), 1);
        store.items[0].age = 1.0;
        store.items[0].x = 0.3;
        store.items[0].y = 41.0 * LAYER + 0.9;
        store.items[0].z = 0.0;
        let mut save = save_with_room();
        fill_inventory(&mut save);
        let report = store.tick(&world, 0.05, (0.0, 41.0 * LAYER, 0.0), &mut save);
        assert_eq!(store.len(), 1);
        assert!(report.backpack_full);
        let report2 = store.tick(&world, 0.05, (0.0, 41.0 * LAYER, 0.0), &mut save);
        assert!(!report2.backpack_full, "toast is not spammy");
        assert_eq!(save.count_item(2), 0);
    }

    #[test]
    fn store_caps_at_256_and_evicts_the_oldest() {
        let mut store = DroppedItemStore::new();
        let world = Floor;
        for i in 0..260 {
            store.spawn_mined(&world, 0, 0, 41, 2, 1, 0, (0.0, 42.0, 0.0), i);
        }
        assert_eq!(store.len(), DROP_CAP);
        assert!(store.items.iter().all(|d| d.born > 4));
    }

    #[test]
    fn unloaded_columns_freeze_drops_in_place() {
        let mut store = DroppedItemStore::new();
        store.spawn_mined(&Floor, 0, 0, 41, 2, 1, 0, (0.0, 42.0, 0.0), 1);
        let y0 = store.items[0].y;
        let mut save = save_with_room();
        store.tick(&Unloaded, 0.5, (0.0, 12.0, 0.0), &mut save);
        assert!((store.items[0].y - y0).abs() < 1e-9);
    }
}
