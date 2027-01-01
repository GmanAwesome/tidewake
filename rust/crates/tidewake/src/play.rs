//! Inventory screens, tidecall, dusk spawns and the spire offering loop.
//! Numbers follow the Python session.

use tidewake_core::bag;
use tidewake_core::chunk::{self, SpireSite};
use tidewake_core::craft::{self, Ing};
use tidewake_core::hex::{self, cell_at, center};
use tidewake_core::lesson;
use tidewake_core::materials::id;
use tidewake_core::player::{raycast, Cells};
use tidewake_core::save::Slot;
use tidewake_core::tide;
use tidewake_ui::{Screen, UiRecipe, UiSlot};
use winit::keyboard::KeyCode;

use crate::game::{Game, Keys, Panel};
use crate::sfx::Cue;

const REGION: i64 = 88;
const GLIMMER: u16 = 263;
const AETHERITE: u16 = 260;

const ABILITIES: &[(&str, &str)] = &[
    ("Glide", "Hold Space while falling to glide on the wind."),
    ("Updraft", "Press Space in the air for a second jump."),
    ("Tidecall", "Press T to hurry the sky toward the next tide."),
];

impl Game {
    /// Seed a screen for `TIDEWAKE_SCREEN` shots. Not used in normal play.
    pub(crate) fn preview(&mut self, which: &str) {
        self.save.ensure_inv();
        self.save.hotbar[0] = Slot::stack(9, 12);
        self.save.hotbar[1] = Slot::stack(26, 8);
        self.save.hotbar[2] = Slot::stack(316, 4);
        self.save.hotbar[3] = Slot::fresh(274, 1);
        self.save.bag[0] = Slot::stack(266, 6);
        self.save.bag[1] = Slot::stack(256, 10);
        self.save.stats.achieved = vec!["first".into(), "craft".into()];
        self.save.stats.spires = 2;
        self.player.can_glide = true;
        self.player.can_updraft = true;
        match which {
            "bench" => {
                self.craft_n = 3;
                self.grid = vec![Slot::empty(); 9];
                self.grid[0] = Slot::stack(315, 1);
                self.grid[1] = Slot::stack(315, 1);
                self.grid[2] = Slot::stack(315, 1);
                self.screen = Screen::Backpack;
            }
            "kiln" => {
                self.save.kilns.push(tidewake_core::stations::Kiln::at(0, 0, 1));
                let kiln = &mut self.save.kilns[0];
                kiln.input = Slot::stack(1, 8);
                kiln.fuel = Slot::stack(257, 3);
                kiln.output = Slot::stack(tidewake_core::craft::smelt(1).unwrap_or(1), 2);
                kiln.burn = 20.0;
                kiln.burn_max = 64.0;
                kiln.prog = 0.45;
                self.panel = Some(Panel::Kiln(0));
                self.screen = Screen::Kiln;
            }
            "chest" => {
                self.save.chests.push(tidewake_core::stations::Chest::at(0, 0, 1));
                self.save.chests[0].slots[0] = Slot::stack(266, 12);
                self.save.chests[0].slots[1] = Slot::stack(263, 4);
                self.panel = Some(Panel::Chest(0));
                self.screen = Screen::Chest;
            }
            "path" => {
                self.path_sel = 2;
                self.screen = Screen::Path;
            }
            _ => {
                self.craft_n = 2;
                self.grid = vec![Slot::empty(); 4];
                self.grid[0] = Slot::stack(9, 1);
                self.screen = Screen::Backpack;
            }
        }
    }

    pub(crate) fn toast(&mut self, title: impl Into<String>, sub: impl Into<String>, seconds: f32) {
        self.toast_title = title.into();
        self.toast_sub = sub.into();
        self.toast_left = seconds;
    }

    pub(crate) fn advance_tide(&mut self, dt: f32) {
        let old = tide::phase_of(self.time);
        let speed = if self.tide_rush > 0.0 { 25.0 } else { 1.0 };
        self.time += dt * speed;
        if self.tide_rush > 0.0 {
            self.tide_rush = (self.tide_rush - dt).max(0.0);
            let new = tide::phase_of(self.time);
            if (old < 0.5 && new >= 0.5) || new < old {
                self.tide_rush = 0.0;
            }
        }
    }

    pub(crate) fn buy_gift(&mut self) {
        let Some(id) = self.glimmer.next_gift() else {
            self.toast("Every gift is yours", "This sky has nothing left to sell.", 2.5);
            return;
        };
        let Some(gift) = tidewake_core::glimmer::GIFTS.iter().find(|g| g.0 == id) else { return };
        let cost = gift.2 as u16;
        if self.save.count_item(263) < cost {
            self.toast("Not enough Glimmer", format!("{} costs {}.", gift.1, gift.2), 3.0);
            return;
        }
        self.glimmer.motes += gift.2;
        if self.glimmer.buy(id) {
            self.save.remove_item(263, cost);
            self.save.stats.gifts += 1;
            self.toast(gift.1, "A lasting gift for this sky.", 3.5);
            self.cue(Cue::Chime);
        }
    }

    pub(crate) fn call_tide(&mut self) {
        if self.save.stats.spires >= 3 {
            self.tide_rush = 30.0;
            self.toast("You call the tide", "The sky hurries toward the next tide.", 3.0);
            self.cue(Cue::Chime);
        } else {
            self.toast("Tidecall is not yours yet", "Wake three spires to learn it.", 2.5);
        }
    }

    pub(crate) fn open_craft(&mut self, n: u8) {
        if self.screen == Screen::Backpack && self.craft_n == n {
            self.close_container();
            return;
        }
        if self.craft_n != n {
            self.return_grid();
            self.craft_n = n;
            self.grid = vec![Slot::empty(); (n as usize) * (n as usize)];
            self.book_scroll = 0;
        }
        let need = (n as usize) * (n as usize);
        if self.grid.len() != need {
            self.grid.resize(need, Slot::empty());
        }
        self.menu_from = Screen::Play;
        self.screen = Screen::Backpack;
        self.wants_cursor = true;
    }

    pub(crate) fn open_kiln(&mut self, index: usize) {
        self.panel = Some(Panel::Kiln(index));
        self.menu_from = Screen::Play;
        self.screen = Screen::Kiln;
        self.wants_cursor = true;
    }

    pub(crate) fn open_chest(&mut self, index: usize) {
        self.panel = Some(Panel::Chest(index));
        self.menu_from = Screen::Play;
        self.screen = Screen::Chest;
        self.wants_cursor = true;
    }

    pub(crate) fn open_path(&mut self) {
        if self.screen == Screen::Path {
            self.close_container();
            return;
        }
        self.menu_from = if self.screen == Screen::Pause { Screen::Pause } else { Screen::Play };
        self.screen = Screen::Path;
        self.wants_cursor = true;
    }

    pub(crate) fn close_container(&mut self) {
        self.return_grid();
        if let Some(held) = self.cursor_item.take() {
            self.keep(held);
        }
        self.drag_from = None;
        self.panel = None;
        self.screen = if self.menu_from == Screen::Pause { Screen::Pause } else { Screen::Play };
    }

    pub(crate) fn container_open(&self) -> bool {
        matches!(self.screen, Screen::Backpack | Screen::Kiln | Screen::Chest | Screen::Path)
    }

    fn return_grid(&mut self) {
        for slot in std::mem::take(&mut self.grid) {
            if !slot.is_empty() {
                self.keep(slot);
            }
        }
        let n = (self.craft_n as usize) * (self.craft_n as usize);
        self.grid = vec![Slot::empty(); n.max(4)];
    }

    fn keep(&mut self, slot: Slot) {
        let left = self.save.give_stack(slot);
        if left > 0 {
            self.toss(Slot::carried(slot.id, left, slot.uses));
        }
    }

    pub(crate) fn toss(&mut self, slot: Slot) {
        if slot.is_empty() {
            return;
        }
        let (fx, fz) = (self.player.yaw.sin() as f64, -self.player.yaw.cos() as f64);
        self.drops.spawn_toss(
            slot,
            self.player.x + fx * 0.8,
            self.player.y + 1.3,
            self.player.z + fz * 0.8,
            fx * 5.0,
            2.0,
            fz * 5.0,
        );
    }

    pub(crate) fn drop_held(&mut self, all: bool) {
        let sel = self.save.selected;
        let Some(slot) = self.save.hotbar.get_mut(sel) else { return };
        if slot.is_empty() {
            return;
        }
        let n = if all { slot.count } else { 1.min(slot.count) };
        let thrown = Slot::carried(slot.id, n, slot.uses);
        slot.count -= n;
        if slot.count == 0 {
            *slot = Slot::empty();
        }
        self.toss(thrown);
    }

    pub(crate) fn tick_loose(&mut self, dt: f32) {
        let player = (self.player.x, self.player.y, self.player.z);
        let mut drops = std::mem::take(&mut self.drops);
        let mut save = std::mem::replace(
            &mut self.save,
            tidewake_core::save::SkySave::fresh("tmp", 0, false, 0.0, 0.0, 0.0),
        );
        let before: Vec<(u16, u16, u64)> = drops.items.iter().map(|d| (d.id, d.count, d.born)).collect();
        let report = drops.tick(self, dt, player, &mut save);
        self.drops = drops;
        self.save = save;
        if report.collected > 0 {
            for (id, n, born) in before {
                if !self.drops.items.iter().any(|d| d.born == born) {
                    self.note_pickup(id, n);
                }
            }
        }
        self.pickup_combo = (self.pickup_combo - dt).max(0.0);
        if report.collected > 0 {
            let pitch = report.last_pitch + self.pickup_combo * 0.12;
            self.pickup_combo = (self.pickup_combo + report.collected as f32 * 0.25).min(4.0);
            self.cue(Cue::Pop { pitch });
        }
        if report.backpack_full {
            self.toast("Backpack full", "", 1.8);
        }
    }

    pub(crate) fn on_book_scroll(&mut self, delta: i32) {
        let n = self.recipe_rows().len() as i32;
        let vis = tidewake_ui::book_page_rows(self.ui_in.fw, self.ui_in.fh);
        self.book_scroll = (self.book_scroll + delta).clamp(0, (n - vis).max(0));
    }

    /// A command line or a name field is eating keystrokes.
    pub(crate) fn text_focused(&self) -> bool {
        self.command.is_some() || self.screen == Screen::NewSky || self.modal == 1
    }

