//! The Path. Node titles and the counts that unlock them match `achievements.py`.

use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Stats {
    pub mined: u32,
    pub crafted: u32,
    pub placed: u32,
    pub doors: u32,
    pub motes: u32,
    pub fished: u32,
    pub tilled: u32,
    pub farmed: u32,
    pub smelted: u32,
    pub spires: u32,
    pub gifts: u32,
    pub play: f32,
    pub waystones: u32,
    pub tinker: u32,
    pub achieved: Vec<String>,
}

impl Default for Stats {
    fn default() -> Self {
        Self {
            mined: 0,
            crafted: 0,
            placed: 0,
            doors: 0,
            motes: 0,
            fished: 0,
            tilled: 0,
            farmed: 0,
            smelted: 0,
            spires: 0,
            gifts: 0,
            play: 0.0,
            waystones: 0,
            tinker: 0,
            achieved: Vec::new(),
        }
    }
}

/// One step on the Path. Column and row match `achievements.py`.
#[derive(Clone, Copy, Debug)]
pub struct Node {
    pub id: &'static str,
    pub title: &'static str,
    pub parent: Option<&'static str>,
    pub col: i32,
    pub row: i32,
    pub how: &'static str,
}

/// id, title, parent, column, row, how. The checks live in `earned`.
pub const NODES: &[Node] = &[
    Node { id: "first", title: "First steps", parent: None, col: 0, row: 2, how: "Hold left click on a tree or a block of turf to gather it. Wood comes off by hand; stone needs a pick." },
    Node { id: "gather", title: "Gatherer", parent: Some("first"), col: 1, row: 0, how: "Mine 24 cells. Better picks dig faster and can collect Emberite, Verdigris, Silverine, and glowing Aetherite deeper in." },
    Node { id: "craft", title: "Crafter", parent: Some("first"), col: 1, row: 2, how: "Press E to open your backpack. Turn Heartwood into Planks, and Planks into Sticks and a Tinker Bench." },
    Node { id: "tinker", title: "Tinker", parent: Some("craft"), col: 2, row: 1, how: "Place a Tinker Bench and right-click it for the full 3x3 grid. Click a recipe in the book to fill the grid for you." },
    Node { id: "kiln", title: "Kiln tender", parent: Some("tinker"), col: 3, row: 1, how: "A kiln is eight stone in a ring. Right-click it, add fuel (wood, sticks or Emberite) and an ore, sand, clay or raw food." },
    Node { id: "build", title: "Builder", parent: Some("craft"), col: 2, row: 3, how: "Place 20 blocks. Pick a hotbar slot with 1-9 or the wheel, then right-click." },
    Node { id: "hatch", title: "Doors and ladders", parent: Some("build"), col: 3, row: 3, how: "A door needs two empty cells, one above the other. Right-click to open it. Ladders hang on a wall." },
    Node { id: "wander", title: "Mote catcher", parent: Some("first"), col: 1, row: 4, how: "Floating motes are Glimmer. Walk into one to catch it. Pale motes drift by day; golden ones come thick at dusk." },
    Node { id: "shrine", title: "Wayfarer", parent: Some("wander"), col: 2, row: 4, how: "Right-click a waystone and spend 1 Glimmer so it remembers you. Attune two, then travel between them for free." },
    Node { id: "font", title: "Tidewell gift", parent: Some("shrine"), col: 3, row: 4, how: "Right-click a Tidewell and spend 2-4 Glimmer on a lasting gift: Mote Sense, Keen Reach, Lightfoot, Deep Breath or Brightwake." },
    Node { id: "angler", title: "Angler", parent: Some("first"), col: 1, row: 5, how: "Craft a fishing rod. Right-click a still pool, wait for the bobber to dip, then reel." },
    Node { id: "plant", title: "Planter", parent: Some("first"), col: 1, row: 6, how: "Craft a hoe and right-click turf or loam to till a bed. Plant grain, root or duskberry seeds." },
    Node { id: "harvest", title: "Harvest", parent: Some("plant"), col: 2, row: 6, how: "Crops grow through four stages. Break a ripe plant for food and more seeds. Three ears of skywheat bake into a loaf." },
    Node { id: "spire", title: "Spire waker", parent: Some("first"), col: 1, row: 7, how: "Place what each dormant spire longs for on the six cells around its base. The gifts are Glide, then Updraft, then Tidecall." },
];

fn earned(s: &Stats, id: &str) -> bool {
    match id {
        "first" => s.mined >= 1 || s.play > 20.0,
        "gather" => s.mined >= 24,
        "craft" => s.crafted >= 1,
        "tinker" => s.tinker >= 1,
        "kiln" => s.smelted >= 1,
        "build" => s.placed >= 20,
        "hatch" => s.doors >= 1,
        "wander" => s.motes >= 1,
        "shrine" => s.waystones >= 1,
        "font" => s.gifts >= 1,
        "angler" => s.fished >= 1,
        "plant" => s.tilled >= 1,
        "harvest" => s.farmed >= 1,
        "spire" => s.spires >= 1,
        _ => false,
    }
}

/// Unlock every node whose parent is already earned. Returns new titles.
pub fn poll(stats: &mut Stats) -> Vec<&'static str> {
    let mut titles = Vec::new();
    loop {
        let mut added = false;
        for node in NODES {
            if stats.achieved.iter().any(|a| a == node.id) {
                continue;
            }
            if let Some(p) = node.parent {
                if !stats.achieved.iter().any(|a| a == p) {
                    continue;
                }
            }
            if earned(stats, node.id) {
                stats.achieved.push(node.id.into());
                titles.push(node.title);
                added = true;
            }
        }
        if !added {
            break;
        }
    }
    titles
}

pub fn lines(stats: &Stats) -> Vec<String> {
    NODES
        .iter()
        .map(|node| {
            let mark = if stats.achieved.iter().any(|a| a == node.id) { "done" } else { "open" };
            format!("{mark}  {} — {}", node.title, node.how)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mining_opens_first_steps_then_gatherer() {
        let mut s = Stats::default();
        s.mined = 1;
        assert_eq!(poll(&mut s), vec!["First steps"]);
        s.mined = 24;
        assert_eq!(poll(&mut s), vec!["Gatherer"]);
    }
}
