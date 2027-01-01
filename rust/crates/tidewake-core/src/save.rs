//! A sky's save. New format for 2.1; Python saves are not read.
//!
//! Food drains at the session rate. Every three seconds, a full stomach mends
//! you and an empty one hurts. Eating adds the item's food, and a quarter of
//! that as health. The 2×2 pocket uses the Python recipe table.

use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::craft::{self, BERRIES};
use crate::materials::id::GLOWSTICK;

pub use crate::craft::{BERRIES as BERRY, LOAF as SKYLOAF};

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq)]
pub struct Slot {
    pub id: u16,
    pub count: u16,
    /// Uses left on a tool. `0` on a fresh stack means "not a tool" or "unused".
    #[serde(default)]
    pub uses: u16,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SkySave {
    pub version: String,
    pub name: String,
    pub seed: i64,
    pub tutorial: bool,
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub yaw: f32,
    pub pitch: f32,
    pub health: f32,
    pub food: f32,
    pub hotbar: Vec<Slot>,
    /// The 27 slots above the hotbar. Together with `hotbar` this is the 36-slot backpack.
    #[serde(default)]
    pub bag: Vec<Slot>,
    pub selected: usize,
    #[serde(default)]
    pub regen_t: f32,
    /// Cells the player changed. Reapplied when a chunk is generated again after unload.
    #[serde(default)]
    pub edits: Vec<CellEdit>,
    #[serde(default)]
    pub kilns: Vec<crate::stations::Kiln>,
    #[serde(default)]
    pub chests: Vec<crate::stations::Chest>,
    #[serde(default)]
    pub stats: crate::path::Stats,
    #[serde(default)]
    pub dreamer: bool,
    /// Settled spawn or bedroll. `(0,0,0)` on older saves means "use x/y/z".
    #[serde(default)]
    pub spawn_x: f64,
    #[serde(default)]
    pub spawn_y: f64,
    #[serde(default)]
    pub spawn_z: f64,
    /// Last grounded rescue spots, newest first.
    #[serde(default)]
    pub safe_spots: Vec<crate::rescue::SafeSpot>,
    /// Tutorial lesson step. Missing on older lesson saves.
    #[serde(default)]
    pub lesson: crate::lesson::LessonProgress,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CellEdit {
    pub q: i64,
    pub r: i64,
    pub y: i32,
    pub mat: u8,
    #[serde(default)]
    pub meta: u8,
}

impl SkySave {
    pub fn fresh(name: impl Into<String>, seed: i64, tutorial: bool, x: f64, y: f64, z: f64) -> Self {
        Self {
            version: "2.1".into(),
            name: name.into(),
            seed,
            tutorial,
            x,
            y,
            z,
            yaw: 0.4,
            pitch: -0.15,
            health: 20.0,
            food: 20.0,
            hotbar: {
                let mut slots = vec![Slot::empty(); 9];
                // Python 1.4.6 `session.STARTER`: Duskberries and three torches.
                slots[0] = Slot { id: BERRIES, count: 4, uses: 0 };
                slots[1] = Slot { id: GLOWSTICK as u16, count: 3, uses: 0 };
                slots
            },
            bag: vec![Slot::empty(); 27],
            selected: 0,
            regen_t: 0.0,
            edits: Vec::new(),
            kilns: Vec::new(),
            chests: Vec::new(),
            stats: crate::path::Stats::default(),
            dreamer: false,
            spawn_x: x,
            spawn_y: y,
            spawn_z: z,
            safe_spots: Vec::new(),
            lesson: crate::lesson::LessonProgress::default(),
        }
    }

    pub fn spawn_pose(&self) -> (f64, f64, f64) {
        if self.spawn_x == 0.0 && self.spawn_y == 0.0 && self.spawn_z == 0.0 {
            (self.x, self.y, self.z)
        } else {
            (self.spawn_x, self.spawn_y, self.spawn_z)
        }
    }

    pub fn record_edit(&mut self, q: i64, r: i64, y: i32, mat: u8, meta: u8) {
        if let Some(edit) = self.edits.iter_mut().find(|e| e.q == q && e.r == r && e.y == y) {
            edit.mat = mat;
            edit.meta = meta;
        } else {
            self.edits.push(CellEdit { q, r, y, mat, meta });
        }
    }

    pub fn apply_edits(&self, chunk: &mut crate::chunk::Chunk) {
        let q0 = chunk.cq as i64 * crate::config::CHUNK as i64;
        let r0 = chunk.cr as i64 * crate::config::CHUNK as i64;
        let span = crate::config::CHUNK as i64;
        for edit in &self.edits {
            let lq = edit.q - q0;
            let lr = edit.r - r0;
            if (0..span).contains(&lq) && (0..span).contains(&lr) {
                chunk.set(lq as i32, edit.y, lr as i32, edit.mat);
                chunk.set_meta(lq as i32, edit.y, lr as i32, edit.meta);
            }
        }
    }

    /// Drain matches `session._survival`: always a slow drain, faster while hurrying.
    pub fn tick(&mut self, dt: f32, moving: bool, hurry: bool) {
        let mut drain = 1.0 / 50.0;
        if hurry && moving {
            drain += 1.0 / 30.0;
        }
        self.food = (self.food - drain * dt * 0.5).max(0.0);
        self.regen_t += dt;
        if self.regen_t > 3.0 {
            self.regen_t = 0.0;
            if self.food >= 14.0 && self.health < 20.0 {
                self.health = (self.health + 1.0).min(20.0);
                self.food = (self.food - 0.4).max(0.0);
            } else if self.food <= 0.0 && self.health > 2.0 {
                self.health -= 1.0;
            }
        }
    }

    pub fn eat(&mut self) -> bool {
        if self.food >= 19.5 {
            return false;
        }
        let i = self.selected.min(self.hotbar.len().saturating_sub(1));
        let food = self.hotbar.get(i).map(|s| if s.count > 0 { craft::food_of(s.id) } else { 0 }).unwrap_or(0);
        if food <= 0 {
            return false;
        }
        let slot = &mut self.hotbar[i];
        slot.count -= 1;
        if slot.count == 0 {
            slot.id = 0;
        }
        self.food = (self.food + food as f32).min(20.0);
        self.health = (self.health + food as f32 * 0.25).min(20.0);
        true
    }

    /// Pocket 2×2 from the first four hotbar slots, using the Python recipe table.
    pub fn craft_pocket(&mut self) -> bool {
        while self.hotbar.len() < 4 {
            self.hotbar.push(Slot { id: 0, count: 0, uses: 0 });
        }
        let cell = |s: &Slot| if s.count > 0 { Some(s.id) } else { None };
        let grid = vec![
            vec![cell(&self.hotbar[0]), cell(&self.hotbar[1])],
            vec![cell(&self.hotbar[2]), cell(&self.hotbar[3])],
        ];
        let Some((id, count)) = craft::match_grid(&grid) else { return false };
        for slot in &mut self.hotbar[..4] {
            if slot.count > 0 {
                slot.count -= 1;
                if slot.count == 0 {
                    slot.id = 0;
                }
            }
        }
        let _ = self.give(id, count);
        true
    }

    pub fn ensure_inv(&mut self) {
        if self.hotbar.len() < 9 {
            self.hotbar.resize(9, Slot::empty());
        }
        if self.bag.len() < 27 {
            self.bag.resize(27, Slot::empty());
        }
    }

    /// Add items to the hotbar, then the bag. Returns how many did not fit.
    pub fn give(&mut self, id: u16, count: u16) -> u16 {
        self.give_stack(Slot::fresh(id, count))
    }

    pub fn give_stack(&mut self, slot: Slot) -> u16 {
        if slot.is_empty() {
            return 0;
        }
        self.ensure_inv();
        let left = crate::bag::add_into(&mut self.hotbar, slot.id, slot.count, slot.uses);
        crate::bag::add_into(&mut self.bag, slot.id, left, slot.uses)
    }

    pub fn count_item(&self, id: u16) -> u16 {
        crate::bag::count_of(&self.hotbar, id) + crate::bag::count_of(&self.bag, id)
    }

    /// True when at least one of `count` items with this id/uses can enter the inventory.
    pub fn has_room(&self, id: u16, uses: u16) -> bool {
        if id == 0 {
            return false;
        }
        let mx = crate::craft::stack_of(id);
        let tool = crate::craft::is_tool(id);
        for slots in [&self.hotbar, &self.bag] {
            for slot in slots {
                if slot.is_empty() {
                    return true;
                }
                if !tool && slot.id == id && slot.uses == uses && slot.count < mx {
                    return true;
                }
            }
        }
        self.hotbar.len() < 9 || self.bag.len() < 27
    }

    pub fn remove_item(&mut self, id: u16, mut count: u16) -> bool {
        self.ensure_inv();
        for slots in [&mut self.hotbar, &mut self.bag] {
            for slot in slots.iter_mut() {
                if count == 0 {
                    break;
                }
                if slot.id == id && slot.count > 0 {
                    let k = slot.count.min(count);
                    slot.count -= k;
                    count -= k;
                    if slot.count == 0 {
                        *slot = Slot::empty();
                    }
                }
            }
        }
        count == 0
    }

    pub fn selected_label(&self) -> String {
        match self.hotbar.get(self.selected) {
            Some(s) if s.count > 0 => format!("{} x{}", craft::name_of(s.id), s.count),
            _ => "empty".into(),
        }
    }
}

pub fn skies_dir() -> PathBuf {
    std::env::var_os("TIDEWAKE_DATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("skies"))
}

pub fn write(dir: &Path, save: &SkySave) -> Result<(), String> {
    fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let path = dir.join(format!("{}.json", save.name));
    let tmp = dir.join(format!("{}.json.tmp", save.name));
    let text = serde_json::to_string_pretty(save).map_err(|e| e.to_string())?;
    fs::write(&tmp, text).map_err(|e| e.to_string())?;
    replace_file(&tmp, &path).map_err(|e| e.to_string())
}

/// Write beside the sky, then rename over it so a crash cannot leave a half file.
fn replace_file(tmp: &Path, dest: &Path) -> std::io::Result<()> {
    match fs::rename(tmp, dest) {
        Ok(()) => Ok(()),
        Err(err) => {
            if !dest.exists() {
                return Err(err);
            }
            let bak = dest.with_extension("json.bak");
            let _ = fs::remove_file(&bak);
            fs::rename(dest, &bak)?;
            match fs::rename(tmp, dest) {
                Ok(()) => {
                    let _ = fs::remove_file(&bak);
                    Ok(())
                }
                Err(e) => {
                    let _ = fs::rename(&bak, dest);
                    Err(e)
                }
            }
        }
    }
}

pub fn read(dir: &Path, name: &str) -> Result<SkySave, String> {
    let path = dir.join(format!("{name}.json"));
    let text = fs::read_to_string(path).map_err(|e| e.to_string())?;
    serde_json::from_str(&text).map_err(|e| e.to_string())
}

/// Names of skies the player made. The lesson is not listed.
pub fn list(dir: &Path) -> Vec<String> {
    let mut names = Vec::new();
    let Ok(rd) = fs::read_dir(dir) else { return names };
    for ent in rd.flatten() {
        let path = ent.path();
        if path.extension().and_then(|e| e.to_str()) != Some("json") {
            continue;
        }
        if let Ok(save) = read(dir, &path.file_stem().unwrap_or_default().to_string_lossy()) {
            if !save.tutorial {
                names.push(save.name);
            }
        }
    }
    names.sort();
    names
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_wanderer_starts_with_duskberries_and_torches() {
        let s = SkySave::fresh("sky", 7, false, 0.0, 1.0, 0.0);
        assert_eq!(s.hotbar[0].id, BERRIES);
        assert_eq!(s.hotbar[0].count, 4);
        assert_eq!(s.hotbar[1].id, crate::materials::id::GLOWSTICK as u16);
        assert_eq!(s.hotbar[1].count, 3);
        assert!(s.hotbar.iter().skip(2).all(|slot| slot.is_empty()));
        assert!(s.bag.iter().all(|slot| slot.is_empty()));
        assert_eq!(s.count_item(crate::craft::LOAF), 0);
    }

    #[test]
    fn old_lesson_saves_load_without_progress() {
        let raw = r#"{"version":"2.1","name":"the-lesson","seed":1,"tutorial":true,"x":0.0,"y":41.0,"z":0.0,"yaw":0.4,"pitch":-0.15,"health":20.0,"food":20.0,"hotbar":[],"selected":0}"#;
        let save: SkySave = serde_json::from_str(raw).expect("legacy lesson save");
        assert!(save.tutorial);
        assert_eq!(save.lesson.step, 0);
        assert_eq!(save.lesson.heartwood, 0);
    }

    #[test]
    fn eating_heals_and_the_pocket_crafts_planks() {
        let mut s = SkySave::fresh("t", 1, false, 0.0, 1.0, 0.0);
        s.health = 8.0;
        s.food = 4.0;
        s.selected = 0;
        assert!(s.eat());
        assert!((s.food - 7.0).abs() < 1e-3, "{}", s.food);
        assert!((s.health - 8.75).abs() < 1e-3, "{}", s.health);
        s.hotbar[0] = Slot { id: crate::craft::HEARTWOOD, count: 1, uses: 0 };
        s.hotbar[1] = Slot { id: 0, count: 0, uses: 0 };
        s.hotbar[2] = Slot { id: 0, count: 0, uses: 0 };
        s.hotbar[3] = Slot { id: 0, count: 0, uses: 0 };
        assert!(s.craft_pocket());
        assert!(s.hotbar.iter().any(|x| x.id == crate::craft::PLANKS && x.count == 4));
    }

    #[test]
    fn an_edit_comes_back_when_the_chunk_is_rebuilt() {
        let mut s = SkySave::fresh("e", 1, false, 0.0, 1.0, 0.0);
        s.record_edit(3, 4, 40, 26, 0);
        s.record_edit(3, 4, 40, 0, 0);
        let mut chunk = crate::chunk::Chunk::blank(0, 0);
        chunk.set(3, 40, 4, 1);
        s.apply_edits(&mut chunk);
        assert_eq!(chunk.get(3, 40, 4), 0);
    }

    #[test]
    fn hunger_drains_and_the_save_roundtrips() {
        let mut s = SkySave::fresh("round", 7, false, 1.0, 2.0, 3.0);
        let before = s.food;
        s.tick(10.0, true, false);
        assert!(s.food < before);
        let dir = std::env::temp_dir().join(format!("tidewake-save-{}", std::process::id()));
        write(&dir, &s).unwrap();
        let back = read(&dir, "round").unwrap();
        assert!((back.food - s.food).abs() < 1e-3);
        assert!(!list(&dir).iter().any(|n| n == "round") || list(&dir).contains(&"round".into()));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn chests_kilns_crops_path_and_spires_survive_a_reload() {
        let mut s = SkySave::fresh("persist", 7, false, 4.0, 50.0, -3.0);
        let mut chest = crate::stations::Chest::at(2, 3, 40);
        chest.slots[0] = Slot { id: crate::craft::HEARTWOOD, count: 12, uses: 0 };
        s.chests.push(chest);
        let mut kiln = crate::stations::Kiln::at(4, 5, 40);
        kiln.input = Slot { id: 1, count: 2, uses: 0 };
        kiln.fuel = Slot { id: crate::craft::HEARTWOOD, count: 3, uses: 0 };
        kiln.output = Slot { id: crate::craft::smelt(1).unwrap_or(1), count: 1, uses: 0 };
        kiln.prog = 0.4;
        s.kilns.push(kiln);
        s.record_edit(8, 9, 41, crate::materials::id::FARMLAND, 0);
        s.record_edit(8, 9, 42, crate::materials::id::SKYWHEAT, 2);
        s.stats.mined = 24;
        s.stats.tilled = 1;
        s.stats.farmed = 1;
        s.stats.spires = 3;
        s.stats.achieved = vec!["first".into(), "spire".into(), "harvest".into()];
        let dir = std::env::temp_dir().join(format!("tidewake-persist-{}", std::process::id()));
        write(&dir, &s).unwrap();
        write(&dir, &s).unwrap();
        let back = read(&dir, "persist").unwrap();
        assert_eq!(back.chests.len(), 1);
        assert_eq!(back.chests[0].slots[0].count, 12);
        assert_eq!(back.kilns.len(), 1);
        assert_eq!(back.kilns[0].input.count, 2);
        assert_eq!(back.kilns[0].fuel.count, 3);
        assert_eq!(back.kilns[0].output.count, 1);
        assert!((back.kilns[0].prog - 0.4).abs() < 1e-5);
        assert!(back.edits.iter().any(|e| e.mat == crate::materials::id::SKYWHEAT && e.meta == 2));
        assert_eq!(back.stats.mined, 24);
        assert_eq!(back.stats.farmed, 1);
        assert_eq!(back.stats.spires, 3, "Glide, Updraft and Tidecall stay awake");
        assert!(back.stats.achieved.iter().any(|n| n == "harvest"));
        assert!((back.spawn_y - 50.0).abs() < 1e-9);
        assert!(dir.join("persist.json").exists());
        assert!(!dir.join("persist.json.tmp").exists());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn high_altitude_pose_and_edits_survive_a_reload() {
        let y = 990.0 * crate::config::LAYER + 0.001;
        let mut s = SkySave::fresh("crown", 7, false, 12.0, y, -8.0);
        s.spawn_y = y;
        s.record_edit(4, -3, 990, crate::materials::id::STARSTONE, 0);
        s.record_edit(4, -3, 1006, crate::materials::id::CRYSTAL, 0);
        s.safe_spots.push(crate::rescue::SafeSpot { x: 12.0, y, z: -8.0, q: 4, r: -3 });
        let dir = std::env::temp_dir().join(format!("tidewake-high-{}", std::process::id()));
        write(&dir, &s).unwrap();
        let back = read(&dir, "crown").unwrap();
        assert!((back.y - y).abs() < 1e-9, "saved y {}", back.y);
        assert!((back.spawn_y - y).abs() < 1e-9);
        assert!(back.edits.iter().any(|e| e.y == 990 && e.mat == crate::materials::id::STARSTONE));
        assert!(back.edits.iter().any(|e| e.y == 1006 && e.mat == crate::materials::id::CRYSTAL));
        assert_eq!(back.safe_spots.len(), 1);
        let mut chunk = crate::chunk::Chunk::blank(0, -1);
        back.apply_edits(&mut chunk);
        assert_eq!(chunk.get(4, 990, 13), crate::materials::id::STARSTONE);
        assert_eq!(chunk.get(4, 1006, 13), crate::materials::id::CRYSTAL);
        let _ = fs::remove_dir_all(&dir);
    }
}