    /// Play hotkeys. Returns true when the key was used. Command text and name fields swallow these.
    pub(crate) fn handle_key(&mut self, code: KeyCode, down: bool) -> bool {
        if !down {
            return false;
        }
        let typing = self.command.is_some();
        match code {
            KeyCode::KeyR if self.screen == Screen::Play && !typing => {
                self.try_eat();
                true
            }
            KeyCode::KeyJ | KeyCode::Tab if !typing && matches!(self.screen, Screen::Play | Screen::Pause) => {
                self.menu_from = self.screen;
                self.journal_tab = 0;
                self.screen = Screen::Journal;
                self.wants_cursor = true;
                true
            }
            KeyCode::KeyP if !typing && matches!(self.screen, Screen::Play | Screen::Pause | Screen::Path) => {
                self.open_path();
                true
            }
            KeyCode::KeyQ if self.screen == Screen::Play && !typing => {
                self.drop_held(self.keys.fast);
                true
            }
            KeyCode::KeyT if self.screen == Screen::Play && !typing => {
                self.call_tide();
                true
            }
            KeyCode::KeyE if self.screen == Screen::Play && !typing => {
                self.open_craft(2);
                true
            }
            KeyCode::KeyE if !typing && self.container_open() => {
                self.close_container();
                true
            }
            KeyCode::KeyG if self.screen == Screen::Play && !typing => {
                self.buy_gift();
                true
            }
            KeyCode::Digit1 | KeyCode::Digit2 | KeyCode::Digit3 | KeyCode::Digit4 | KeyCode::Digit5 | KeyCode::Digit6
            | KeyCode::Digit7 | KeyCode::Digit8 | KeyCode::Digit9
                if !self.text_focused() =>
            {
                self.save.selected = match code {
                    KeyCode::Digit1 => 0,
                    KeyCode::Digit2 => 1,
                    KeyCode::Digit3 => 2,
                    KeyCode::Digit4 => 3,
                    KeyCode::Digit5 => 4,
                    KeyCode::Digit6 => 5,
                    KeyCode::Digit7 => 6,
                    KeyCode::Digit8 => 7,
                    _ => 8,
                };
                true
            }
            _ => false,
        }
    }

    /// Alt-tab and other focus losses must not leave walk or mine held down.
    pub(crate) fn on_focus_lost(&mut self) {
        self.grabbed = false;
        self.keys = Keys::idle();
        if self.screen == Screen::Play {
            self.screen = Screen::Pause;
            self.wants_cursor = true;
        }
    }

    pub(crate) fn pick_path(&mut self, i: usize) {
        self.path_sel = i.min(tidewake_core::path::NODES.len().saturating_sub(1));
    }

    pub(crate) fn drop_cursor(&mut self) {
        if let Some(held) = self.cursor_item.take() {
            self.toss(held);
        }
        self.drag_from = None;
    }

    pub(crate) fn press_slot(&mut self, kind: u8, index: u16, right: bool, shift: bool) {
        self.save.ensure_inv();
        if kind == 3 {
            self.take_craft(shift);
            self.drag_from = None;
            return;
        }
        if shift && !right {
            self.shift_slot(kind, index);
            self.drag_from = None;
            self.cue(Cue::Click);
            return;
        }
        self.click_slot(kind, index as usize, right);
        self.drag_from = if right { None } else { Some((kind, index)) };
        self.cue(Cue::Click);
    }

    pub(crate) fn release_slot(&mut self, kind: u8, index: u16) {
        let Some(from) = self.drag_from.take() else { return };
        if from != (kind, index) && self.cursor_item.is_some() {
            self.click_slot(kind, index as usize, false);
        }
    }

    fn click_slot(&mut self, kind: u8, index: usize, right: bool) {
        let cursor = self.cursor_item.take();
        self.cursor_item = match kind {
            0 => bag::click(&mut self.save.hotbar, index, cursor, right),
            1 => bag::click(&mut self.save.bag, index, cursor, right),
            2 => bag::click(&mut self.grid, index, cursor, right),
            4 => {
                if let Some(Panel::Chest(i)) = self.panel {
                    if let Some(chest) = self.save.chests.get_mut(i) {
                        bag::click(&mut chest.slots, index, cursor, right)
                    } else {
                        cursor
                    }
                } else {
                    cursor
                }
            }
            5 => {
                if let Some(Panel::Kiln(i)) = self.panel {
                    if let Some(kiln) = self.save.kilns.get_mut(i) {
                        let mut slots = [kiln.input, kiln.fuel, kiln.output];
                        let took_out = index == 2 && cursor.is_none() && slots[2].count > 0;
                        let next = bag::click(&mut slots, index, cursor, right);
                        kiln.input = slots[0];
                        kiln.fuel = slots[1];
                        kiln.output = slots[2];
                        if took_out {
                            self.note_smelt_taken();
                        }
                        next
                    } else {
                        cursor
                    }
                } else {
                    cursor
                }
            }
            _ => cursor,
        };
    }

    fn shift_slot(&mut self, kind: u8, index: u16) {
        let i = index as usize;
        match (kind, self.screen) {
            (0 | 1, Screen::Chest) => self.shift_player_to_chest(kind == 0, i),
            (0 | 1, Screen::Kiln) => self.shift_player_to_kiln(kind == 0, i),
            (0, _) => bag::shift_backpack(&mut self.save.hotbar, &mut self.save.bag, true, i),
            (1, _) => bag::shift_backpack(&mut self.save.hotbar, &mut self.save.bag, false, i),
            (2, _) => {
                bag::shift_into(&mut self.grid, i, &mut self.save.hotbar);
                if self.grid.get(i).is_some_and(|s| !s.is_empty()) {
                    bag::shift_into(&mut self.grid, i, &mut self.save.bag);
                }
            }
            (4, _) => {
                let Some(Panel::Chest(ci)) = self.panel else { return };
                let Some(slot) = self.save.chests.get(ci).and_then(|c| c.slots.get(i)).copied() else { return };
                if slot.is_empty() {
                    return;
                }
                let left = self.save.give_stack(slot);
                if let Some(chest) = self.save.chests.get_mut(ci) {
                    if left == 0 {
                        chest.slots[i] = Slot::empty();
                    } else {
                        chest.slots[i].count = left;
                    }
                }
            }
            (5, _) => self.shift_kiln(i),
            _ => {}
        }
    }

    pub(crate) fn shift_kiln(&mut self, index: usize) {
        let Some(Panel::Kiln(ki)) = self.panel else { return };
        let slot = {
            let Some(kiln) = self.save.kilns.get(ki) else { return };
            match index {
                0 => kiln.input,
                1 => kiln.fuel,
                _ => kiln.output,
            }
        };
        if slot.is_empty() {
            return;
        }
        let remain = self.save.give_stack(slot);
        if index >= 2 && remain == 0 {
            self.note_smelt_taken();
        }
        if let Some(kiln) = self.save.kilns.get_mut(ki) {
            let dest = match index {
                0 => &mut kiln.input,
                1 => &mut kiln.fuel,
                _ => &mut kiln.output,
            };
            if remain == 0 {
                *dest = Slot::empty();
            } else {
                dest.count = remain;
            }
        }
    }

    pub(crate) fn take_craft(&mut self, shift: bool) {
        let n = self.craft_n as usize;
        let Some((id, count)) = bag::craft_match(&self.grid, n) else { return };
        if shift {
            let mut made = 0;
            while bag::craft_match(&self.grid, n) == Some((id, count)) && made < 64 {
                bag::craft_take(&mut self.grid);
                let left = self.save.give(id, count);
                if left > 0 {
                    self.toss(Slot::fresh(id, left));
                    break;
                }
                made += 1;
                self.save.stats.crafted += 1;
                self.note_craft(id);
            }
        } else if let Some(next) = bag::take_output(self.cursor_item.take(), id, count) {
            self.cursor_item = next;
            bag::craft_take(&mut self.grid);
            self.save.stats.crafted += 1;
            self.note_craft(id);
        }
        self.cue(Cue::Craft);
    }

    pub(crate) fn fill_from_recipe(&mut self, index: u16) {
        let Some(rec) = craft::recipes().get(index as usize) else { return };
        let n = self.craft_n as usize;
        if craft::recipe_size(&rec.rows) > n {
            return;
        }
        self.save.ensure_inv();
        let mut inv = self.save.hotbar.clone();
        inv.extend_from_slice(&self.save.bag);
        let mut have = inv.clone();
        have.extend(self.grid.iter().copied());
        if !bag::can_make(&have, &rec.rows) {
            let need = needs_line(&rec.rows);
            self.toast("Missing ingredients", need, 2.5);
            return;
        }
        if self.grid.len() != n * n {
            self.grid.resize(n * n, Slot::empty());
        }
        bag::fill_recipe(&mut inv, &mut self.grid, n, &rec.rows);
        self.save.hotbar = inv.iter().take(9).copied().collect();
        self.save.bag = inv.iter().skip(9).take(27).copied().collect();
        self.save.ensure_inv();
        self.cue(Cue::Click);
    }

    pub(crate) fn recipe_rows(&self) -> Vec<UiRecipe> {
        let n = self.craft_n.max(2) as usize;
        let mut have = self.save.hotbar.clone();
        have.extend_from_slice(&self.save.bag);
        have.extend(self.grid.iter().copied());
        let mut out = Vec::new();
        let mut seen = std::collections::HashSet::new();
        for (i, rec) in craft::recipes().iter().enumerate() {
            if craft::recipe_size(&rec.rows) > n {
                continue;
            }
            let key = (rec.result, rec.count, format_rows(&rec.rows));
            if !seen.insert(key) {
                continue;
            }
            let ready = bag::can_make(&have, &rec.rows);
            let title = if rec.count > 1 {
                format!("{} x{}", craft::name_of(rec.result), rec.count)
            } else {
                craft::name_of(rec.result)
            };
            out.push(UiRecipe {
                index: i as u16,
                result: rec.result,
                count: rec.count,
                title,
                needs: needs_line(&rec.rows),
                ready,
            });
        }
        out.sort_by_key(|r| !r.ready);
        out
    }

