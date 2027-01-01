//! Backpack slots. Pick, place, split and shift-click match `inventory.py`.
//!
//! A slot with `count == 0` is empty. Tools never merge. The hotbar is the
//! first nine slots of the carried inventory; the bag is the other twenty-seven.

use std::collections::HashMap;

use crate::craft::{self, Ing};
use crate::save::Slot;

impl Slot {
    pub const fn stack(id: u16, count: u16) -> Self {
        Self { id, count, uses: 0 }
    }

    pub const fn carried(id: u16, count: u16, uses: u16) -> Self {
        Self { id, count, uses }
    }

    pub const fn empty() -> Self {
        Self { id: 0, count: 0, uses: 0 }
    }

    pub fn is_empty(&self) -> bool {
        self.id == 0 || self.count == 0
    }

    pub fn fresh(id: u16, count: u16) -> Self {
        Self { id, count, uses: craft::fresh_uses(id) }
    }
}

/// Put items into `slots`. Returns how many did not fit.
pub fn add_into(slots: &mut [Slot], id: u16, mut count: u16, uses: u16) -> u16 {
    if id == 0 || count == 0 {
        return 0;
    }
    let mx = craft::stack_of(id);
    if !craft::is_tool(id) {
        for slot in slots.iter_mut() {
            if count == 0 {
                break;
            }
            if slot.id == id && slot.count > 0 && slot.count < mx {
                let k = (mx - slot.count).min(count);
                slot.count += k;
                count -= k;
            }
        }
    }
    for slot in slots.iter_mut() {
        if count == 0 {
            break;
        }
        if slot.is_empty() {
            let k = mx.min(count);
            *slot = Slot::carried(id, k, uses);
            count -= k;
        }
    }
    count
}

/// Minecraft-style click. `right` splits or places one. Returns the new cursor.
pub fn click(slots: &mut [Slot], index: usize, cursor: Option<Slot>, right: bool) -> Option<Slot> {
    if index >= slots.len() {
        return cursor;
    }
    if !right {
        let Some(mut held) = cursor else {
            let taken = slots[index];
            slots[index] = Slot::empty();
            return if taken.is_empty() { None } else { Some(taken) };
        };
        if slots[index].is_empty() {
            slots[index] = held;
            return None;
        }
        if slots[index].id == held.id && !craft::is_tool(slots[index].id) {
            let mx = craft::stack_of(slots[index].id);
            let room = mx.saturating_sub(slots[index].count);
            let k = room.min(held.count);
            slots[index].count += k;
            held.count -= k;
            return if held.count > 0 { Some(held) } else { None };
        }
        let prev = slots[index];
        slots[index] = held;
        return Some(prev);
    }
    let Some(mut held) = cursor else {
        if slots[index].is_empty() {
            return None;
        }
        let half = (slots[index].count + 1) / 2;
        let taken = Slot::carried(slots[index].id, half, slots[index].uses);
        slots[index].count -= half;
        if slots[index].count == 0 {
            slots[index] = Slot::empty();
        }
        return Some(taken);
    };
    if slots[index].is_empty() {
        slots[index] = Slot::carried(held.id, 1, held.uses);
        held.count -= 1;
    } else if slots[index].id == held.id
        && slots[index].count < craft::stack_of(slots[index].id)
        && !craft::is_tool(slots[index].id)
    {
        slots[index].count += 1;
        held.count -= 1;
    } else {
        let prev = slots[index];
        slots[index] = held;
        return Some(prev);
    }
    if held.count > 0 { Some(held) } else { None }
}

/// Shift-click: move a stack from `src[index]` into `dst`, filling partial stacks first.
pub fn shift_into(src: &mut [Slot], index: usize, dst: &mut [Slot]) {
    if index >= src.len() || src[index].is_empty() {
        return;
    }
    let moving = src[index];
    let left = add_into(dst, moving.id, moving.count, moving.uses);
    if left == 0 {
        src[index] = Slot::empty();
    } else {
        src[index].count = left;
    }
}

/// Inside the backpack, shift-click swaps a stack between the hotbar and the bag.
pub fn shift_backpack(hotbar: &mut [Slot], bag: &mut [Slot], from_hotbar: bool, index: usize) {
    if from_hotbar {
        shift_into(hotbar, index, bag);
    } else {
        shift_into(bag, index, hotbar);
    }
}

