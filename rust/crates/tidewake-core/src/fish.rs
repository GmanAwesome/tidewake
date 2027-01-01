//! Cast, bite and catch. Times and weights match `fishing.py` for a mild shore.

pub const ROD: u16 = 294;
pub const WAIT: (f32, f32) = (2.2, 7.5);
pub const BITE: (f32, f32) = (1.1, 1.7);

pub const REED_MINNOW: u16 = 295;
pub const SILVERFIN: u16 = 296;
pub const DUSKPERCH: u16 = 297;
pub const CLOUD_KOI: u16 = 301;
pub const GLIMMERFIN: u16 = 302;

#[derive(Clone, Copy)]
pub struct Cast {
    pub wait: f32,
    pub window: f32,
    pub t: f32,
}

impl Cast {
    pub fn start(roll: f32) -> Self {
        let roll = roll.clamp(0.0, 0.999);
        Self { wait: WAIT.0 + roll * (WAIT.1 - WAIT.0), window: BITE.0 + (roll * 3.1).fract() * (BITE.1 - BITE.0), t: 0.0 }
    }

    /// None while waiting, Some(true) during the bite, Some(false) if the bite was missed.
    pub fn tick(&mut self, dt: f32) -> Option<bool> {
        self.t += dt;
        if self.t < self.wait {
            None
        } else if self.t < self.wait + self.window {
            Some(true)
        } else {
            Some(false)
        }
    }
}

/// Mild-shore catch. Dusk makes duskperch and glimmerfin more likely. `roll` is 0..1.
pub fn catch_id(roll: f32, dusk: bool) -> (u16, u16) {
    let bag: &[(u16, u32)] = if dusk {
        &[(REED_MINNOW, 5), (SILVERFIN, 4), (DUSKPERCH, 1), (CLOUD_KOI, 1), (GLIMMERFIN, 1)]
    } else {
        &[(REED_MINNOW, 5), (SILVERFIN, 4), (CLOUD_KOI, 1)]
    };
    let total: u32 = bag.iter().map(|(_, w)| w).sum();
    let mut pick = (roll.clamp(0.0, 0.999) * total as f32) as u32;
    for (id, w) in bag {
        if pick < *w {
            return (*id, 1);
        }
        pick -= w;
    }
    (REED_MINNOW, 1)
}

/// Realm name groups from `fishing.biome_group`.
pub fn biome_group(realm: u8) -> &'static str {
    let name = crate::biomes::REALM_NAMES.get(realm as usize).copied().unwrap_or("").to_ascii_lowercase();
    if name.contains("frost") {
        "frost"
    } else if ["dune", "mesa", "salt", "chalk", "cinder", "canyon", "basalt"].iter().any(|w| name.contains(w)) {
        "arid"
    } else if name.contains("moss") || name.contains("fen") {
        "wet"
    } else if ["lumen", "starfall", "lavender"].iter().any(|w| name.contains(w)) {
        "lumen"
    } else if name.contains("cloud") {
        "sky"
    } else {
        "mild"
    }
}

const SALTSKIPPER: u16 = 298;
const MOSS_EEL: u16 = 299;
const FROSTFIN: u16 = 300;