    pub(crate) fn tick_gloom(&mut self, dt: f32) {
        let dusk = tide::atmosphere(self.time).dusk;
        self.mobs.world_seed = self.save.seed as u64;
        self.despawn_mobs();
        if !self.prefs.creatures {
            return;
        }
        self.mob_spawn_t -= dt;
        if self.mob_spawn_t > 0.0 {
            return;
        }
        self.mob_spawn_t = 1.0;
        if self.tutorial {
            self.replenish_tutorial();
            return;
        }
        if self.mobs.ground_passive_count() < tidewake_core::mobs::GROUND_CAP {
            self.try_spawn_ground(false);
        }
        self.try_spawn_flyers(dusk);
        if dusk > 0.55 && self.prefs.dusk_critters {
            let hostile = self.mobs.iter().filter(|m| m.hostile && m.alive && m.hp > 0.0).count();
            if hostile < 6 {
                self.try_spawn_hostile();
            }
        }
    }

    pub(crate) fn replenish_tutorial(&mut self) {
        self.mobs.world_seed = self.save.seed as u64;
        if self.cast_cool.len() < lesson::cast().len() + 1 {
            self.cast_cool.resize(lesson::cast().len() + 1, 0.0);
            self.cast_live.resize(lesson::cast().len() + 1, false);
            self.cast_dead.resize(lesson::cast().len() + 1, false);
        }
        let have: std::collections::HashSet<usize> = self.mobs.iter().filter_map(|m| m.tut_id).collect();
        for i in 0..lesson::cast().len() {
            let live = have.contains(&i);
            if self.cast_live.get(i).copied().unwrap_or(false) && !live {
                let wait = 45.0 + (i as f32 * 3.0) % 16.0;
                if let Some(slot) = self.cast_cool.get_mut(i) {
                    *slot = wait;
                }
                if let Some(dead) = self.cast_dead.get_mut(i) {
                    *dead = true;
                }
            }
            if let Some(flag) = self.cast_live.get_mut(i) {
                *flag = live;
            }
        }
        for (i, (kind, q, r, hover, tether)) in lesson::cast().into_iter().enumerate() {
            if have.contains(&i) {
                continue;
            }
            if self.cast_cool.get(i).copied().unwrap_or(0.0) > 0.0 {
                continue;
            }
            let (x, z) = center(q, r);
            if (x - self.player.x).hypot(z - self.player.z) > 120.0 {
                continue;
            }
            if self.cast_dead.get(i).copied().unwrap_or(false) && self.lesson_in_view(x, z) {
                continue;
            }
            let (mx, my, mz) = if hover > 0.0 {
                (x, (lesson::SURFACE as f64 + 1.0 + hover) * tidewake_core::config::LAYER, z)
            } else {
                let Some((sx, sy, sz, _)) = tidewake_core::mobs::spawn_spot(self, x, z) else { continue };
                (sx, sy, sz)
            };
            let mut mob = tidewake_core::mobs::Mob::new(kind, mx, my, mz, 0.2);
            mob.tether = Some(tether);
            mob.home = (mx, my, mz);
            mob.cruise_y = my;
            mob.tut_id = Some(i);
            self.mobs.push(mob);
            if let Some(flag) = self.cast_live.get_mut(i) {
                *flag = true;
            }
        }
    }

    fn unit(&mut self) -> f32 {
        self.spawn_salt = self.spawn_salt.wrapping_mul(1664525).wrapping_add(1013904223);
        (self.spawn_salt >> 8) as f32 / 16_777_216.0
    }

    fn try_spawn_hostile(&mut self) {
        self.try_spawn_ground(true);
    }

    pub(crate) fn try_spawn_ground(&mut self, hostile: bool) {
        if self.mobs.len() >= tidewake_core::mobs::GLOBAL_CAP {
            return;
        }
        for _ in 0..6 {
            let ang = self.unit() as f64 * std::f64::consts::TAU;
            let dist = if hostile { 14.0 + self.unit() as f64 * 14.0 } else { 18.0 + self.unit() as f64 * 22.0 };
            let x = self.player.x + ang.cos() * dist;
            let z = self.player.z + ang.sin() * dist;
            let Some((sx, sy, sz, ground)) = tidewake_core::mobs::spawn_spot(self, x, z) else { continue };
            let (q, r) = cell_at(sx, sz);
            let realm = self.realm_at(q, r);
            let kind = if hostile {
                if self.unit() < 0.15 { "brute" } else { "gloomling" }
            } else {
                if !tidewake_core::mobs::ground_material_ok(ground) {
                    continue;
                }
                let opts: Vec<&'static str> = ["woolhop", "pebblebeak", "mossback", "mossturtle", "crystalbeetle", "islekit"]
                    .into_iter()
                    .filter(|k| tidewake_core::mobs::passive_realms(k).contains(&realm))
                    .collect();
                if opts.is_empty() {
                    continue;
                }
                opts[(self.unit() * opts.len() as f32) as usize % opts.len()]
            };
            if hostile {
                let ly = (sy / tidewake_core::config::LAYER).floor() as i32;
                let bright = std::iter::once((0i64, 0i64)).chain(hex::DIRS.into_iter().map(|(dq, dr)| (dq as i64, dr as i64))).any(|(dq, dr)| {
                    (0..2).any(|dy| {
                        let m = self.get(q + dq, r + dr, ly + dy);
                        m == id::GLOWSTICK || m == id::LANTERN || m == id::LUMEN_LAMP
                    })
                });
                if bright {
                    continue;
                }
            }
            let n = if hostile { 1 } else { 1 + (self.unit() * 3.0) as i32 }.clamp(1, 3);
            for _ in 0..n {
                if self.mobs.len() >= tidewake_core::mobs::GLOBAL_CAP {
                    return;
                }
                let jx = sx + (self.unit() as f64 - 0.5) * 0.8;
                let jz = sz + (self.unit() as f64 - 0.5) * 0.8;
                let mut mob = tidewake_core::mobs::Mob::new(kind, jx, sy, jz, ang as f32);
                mob.on_ground = true;
                self.mobs.push(mob);
            }
            return;
        }
    }

    fn try_spawn_flyers(&mut self, dusk: f32) {
        if self.mobs.len() >= tidewake_core::mobs::GLOBAL_CAP {
            return;
        }
        let whales = self.mobs.iter().filter(|m| m.kind == "skywhale" && m.alive && m.hp > 0.0).count();
        let fairies = self.mobs.iter().filter(|m| m.kind == "fairy" && m.alive && m.hp > 0.0).count();
        let jellies = self.mobs.iter().filter(|m| m.kind == "skyjelly" && m.alive && m.hp > 0.0).count();
        let rays = self.mobs.iter().filter(|m| m.kind == "cloudray" && m.alive && m.hp > 0.0).count();
        if whales < 2 {
            self.spawn_flyer("skywhale", 32.0, 70.0, 10.0, 20.0);
        }
        if jellies < 3 {
            self.spawn_flyer("skyjelly", 16.0, 42.0, 3.0, 9.0);
        }
        if rays < 3 {
            self.spawn_flyer("cloudray", 22.0, 55.0, 6.0, 14.0);
        }
        let want_fairies = if dusk > 0.3 { 6 } else { 3 };
        if fairies < want_fairies {
            self.spawn_fairy();
        }
    }

    fn spawn_flyer(&mut self, kind: &'static str, d0: f64, d1: f64, h0: f64, h1: f64) {
        if self.mobs.len() >= tidewake_core::mobs::GLOBAL_CAP {
            return;
        }
        for _ in 0..4 {
            let ang = self.unit() as f64 * std::f64::consts::TAU;
            let dist = d0 + self.unit() as f64 * (d1 - d0);
            let x = self.player.x + ang.cos() * dist;
            let z = self.player.z + ang.sin() * dist;
            let (q, r) = cell_at(x, z);
            if !self.column_loaded(q, r) {
                continue;
            }
            let top = tidewake_core::mobs::column_top(self, q, r);
            let base = if let Some(t) = top {
                (t as f64 + 1.0) * tidewake_core::config::LAYER
            } else {
                self.player.y.max(tidewake_core::config::CLOUD_SEA as f64 * tidewake_core::config::LAYER + 8.0)
            };
            let y = base + h0 + self.unit() as f64 * (h1 - h0);
            let mut mob = tidewake_core::mobs::Mob::new(kind, x, y, z, ang as f32);
            mob.on_ground = false;
            mob.cruise_y = y;
            self.mobs.push(mob);
            return;
        }
    }

    fn spawn_fairy(&mut self) {
        if self.mobs.len() >= tidewake_core::mobs::GLOBAL_CAP {
            return;
        }
        for _ in 0..8 {
            let ang = self.unit() as f64 * std::f64::consts::TAU;
            let dist = 8.0 + self.unit() as f64 * 18.0;
            let x = self.player.x + ang.cos() * dist;
            let z = self.player.z + ang.sin() * dist;
            let (q, r) = cell_at(x, z);
            if !self.column_loaded(q, r) {
                continue;
            }
            let Some(top) = tidewake_core::mobs::column_top(self, q, r) else { continue };
            let above = self.get(q, r, top + 1);
            let ground = self.get(q, r, top);
            if !tidewake_core::mobs::flower_block(above) && !matches!(ground, id::TURF | id::LOAM | id::MOSSROCK) {
                continue;
            }
            let (cx, cz) = center(q, r);
            let y = (top as f64 + 1.0) * tidewake_core::config::LAYER + 0.4;
            let mut mob = tidewake_core::mobs::Mob::new(
                "fairy",
                cx + (self.unit() as f64 - 0.5) * 0.6,
                y,
                cz + (self.unit() as f64 - 0.5) * 0.6,
                ang as f32,
            );
            mob.on_ground = false;
            self.mobs.push(mob);
            return;
        }
    }

    fn realm_at(&self, q: i64, r: i64) -> u8 {
        let (cq, cr) = tidewake_core::hex::chunk_of(q, r);
        let lq = q.rem_euclid(tidewake_core::config::CHUNK as i64) as i32;
        let lr = r.rem_euclid(tidewake_core::config::CHUNK as i64) as i32;
        self.chunks.get(&(cq, cr)).map(|s| {
            let i = (lr * tidewake_core::config::CHUNK + lq) as usize;
            s.cpu.realm.get(i).copied().unwrap_or(0)
        }).unwrap_or(0)
    }