pub fn count_of(slots: &[Slot], id: u16) -> u16 {
    slots.iter().filter(|s| s.id == id && s.count > 0).map(|s| s.count).sum()
}

pub fn grid_rows(grid: &[Slot], n: usize) -> Vec<Vec<Option<u16>>> {
    (0..n)
        .map(|r| {
            (0..n)
                .map(|c| {
                    let slot = grid.get(r * n + c);
                    match slot {
                        Some(s) if !s.is_empty() => Some(s.id),
                        _ => None,
                    }
                })
                .collect()
        })
        .collect()
}

/// `(result id, count)` when the grid matches a recipe of at most `n`.
pub fn craft_match(grid: &[Slot], n: usize) -> Option<(u16, u16)> {
    craft::match_grid(&grid_rows(grid, n))
}

/// Consume one of each filled cell. Returns false when the grid was empty.
pub fn craft_take(grid: &mut [Slot]) -> bool {
    let mut any = false;
    for slot in grid.iter_mut() {
        if slot.is_empty() {
            continue;
        }
        any = true;
        slot.count -= 1;
        if slot.count == 0 {
            *slot = Slot::empty();
        }
    }
    any
}

/// Take one craft output onto the cursor. `None` means the cursor blocked it.
pub fn take_output(cursor: Option<Slot>, result: u16, count: u16) -> Option<Option<Slot>> {
    let uses = craft::fresh_uses(result);
    match cursor {
        None => Some(Some(Slot::fresh(result, count))),
        Some(mut held) if held.id == result && !craft::is_tool(result) && held.count + count <= craft::stack_of(result) => {
            held.count += count;
            let _ = uses;
            Some(Some(held))
        }
        Some(_) => None,
    }
}

fn ingredient_ok(want: Ing, id: u16) -> bool {
    match want {
        Ing::Id(w) => w == id,
        Ing::Group(g) => craft::group_has(g, id),
    }
}

pub fn can_make(slots: &[Slot], rows: &[Vec<Option<Ing>>]) -> bool {
    let mut have: HashMap<u16, u32> = HashMap::new();
    for slot in slots {
        if !slot.is_empty() {
            *have.entry(slot.id).or_insert(0) += slot.count as u32;
        }
    }
    for (want, n) in craft::recipe_needs(rows) {
        let got = match want {
            Ing::Id(id) => have.get(&id).copied().unwrap_or(0),
            Ing::Group(g) => have.iter().filter(|(id, _)| craft::group_has(g, **id)).map(|(_, c)| *c).sum(),
        };
        if got < n as u32 {
            return false;
        }
    }
    true
}

