//! Crafting grid from `items.py`. Recipes, groups, food and smelt results are
//! the Python tables, dumped so the ids stay the ones the game uses.

use std::collections::HashMap;
use std::sync::OnceLock;

use serde::Deserialize;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ing {
    Id(u16),
    Group(&'static str),
}

#[derive(Clone, Debug)]
pub struct Recipe {
    pub rows: Vec<Vec<Option<Ing>>>,
    pub result: u16,
    pub count: u16,
    pub shapeless: bool,
}

struct Book {
    recipes: Vec<Recipe>,
    groups: HashMap<String, Vec<u16>>,
    names: HashMap<u16, String>,
    food: HashMap<u16, i32>,
    stack: HashMap<u16, u16>,
    tool: HashMap<u16, bool>,
    kind: HashMap<u16, String>,
    damage: HashMap<u16, f32>,
    smelt: HashMap<u16, u16>,
    fuel: HashMap<u16, f32>,
}

#[derive(Deserialize)]
struct Raw {
    items: Vec<RawItem>,
    groups: HashMap<String, Vec<u16>>,
    recipes: Vec<RawRecipe>,
    smelt: HashMap<String, u16>,
    fuel: HashMap<String, f32>,
    named: HashMap<String, u16>,
}

#[derive(Deserialize)]
struct RawItem {
    id: u16,
    name: String,
    food: i32,
    #[serde(default = "stack_64")]
    stack: u16,
    #[serde(default)]
    kind: String,
    /// Melee damage. Missing values fall back to the Python tool formula.
    #[serde(default)]
    damage: Option<f32>,
}

fn stack_64() -> u16 {
    64
}

#[derive(Deserialize)]
struct RawRecipe {
    rows: Vec<Vec<Option<RawCell>>>,
    result: u16,
    count: u16,
    shapeless: bool,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum RawCell {
    Id(u16),
    Group(String),
}

fn book() -> &'static Book {
    static BOOK: OnceLock<Book> = OnceLock::new();
    BOOK.get_or_init(|| {
        let raw: Raw = serde_json::from_str(include_str!("recipes.json")).expect("recipes.json");
        let leak = |s: String| -> &'static str { Box::leak(s.into_boxed_str()) };
        let recipes = raw
            .recipes
            .into_iter()
            .map(|r| Recipe {
                rows: r
                    .rows
                    .into_iter()
                    .map(|row| {
                        row.into_iter()
                            .map(|c| {
                                c.map(|c| match c {
                                    RawCell::Id(id) => Ing::Id(id),
                                    RawCell::Group(g) => Ing::Group(leak(g)),
                                })
                            })
                            .collect()
                    })
                    .collect(),
                result: r.result,
                count: r.count,
                shapeless: r.shapeless,
            })
            .collect();
        let names = raw.items.iter().map(|i| (i.id, i.name.clone())).collect();
        let food = raw.items.iter().filter(|i| i.food > 0).map(|i| (i.id, i.food)).collect();
        let stack = raw.items.iter().map(|i| (i.id, i.stack.max(1))).collect();
        let tool = raw.items.iter().map(|i| (i.id, i.kind == "tool")).collect();
        let kind = raw.items.iter().map(|i| (i.id, i.kind.clone())).collect();
        let damage = raw
            .items
            .iter()
            .map(|i| (i.id, i.damage.unwrap_or_else(|| default_damage(i.id, &i.kind))))
            .collect();
        let smelt = raw.smelt.into_iter().filter_map(|(k, v)| k.parse().ok().map(|id: u16| (id, v))).collect();
        let fuel = raw.fuel.into_iter().filter_map(|(k, v)| k.parse().ok().map(|id: u16| (id, v))).collect();
        let _ = raw.named;
        Book { recipes, groups: raw.groups, names, food, stack, tool, kind, damage, smelt, fuel }
    })
}

/// Every recipe, in the Python table order.
pub fn recipes() -> &'static [Recipe] {
    &book().recipes
}

pub fn name_of(id: u16) -> String {
    book().names.get(&id).cloned().unwrap_or_else(|| format!("item {id}"))
}

pub fn stack_of(id: u16) -> u16 {
    book().stack.get(&id).copied().unwrap_or(64).max(1)
}

/// Tools never merge, matching `click_slot`.
pub fn is_tool(id: u16) -> bool {
    book().tool.get(&id).copied().unwrap_or(false)
}

pub fn kind_of(id: u16) -> String {
    book().kind.get(&id).cloned().unwrap_or_default()
}

/// Melee damage stored on the item. Bare hands and unknown ids deal 1.
pub fn damage_of(id: u16) -> f32 {
    if id == 0 {
        return 1.0;
    }
    book().damage.get(&id).copied().unwrap_or(1.0)
}