    pub(crate) fn refresh_look(&mut self) {
        self.look_hint.clear();
        let ((ex, ey, ez), (dx, dy, dz)) = self.aim();
        if let tidewake_core::combat::AimHit::Mob { id, .. } =
            tidewake_core::combat::select_aim(self, &self.mobs, ex, ey, ez, dx, dy, dz, self.reach())
        {
            if let Some(mob) = self.mobs.iter().find(|m| m.id == id) {
                let mut name = mob.kind.to_string();
                if let Some(first) = name.get_mut(0..1) {
                    first.make_ascii_uppercase();
                }
                self.look_hint = format!("{name}  {:.0}/{:.0}", mob.hp.max(0.0), mob.max_hp);
            }
            return;
        }
        let (hit, _) = raycast(self, ex, ey, ez, dx, dy, dz, self.reach(), true);
        let Some((q, r, y)) = hit else { return };
        if self.get(q, r, y) != id::DORMANT_SPIRE {
            return;
        }
        let Some(sp) = self.spire_here(q, r) else { return };
        let missing = self.missing_offerings(&sp);
        if missing.is_empty() {
            self.look_hint = "The offering is complete.".into();
        } else {
            let names: Vec<String> = missing.into_iter().map(|m| craft::name_of(m as u16)).collect();
            self.look_hint = format!("It longs for: {}  (place them around its base)", names.join(", "));
        }
    }

    pub(crate) fn offer_spire(&mut self, q: i64, r: i64, y: i32) {
        let (rq, rr) = (q.div_euclid(REGION), r.div_euclid(REGION));
        for ar in rq - 1..=rq + 1 {
            for br in rr - 1..=rr + 1 {
                let Some(sp) = chunk::spire_at(&self.gen, ar, br) else { continue };
                if hex::hex_distance(q, r, sp.q, sp.r) != 1 || y != sp.top + 1 {
                    continue;
                }
                if self.get(sp.q, sp.r, sp.top + 1) == id::AWAKE_SPIRE {
                    continue;
                }
                let missing = self.missing_offerings(&sp);
                if missing.is_empty() {
                    self.awaken(&sp);
                } else {
                    let names: Vec<String> = missing.into_iter().map(|m| craft::name_of(m as u16)).collect();
                    self.toast("The spire stirs...", format!("It still longs for {}", names.join(", ")), 3.5);
                    self.cue(Cue::Chime);
                }
            }
        }
    }

    fn missing_offerings(&self, sp: &SpireSite) -> Vec<u8> {
        let mut have = Vec::new();
        for (dq, dr) in hex::DIRS {
            let m = self.get(sp.q + dq as i64, sp.r + dr as i64, sp.top + 1);
            if m > 0 {
                have.push(m);
            }
        }
        sp.wants.iter().take(sp.want_count as usize).copied().filter(|w| !have.contains(w)).collect()
    }

    fn awaken(&mut self, sp: &SpireSite) {
        let mut y = sp.top + 1;
        for _ in 0..sp.height {
            if self.get(sp.q, sp.r, y) == id::DORMANT_SPIRE {
                self.set_cell(sp.q, sp.r, y, id::AWAKE_SPIRE, 0);
            }
            y += 1;
        }
        self.save.stats.spires += 1;
        let _ = self.save.give(GLIMMER, 6);
        let _ = self.save.give(AETHERITE, 1);
        self.player.can_glide = self.save.stats.spires >= 1;
        self.player.can_updraft = self.save.stats.spires >= 2;
        self.cue(Cue::Chime);
        let n = self.save.stats.spires as usize;
        if n > 0 && n <= ABILITIES.len() {
            let (name, how) = ABILITIES[n - 1];
            self.toast(format!("A spire awakens! You learned {name}"), format!("{how} It also left you Aetherite and Glimmer."), 7.0);
        } else {
            self.toast("A spire awakens!", format!("{n} spires sing in this sky now."), 6.0);
        }
    }

    fn spire_here(&self, q: i64, r: i64) -> Option<SpireSite> {
        let (rq, rr) = (q.div_euclid(REGION), r.div_euclid(REGION));
        for ar in rq - 1..=rq + 1 {
            for br in rr - 1..=rr + 1 {
                if let Some(sp) = chunk::spire_at(&self.gen, ar, br) {
                    if sp.q == q && sp.r == r {
                        return Some(sp);
                    }
                }
            }
        }
        None
    }

    pub(crate) fn view_slot(slot: &Slot) -> UiSlot {
        if slot.is_empty() {
            UiSlot::empty()
        } else {
            let max_uses = craft::fresh_uses(slot.id) as i32;
            UiSlot {
                id: slot.id,
                label: craft::name_of(slot.id),
                count: slot.count as i32,
                uses: if max_uses > 0 { slot.uses as i32 } else { 0 },
                max_uses,
            }
        }
    }

    /// Shift-click from the backpack into the open chest, matching `ChestScreen.other`.
    pub(crate) fn shift_player_to_chest(&mut self, from_hotbar: bool, index: usize) {
        let Some(Panel::Chest(ci)) = self.panel else { return };
        let slot = if from_hotbar {
            self.save.hotbar.get(index).copied()
        } else {
            self.save.bag.get(index).copied()
        };
        let Some(slot) = slot.filter(|s| !s.is_empty()) else { return };
        let Some(chest) = self.save.chests.get_mut(ci) else { return };
        let left = bag::add_into(&mut chest.slots, slot.id, slot.count, slot.uses);
        self.note_store();
        let src = if from_hotbar { &mut self.save.hotbar } else { &mut self.save.bag };
        if let Some(cell) = src.get_mut(index) {
            if left == 0 {
                *cell = Slot::empty();
            } else {
                cell.count = left;
            }
        }
    }

    /// Kiln shift from the backpack: fuel that is not itself smeltable goes in the fuel slot.
    pub(crate) fn shift_player_to_kiln(&mut self, from_hotbar: bool, index: usize) {
        let Some(Panel::Kiln(ki)) = self.panel else { return };
        let slot = if from_hotbar {
            self.save.hotbar.get(index).copied()
        } else {
            self.save.bag.get(index).copied()
        };
        let Some(mut slot) = slot.filter(|s| !s.is_empty()) else { return };
        let dest_fuel = craft::fuel_of(slot.id).is_some() && craft::smelt(slot.id).is_none();
        let Some(kiln) = self.save.kilns.get_mut(ki) else { return };
        let dest = if dest_fuel { &mut kiln.fuel } else { &mut kiln.input };
        if dest.is_empty() {
            *dest = slot;
            slot = Slot::empty();
        } else if dest.id == slot.id && !craft::is_tool(slot.id) {
            let room = craft::stack_of(slot.id).saturating_sub(dest.count);
            let n = room.min(slot.count);
            dest.count += n;
            slot.count -= n;
            if slot.count == 0 {
                slot = Slot::empty();
            }
        }
        let src = if from_hotbar { &mut self.save.hotbar } else { &mut self.save.bag };
        if let Some(cell) = src.get_mut(index) {
            *cell = slot;
        }
    }

    /// F4. Matches Python `session.set_dev`: on starts flight and lists the controls.
    pub(crate) fn set_dev(&mut self, on: bool) {
        self.dev = on;
        if on {
            self.player.drifting = true;
            self.player.vy = 0.0;
            self.save.health = 20.0;
            self.save.food = 20.0;
            self.toast(
                "Dev mode on",
                "F fly · N noclip · [ ] speed · F5 camera · F7 admin panel · instant break, endless items",
                4.0,
            );
        } else {
            self.player.drifting = self.save.dreamer;
            self.player.noclip = false;
            if self.screen == Screen::Admin {
                self.close_admin();
            }
            self.toast("Dev mode off", "Back to wandering: mining takes time and things cost items.", 4.0);
        }
    }

    pub(crate) fn toggle_fly(&mut self) {
        if !self.dev {
            return;
        }
        self.player.drifting = !self.player.drifting;
        self.player.vy = 0.0;
        self.toast(
            if self.player.drifting { "Flying" } else { "Walking" },
            if self.player.drifting { "Space up, Ctrl / C down, Shift faster" } else { "" },
            1.5,
        );
    }

    pub(crate) fn toggle_noclip(&mut self) {
        if !self.dev {
            return;
        }
        self.player.noclip = !self.player.noclip;
        if self.player.noclip {
            self.player.drifting = true;
            self.player.vy = 0.0;
        }
        self.toast(
            if self.player.noclip { "Noclip on" } else { "Noclip off" },
            if self.player.noclip { "Fly through anything." } else { "" },
            2.0,
        );
    }

    /// `[` / `]` : multiply fly speed by 0.8 or 1.25, clamped to 2..=120, matching 1.4.6.
    pub(crate) fn nudge_fly_speed(&mut self, faster: bool) {
        if !self.dev {
            return;
        }
        let next = self.player.fly_speed * if faster { 1.25 } else { 0.8 };
        self.player.fly_speed = next.clamp(2.0, 120.0);
        self.toast(format!("Flying speed {:.0}", self.player.fly_speed), "", 1.2);
    }

    pub(crate) fn set_fly_speed(&mut self, speed: Option<f64>) {
        let speed = speed.unwrap_or(tidewake_core::config::DRIFT_SPEED);
        self.player.fly_speed = speed.clamp(2.0, 120.0);
        self.toast(format!("Flying speed {:.0}", self.player.fly_speed), "", 2.0);
    }

    pub(crate) fn toggle_admin(&mut self) {
        if self.screen == Screen::Admin {
            self.close_admin();
            return;
        }
        if self.screen != Screen::Play {
            return;
        }
        if !self.dev {
            self.toast("Dev mode is off", "Press F4 to turn it on, then F7 for the admin panel.", 3.0);
            return;
        }
        self.menu_from = Screen::Play;
        self.screen = Screen::Admin;
        self.wants_cursor = true;
        self.admin_scroll = 0;
    }

    pub(crate) fn close_admin(&mut self) {
        if self.screen == Screen::Admin {
            self.screen = Screen::Play;
        }
    }