/// Move one of each ingredient from `inv` onto `grid` in the recipe's shape.
/// Anything already on the grid goes back into `inv` first.
pub fn fill_recipe(inv: &mut [Slot], grid: &mut [Slot], n: usize, rows: &[Vec<Option<Ing>>]) {
    for slot in grid.iter_mut() {
        if slot.is_empty() {
            continue;
        }
        let moving = *slot;
        let left = add_into(inv, moving.id, moving.count, moving.uses);
        if left == 0 {
            *slot = Slot::empty();
        } else {
            slot.count = left;
        }
    }
    for (r, row) in rows.iter().enumerate() {
        for (c, cell) in row.iter().enumerate() {
            let Some(want) = cell else { continue };
            if r >= n || c >= n {
                continue;
            }
            let Some(i) = inv.iter().position(|s| !s.is_empty() && ingredient_ok(*want, s.id)) else {
                continue;
            };
            let uses = inv[i].uses;
            let id = inv[i].id;
            grid[r * n + c] = Slot::carried(id, 1, uses);
            inv[i].count -= 1;
            if inv[i].count == 0 {
                inv[i] = Slot::empty();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::craft::{HEARTWOOD, LOAF, PLANKS, WHEAT};

    fn slot(id: u16, n: u16) -> Slot {
        Slot::stack(id, n)
    }

    #[test]
    fn pick_place_merge_and_swap() {
        let mut slots = vec![slot(PLANKS, 10), Slot::empty(), slot(HEARTWOOD, 3)];
        let cursor = click(&mut slots, 0, None, false);
        assert_eq!(cursor, Some(slot(PLANKS, 10)));
        assert!(slots[0].is_empty());
        let cursor = click(&mut slots, 1, cursor, false);
        assert!(cursor.is_none());
        assert_eq!(slots[1], slot(PLANKS, 10));
        let cursor = click(&mut slots, 2, Some(slot(PLANKS, 4)), false);
        assert_eq!(cursor, Some(slot(HEARTWOOD, 3)));
        assert_eq!(slots[2], slot(PLANKS, 4));
        let mut slots = vec![slot(PLANKS, 60)];
        let cursor = click(&mut slots, 0, Some(slot(PLANKS, 10)), false);
        assert_eq!(slots[0].count, 64);
        assert_eq!(cursor, Some(slot(PLANKS, 6)));
    }

    #[test]
    fn right_click_splits_and_places_one() {
        let mut slots = vec![slot(PLANKS, 5)];
        let cursor = click(&mut slots, 0, None, true);
        assert_eq!(cursor.unwrap().count, 3);
        assert_eq!(slots[0].count, 2);
        let mut slots = vec![slot(PLANKS, 1), Slot::empty()];
        let cursor = click(&mut slots, 0, None, true);
        assert_eq!(cursor.as_ref().map(|c| c.count), Some(1));
        assert!(slots[0].is_empty());
        let cursor = click(&mut slots, 1, cursor, true);
        assert!(cursor.is_none());
        assert_eq!(slots[1].count, 1);
        let mut slots = vec![slot(PLANKS, 2)];
        let cursor = click(&mut slots, 0, Some(slot(PLANKS, 4)), true);
        assert_eq!(slots[0].count, 3);
        assert_eq!(cursor.unwrap().count, 3);
    }

    #[test]
    fn tools_do_not_merge_and_shift_click_moves_stacks() {
        let pick = Slot::fresh(274, 1);
        let mut slots = vec![pick, Slot::empty()];
        let cursor = click(&mut slots, 0, Some(Slot::fresh(274, 1)), false);
        assert!(cursor.is_some());
        assert_eq!(slots[0].count, 1);
        assert_eq!(slots[1].count, 0);
        let mut hotbar = vec![slot(PLANKS, 20)];
        hotbar.resize(9, Slot::empty());
        let mut bag = vec![Slot::empty(); 27];
        bag[0] = slot(WHEAT, 3);
        shift_backpack(&mut hotbar, &mut bag, true, 0);
        assert!(hotbar[0].is_empty());
        assert_eq!(bag.iter().find(|s| s.id == PLANKS).map(|s| s.count), Some(20));
        shift_backpack(&mut hotbar, &mut bag, false, 0);
        assert_eq!(hotbar[0], slot(WHEAT, 3));
        assert!(bag[0].is_empty());
    }

    #[test]
    fn a_grid_matches_planks_and_a_loaf_and_click_fills_it() {
        let mut grid = vec![Slot::empty(); 4];
        grid[0] = slot(HEARTWOOD, 2);
        assert_eq!(craft_match(&grid, 2), Some((PLANKS, 4)));
        assert!(craft_take(&mut grid));
        assert_eq!(grid[0].count, 1);
        assert_eq!(craft_match(&grid, 2), Some((PLANKS, 4)));
        let mut wide = vec![Slot::empty(); 9];
        wide[0] = slot(WHEAT, 1);
        wide[1] = slot(WHEAT, 1);
        wide[2] = slot(WHEAT, 1);
        assert_eq!(craft_match(&wide, 3), Some((LOAF, 1)));
        let mut inv = vec![slot(HEARTWOOD, 4), slot(PLANKS, 8)];
        let mut grid = vec![Slot::empty(); 4];
        let recipe = craft::recipes().iter().find(|r| r.result == PLANKS && craft::recipe_size(&r.rows) <= 2).unwrap();
        assert!(can_make(&inv, &recipe.rows));
        fill_recipe(&mut inv, &mut grid, 2, &recipe.rows);
        assert_eq!(craft_match(&grid, 2), Some((PLANKS, 4)));
        assert_eq!(count_of(&inv, HEARTWOOD), 3);
        let cursor = take_output(None, PLANKS, 4).unwrap();
        assert_eq!(cursor, Some(slot(PLANKS, 4)));
        assert!(take_output(Some(slot(HEARTWOOD, 1)), PLANKS, 4).is_none());
    }
}