fn default_damage(id: u16, kind: &str) -> f32 {
    if kind == "tool" {
        if let Some((tool, tier)) = crate::mine::tool_of(id) {
            return tool_damage(tool, tier);
        }
    }
    1.0
}

/// Python `Item.damage` for tools: `2.0 + tier * 1.2`, plus 0.5 for a hatchet
/// and 2.5 for a blade.
pub fn tool_damage(kind: u8, tier: u8) -> f32 {
    let extra = match kind {
        4 => 2.5,
        2 => 0.5,
        _ => 0.0,
    };
    2.0 + tier as f32 * 1.2 + extra
}

/// Admin "Every item" order from `items.sort_key`: tools, food, dyes, materials, then blocks.
pub fn admin_items() -> Vec<(u16, String)> {
    let mut ids: Vec<u16> = book().names.keys().copied().collect();
    ids.sort_by_key(|id| admin_sort_key(*id));
    ids.into_iter().map(|id| (id, name_of(id))).collect()
}

fn admin_sort_key(id: u16) -> (u8, String, String, u16) {
    let name = name_of(id);
    let lower = name.to_ascii_lowercase();
    let kind = kind_of(id);
    let group = if matches!(kind.as_str(), "tool" | "rod" | "hoe" | "pail") {
        0
    } else if matches!(kind.as_str(), "food" | "seed") {
        1
    } else if lower.ends_with("dye") {
        2
    } else if kind != "block" {
        3
    } else if ["jelly", "checker", "stripe", "shimmer cloud", "cosmic star"].iter().any(|s| lower.contains(s)) {
        7
    } else if ["patterned tile", "terrazzo", "woven panel", "stained glass", "crystal lamp", "banner"]
        .iter()
        .any(|s| lower.contains(s))
    {
        6
    } else if id < 129 {
        4
    } else {
        5
    };
    let parts: Vec<&str> = lower.split_whitespace().collect();
    let stem = if parts.len() >= 2 { parts[parts.len() - 2..].join(" ") } else { lower.clone() };
    (group, stem, lower, id)
}

/// Durability a fresh tool, rod or hoe is born with. `0` means the item does not wear.
pub fn fresh_uses(id: u16) -> u16 {
    match id {
        274..=277 => 60,
        278..=281 => 130,
        282..=285 => 260,
        286..=289 => 520,
        290..=293 => 1600,
        294 => 80,
        311 => 100,
        _ => 0,
    }
}

pub fn ing_name(ing: Ing) -> String {
    match ing {
        Ing::Id(id) => name_of(id),
        Ing::Group("stoneish") => "any stone".into(),
        Ing::Group("patterned_tiles") => "any Patterned Tile".into(),
        Ing::Group("terrazzos") => "any Terrazzo".into(),
        Ing::Group("woven_panels") => "any Woven Panel".into(),
        Ing::Group("stained_glasss") => "any Stained Glass".into(),
        Ing::Group("crystal_lamps") => "any Crystal Lamp".into(),
        Ing::Group("banners") => "any Banner".into(),
        Ing::Group(g) => format!("any {}", g.replace('_', " ")),
    }
}

pub fn group_has(group: &str, id: u16) -> bool {
    in_group(group, id)
}

pub fn recipe_size(rows: &[Vec<Option<Ing>>]) -> usize {
    let w = rows.iter().map(|r| r.len()).max().unwrap_or(0);
    rows.len().max(w)
}

/// Ingredient counts for the recipe book. Groups stay groups.
pub fn recipe_needs(rows: &[Vec<Option<Ing>>]) -> Vec<(Ing, u16)> {
    let mut order: Vec<Ing> = Vec::new();
    let mut counts: Vec<u16> = Vec::new();
    for row in rows {
        for cell in row {
            let Some(ing) = cell else { continue };
            if let Some(i) = order.iter().position(|e| ing_eq(*e, *ing)) {
                counts[i] += 1;
            } else {
                order.push(*ing);
                counts.push(1);
            }
        }
    }
    order.into_iter().zip(counts).collect()
}

fn ing_eq(a: Ing, b: Ing) -> bool {
    match (a, b) {
        (Ing::Id(x), Ing::Id(y)) => x == y,
        (Ing::Group(x), Ing::Group(y)) => x == y,
        _ => false,
    }
}

pub fn food_of(id: u16) -> i32 {
    book().food.get(&id).copied().unwrap_or(0)
}

pub fn smelt(id: u16) -> Option<u16> {
    book().smelt.get(&id).copied()
}

/// Seconds of burn one item gives, before it is multiplied by the smelt time.
pub fn fuel_of(id: u16) -> Option<f32> {
    book().fuel.get(&id).copied()
}

