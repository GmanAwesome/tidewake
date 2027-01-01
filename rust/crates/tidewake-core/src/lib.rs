//! Tidewake 2.1 simulation core: hex world, v6 generator, and the systems around them.
//!
//! The Python package remains the spec. This crate has no window and no GPU.

pub mod bag;
pub mod biomes;
pub mod cache;
pub mod chunk;
pub mod columns;
pub mod combat;
pub mod config;
pub mod farm;
pub mod fish;
pub mod grand;
pub mod craft;
pub mod drops;
pub mod glimmer;
pub mod hex;
pub mod lesson;
pub mod materials;
pub mod mine;
pub mod mob_ai;
pub mod mobs;
pub mod player;
pub mod noise;
pub mod path;
pub mod pyrandom;
pub mod rescue;
pub mod strata;
pub mod updraft;
pub mod save;
pub mod settings;
pub mod stream;
pub mod stations;
pub mod showpieces;
pub mod structures;
pub mod tide;
pub mod tiers;
pub mod trees;

pub use columns::{size_class, Column, Generator, SizeClass};

pub use config::VERSION;