/// `(item, count)`. Treasure uses the low end of `roll`, then a fish from the biome table.
pub fn roll_catch(realm: u8, dusk: bool, roll: f32) -> (u16, u16) {
    let roll = roll.clamp(0.0, 0.999);
    let treasure_at = if dusk { 0.12 } else { 0.08 };
    if roll < treasure_at {
        let bag: &[(u16, u16, u32)] = &[
            (256, 1, 8),
            (261, 1, 4),
            (93, 1, 3),
            (272, 1, 2),
            (crate::craft::BERRIES, 2, 3),
            (crate::materials::id::LUMEN_SHARD as u16, 1, 2),
            (263, 1, 2),
            (259, 1, 1),
            (260, 1, 1),
        ];
        return pick_weighted(bag, (roll / treasure_at).clamp(0.0, 0.999));
    }
    let bag: &[(u16, u16, u32)] = match biome_group(realm) {
        "arid" => &[(SALTSKIPPER, 1, 5), (SILVERFIN, 1, 3), (REED_MINNOW, 1, 1), (CLOUD_KOI, 1, 1)],
        "wet" => &[(MOSS_EEL, 1, 5), (DUSKPERCH, 1, if dusk { 3 } else { 1 }), (SILVERFIN, 1, 2), (CLOUD_KOI, 1, 1)],
        "frost" => &[(FROSTFIN, 1, 5), (SILVERFIN, 1, 2), (CLOUD_KOI, 1, 1)],
        "lumen" => &[
            (SILVERFIN, 1, 3),
            (CLOUD_KOI, 1, 3),
            (DUSKPERCH, 1, if dusk { 2 } else { 1 }),
            (GLIMMERFIN, 1, if dusk { 1 } else { 0 }),
        ],
        "sky" => &[(CLOUD_KOI, 1, 4), (SILVERFIN, 1, 3), (REED_MINNOW, 1, 2), (GLIMMERFIN, 1, if dusk { 1 } else { 0 })],
        _ => &[(REED_MINNOW, 1, 5), (SILVERFIN, 1, 4), (DUSKPERCH, 1, if dusk { 1 } else { 0 }), (CLOUD_KOI, 1, 1)],
    };
    let fish_roll = ((roll - treasure_at) / (1.0 - treasure_at)).clamp(0.0, 0.999);
    pick_weighted(bag, fish_roll)
}

fn pick_weighted(bag: &[(u16, u16, u32)], roll: f32) -> (u16, u16) {
    let live: Vec<_> = bag.iter().copied().filter(|(_, _, w)| *w > 0).collect();
    let total: u32 = live.iter().map(|(_, _, w)| w).sum();
    if total == 0 {
        return (REED_MINNOW, 1);
    }
    let mut pick = (roll.clamp(0.0, 0.999) * total as f32) as u32;
    for (id, n, w) in live {
        if pick < w {
            return (id, n);
        }
        pick -= w;
    }
    (REED_MINNOW, 1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_bite_window_matches_fishing_py() {
        let mut c = Cast::start(0.0);
        assert!((c.wait - 2.2).abs() < 1e-3);
        assert!(c.tick(2.0).is_none());
        assert_eq!(c.tick(0.3), Some(true));
        assert_eq!(catch_id(0.0, false).0, REED_MINNOW);
    }

    fn fish_ids(realm: u8, dusk: bool) -> Vec<u16> {
        let mut ids = Vec::new();
        for i in 0..200 {
            let roll = 0.13 + (i as f32) * 0.0043;
            let (id, _) = roll_catch(realm, dusk, roll);
            if !ids.contains(&id) {
                ids.push(id);
            }
        }
        ids
    }

    #[test]
    fn biomes_roll_their_own_catches() {
        assert_eq!(biome_group(0), "mild");
        assert_eq!(biome_group(3), "frost");
        assert_eq!(biome_group(5), "wet");
        assert_eq!(biome_group(6), "arid");
        assert_eq!(biome_group(7), "lumen");
        assert_eq!(biome_group(14), "sky");

        let mild = fish_ids(0, false);
        let arid = fish_ids(6, false);
        let wet = fish_ids(5, false);
        let frost = fish_ids(3, false);
        let lumen = fish_ids(7, true);
        let sky = fish_ids(14, true);

        assert!(mild.contains(&REED_MINNOW), "{mild:?}");
        assert!(!mild.contains(&SALTSKIPPER) && !mild.contains(&FROSTFIN) && !mild.contains(&MOSS_EEL), "{mild:?}");

        assert!(arid.contains(&SALTSKIPPER), "{arid:?}");
        assert!(!arid.contains(&FROSTFIN) && !arid.contains(&MOSS_EEL), "{arid:?}");

        assert!(wet.contains(&MOSS_EEL), "{wet:?}");
        assert!(!wet.contains(&SALTSKIPPER) && !wet.contains(&FROSTFIN), "{wet:?}");

        assert!(frost.contains(&FROSTFIN), "{frost:?}");
        assert!(!frost.contains(&SALTSKIPPER) && !frost.contains(&MOSS_EEL), "{frost:?}");

        assert!(lumen.contains(&CLOUD_KOI) && lumen.contains(&GLIMMERFIN), "{lumen:?}");
        assert!(sky.contains(&CLOUD_KOI) && sky.contains(&GLIMMERFIN), "{sky:?}");
        assert_ne!(arid, mild);
        assert_ne!(wet, frost);
    }
}