pub const SMELT_TIME: f32 = 4.0;

fn in_group(group: &str, id: u16) -> bool {
    book().groups.get(group).map(|g| g.binary_search(&id).is_ok()).unwrap_or(false)
}

fn cell_ok(want: Option<Ing>, have: Option<u16>) -> bool {
    match (want, have) {
        (None, None) => true,
        (None, Some(_)) | (Some(_), None) => false,
        (Some(Ing::Id(w)), Some(h)) => w == h,
        (Some(Ing::Group(g)), Some(h)) => in_group(g, h),
    }
}

fn trim(grid: &[Vec<Option<u16>>]) -> Vec<Vec<Option<u16>>> {
    let mut rows: Vec<Vec<Option<u16>>> = grid.to_vec();
    while rows.first().is_some_and(|r| r.iter().all(|c| c.is_none())) {
        rows.remove(0);
    }
    while rows.last().is_some_and(|r| r.iter().all(|c| c.is_none())) {
        rows.pop();
    }
    if rows.is_empty() {
        return rows;
    }
    let cols = rows[0].len();
    let left = rows.iter().map(|r| r.iter().position(|c| c.is_some()).unwrap_or(cols)).min().unwrap_or(0);
    let right = rows
        .iter()
        .map(|r| r.iter().rposition(|c| c.is_some()).map(|i| i + 1).unwrap_or(0))
        .max()
        .unwrap_or(0);
    if left >= right {
        return Vec::new();
    }
    rows.into_iter().map(|r| r[left..right].to_vec()).collect()
}

/// Match a crafting grid the way `items.match` does, including mirrors and groups.
pub fn match_grid(grid: &[Vec<Option<u16>>]) -> Option<(u16, u16)> {
    let g = trim(grid);
    if g.is_empty() {
        return None;
    }
    let mut flat: Vec<u16> = g.iter().flatten().copied().flatten().collect();
    flat.sort();
    for recipe in &book().recipes {
        if recipe.shapeless {
            let want: Vec<Ing> = recipe.rows.iter().flatten().copied().flatten().collect();
            if want.len() != flat.len() {
                continue;
            }
            let mut pool = flat.clone();
            let mut ok = true;
            for w in want {
                if let Some(i) = pool.iter().position(|h| cell_ok(Some(w), Some(*h))) {
                    pool.remove(i);
                } else {
                    ok = false;
                    break;
                }
            }
            if ok {
                return Some((recipe.result, recipe.count));
            }
            continue;
        }
        if recipe.rows.len() != g.len() || recipe.rows[0].len() != g[0].len() {
            continue;
        }
        for mirror in [false, true] {
            let ok = recipe.rows.iter().zip(g.iter()).all(|(want, have)| {
                let check = |a: Option<Ing>, b: &Option<u16>| cell_ok(a, *b);
                if mirror {
                    want.iter().rev().zip(have.iter()).all(|(a, b)| check(*a, b))
                } else {
                    want.iter().zip(have.iter()).all(|(a, b)| check(*a, b))
                }
            });
            if ok {
                return Some((recipe.result, recipe.count));
            }
        }
    }
    None
}

/// First id that is not a block. The icon atlas stores these in order after the block cells.
pub const ITEM_LO: u16 = 256;

/// Highest item id in the recipe book.
pub fn item_hi() -> u16 {
    book().names.keys().copied().filter(|id| *id >= ITEM_LO).max().unwrap_or(ITEM_LO)
}

pub const STICK: u16 = 256;
pub const BERRIES: u16 = 266;
pub const WHEAT: u16 = 315;
pub const LOAF: u16 = 316;
pub const HEARTWOOD: u16 = 9;
pub const PLANKS: u16 = 26;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recipes_match_the_python_table() {
        assert_eq!(book().recipes.len(), 275);
        assert_eq!(match_grid(&[vec![Some(HEARTWOOD)]]), Some((PLANKS, 4)));
        assert_eq!(
            match_grid(&[vec![Some(WHEAT), Some(WHEAT), Some(WHEAT)]]),
            Some((LOAF, 1))
        );
        // kiln is a ring of any stone
        let stone = 1u16;
        let grid = vec![
            vec![Some(stone), Some(stone), Some(stone)],
            vec![Some(stone), None, Some(stone)],
            vec![Some(stone), Some(stone), Some(stone)],
        ];
        assert_eq!(match_grid(&grid).map(|r| r.0), Some(28));
        assert_eq!(food_of(LOAF), 6);
        assert_eq!(food_of(BERRIES), 3);
        assert_eq!(smelt(11), None);
        assert!(smelt(1).is_some());
    }
}