    pub(crate) fn admin_cmd(&mut self, cmd: &str) {
        if !self.dev && cmd != "dev" {
            self.set_dev(true);
        }
        match cmd {
            "dev" => self.set_dev(!self.dev),
            "fly" => self.toggle_fly(),
            "noclip" => self.toggle_noclip(),
            "speed-" => {
                let next = (self.player.fly_speed - 5.0).max(2.0);
                self.set_fly_speed(Some(next));
            }
            "speed+" => {
                let next = (self.player.fly_speed + 5.0).min(120.0);
                self.set_fly_speed(Some(next));
            }
            "speed" => self.set_fly_speed(None),
            "tide-light" => self.apply_tide_cmd("light"),
            "tide-dusk" => self.apply_tide_cmd("dusk"),
            "heal" => {
                self.save.health = 20.0;
                self.save.food = 20.0;
                self.toast("Healed", "Food is full too.", 1.5);
            }
            "tp-spire" => self.teleport_spire(),
            "tp-spawn" => self.teleport_spawn(),
            "weather" => {
                self.raining = !self.raining;
                self.toast(if self.raining { "Weather: rain" } else { "Weather: clear" }, "", 2.0);
            }
            "killmobs" => self.clear_creatures(),
            "mobs" => self.toggle_gloomlings(),
            "spawn-woolhop" => self.spawn_creature("woolhop"),
            "spawn-pebblebeak" => self.spawn_creature("pebblebeak"),
            "spawn-mossback" => self.spawn_creature("mossback"),
            "spawn-gloomling" => self.spawn_creature("gloomling"),
            "pos" => {
                if self.pos1.is_none() || self.pos2.is_some() {
                    self.mark_pos(true);
                } else {
                    self.mark_pos(false);
                }
            }
            "undo" => self.undo_fill(),
            "clearinv" => self.empty_backpack(),
            _ => {}
        }
    }

    pub(crate) fn admin_give(&mut self, id: u16) {
        if !self.dev {
            self.set_dev(true);
        }
        let n = tidewake_core::craft::stack_of(id);
        let _ = self.save.give(id, n);
        self.toast(format!("Gave {n} {}", tidewake_core::craft::name_of(id)), "", 1.5);
    }

    /// Whisper commands. Admin verbs need F4, matching 1.4.6.
    pub(crate) fn run_whisper(&mut self) {
        let line = self.command.take().unwrap_or_default();
        let mut parts = line.split_whitespace();
        let Some(cmd) = parts.next().map(|s| s.to_ascii_lowercase()) else { return };
        let args: Vec<&str> = parts.collect();
        let open = matches!(cmd.as_str(), "help" | "seed" | "locate" | "dev");
        if !open && !self.dev {
            self.toast("That is an admin command", "Press F4 to turn on dev mode first.", 3.5);
            return;
        }
        match cmd.as_str() {
            "help" => self.toggle_admin_force(),
            "dev" => {
                let on = args.first().map(|a| matches!(*a, "on" | "1" | "true")).unwrap_or(!self.dev);
                self.set_dev(on);
            }
            "fly" => self.toggle_fly(),
            "noclip" => self.toggle_noclip(),
            "speed" => {
                let parsed = args.first().and_then(|s| s.parse::<f64>().ok());
                if args.first().is_some() && parsed.is_none() {
                    self.toast("Those words did not make sense", "Use /speed 20, or /speed to reset.", 3.0);
                } else {
                    self.set_fly_speed(parsed);
                }
            }
            "tide" | "time" => self.apply_tide_cmd(args.first().copied().unwrap_or("light")),
            "weather" => {
                let arg = args.first().copied().unwrap_or("");
                self.raining = arg.starts_with('r');
                self.toast(if self.raining { "Weather: rain" } else { "Weather: clear" }, "", 2.0);
            }
            "killmobs" | "kill" | "butcher" => self.clear_creatures(),
            "mobs" => {
                let on = args.first().map(|a| matches!(*a, "on" | "1" | "true")).unwrap_or(!self.prefs.dusk_critters);
                if on != self.prefs.dusk_critters {
                    self.toggle_gloomlings();
                }
            }
            "spawn" => {
                if let Some(kind) = args.first() {
                    self.spawn_creature(kind);
                } else {
                    self.toast("Use /spawn woolhop", "woolhop, pebblebeak, mossback, gloomling", 3.0);
                }
            }
            "pos1" => self.mark_pos(true),
            "pos2" => self.mark_pos(false),
            "undo" => self.undo_fill(),
            "clearinv" => self.empty_backpack(),
            "fill" => self.fill_marked(args.first().copied()),
            "clear" => self.fill_marked(Some("air")),
            "give" => self.give_named(&args),
            "heal" => {
                self.save.health = 20.0;
                self.toast("Healed", "", 1.5);
            }
            "feed" => {
                self.save.food = 20.0;
                self.toast("Fed", "", 1.5);
            }
            "tp" | "teleport" => self.teleport_cmd(&args),
            "dreamer" => {
                self.save.dreamer = !self.save.dreamer;
                self.player.drifting = self.save.dreamer;
                self.player.can_glide = true;
                self.player.can_updraft = true;
            }
            "seed" => self.toast(format!("Seed: {}", self.gen.seed), "", 4.0),
            _ => self.toast(format!("Unknown command: {cmd}"), "Type /help or press F7 for the admin panel.", 4.0),
        }
    }

    fn toggle_admin_force(&mut self) {
        if !self.dev {
            self.set_dev(true);
        }
        if self.screen != Screen::Admin {
            self.menu_from = Screen::Play;
            self.screen = Screen::Admin;
            self.wants_cursor = true;
        }
    }

    fn apply_tide_cmd(&mut self, arg: &str) {
        let a = arg.to_ascii_lowercase();
        let phase = if matches!(a.as_str(), "dusk" | "night" | "d" | "n") {
            0.5
        } else if matches!(a.as_str(), "light" | "day" | "l" | "morning") {
            0.0
        } else if let Ok(v) = a.parse::<f32>() {
            v.rem_euclid(1.0)
        } else {
            0.0
        };
        let cycle = (self.time / 720.0).floor();
        self.time = (cycle + phase) * 720.0;
        self.toast("The tide turns", tide::name(phase), 2.0);
    }

    fn give_named(&mut self, args: &[&str]) {
        if args.is_empty() {
            self.toast("No such item", "Try /give stone pick, /give planks 64, /give glimmer 10", 3.0);
            return;
        }
        let mut count = 1u16;
        let mut name_parts = args;
        if let Some(last) = args.last() {
            if last.chars().all(|c| c.is_ascii_digit()) {
                count = last.parse().unwrap_or(1);
                name_parts = &args[..args.len() - 1];
            }
        }
        let name = name_parts.join(" ").replace('_', " ");
        for id in 1..400u16 {
            if tidewake_core::craft::name_of(id).eq_ignore_ascii_case(&name) {
                let _ = self.save.give(id, count.max(1));
                self.toast(format!("Gave {count} {}", tidewake_core::craft::name_of(id)), "", 2.0);
                return;
            }
        }
        self.toast("No such item", "Try /give stone pick, /give planks 64, /give glimmer 10", 3.0);
    }

    fn teleport_cmd(&mut self, args: &[&str]) {
        match args.first().copied() {
            Some("spawn") => self.teleport_spawn(),
            Some("spire") => self.teleport_spire(),
            Some(x) => {
                let Ok(x) = x.replace(',', "").parse::<f64>() else {
                    self.toast("Those words did not make sense", "Use /tp spawn, /tp spire, or /tp x z.", 3.0);
                    return;
                };
                if args.len() >= 3 {
                    let (Ok(y), Ok(z)) = (args[1].replace(',', "").parse::<f64>(), args[2].replace(',', "").parse::<f64>()) else {
                        self.toast("Those words did not make sense", "Use /tp x y z.", 3.0);
                        return;
                    };
                    self.place_feet(x, y, z);
                    self.toast(format!("Moved to {x:.0}, {y:.0}, {z:.0}"), "", 3.0);
                    return;
                }
                let Some(z) = args.get(1).and_then(|s| s.replace(',', "").parse::<f64>().ok()) else {
                    self.toast("Those words did not make sense", "Use /tp x z.", 3.0);
                    return;
                };
                let (q, r) = cell_at(x, z);
                let col = self.gen.sample(q, r);
                let y = (col.top as f64 + 2.0) * tidewake_core::config::LAYER;
                self.place_feet(x, y, z);
                self.toast(format!("Moved to {x:.0}, {z:.0}"), "", 3.0);
            }
            None => self.toast("Use /tp spawn, /tp spire, or /tp x z", "", 3.0),
        }
    }

    fn teleport_spawn(&mut self) {
        self.place_feet(self.spawn.0, self.spawn.1, self.spawn.2);
        self.toast("Back to your waking spot", "", 2.0);
    }

    fn teleport_spire(&mut self) {
        const REGION: i64 = 88;
        let (pq, pr) = cell_at(self.player.x, self.player.z);
        let reach = 320_i64;
        let mut best: Option<(f64, i64, i64, i32)> = None;
        let rq0 = (pq - reach).div_euclid(REGION);
        let rq1 = (pq + reach).div_euclid(REGION);
        let rr0 = (pr - reach).div_euclid(REGION);
        let rr1 = (pr + reach).div_euclid(REGION);
        for rq in rq0..=rq1 {
            for rr in rr0..=rr1 {
                let Some(sp) = tidewake_core::chunk::spire_at(&self.gen, rq, rr) else { continue };
                if self.get(sp.q, sp.r, sp.top + 1) == tidewake_core::materials::id::AWAKE_SPIRE {
                    continue;
                }
                let (x, z) = center(sp.q, sp.r);
                let d = (x - self.player.x).hypot(z - self.player.z);
                if best.map(|b| d < b.0).unwrap_or(true) {
                    best = Some((d, sp.q, sp.r, sp.top));
                }
            }
        }
        if let Some((_, q, r, top)) = best {
            let (x, z) = center(q + 5, r + 2);
            self.place_feet(x, (top as f64 + 4.0) * tidewake_core::config::LAYER, z);
            self.toast("Drifted near a spire", "", 3.0);
        } else {
            self.toast("No sleeping spire nearby", "", 3.0);
        }
    }

    fn clear_creatures(&mut self) {
        let n = self.mobs.len();
        self.mobs.clear();
        self.toast(format!("Cleared {n} creatures"), "", 2.0);
    }

