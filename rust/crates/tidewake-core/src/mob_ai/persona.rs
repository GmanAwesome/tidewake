//! Stable per-individual personality, derived from `(world_seed, mob.id)`.
//!
//! Nothing here is saved: the same id in the same sky always rebuilds the same
//! persona after a load.

use super::Species;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Quirk {
    Grazer,
    Skittish,
    Wanderer,
    PeckLoop,
    Homebody,
    Shellshy,
    Gleam,
    Stalker,
    Flanker,
    Lurker,
    Bruiser,
    Banker,
    Pairflyer,
    Drifter,
    FlowerLover,
    Host,
}

#[derive(Clone, Copy, Debug)]
pub struct Persona {
    pub seed: u64,
    pub speed_mul: f32,
    pub turn_mul: f32,
    pub curiosity: f32,
    pub boldness: f32,
    pub idle_mul: f32,
    pub wander_radius: f32,
    pub sociability: f32,
    pub handedness: f32,
    pub quirk: Quirk,
    /// Rare woolhop-only trait: now and then trail the player. Never set on other species.
    pub follows_player: bool,
    pub size_mul: f32,
    pub tint_value: f32,
    pub tint_hue: f32,
    pub gait_mul: f32,
    pub bob_mul: f32,
    pub anim_phase: f32,
}

impl Default for Persona {
    fn default() -> Self {
        Self::from_seed(0, 1, Species::Woolhop)
    }
}

impl Persona {
    pub fn from_seed(world_seed: u64, id: u64, species: Species) -> Self {
        let seed = hash_pair(world_seed, id);
        let u = |salt: u32| unit(seed, salt);
        let quirks = quirks_for(species);
        let quirk = quirks[(u(11) * quirks.len() as f32) as usize % quirks.len()];
        Self {
            seed,
            speed_mul: 0.8 + u(1) * 0.4,
            turn_mul: 0.7 + u(2) * 0.6,
            curiosity: u(3),
            boldness: u(4),
            idle_mul: 0.6 + u(5) * 1.4,
            wander_radius: 4.0 + u(6) * 10.0,
            sociability: u(7),
            handedness: if u(8) < 0.5 { -1.0 } else { 1.0 },
            quirk,
            follows_player: species == Species::Woolhop && u(23) < 0.05,
            size_mul: 0.9 + u(12) * 0.2,
            tint_value: (u(13) - 0.5) * 0.12,
            tint_hue: (u(14) - 0.5) * 0.06,
            gait_mul: 0.85 + u(15) * 0.30,
            bob_mul: 0.7 + u(16) * 0.6,
            anim_phase: u(17) * std::f32::consts::TAU,
        }
    }

    pub fn spawn_yaw(world_seed: u64, id: u64) -> f32 {
        unit(hash_pair(world_seed, id), 21) * std::f32::consts::TAU
    }

    pub fn spawn_idle(world_seed: u64, id: u64) -> f32 {
        0.15 + unit(hash_pair(world_seed, id), 22) * 1.4
    }
}

fn quirks_for(species: Species) -> &'static [Quirk] {
    match species {
        Species::Woolhop => &[Quirk::Grazer, Quirk::Skittish, Quirk::Wanderer],
        Species::Pebblebeak => &[Quirk::PeckLoop, Quirk::Wanderer, Quirk::Homebody],
        Species::Mossback => &[Quirk::Homebody, Quirk::Grazer, Quirk::Wanderer],
        Species::Mossturtle => &[Quirk::Shellshy, Quirk::Homebody, Quirk::Grazer],
        Species::Crystalbeetle => &[Quirk::Gleam, Quirk::Skittish, Quirk::Wanderer],
        Species::Islekit => &[Quirk::Homebody, Quirk::Skittish, Quirk::Wanderer],
        Species::Gloomling => &[Quirk::Flanker, Quirk::Lurker, Quirk::Stalker],
        Species::Brute => &[Quirk::Bruiser, Quirk::Stalker, Quirk::Homebody],
        Species::Skywhale => &[Quirk::Banker, Quirk::Wanderer, Quirk::Drifter],
        Species::Cloudray => &[Quirk::Pairflyer, Quirk::Banker, Quirk::Drifter],
        Species::Skyjelly => &[Quirk::Drifter, Quirk::Homebody, Quirk::Wanderer],
        Species::Fairy => &[Quirk::FlowerLover, Quirk::Drifter, Quirk::Wanderer],
        Species::Guide => &[Quirk::Host],
    }
}

pub fn hash_pair(world_seed: u64, id: u64) -> u64 {
    let mut z = world_seed
        .wrapping_mul(0x9E37_79B9_7F4A_7C15)
        ^ id.wrapping_mul(0xBF58_476D_1CE4_E5B9)
        ^ 0x94D0_49BB_1331_11EB;
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

fn unit(seed: u64, salt: u32) -> f32 {
    let mut z = seed ^ (salt as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^= z >> 31;
    ((z >> 40) as f32) / ((1u32 << 24) as f32)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fidget {
    EarFlick,
    TailSwish,
    HeadShake,
    Sniff,
    LookAround,
    Sit,
    Lie,
}

pub fn fidgets_for(species: Species) -> &'static [(Fidget, f32)] {
    match species {
        Species::Woolhop => &[
            (Fidget::EarFlick, 1.2),
            (Fidget::Sniff, 1.0),
            (Fidget::LookAround, 1.0),
            (Fidget::TailSwish, 0.6),
            (Fidget::Sit, 0.5),
            (Fidget::Lie, 0.3),
        ],
        Species::Pebblebeak => &[
            (Fidget::HeadShake, 1.1),
            (Fidget::Sniff, 0.8),
            (Fidget::LookAround, 1.0),
            (Fidget::EarFlick, 0.4),
        ],
        Species::Islekit => &[
            (Fidget::TailSwish, 1.3),
            (Fidget::EarFlick, 1.1),
            (Fidget::Sniff, 0.9),
            (Fidget::LookAround, 0.8),
            (Fidget::Sit, 0.6),
        ],
        Species::Gloomling => &[
            (Fidget::LookAround, 1.2),
            (Fidget::HeadShake, 0.7),
            (Fidget::Sniff, 0.5),
        ],
        _ => &[
            (Fidget::LookAround, 1.0),
            (Fidget::HeadShake, 0.6),
            (Fidget::Sniff, 0.5),
            (Fidget::Sit, 0.3),
        ],
    }
}

pub fn pick_fidget(species: Species, seed: u64, tick: u32, prev: Option<Fidget>) -> Fidget {
    let table = fidgets_for(species);
    let mut total = 0.0;
    for (f, w) in table {
        if prev != Some(*f) {
            total += *w;
        }
    }
    let mut pick = unit(seed, 80 + tick % 97) * total.max(1e-3);
    for (f, w) in table {
        if prev == Some(*f) {
            continue;
        }
        if pick <= *w {
            return *f;
        }
        pick -= *w;
    }
    table[0].0
}
