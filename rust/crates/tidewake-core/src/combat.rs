//! Player-versus-mob hunting: aim, damage, drops, and death.
//!
//! Numbers follow Tidewake 1.4.6 (`entities.KINDS`, `items.Item.damage`,
//! `session.attack` / `session.kill`) with the 2.1 hunt rules on top:
//! attack reach matches block reach, hits grant brief invulnerability, and
//! skywhales plus fairies drop existing items.

use crate::craft;
use crate::mine;
use crate::mobs::Mob;
use crate::player::{raycast_along, Cells};

/// Python `session.attack` cooldown. Spam-clicking cannot melt a mob.
pub const ATTACK_COOLDOWN: f32 = 0.45;
/// Seconds a struck mob ignores further hits.
pub const INVULN_SECS: f32 = 0.5;
/// Red hurt flash, matching Python `mob.hurt = 0.35`.
pub const HURT_FLASH: f32 = 0.35;
/// Tip-over and fade after hp hits 0.
pub const DEATH_SECS: f32 = 0.55;
/// Bare-hand damage. Tools and blades read higher values from item data.
pub const BARE_HAND: f32 = 1.0;

/// Inclusive drop range for one item. `lo` may be 0.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DropRange {
    pub id: u16,
    pub lo: u16,
    pub hi: u16,
}

/// What the aim ray struck first.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum AimHit {
    Mob { id: u64, t: f64 },
    Block { q: i64, r: i64, y: i32, t: f64 },
    None,
}

const FLUFF: u16 = 261;
const PLUME: u16 = 262;
const GLOOM: u16 = 264;
const HOPMEAT: u16 = 267;
const EGG: u16 = 269;
const EMBERITE: u16 = 257;
const GLIMMER: u16 = 263;
const MOSSROCK: u16 = 16;
const VINE: u16 = 13;
const SPROUT: u16 = 19;
const CRYSTAL: u16 = 12;
const CLOUDSTUFF: u16 = 17;

/// Melee damage of the held item. `0` is an empty hand.
pub fn held_damage(item: u16) -> f32 {
    if item == 0 {
        return BARE_HAND;
    }
    let stored = craft::damage_of(item);
    if stored > 0.0 {
        return stored;
    }
    if let Some((kind, tier)) = mine::tool_of(item) {
        return craft::tool_damage(kind, tier);
    }
    BARE_HAND
}

/// Drop table for a species. Matches Python `entities.KINDS` where that table
/// listed drops; skywhales and fairies gain Cloudstuff and Glimmer.
pub fn drop_table(kind: &str) -> &'static [DropRange] {
    match kind {
        "woolhop" => &[
            DropRange { id: FLUFF, lo: 1, hi: 2 },
            DropRange { id: HOPMEAT, lo: 1, hi: 2 },
        ],
        "pebblebeak" => &[
            DropRange { id: PLUME, lo: 0, hi: 2 },
            DropRange { id: EGG, lo: 0, hi: 1 },
        ],
        "mossback" => &[
            DropRange { id: MOSSROCK, lo: 1, hi: 2 },
            DropRange { id: VINE, lo: 0, hi: 2 },
        ],
        "gloomling" => &[DropRange { id: GLOOM, lo: 1, hi: 2 }],
        "brute" => &[
            DropRange { id: GLOOM, lo: 2, hi: 4 },
            DropRange { id: EMBERITE, lo: 0, hi: 2 },
        ],
        "skywhale" => &[DropRange { id: CLOUDSTUFF, lo: 1, hi: 2 }],
        "fairy" => &[DropRange { id: GLIMMER, lo: 0, hi: 1 }],
        "skyjelly" => &[DropRange { id: FLUFF, lo: 0, hi: 2 }],
        "cloudray" => &[DropRange { id: PLUME, lo: 0, hi: 2 }],
        "mossturtle" => &[
            DropRange { id: MOSSROCK, lo: 1, hi: 2 },
            DropRange { id: SPROUT, lo: 0, hi: 2 },
        ],
        "crystalbeetle" => &[DropRange { id: CRYSTAL, lo: 0, hi: 1 }],
        "islekit" => &[DropRange { id: FLUFF, lo: 0, hi: 1 }],
        _ => &[],
    }
}

/// Inclusive `lo..=hi` from a 0..1 roll, matching `random.randint`.
pub fn roll_count(lo: u16, hi: u16, roll: f32) -> u16 {
    if hi < lo {
        return 0;
    }
    let span = (hi - lo) as f32 + 1.0;
    let n = lo as f32 + (roll.clamp(0.0, 0.999_999) * span).floor();
    (n as u16).clamp(lo, hi)
}