    fn toggle_gloomlings(&mut self) {
        self.prefs.dusk_critters = !self.prefs.dusk_critters;
        if !self.prefs.dusk_critters {
            self.mobs.retain(|m| m.kind != "gloomling" && m.kind != "brute");
        }
        self.toast(
            if self.prefs.dusk_critters { "Dusk gloomlings on" } else { "Dusk gloomlings off" },
            "",
            2.0,
        );
    }

    fn spawn_creature(&mut self, kind: &str) {
        let kind = match kind {
            "woolhop" => "woolhop",
            "pebblebeak" => "pebblebeak",
            "mossback" => "mossback",
            "gloomling" => "gloomling",
            "islekit" => "islekit",
            "fairy" => "fairy",
            "skywhale" => "skywhale",
            "brute" => "brute",
            _ => {
                self.toast("No such creature", "woolhop, pebblebeak, mossback, gloomling", 3.0);
                return;
            }
        };
        let x = self.player.x + 3.0;
        let z = self.player.z;
        let y = if matches!(kind, "fairy" | "skywhale") {
            self.player.y + 2.0
        } else if let Some((_, sy, _, _)) = tidewake_core::mobs::spawn_spot(self, x, z) {
            sy
        } else {
            self.player.y
        };
        self.mobs.world_seed = self.save.seed as u64;
        self.mobs.push(tidewake_core::mobs::Mob::new(kind, x, y, z, 0.4));
        self.toast(format!("Spawned {kind}"), "", 2.0);
    }

    fn look_cell(&self) -> (i64, i64, i32) {
        let ((ex, ey, ez), (dx, dy, dz)) = self.aim();
        let (hit, _) = raycast(self, ex, ey, ez, dx, dy, dz, self.reach(), true);
        hit.unwrap_or_else(|| {
            let (q, r) = cell_at(self.player.x, self.player.z);
            (q, r, (self.player.y / tidewake_core::config::LAYER).floor() as i32 - 1)
        })
    }

    fn mark_pos(&mut self, first: bool) {
        let cell = self.look_cell();
        if first {
            self.pos1 = Some(cell);
            self.pos2 = None;
            self.toast("pos1 set", format!("q {}  r {}  layer {}", cell.0, cell.1, cell.2), 2.5);
        } else {
            self.pos2 = Some(cell);
            self.toast("pos2 set", format!("q {}  r {}  layer {}", cell.0, cell.1, cell.2), 2.5);
        }
    }

    fn empty_backpack(&mut self) {
        self.save.ensure_inv();
        for slot in self.save.hotbar.iter_mut().chain(self.save.bag.iter_mut()) {
            *slot = Slot::empty();
        }
        self.toast("Backpack emptied", "", 2.0);
    }

    fn fill_marked(&mut self, name: Option<&str>) {
        let Some(name) = name else {
            self.toast("Use /fill stone", "Mark a box with /pos1 and /pos2 first.", 3.0);
            return;
        };
        let mat = if matches!(name, "air" | "nothing" | "empty") {
            0
        } else if let Some(id) = tidewake_core::materials::id_named(name) {
            id
        } else {
            self.toast(format!("Not a block: {name}"), "e.g. stone, glass, planks", 3.0);
            return;
        };
        let (Some(a), Some(b)) = (self.pos1, self.pos2) else {
            self.toast("Mark a box first", "Look at a cell and type /pos1, then another and /pos2.", 4.0);
            return;
        };
        let (qa, qb) = (a.0.min(b.0), a.0.max(b.0));
        let (ra, rb) = (a.1.min(b.1), a.1.max(b.1));
        let (ya, yb) = (a.2.min(b.2), a.2.max(b.2));
        let vol = (qb - qa + 1) * (rb - ra + 1) * (yb - ya + 1) as i64;
        if vol > 200_000 {
            self.toast("That box is too big", format!("{vol} cells; the limit is 200,000."), 3.0);
            return;
        }
        let mut backup = Vec::new();
        let mut n = 0usize;
        for q in qa..=qb {
            for r in ra..=rb {
                for y in ya.max(0)..=yb.min(tidewake_core::config::LAYERS - 1) {
                    let old = self.get(q, r, y);
                    if old == mat {
                        continue;
                    }
                    if old == id::DORMANT_SPIRE || old == id::AWAKE_SPIRE {
                        continue;
                    }
                    backup.push((q, r, y, old));
                    self.set_cell(q, r, y, mat, 0);
                    n += 1;
                }
            }
        }
        self.undo.push(backup);
        if self.undo.len() > 5 {
            self.undo.remove(0);
        }
        self.toast(format!("Changed {n} cells"), "Type /undo to take it back.", 3.0);
    }

    fn undo_fill(&mut self) {
        let Some(last) = self.undo.pop() else {
            self.toast("Nothing to undo", "", 2.0);
            return;
        };
        let n = last.len();
        for (q, r, y, mat) in last {
            self.set_cell(q, r, y, mat, 0);
        }
        self.toast(format!("Undid {n} cells"), "", 2.0);
    }

    fn place_feet(&mut self, x: f64, y: f64, z: f64) {
        self.teleport_to(x, y, z);
    }
}

