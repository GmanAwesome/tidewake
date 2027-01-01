//! Per-species goal ticks.
pub(crate) mod woolhop;
pub(crate) mod pebblebeak;
pub(crate) mod mossback;
pub(crate) mod mossturtle;
pub(crate) mod crystalbeetle;
pub(crate) mod islekit;
pub(crate) mod gloomling;
pub(crate) mod brute;
pub(crate) mod skywhale;
pub(crate) mod cloudray;
pub(crate) mod skyjelly;
pub(crate) mod fairy;
pub(crate) mod guide;

use crate::mobs::Mob;
use crate::player::Cells;
use crate::mob_ai::{Drive, HerdMate, MobSense, Species};

pub(crate) fn tick<W: Cells + ?Sized>(
    mob: &mut Mob,
    dt: f32,
    world: &W,
    sense: &MobSense,
    herd: &[HerdMate],
) -> Drive {
    match mob.species {
        Species::Woolhop => woolhop::woolhop(mob, dt, world, sense, herd),
        Species::Pebblebeak => pebblebeak::pebblebeak(mob, dt, world, sense),
        Species::Mossback => mossback::mossback(mob, dt, world, sense),
        Species::Mossturtle => mossturtle::mossturtle(mob, dt, world, sense),
        Species::Crystalbeetle => crystalbeetle::crystalbeetle(mob, dt, world, sense),
        Species::Islekit => islekit::islekit(mob, dt, world, sense),
        Species::Gloomling => gloomling::gloomling(mob, dt, world, sense),
        Species::Brute => brute::brute(mob, dt, sense),
        Species::Skywhale => skywhale::skywhale(mob, dt, world, sense, herd),
        Species::Cloudray => cloudray::cloudray(mob, dt, world, sense, herd),
        Species::Skyjelly => skyjelly::skyjelly(mob, dt, world, sense, herd),
        Species::Fairy => fairy::fairy(mob, dt, world, sense),
        Species::Guide => guide::guide(mob, dt, world, sense, herd),
    }
}