/// Roll every drop for `kind`. `salt` seeds the per-item rolls.
pub fn roll_drops(kind: &str, salt: u32) -> Vec<(u16, u16)> {
    let mut out = Vec::new();
    for (i, drop) in drop_table(kind).iter().enumerate() {
        let mix = salt.wrapping_mul(1664525).wrapping_add(1013904223).wrapping_add(i as u32 * 97);
        let roll = (mix >> 8) as f32 / 16_777_216.0;
        let n = roll_count(drop.lo, drop.hi, roll);
        if n > 0 && drop.id != 0 {
            out.push((drop.id, n));
        }
    }
    out
}

/// Distance along the look ray to the mob body, or `None` on a miss.
/// Matches Python `Mob.hit_test`.
pub fn mob_hit_t(mob: &Mob, ox: f64, oy: f64, oz: f64, dx: f64, dy: f64, dz: f64, reach: f64) -> Option<f64> {
    if !mob.hittable() {
        return None;
    }
    let cx = mob.x;
    let cy = mob.y + (mob.height * mob.scale) as f64 * 0.5;
    let cz = mob.z;
    let rad = (mob.radius.max(mob.height * 0.5) * mob.scale) as f64 + 0.1;
    let lx = cx - ox;
    let ly = cy - oy;
    let lz = cz - oz;
    let t = lx * dx + ly * dy + lz * dz;
    if t < 0.0 || t > reach + rad {
        return None;
    }
    let d2 = lx * lx + ly * ly + lz * lz - t * t;
    if d2 > rad * rad {
        return None;
    }
    Some((t - (rad * rad - d2).max(0.0).sqrt()).max(0.0))
}

/// Nearest huntable mob along the aim ray, if any.
pub fn nearest_mob<'a>(
    mobs: impl IntoIterator<Item = &'a Mob>,
    ox: f64,
    oy: f64,
    oz: f64,
    dx: f64,
    dy: f64,
    dz: f64,
    reach: f64,
) -> Option<(u64, f64)> {
    let mut best: Option<(u64, f64)> = None;
    for mob in mobs {
        let Some(t) = mob_hit_t(mob, ox, oy, oz, dx, dy, dz, reach) else { continue };
        if t > reach {
            continue;
        }
        if best.map(|(_, bt)| t < bt).unwrap_or(true) {
            best = Some((mob.id, t));
        }
    }
    best
}

/// Raycast blocks and mobs. The nearer hit along the aim ray wins.
pub fn select_aim<W: Cells + ?Sized>(
    world: &W,
    mobs: &[Mob],
    ox: f64,
    oy: f64,
    oz: f64,
    dx: f64,
    dy: f64,
    dz: f64,
    reach: f64,
) -> AimHit {
    let (block, _, block_t) = raycast_along(world, ox, oy, oz, dx, dy, dz, reach, true);
    let mob = nearest_mob(mobs.iter(), ox, oy, oz, dx, dy, dz, reach);
    match (mob, block, block_t) {
        (Some((id, t)), Some(_), Some(bt)) if t < bt => AimHit::Mob { id, t },
        (Some((id, t)), None, _) => AimHit::Mob { id, t },
        (_, Some((q, r, y)), Some(t)) => AimHit::Block { q, r, y, t },
        _ => AimHit::None,
    }
}