fn needs_line(rows: &[Vec<Option<Ing>>]) -> String {
    let parts: Vec<String> = craft::recipe_needs(rows)
        .into_iter()
        .map(|(ing, n)| format!("{n} {}", craft::ing_name(ing)))
        .collect();
    let line = parts.join(", ");
    if line.chars().count() > 44 { format!("{}…", line.chars().take(43).collect::<String>()) } else { line }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tidecall_hurries_until_the_next_tide_boundary() {
        let mut game = Game::boot();
        game.time = 0.0;
        game.save.stats.spires = 3;
        game.call_tide();
        assert!((game.tide_rush - 30.0).abs() < 0.01);
        game.advance_tide(10.0);
        assert!(game.tide_rush > 0.0, "still hurrying");
        assert!((game.time - 250.0).abs() < 0.1, "25x clock, time {}", game.time);
        game.advance_tide(5.0);
        assert_eq!(game.tide_rush, 0.0, "the hurry stops when the tide turns");
        assert!(game.time > 360.0);
        let frozen = game.time;
        game.advance_tide(1.0);
        assert!((game.time - frozen - 1.0).abs() < 0.01);
    }

    #[test]
    fn gloomlings_do_not_spawn_in_the_light() {
        let mut game = Game::boot();
        game.time = 0.0;
        game.tutorial = false;
        game.prefs.creatures = true;
        game.prefs.dusk_critters = true;
        game.mob_spawn_t = 0.0;
        game.tick_gloom(0.1);
        assert!(game.mobs.iter().all(|m| m.kind != "gloomling" && m.kind != "brute"));
    }

    #[test]
    fn a_toss_waits_about_a_second_before_it_can_be_picked_up() {
        let mut game = Game::boot();
        game.screen = Screen::Play;
        game.save.ensure_inv();
        for cq in -1..=1 {
            for cr in -1..=1 {
                game.insert_ready((cq, cr), tidewake_core::chunk::Chunk::blank(cq, cr));
            }
        }
        game.save.hotbar[0] = Slot::stack(26, 4);
        game.save.selected = 0;
        assert!(game.handle_key(KeyCode::KeyQ, true));
        assert_eq!(game.save.hotbar[0].count, 3);
        assert_eq!(game.drops.len(), 1);
        assert!(game.drops.items[0].age.abs() < 1e-3);
        game.keys.fast = true;
        game.save.hotbar[0] = Slot::stack(26, 2);
        assert!(game.handle_key(KeyCode::KeyQ, true));
        assert!(game.save.hotbar[0].is_empty());
        assert!(game.drops.items.iter().all(|d| d.age.abs() < 1e-3));
        game.cursor_item = Some(Slot::stack(266, 1));
        game.drop_cursor();
        assert!(game.drops.items.last().unwrap().pickup_at >= 0.5);
        let carried = game.save.count_item(26) + game.save.count_item(266);
        game.tick_loose(0.4);
        assert_eq!(game.save.count_item(26) + game.save.count_item(266), carried, "still in the air");
        assert!(!game.drops.is_empty());
        for drop in &mut game.drops.items {
            drop.age = 0.80;
            drop.x = game.player.x;
            drop.y = game.player.y + 0.9;
            drop.z = game.player.z;
            drop.vx = 0.0;
            drop.vy = 0.0;
            drop.vz = 0.0;
        }
        game.tick_loose(0.02);
        assert!(game.drops.is_empty(), "age past toss grace and standing on the drop picks it up");
        assert!(game.save.count_item(26) + game.save.count_item(266) > carried);
    }

    #[test]
    fn play_hotkeys_wait_while_a_text_field_has_focus() {
        let mut game = Game::boot();
        game.screen = Screen::Play;
        game.save.ensure_inv();
        game.save.hotbar[0] = Slot::stack(26, 3);
        game.save.selected = 0;
        game.command = Some(String::new());
        assert!(!game.handle_key(KeyCode::KeyQ, true));
        assert!(!game.handle_key(KeyCode::KeyT, true));
        assert!(!game.handle_key(KeyCode::KeyE, true));
        assert!(!game.handle_key(KeyCode::KeyP, true));
        assert!(!game.handle_key(KeyCode::Tab, true));
        assert!(!game.handle_key(KeyCode::KeyG, true));
        assert!(!game.handle_key(KeyCode::KeyR, true));
        assert!(!game.handle_key(KeyCode::Digit4, true));
        assert_eq!(game.save.hotbar[0].count, 3);
        assert_eq!(game.save.selected, 0);
        assert!(game.drops.is_empty());
        assert_eq!(game.screen, Screen::Play);
        game.command = None;
        game.screen = Screen::NewSky;
        game.focus_name = true;
        assert!(!game.handle_key(KeyCode::Digit2, true));
        assert_eq!(game.save.selected, 0);
        game.screen = Screen::Play;
        game.modal = 1;
        assert!(!game.handle_key(KeyCode::Digit9, true));
        assert_eq!(game.save.selected, 0);
        game.modal = 0;
        assert!(game.handle_key(KeyCode::Digit3, true));
        assert_eq!(game.save.selected, 2);
    }

    #[test]
    fn the_grid_counts_toward_a_recipe_fill_and_the_book_stops_at_the_last_page() {
        let mut game = Game::boot();
        game.screen = Screen::Backpack;
        game.craft_n = 3;
        game.save.ensure_inv();
        game.save.hotbar[0] = Slot::stack(315, 2);
        game.grid = vec![Slot::empty(); 9];
        game.grid[0] = Slot::stack(315, 1);
        let loaf = craft::recipes()
            .iter()
            .position(|r| r.result == 316 && craft::recipe_size(&r.rows) <= 3)
            .unwrap() as u16;
        game.fill_from_recipe(loaf);
        assert_ne!(game.toast_title, "Missing ingredients");
        assert_eq!(tidewake_core::bag::craft_match(&game.grid, 3), Some((316, 1)));
        assert_eq!(game.save.count_item(315), 0);
        game.ui_in.fw = 1280.0;
        game.ui_in.fh = 720.0;
        game.on_book_scroll(10_000);
        let n = game.recipe_rows().len() as i32;
        let vis = tidewake_ui::book_page_rows(1280.0, 720.0);
        assert_eq!(game.book_scroll, (n - vis).max(0));
        assert!(game.book_scroll < n);
    }

    #[test]
    fn f4_dev_mode_lists_flight_and_speed_keys_change_the_cap() {
        let mut game = Game::boot();
        game.screen = Screen::Play;
        game.set_dev(true);
        assert!(game.dev);
        assert!(game.player.drifting);
        assert!((game.player.fly_speed - 13.0).abs() < 1e-6);
        game.nudge_fly_speed(true);
        assert!(game.player.fly_speed > 13.0, "{}", game.player.fly_speed);
        let faster = game.player.fly_speed;
        game.nudge_fly_speed(false);
        assert!(game.player.fly_speed < faster);
        game.set_fly_speed(None);
        assert!((game.player.fly_speed - 13.0).abs() < 1e-6);
        game.player.fly_speed = 200.0;
        game.set_fly_speed(Some(200.0));
        assert!((game.player.fly_speed - 120.0).abs() < 1e-6);
        game.toggle_noclip();
        assert!(game.player.noclip && game.player.drifting);
        game.command = Some("speed 40".into());
        game.run_whisper();
        assert!((game.player.fly_speed - 40.0).abs() < 1e-6);
        game.set_dev(false);
        assert!(!game.dev && !game.player.noclip);
        game.nudge_fly_speed(true);
        assert!((game.player.fly_speed - 40.0).abs() < 1e-6, "speed keys wait until F4 is on");
    }

    #[test]
    fn admin_commands_wait_for_dev_mode_and_help_opens_the_panel() {
        let mut game = Game::boot();
        game.screen = Screen::Play;
        game.command = Some("speed 30".into());
        game.run_whisper();
        assert!((game.player.fly_speed - 13.0).abs() < 1e-6);
        game.command = Some("help".into());
        game.run_whisper();
        assert!(game.dev);
        assert_eq!(game.screen, Screen::Admin);
        game.close_admin();
        game.command = Some("tide dusk".into());
        game.run_whisper();
        assert!((tide::phase_of(game.time) - 0.5).abs() < 0.02);
    }

    #[test]
    fn losing_focus_releases_movement_and_pauses() {
        let mut game = Game::boot();
        game.screen = Screen::Play;
        game.keys.w = true;
        game.keys.mine = true;
        game.on_focus_lost();
        assert!(!game.keys.w && !game.keys.mine);
        assert_eq!(game.screen, Screen::Pause);
    }

    fn survival_mine_world(held: u16) -> Game {
        let mut game = Game::boot();
        game.screen = Screen::Play;
        game.dev = false;
        game.save.ensure_inv();
        game.save.hotbar = vec![Slot::empty(); 9];
        if held != 0 {
            game.save.hotbar[0] = Slot::fresh(held, 1);
        }
        game.save.selected = 0;
        for cq in -1..=1 {
            for cr in -1..=1 {
                game.insert_ready((cq, cr), tidewake_core::chunk::Chunk::blank(cq, cr));
            }
        }
        let (x, z) = tidewake_core::hex::center(0, 0);
        game.player = tidewake_core::player::Player::at_feet(x, 11.0 * tidewake_core::config::LAYER, z);
        game.player.yaw = 0.0;
        game.player.pitch = -1.35;
        game.sync_cam();
        game
    }

    fn hold_mine_until_broken(game: &mut Game, q: i64, r: i64, y: i32) {
        game.keys.mine = true;
        let mut saw_progress = false;
        for _ in 0..400 {
            game.dig(1.0 / 60.0);
            if let Some((_, prog)) = game.mining {
                if prog > 0.0 && prog < 1.0 {
                    saw_progress = true;
                }
            }
            if game.get(q, r, y) == 0 {
                break;
            }
        }
        assert!(saw_progress, "survival mining never showed progress on ({q},{r},{y})");
        assert_eq!(game.get(q, r, y), 0, "held left-click did not break ({q},{r},{y})");
        assert!(game.edit_version > 0, "breaking a cell must bump edit_version");
        let (cq, cr) = tidewake_core::hex::chunk_of(q, r);
        assert!(game.chunks.get(&(cq, cr)).is_some_and(|s| s.dirty), "broken cell must dirty the chunk mesh");
    }

    #[test]
    fn survival_hold_to_mine_breaks_turf_wood_leaves_and_stone() {
        let cases: &[(u8, u16, u16)] = &[
            (id::TURF, 0, 2),
            (id::TURF, craft::BERRIES, 2),
            (id::TURF, 276, 2),
            (id::HEARTWOOD, 0, id::HEARTWOOD as u16),
            (id::HEARTWOOD, craft::BERRIES, id::HEARTWOOD as u16),
            (id::HEARTWOOD, 275, id::HEARTWOOD as u16),
            (id::CANOPY, 0, 0),
            (id::CANOPY, craft::BERRIES, 0),
            (id::STONE, 274, id::STONE as u16),
        ];
        for &(mat, held, drop) in cases {
            let mut game = survival_mine_world(held);
            game.set_cell(0, 0, 10, mat, 0);
            let before = game.save.count_item(drop);
            hold_mine_until_broken(&mut game, 0, 0, 10);
            if drop != 0 {
                let on_ground = game.drops.items.iter().any(|d| d.id == drop);
                for item in &mut game.drops.items {
                    item.age = 1.0;
                    item.x = game.player.x;
                    item.y = game.player.y + 0.9;
                    item.z = game.player.z;
                }
                game.tick_loose(0.05);
                assert!(
                    on_ground && game.save.count_item(drop) > before,
                    "drop {drop} missing after mining mat {mat} with held {held}"
                );
            }
            assert!(game.save.stats.mined >= 1);
        }
    }

    #[test]
    fn left_click_hits_a_woolhop_and_does_not_mine_the_block_behind() {
        let mut game = survival_mine_world(0);
        game.set_cell(0, 0, 10, id::TURF, 0);
        let (x, z) = tidewake_core::hex::center(0, 0);
        game.player = tidewake_core::player::Player::at_feet(x, 11.0 * tidewake_core::config::LAYER, z + 2.4);
        game.player.yaw = 0.0;
        game.player.pitch = -0.18;
        game.sync_cam();
        let mut hop = tidewake_core::mobs::Mob::new("woolhop", x, 11.0 * tidewake_core::config::LAYER, z, 0.0);
        hop.on_ground = true;
        let id = game.mobs.push(hop);
        let hp0 = game.mobs.iter().find(|m| m.id == id).unwrap().hp;
        game.dig(1.0 / 60.0);
        let hop = game.mobs.iter().find(|m| m.id == id).unwrap();
        assert!(hop.hp < hp0, "left-click did not damage the woolhop, hp {}", hop.hp);
        assert!(hop.hurt > 0.0, "woolhop should flash red");
        assert_eq!(game.get(0, 0, 10), id::TURF, "the block behind the mob was mined");
        let hp1 = hop.hp;
        game.dig(1.0 / 60.0);
        let hop = game.mobs.iter().find(|m| m.id == id).unwrap();
        assert!((hop.hp - hp1).abs() < 1e-5, "spam click ignored the attack cooldown");
    }

    #[test]
    fn hold_to_mine_still_breaks_a_block_when_no_mob_is_nearer() {
        let mut game = survival_mine_world(0);
        game.set_cell(0, 0, 10, id::TURF, 0);
        hold_mine_until_broken(&mut game, 0, 0, 10);
    }

    #[test]
    fn killing_a_woolhop_spawns_fluff_and_raw_hopmeat() {
        let mut game = survival_mine_world(277);
        game.set_cell(0, 0, 10, id::TURF, 0);
        let (x, z) = tidewake_core::hex::center(0, 0);
        game.player = tidewake_core::player::Player::at_feet(x, 11.0 * tidewake_core::config::LAYER, z + 2.4);
        game.player.yaw = 0.0;
        game.player.pitch = -0.18;
        game.sync_cam();
        game.dev = true;
        let mut hop = tidewake_core::mobs::Mob::new("woolhop", x, 11.0 * tidewake_core::config::LAYER, z, 0.0);
        hop.on_ground = true;
        let id = game.mobs.push(hop);
        game.dig(1.0 / 60.0);
        {
            let hop = game.mobs.iter().find(|m| m.id == id).unwrap();
            assert!(hop.hp <= 0.0, "dev strike should kill, hp {}", hop.hp);
            assert!(hop.dying());
        }
        for _ in 0..40 {
            let mut mobs = std::mem::take(&mut game.mobs);
            let sense = tidewake_core::mobs::MobSense::at(x, 11.0 * tidewake_core::config::LAYER, z + 2.2, 0.1, true);
            mobs.update_all(1.0 / 60.0, &game, &sense);
            game.mobs = mobs;
            game.harvest_mob_drops();
            game.despawn_mobs();
        }
        assert!(game.mobs.iter().all(|m| m.id != id), "dead woolhop stayed in the world");
        assert!(game.drops.items.iter().any(|d| d.id == 261), "fluff missing");
        assert!(game.drops.items.iter().any(|d| d.id == 267), "raw hopmeat missing");
    }

    #[test]
    fn duskberries_in_hand_mine_like_bare_hands() {
        let (bare, _) = tidewake_core::mine::mine_time(id::TURF, 0);
        let (berry, drops) = tidewake_core::mine::mine_time(id::TURF, craft::BERRIES);
        assert!((bare - berry).abs() < 1e-6);
        assert!(drops);
        let (wood, _) = tidewake_core::mine::mine_time(id::HEARTWOOD, craft::BERRIES);
        assert!((wood - 2.2).abs() < 1e-3, "{wood}");
        let (stone, drops) = tidewake_core::mine::mine_time(id::STONE, craft::BERRIES);
        assert!((stone - 4.8).abs() < 1e-3, "{stone}");
        assert!(!drops);
    }

    fn tutorial_game() -> Game {
        let mut game = Game::boot();
        game.begin(true, 1);
        game.screen = Screen::Play;
        game.tutorial = true;
        game.save.tutorial = true;
        let (q0, q1, r0, r1) = tidewake_core::lesson::chunk_range();
        for cq in q0..=q1 {
            for cr in r0..=r1 {
                game.insert_ready((cq, cr), tidewake_core::lesson::generate(cq, cr));
            }
        }
        game.mobs_ready = true;
        game
    }

    fn finish_step(game: &mut Game) {
        game.tick_lesson(0.05);
    }

    #[test]
    fn new_and_old_lessons_complete_in_order() {
        let mut game = tutorial_game();
        assert_eq!(game.save.lesson.step, 0);
        assert!(game.lesson_prompt().contains("W A S D"));

        game.player.x += 16.0;
        finish_step(&mut game);
        assert_eq!(game.save.lesson.step, 1, "walk");
        assert!(game.toast_title.contains("Nice. Next: Bram"), "{}", game.toast_title);
        assert!(!game.wayfinder_for_test().is_empty(), "wayfinder should point at Bram");

        game.note_pickup(tidewake_core::lesson::HEARTWOOD_ITEM, 4);
        finish_step(&mut game);
        assert_eq!(game.save.lesson.step, 2, "heartwood");

        game.save.give(9, 4);
        game.open_craft(2);
        game.grid = vec![Slot::stack(9, 1), Slot::empty(), Slot::empty(), Slot::empty()];
        game.take_craft(true);
        game.save.give(26, 8);
        let bench = tidewake_core::craft::recipes().iter().position(|r| r.result == 27).expect("bench recipe");
        game.open_craft(2);
        game.fill_from_recipe(bench as u16);
        if tidewake_core::bag::craft_match(&game.grid, 2).is_none() {
            game.open_craft(3);
            game.fill_from_recipe(bench as u16);
        }
        game.cursor_item = None;
        game.take_craft(true);
        finish_step(&mut game);
        assert!(game.save.lesson.step >= 3, "bench craft step {}", game.save.lesson.step);

        game.open_craft(3);
        game.cursor_item = None;
        let pick = tidewake_core::craft::recipes().iter().position(|r| r.result == 278).expect("stone pick");
        game.save.give(51, 8);
        game.save.give(256, 8);
        game.fill_from_recipe(pick as u16);
        game.take_craft(true);
        finish_step(&mut game);
        assert!(game.save.lesson.step >= 4, "stone pick");

        game.save.kilns.push(tidewake_core::stations::Kiln::at(0, 0, 49));
        {
            let kiln = &mut game.save.kilns[0];
            kiln.input = Slot::stack(267, 1);
            kiln.fuel = Slot::stack(9, 2);
        }
        for _ in 0..80 {
            game.save.kilns[0].tick(0.1);
        }
        assert_eq!(game.save.kilns[0].output.id, 268);
        game.panel = Some(crate::game::Panel::Kiln(0));
        game.shift_kiln(2);
        finish_step(&mut game);
        assert!(game.save.lesson.step >= 5, "smelt taken");

        game.save.chests.push(tidewake_core::stations::Chest::at(1, 1, 49));
        game.panel = Some(crate::game::Panel::Chest(game.save.chests.len() - 1));
        game.save.hotbar[0] = Slot::stack(9, 2);
        game.shift_player_to_chest(true, 0);
        finish_step(&mut game);
        assert!(game.save.lesson.step >= 6, "chest store");

        game.save.lesson.mark(6);
        game.save.lesson.mark(7);
        finish_step(&mut game);
        assert!(game.save.lesson.step >= 7, "build and door");

        let (mx, mz) = tidewake_core::hex::center(
            tidewake_core::lesson::areas()[7].q,
            tidewake_core::lesson::areas()[7].r,
        );
        game.player.x = mx;
        game.player.z = mz;
        game.player.crouching = true;
        let mut kit = tidewake_core::mobs::Mob::new("islekit", mx + 1.2, game.player.y, mz, 0.0);
        kit.on_ground = true;
        game.mobs.push(kit);
        finish_step(&mut game);
        assert!(game.save.lesson.step >= 8, "creatures");

        let (hx, hz) = (game.player.x, game.player.z);
        game.player.yaw = 0.0;
        game.player.pitch = -0.18;
        game.sync_cam();
        game.dev = true;
        let mut hop = tidewake_core::mobs::Mob::new("woolhop", hx, game.player.y, hz - 2.2, 0.0);
        hop.on_ground = true;
        let id = game.mobs.push(hop);
        game.dig(1.0 / 60.0);
        for _ in 0..40 {
            let mut mobs = std::mem::take(&mut game.mobs);
            let sense = tidewake_core::mobs::MobSense::at(hx, game.player.y, hz, 0.1, true);
            mobs.update_all(1.0 / 60.0, &game, &sense);
            game.mobs = mobs;
            game.harvest_mob_drops();
            game.despawn_mobs();
        }
        assert!(game.mobs.iter().all(|m| m.id != id));
        for item in &mut game.drops.items {
            item.age = 1.0;
            item.x = game.player.x;
            item.y = game.player.y + 0.9;
            item.z = game.player.z;
        }
        game.tick_loose(0.05);
        finish_step(&mut game);
        assert!(game.save.lesson.step >= 9, "hopmeat {}", game.save.lesson.step);

        game.save.food = 10.0;
        game.save.hotbar[0] = Slot::stack(268, 1);
        game.save.selected = 0;
        assert!(game.try_eat());
        finish_step(&mut game);
        assert!(game.save.lesson.step >= 10, "cooked meat");

        game.cast = Some(tidewake_core::fish::Cast { wait: 0.1, window: 1.0, t: 0.2 });
        game.reel();
        finish_step(&mut game);
        assert!(game.save.lesson.step >= 11, "fish");

        let farm = tidewake_core::lesson::scaled(-26, 41);
        let plot = (farm.0 + 2, farm.1);
        game.set_cell(plot.0, plot.1, tidewake_core::lesson::SURFACE, tidewake_core::materials::id::FARMLAND, 0);
        game.set_cell(plot.0, plot.1, tidewake_core::lesson::SURFACE + 1, 0, 0);
        game.save.hotbar[0] = Slot::stack(312, 2);
        game.save.selected = 0;
        let (fx, fz) = tidewake_core::hex::center(plot.0, plot.1);
        let fy = (tidewake_core::lesson::SURFACE as f64 + 1.0) * tidewake_core::config::LAYER + 0.02;
        game.player = tidewake_core::player::Player::at_feet(fx, fy, fz);
        game.player.yaw = 0.0;
        game.player.pitch = -1.45;
        game.sync_cam();
        assert!(
            tidewake_core::farm::hydrated(&game, plot.0, plot.1, tidewake_core::lesson::SURFACE),
            "lesson farm soil should be wet"
        );
        assert!(game.sow(312), "seeds should plant on the wet lesson farm");
        finish_step(&mut game);
        assert!(game.save.lesson.step >= 12, "farm");

        let (px, pz) = tidewake_core::hex::center(0, 0);
        let py = (tidewake_core::lesson::SURFACE as f64 + 1.0) * tidewake_core::config::LAYER;
        game.player = tidewake_core::player::Player::at_feet(px, py, pz + 2.4);
        game.spawn_practice_gloom_for_test();
        let gid = game.mobs.iter().find(|m| m.practice).map(|m| m.id).expect("practice gloomling");
        if let Some(mob) = game.mobs.iter_mut().find(|m| m.id == gid) {
            mob.x = px;
            mob.z = pz;
            mob.y = py;
            mob.on_ground = true;
        }
        game.dev = true;
        game.player.yaw = 0.0;
        game.player.pitch = -0.35;
        game.attack_cd = 0.0;
        game.sync_cam();
        game.dig(1.0 / 60.0);
        assert!(game.save.lesson.done(12), "practice gloomling strike");
        finish_step(&mut game);
        assert!(game.save.lesson.step >= 13, "gloom");

        let stone = tidewake_core::lesson::waystone();
        let (sx, sz) = tidewake_core::hex::center(stone.0, stone.1);
        game.player.x = sx;
        game.player.z = sz;
        finish_step(&mut game);
        assert!(game.save.lesson.step >= 14, "glimmer");

        let clock = tidewake_core::lesson::clocktower();
        let (cx, cz) = tidewake_core::hex::center(clock.0, clock.1);
        game.player.x = cx;
        game.player.z = cz;
        finish_step(&mut game);
        assert_eq!(game.save.lesson.step, 15, "finale");
        assert!(game.wayfinder_for_test().is_empty());
    }

    #[test]
    fn hunted_lesson_woolhop_waits_to_respawn() {
        let mut game = tutorial_game();
        game.replenish_tutorial();
        let wool = game.mobs.iter().position(|m| m.kind == "woolhop" && m.tut_id.is_some());
        assert!(wool.is_some(), "tutorial should spawn a woolhop");
        let slot = game.mobs[wool.unwrap()].tut_id.unwrap();
        game.mobs[wool.unwrap()].alive = false;
        game.mobs[wool.unwrap()].hp = 0.0;
        game.despawn_mobs();
        game.replenish_tutorial();
        assert!(game.cast_cool.get(slot).copied().unwrap_or(0.0) >= 45.0, "hunted slot should cool down");
        assert!(game.mobs.iter().all(|m| m.tut_id != Some(slot)), "hunted woolhop respawned immediately");
    }
}

fn format_rows(rows: &[Vec<Option<Ing>>]) -> String {
    rows.iter()
        .map(|row| {
            row.iter()
                .map(|c| match c {
                    None => "-".into(),
                    Some(Ing::Id(id)) => id.to_string(),
                    Some(Ing::Group(g)) => (*g).to_string(),
                })
                .collect::<Vec<_>>()
                .join(",")
        })
        .collect::<Vec<_>>()
        .join("/")
}