/// Apply a player strike: damage, hurt flash, knockback, invulnerability, panic.
/// Returns `true` when the hit landed.
pub fn strike(mob: &mut Mob, amount: f32, from_x: f64, from_z: f64) -> bool {
    if !mob.hittable() || mob.invuln > 0.0 {
        return false;
    }
    mob.hurt_from(amount, from_x, from_z);
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::materials::id;
    use crate::mobs::{kind_stats, Mob};

    struct Air;
    impl Cells for Air {
        fn get(&self, _q: i64, _r: i64, _y: i32) -> u8 {
            0
        }
    }

    struct Wall;
    impl Cells for Wall {
        fn get(&self, q: i64, _r: i64, y: i32) -> u8 {
            if q == 2 && y == 12 { id::STONE } else { 0 }
        }
    }

    #[test]
    fn python_hp_table_matches_kind_stats() {
        let rows = [
            ("woolhop", 8.0),
            ("pebblebeak", 4.0),
            ("mossback", 14.0),
            ("gloomling", 10.0),
            ("brute", 26.0),
            ("skywhale", 40.0),
            ("fairy", 2.0),
            ("skyjelly", 6.0),
            ("cloudray", 10.0),
            ("mossturtle", 16.0),
            ("crystalbeetle", 5.0),
            ("islekit", 4.0),
        ];
        for (kind, hp) in rows {
            assert_eq!(kind_stats(kind).0, hp, "{kind}");
            let mob = Mob::new(kind, 0.0, 10.0, 0.0, 0.0);
            assert_eq!(mob.hp, hp);
            assert_eq!(mob.max_hp, hp);
        }
    }

    #[test]
    fn damage_is_bare_hand_then_tools_then_blades() {
        assert!((held_damage(0) - 1.0).abs() < 1e-6);
        assert!((held_damage(266) - 1.0).abs() < 1e-6, "berries are not a weapon");
        let pick = held_damage(274);
        let axe = held_damage(275);
        let blade = held_damage(277);
        let aether_blade = held_damage(293);
        assert!(pick > 1.0, "wooden pick {pick}");
        assert!(axe > pick, "hatchet {axe} vs pick {pick}");
        assert!(blade > axe, "blade {blade} vs hatchet {axe}");
        assert!(aether_blade > blade, "aetherite blade {aether_blade}");
        assert!((held_damage(274) - 2.0).abs() < 1e-5);
        assert!((held_damage(277) - 4.5).abs() < 1e-5);
        assert!((held_damage(293) - 9.3).abs() < 1e-5);
        assert!((craft::damage_of(277) - 4.5).abs() < 1e-5);
    }

    #[test]
    fn woolhop_always_drops_fluff_and_raw_hopmeat() {
        for salt in 0..40 {
            let drops = roll_drops("woolhop", salt);
            let fluff: u16 = drops.iter().filter(|d| d.0 == FLUFF).map(|d| d.1).sum();
            let meat: u16 = drops.iter().filter(|d| d.0 == HOPMEAT).map(|d| d.1).sum();
            assert!((1..=2).contains(&fluff), "fluff {fluff} salt {salt}");
            assert!((1..=2).contains(&meat), "hopmeat {meat} salt {salt}");
        }
        assert!(drop_table("gloomling").iter().any(|d| d.id == GLOOM));
        assert!(drop_table("brute").iter().any(|d| d.id == EMBERITE));
        assert!(drop_table("skywhale").iter().any(|d| d.id == CLOUDSTUFF));
        assert!(drop_table("fairy").iter().any(|d| d.id == GLIMMER));
        assert!(drop_table("guide").is_empty());
    }

    #[test]
    fn strike_reduces_hp_then_kills_and_starts_death() {
        let mut hop = Mob::new("woolhop", 0.0, 10.0, 2.0, 0.0);
        hop.id = 3;
        assert!(strike(&mut hop, 3.0, 0.0, 0.0));
        assert!((hop.hp - 5.0).abs() < 1e-5);
        assert!(hop.hurt > 0.0);
        assert!(hop.invuln > 0.0);
        assert!(hop.panic >= 3.0);
        assert!(hop.vz > 0.0 || hop.vx.abs() > 0.0, "knockback");
        assert!(!strike(&mut hop, 3.0, 0.0, 0.0), "invulnerable");
        assert!((hop.hp - 5.0).abs() < 1e-5);
        hop.invuln = 0.0;
        assert!(strike(&mut hop, 5.0, 0.0, 0.0));
        assert!(hop.hp <= 0.0);
        assert!(hop.dying());
        assert!(hop.alive, "death animation keeps the body");
        hop.tick_death(DEATH_SECS + 0.01);
        assert!(!hop.alive);
        assert!(hop.drops_ready);
    }

    #[test]
    fn nearest_target_prefers_the_closer_of_mob_or_block() {
        let mut hop = Mob::new("woolhop", 0.0, 10.0, -3.0, 0.0);
        hop.id = 9;
        // Eye at origin looking toward -z. Woolhop sits 3 m ahead; no block.
        let aim = select_aim(&Air, &[hop.clone()], 0.0, 10.5, 0.0, 0.0, 0.0, -1.0, 8.0);
        match aim {
            AimHit::Mob { id, t } => {
                assert_eq!(id, 9);
                assert!(t < 4.0, "mob t {t}");
            }
            other => panic!("expected mob, got {other:?}"),
        }

        // Stone wall at q=2 is about x≈3. Looking +x, wall is nearer than a mob behind it.
        hop.x = 6.0;
        hop.y = 12.0 * crate::config::LAYER;
        hop.z = 0.0;
        let eye_y = hop.y + 0.5;
        let behind = select_aim(&Wall, &[hop.clone()], 0.0, eye_y, 0.0, 1.0, 0.0, 0.0, 8.0);
        match behind {
            AimHit::Block { q, .. } => assert_eq!(q, 2),
            other => panic!("block in front should win, got {other:?}"),
        }

        hop.x = 1.2;
        let front = select_aim(&Wall, &[hop], 0.0, eye_y, 0.0, 1.0, 0.0, 0.0, 8.0);
        match front {
            AimHit::Mob { id, .. } => assert_eq!(id, 9),
            other => panic!("mob in front should win, got {other:?}"),
        }
    }

    #[test]
    fn guides_are_not_hunted() {
        let mut guide = Mob::guide("Willow", "Hello", 0.0, 10.0, -2.0);
        guide.id = 1;
        assert!(mob_hit_t(&guide, 0.0, 10.8, 0.0, 0.0, 0.0, -1.0, 8.0).is_none());
        assert!(!strike(&mut guide, 9.0, 0.0, 0.0));
        assert!(guide.alive);
        assert_eq!(guide.hp, 20.0);
    }
}
