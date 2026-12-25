//! Note tables and chord charts taken from tidewake/music.py (v9).
//! Generated from that module so the arrangements stay literal.

pub type Notes = &'static [(Option<i8>, f64)];

pub static LIGHT_INTRO: Notes = &[(None, 4.0), (Some(2), 1.0), (Some(3), 1.0), (Some(4), 2.0), (Some(5), 1.0), (Some(4), 0.5), (Some(3), 0.5), (Some(2), 1.0), (Some(1), 1.0), (Some(3), 0.5), (Some(4), 0.5), (Some(5), 0.5), (Some(6), 0.5), (Some(4), 2.0)];
pub static LIGHT_A: Notes = &[(Some(2), 0.5), (Some(3), 0.5), (Some(4), 1.0), (Some(4), 0.5), (Some(5), 0.5), (Some(4), 1.0), (Some(3), 0.5), (Some(2), 0.5), (Some(1), 0.5), (Some(2), 0.5), (Some(3), 0.5), (Some(5), 1.5), (Some(7), 1.0), (Some(4), 0.5), (Some(5), 0.5), (Some(6), 1.0), (Some(5), 0.5), (Some(4), 0.5), (Some(4), 1.0), (Some(4), 0.5), (Some(6), 0.5), (Some(8), 1.0), (Some(7), 0.5), (Some(6), 0.5), (Some(5), 1.5), (Some(6), 0.5), (Some(7), 1.0), (Some(4), 1.0), (Some(5), 0.5), (Some(4), 0.5), (Some(3), 0.5), (Some(2), 0.5), (Some(1), 1.0), (Some(2), 1.0), (Some(3), 0.5), (Some(2), 0.5), (Some(1), 0.5), (Some(3), 0.5), (Some(5), 1.0), (Some(4), 1.0), (Some(3), 0.5), (Some(4), 0.5), (Some(5), 0.5), (Some(6), 0.5), (Some(4), 2.0)];
pub static LIGHT_A2: Notes = &[(Some(2), 0.5), (Some(3), 0.5), (Some(4), 1.0), (Some(4), 0.5), (Some(5), 0.5), (Some(4), 1.0), (Some(3), 0.5), (Some(2), 0.5), (Some(1), 0.5), (Some(2), 0.5), (Some(3), 0.5), (Some(5), 1.5), (Some(7), 1.0), (Some(4), 0.5), (Some(5), 0.5), (Some(6), 1.0), (Some(5), 0.5), (Some(4), 0.5), (Some(4), 1.0), (Some(4), 0.5), (Some(6), 0.5), (Some(8), 1.0), (Some(7), 0.5), (Some(6), 0.5), (Some(5), 0.5), (Some(6), 0.5), (Some(7), 1.0), (Some(8), 0.5), (Some(7), 0.5), (Some(5), 1.0), (Some(3), 1.5), (Some(4), 0.5), (Some(5), 1.0), (Some(8), 1.0), (Some(7), 0.5), (Some(6), 0.5), (Some(8), 0.5), (Some(7), 0.5), (Some(6), 0.5), (Some(4), 0.5), (Some(1), 0.5), (Some(6), 0.5), (Some(7), 4.0)];
pub static LIGHT_B: Notes = &[(Some(5), 1.5), (Some(4), 0.5), (Some(2), 1.0), (Some(1), 1.0), (Some(2), 0.5), (Some(1), 0.5), (Some(-1), 1.0), (Some(1), 2.0), (Some(2), 1.5), (Some(4), 0.5), (Some(7), 1.0), (Some(6), 1.0), (Some(5), 2.0), (Some(4), 1.0), (Some(2), 1.0), (Some(7), 1.0), (Some(4), 0.5), (Some(5), 0.5), (Some(6), 1.0), (Some(5), 0.5), (Some(4), 0.5), (Some(4), 1.0), (Some(4), 0.5), (Some(6), 0.5), (Some(8), 1.0), (Some(7), 0.5), (Some(6), 0.5), (Some(5), 0.5), (Some(6), 0.5), (Some(7), 0.5), (Some(8), 0.5), (Some(9), 0.5), (Some(8), 0.5), (Some(7), 0.5), (Some(6), 0.5), (Some(4), 0.5), (Some(5), 0.5), (Some(6), 0.5), (Some(7), 0.5), (Some(8), 1.25), (None, 0.75)];

pub static DUSK_INTRO: Notes = &[(None, 4.0), (Some(4), 1.5), (Some(3), 0.5), (Some(2), 1.0), (Some(4), 1.0), (Some(5), 2.0), (Some(4), 2.0), (Some(1), 2.0), (Some(-1), 2.0)];
pub static DUSK_A: Notes = &[(Some(4), 1.5), (Some(3), 0.5), (Some(2), 1.0), (Some(4), 1.0), (Some(5), 1.5), (Some(4), 0.5), (Some(2), 2.0), (Some(5), 1.0), (Some(2), 0.5), (Some(3), 0.5), (Some(4), 1.0), (Some(3), 0.5), (Some(2), 0.5), (Some(4), 1.0), (Some(1), 0.5), (Some(2), 0.5), (Some(1), 1.0), (Some(-1), 1.0), (Some(0), 1.5), (Some(1), 0.5), (Some(2), 1.0), (Some(4), 1.0), (Some(5), 1.0), (Some(4), 1.0), (Some(5), 1.0), (Some(7), 1.0), (Some(8), 1.5), (Some(7), 0.5), (Some(5), 1.0), (Some(3), 1.0), (Some(4), 1.0), (Some(6), 1.0), (Some(4), 2.0)];
pub static DUSK_A2: Notes = &[(Some(4), 1.5), (Some(3), 0.5), (Some(2), 1.0), (Some(4), 1.0), (Some(5), 1.5), (Some(4), 0.5), (Some(2), 2.0), (Some(5), 1.0), (Some(2), 0.5), (Some(3), 0.5), (Some(4), 1.0), (Some(3), 0.5), (Some(2), 0.5), (Some(4), 1.0), (Some(1), 0.5), (Some(2), 0.5), (Some(1), 1.0), (Some(-1), 1.0), (Some(2), 1.0), (Some(4), 1.0), (Some(5), 1.0), (Some(7), 1.0), (Some(8), 1.5), (Some(7), 0.5), (Some(5), 1.0), (Some(3), 1.0), (Some(4), 0.5), (Some(6), 0.5), (Some(8), 0.5), (Some(7), 0.5), (Some(6), 0.5), (Some(4), 0.5), (Some(1), 0.5), (Some(-1), 0.5), (Some(0), 4.0)];
pub static DUSK_B: Notes = &[(Some(5), 2.0), (Some(4), 1.0), (Some(3), 1.0), (Some(4), 1.5), (Some(3), 0.5), (Some(2), 1.0), (Some(1), 1.0), (Some(2), 1.0), (Some(4), 1.0), (Some(6), 2.0), (Some(5), 3.0), (Some(4), 1.0), (Some(5), 1.0), (Some(2), 0.5), (Some(3), 0.5), (Some(4), 1.0), (Some(3), 0.5), (Some(2), 0.5), (Some(4), 1.0), (Some(4), 0.5), (Some(6), 0.5), (Some(8), 1.0), (Some(7), 0.5), (Some(6), 0.5), (Some(7), 2.0), (Some(4), 1.0), (Some(2), 1.0), (Some(1), 1.0), (Some(2), 1.0), (Some(1), 1.0), (Some(-1), 1.0)];

pub static CAVE_INTRO: Notes = &[(None, 4.0), (Some(0), 2.0), (Some(2), 1.0), (Some(4), 1.0), (Some(5), 2.0), (Some(4), 2.0), (Some(1), 2.0), (Some(-1), 2.0)];
pub static CAVE_A: Notes = &[(Some(0), 2.0), (Some(2), 1.0), (Some(4), 1.0), (Some(5), 2.0), (Some(4), 1.0), (Some(2), 1.0), (Some(3), 1.0), (Some(5), 1.0), (Some(7), 2.0), (Some(6), 2.0), (Some(4), 2.0), (Some(4), 1.0), (Some(1), 0.5), (Some(2), 0.5), (Some(3), 1.0), (Some(2), 0.5), (Some(1), 0.5), (Some(0), 1.0), (Some(0), 0.5), (Some(2), 0.5), (Some(4), 1.0), (Some(3), 0.5), (Some(2), 0.5), (Some(3), 2.0), (Some(5), 1.0), (Some(3), 1.0), (Some(1), 2.0), (Some(-1), 2.0)];
pub static CAVE_A2: Notes = &[(Some(0), 2.0), (Some(2), 1.0), (Some(4), 1.0), (Some(5), 2.0), (Some(4), 1.0), (Some(2), 1.0), (Some(3), 1.0), (Some(5), 1.0), (Some(7), 2.0), (Some(6), 2.0), (Some(4), 2.0), (Some(4), 1.0), (Some(1), 0.5), (Some(2), 0.5), (Some(3), 1.0), (Some(2), 0.5), (Some(1), 0.5), (Some(0), 1.0), (Some(0), 0.5), (Some(2), 0.5), (Some(4), 1.0), (Some(3), 0.5), (Some(2), 0.5), (Some(3), 2.0), (Some(5), 1.0), (Some(3), 1.0), (Some(1), 2.0), (Some(-1), 2.0)];
pub static CAVE_B: Notes = &[(Some(5), 2.0), (Some(7), 2.0), (Some(8), 1.5), (Some(7), 0.5), (Some(5), 2.0), (Some(4), 2.0), (Some(2), 1.0), (Some(0), 1.0), (Some(1), 2.0), (Some(4), 2.0), (Some(2), 1.5), (Some(3), 0.5), (Some(5), 2.0), (Some(5), 1.0), (Some(2), 0.5), (Some(3), 0.5), (Some(4), 1.0), (Some(3), 0.5), (Some(2), 0.5), (Some(4), 1.0), (Some(6), 1.0), (Some(8), 1.0), (Some(6), 1.0), (Some(7), 4.0)];

pub static REEF_INTRO: Notes = &[(None, 4.0), (Some(4), 1.0), (Some(5), 1.0), (Some(7), 2.0), (Some(6), 1.0), (Some(5), 0.5), (Some(4), 0.5), (Some(2), 1.0), (Some(4), 1.0), (Some(1), 0.5), (Some(2), 0.5), (Some(3), 0.5), (Some(6), 0.5), (Some(4), 2.0)];
pub static REEF_A: Notes = &[(Some(4), 0.5), (Some(4), 0.5), (Some(5), 0.5), (Some(4), 0.5), (Some(2), 1.0), (Some(0), 1.0), (Some(1), 0.5), (Some(2), 0.5), (Some(4), 1.0), (Some(6), 1.0), (Some(4), 1.0), (Some(7), 1.0), (Some(4), 0.5), (Some(5), 0.5), (Some(6), 1.0), (Some(5), 0.5), (Some(4), 0.5), (Some(4), 1.0), (Some(6), 0.5), (Some(8), 0.5), (Some(7), 1.0), (Some(6), 1.0), (Some(5), 0.5), (Some(4), 0.5), (Some(2), 0.5), (Some(4), 0.5), (Some(7), 2.0), (Some(6), 1.0), (Some(5), 0.5), (Some(4), 0.5), (Some(2), 1.0), (Some(4), 1.0), (Some(1), 1.0), (Some(1), 0.5), (Some(3), 0.5), (Some(5), 1.0), (Some(4), 0.5), (Some(3), 0.5), (Some(4), 1.0), (Some(6), 1.0), (Some(4), 2.0)];
pub static REEF_A2: Notes = &[(Some(4), 0.5), (Some(4), 0.5), (Some(5), 0.5), (Some(4), 0.5), (Some(2), 1.0), (Some(0), 1.0), (Some(1), 0.5), (Some(2), 0.5), (Some(4), 1.0), (Some(6), 1.0), (Some(4), 1.0), (Some(7), 1.0), (Some(4), 0.5), (Some(5), 0.5), (Some(6), 1.0), (Some(5), 0.5), (Some(4), 0.5), (Some(4), 1.0), (Some(6), 0.5), (Some(8), 0.5), (Some(7), 1.0), (Some(6), 1.0), (Some(5), 1.5), (Some(4), 0.5), (Some(2), 1.0), (Some(5), 1.0), (Some(3), 0.5), (Some(4), 0.5), (Some(5), 1.0), (Some(8), 1.0), (Some(7), 1.0), (Some(6), 0.5), (Some(7), 0.5), (Some(8), 0.5), (Some(6), 0.5), (Some(4), 0.5), (Some(6), 0.5), (Some(8), 0.5), (Some(6), 0.5), (Some(7), 4.0)];
pub static REEF_B: Notes = &[(Some(3), 1.5), (Some(4), 0.5), (Some(5), 1.0), (Some(3), 1.0), (Some(2), 1.5), (Some(1), 0.5), (Some(0), 2.0), (Some(5), 1.0), (Some(4), 0.5), (Some(5), 0.5), (Some(7), 1.0), (Some(9), 1.0), (Some(8), 1.0), (Some(6), 1.0), (Some(4), 2.0), (Some(7), 1.0), (Some(4), 0.5), (Some(5), 0.5), (Some(6), 1.0), (Some(5), 0.5), (Some(4), 0.5), (Some(6), 0.5), (Some(7), 0.5), (Some(8), 0.5), (Some(9), 0.5), (Some(8), 0.5), (Some(7), 0.5), (Some(6), 0.5), (Some(4), 0.5), (Some(4), 0.5), (Some(6), 0.5), (Some(8), 0.5), (Some(9), 0.5), (Some(10), 0.5), (Some(9), 0.5), (Some(8), 0.5), (Some(6), 0.5), (Some(4), 0.5), (Some(5), 0.5), (Some(6), 0.5), (Some(7), 0.5), (Some(8), 1.25), (None, 0.75)];

pub static WIND_INTRO: Notes = &[(Some(0), 0.5), (Some(0), 0.5), (Some(1), 0.5), (Some(2), 0.5), (Some(4), 2.0), (Some(3), 1.0), (Some(1), 0.5), (Some(2), 0.5), (Some(3), 1.0), (Some(6), 1.0), (Some(5), 1.5), (Some(4), 0.5), (Some(2), 2.0), (Some(4), 1.0), (Some(6), 1.0), (Some(8), 1.5), (None, 0.5)];
pub static WIND_A: Notes = &[(Some(0), 0.5), (Some(0), 0.5), (Some(1), 0.5), (Some(2), 0.5), (Some(4), 1.5), (Some(2), 0.5), (Some(3), 1.0), (Some(1), 0.5), (Some(2), 0.5), (Some(3), 1.0), (Some(6), 1.0), (Some(5), 1.5), (Some(4), 0.5), (Some(2), 1.0), (Some(0), 1.0), (Some(4), 1.0), (Some(1), 0.5), (Some(2), 0.5), (Some(3), 1.0), (Some(2), 0.5), (Some(1), 0.5), (Some(0), 1.0), (Some(0), 0.5), (Some(2), 0.5), (Some(4), 1.0), (Some(3), 0.5), (Some(2), 0.5), (Some(1), 1.5), (Some(2), 0.5), (Some(3), 1.0), (Some(6), 1.0), (Some(5), 1.0), (Some(3), 0.5), (Some(5), 0.5), (Some(7), 1.0), (Some(5), 1.0), (Some(4), 1.0), (Some(6), 1.0), (Some(8), 2.0)];
pub static WIND_A2: Notes = &[(Some(0), 0.5), (Some(0), 0.5), (Some(1), 0.5), (Some(2), 0.5), (Some(4), 1.5), (Some(2), 0.5), (Some(3), 1.0), (Some(1), 0.5), (Some(2), 0.5), (Some(3), 1.0), (Some(6), 1.0), (Some(5), 1.5), (Some(4), 0.5), (Some(2), 1.0), (Some(0), 1.0), (Some(4), 1.0), (Some(1), 0.5), (Some(2), 0.5), (Some(3), 1.0), (Some(2), 0.5), (Some(1), 0.5), (Some(2), 1.0), (Some(4), 1.0), (Some(6), 1.0), (Some(9), 1.0), (Some(7), 1.5), (Some(5), 0.5), (Some(3), 1.0), (Some(5), 1.0), (Some(4), 0.5), (Some(6), 0.5), (Some(8), 0.5), (Some(6), 0.5), (Some(4), 0.5), (Some(1), 0.5), (Some(-1), 0.5), (Some(1), 0.5), (Some(0), 4.0)];
pub static WIND_B: Notes = &[(Some(4), 2.0), (Some(2), 1.0), (Some(0), 1.0), (Some(5), 1.5), (Some(4), 0.5), (Some(2), 2.0), (Some(3), 1.0), (Some(1), 1.0), (Some(3), 1.0), (Some(6), 1.0), (Some(4), 3.0), (Some(2), 1.0), (Some(7), 1.0), (Some(4), 0.5), (Some(5), 0.5), (Some(6), 1.0), (Some(5), 0.5), (Some(4), 0.5), (Some(2), 1.0), (Some(2), 0.5), (Some(4), 0.5), (Some(6), 1.0), (Some(5), 0.5), (Some(4), 0.5), (Some(4), 0.5), (Some(6), 0.5), (Some(8), 0.5), (Some(6), 0.5), (Some(4), 1.0), (Some(1), 1.0), (Some(4), 1.0), (Some(6), 1.0), (Some(8), 1.0), (Some(6), 1.0)];

pub static EMBER_INTRO: Notes = &[(None, 4.0), (Some(2), 1.5), (Some(4), 0.5), (Some(5), 2.0), (Some(3), 2.0), (Some(5), 2.0), (Some(4), 2.0), (Some(1), 2.0)];
pub static EMBER_A: Notes = &[(Some(2), 1.5), (Some(1), 0.5), (Some(0), 1.0), (Some(2), 1.0), (Some(1), 1.5), (Some(2), 0.5), (Some(4), 2.0), (Some(5), 1.0), (Some(4), 0.5), (Some(5), 0.5), (Some(7), 1.0), (Some(5), 1.0), (Some(3), 3.0), (Some(2), 0.5), (Some(3), 0.5), (Some(4), 1.0), (Some(1), 0.5), (Some(2), 0.5), (Some(3), 1.0), (Some(2), 0.5), (Some(1), 0.5), (Some(1), 1.5), (Some(2), 0.5), (Some(4), 1.0), (Some(6), 1.0), (Some(5), 1.0), (Some(3), 1.0), (Some(1), 1.0), (Some(3), 1.0), (Some(4), 2.0), (Some(6), 1.0), (Some(4), 1.0)];
pub static EMBER_A2: Notes = &[(Some(2), 1.5), (Some(1), 0.5), (Some(0), 1.0), (Some(2), 1.0), (Some(1), 1.5), (Some(2), 0.5), (Some(4), 2.0), (Some(5), 1.0), (Some(4), 0.5), (Some(5), 0.5), (Some(7), 1.0), (Some(5), 1.0), (Some(3), 3.0), (Some(2), 0.5), (Some(3), 0.5), (Some(7), 1.5), (Some(6), 0.5), (Some(5), 1.0), (Some(2), 1.0), (Some(1), 1.0), (Some(1), 0.5), (Some(3), 0.5), (Some(5), 1.0), (Some(4), 0.5), (Some(3), 0.5), (Some(4), 1.0), (Some(6), 1.0), (Some(8), 1.0), (Some(6), 1.0), (Some(7), 4.0)];
pub static EMBER_B: Notes = &[(Some(2), 2.0), (Some(0), 2.0), (Some(5), 1.5), (Some(3), 0.5), (Some(0), 2.0), (Some(4), 1.0), (Some(2), 1.0), (Some(4), 1.0), (Some(7), 1.0), (Some(6), 2.0), (Some(4), 2.0), (Some(7), 1.0), (Some(4), 0.5), (Some(5), 0.5), (Some(6), 1.0), (Some(5), 0.5), (Some(4), 0.5), (Some(6), 1.5), (Some(5), 0.5), (Some(3), 1.0), (Some(1), 1.0), (Some(4), 1.0), (Some(6), 1.0), (Some(8), 2.0), (Some(4), 1.0), (Some(6), 0.5), (Some(5), 0.5), (Some(4), 1.0), (Some(1), 1.0)];

pub static FIRST_INTRO: Notes = &[(None, 6.0), (Some(0), 1.0), (Some(2), 1.0), (Some(4), 2.0), (Some(5), 1.0), (Some(4), 0.5), (Some(2), 0.5), (Some(0), 2.0), (Some(4), 2.0)];
pub static FIRST_A: Notes = &[(Some(0), 1.0), (Some(2), 0.5), (Some(4), 0.5), (Some(5), 1.0), (Some(4), 1.0), (Some(2), 1.0), (Some(0), 1.0), (Some(2), 2.0), (Some(7), 1.0), (Some(4), 0.5), (Some(5), 0.5), (Some(6), 1.0), (Some(5), 0.5), (Some(4), 0.5), (Some(4), 1.0), (Some(2), 0.5), (Some(0), 0.5), (Some(2), 1.0), (Some(4), 1.0), (Some(0), 1.0), (Some(0), 0.5), (Some(2), 0.5), (Some(4), 1.0), (Some(3), 0.5), (Some(2), 0.5), (Some(5), 1.0), (Some(4), 0.5), (Some(5), 0.5), (Some(7), 1.0), (Some(5), 1.0), (Some(4), 2.0), (Some(2), 1.0), (Some(0), 1.0), (None, 4.0)];
pub static FIRST_A2: Notes = &[(Some(0), 1.0), (Some(2), 0.5), (Some(4), 0.5), (Some(5), 1.0), (Some(4), 1.0), (Some(2), 1.0), (Some(0), 1.0), (Some(2), 2.0), (Some(7), 1.0), (Some(4), 0.5), (Some(5), 0.5), (Some(6), 1.0), (Some(5), 0.5), (Some(4), 0.5), (Some(4), 1.0), (Some(2), 0.5), (Some(5), 1.5), (Some(4), 0.5), (Some(2), 1.0), (Some(5), 1.0), (Some(4), 1.0), (Some(4), 0.5), (Some(6), 0.5), (Some(8), 1.0), (Some(7), 0.5), (Some(6), 0.5), (Some(5), 1.0), (Some(7), 1.0), (Some(4), 2.0), (Some(0), 2.0), (None, 4.5)];
pub static FIRST_B: Notes = &[(Some(5), 2.0), (Some(4), 1.0), (Some(2), 1.0), (Some(0), 2.0), (Some(4), 2.0), (Some(5), 1.0), (Some(2), 0.5), (Some(3), 0.5), (Some(4), 1.0), (Some(3), 0.5), (Some(2), 0.5), (Some(4), 1.0), (Some(6), 1.0), (Some(7), 2.0), (Some(5), 1.0), (Some(4), 1.0), (Some(2), 1.0), (Some(0), 1.0), (Some(2), 2.0), (Some(4), 2.0), (None, 8.0)];

pub static UNDER_INTRO: Notes = &[(None, 4.0), (Some(0), 2.0), (Some(2), 2.0), (Some(3), 2.0), (Some(2), 1.0), (Some(0), 1.0), (Some(-2), 2.0), (Some(0), 2.0)];
pub static UNDER_A: Notes = &[(Some(0), 2.0), (Some(3), 1.0), (Some(2), 1.0), (Some(0), 1.5), (Some(-2), 0.5), (Some(0), 2.0), (Some(5), 1.0), (Some(2), 0.5), (Some(3), 0.5), (Some(4), 1.0), (Some(3), 0.5), (Some(2), 0.5), (Some(3), 2.0), (Some(2), 1.0), (Some(0), 1.0), (Some(2), 1.5), (Some(3), 0.5), (Some(5), 2.0), (Some(3), 1.0), (Some(2), 1.0), (Some(0), 2.0), (Some(0), 1.0), (Some(0), 0.5), (Some(2), 0.5), (Some(4), 1.0), (Some(3), 0.5), (Some(2), 0.5), (Some(0), 2.0), (None, 2.0)];
pub static UNDER_A2: Notes = &[(Some(0), 2.0), (Some(3), 1.0), (Some(2), 1.0), (Some(0), 1.5), (Some(-2), 0.5), (Some(0), 2.0), (Some(5), 1.0), (Some(2), 0.5), (Some(3), 0.5), (Some(4), 1.0), (Some(3), 0.5), (Some(2), 0.5), (Some(3), 2.0), (Some(2), 1.0), (Some(5), 2.0), (Some(3), 1.0), (Some(2), 1.0), (Some(0), 2.0), (Some(-2), 2.0), (Some(0), 4.0), (Some(3), 2.0), (Some(0), 2.0), (None, 1.0)];
pub static UNDER_B: Notes = &[(Some(3), 2.0), (Some(5), 2.0), (Some(7), 2.0), (Some(5), 2.0), (Some(3), 1.0), (Some(0), 0.5), (Some(1), 0.5), (Some(2), 1.0), (Some(1), 0.5), (Some(0), 0.5), (Some(2), 2.0), (Some(0), 2.0), (Some(3), 1.0), (Some(5), 1.0), (Some(3), 1.0), (Some(2), 1.0), (Some(0), 4.0), (None, 8.0)];

pub static RAIN_INTRO: Notes = &[(None, 2.0), (Some(4), 1.5), (Some(3), 0.5), (Some(2), 2.0), (Some(0), 2.0), (Some(2), 1.0), (Some(3), 1.0), (Some(4), 2.0), (Some(2), 2.0), (Some(0), 2.0)];
pub static RAIN_A: Notes = &[(Some(4), 1.5), (Some(3), 0.5), (Some(2), 1.0), (Some(0), 1.0), (Some(2), 1.5), (Some(3), 0.5), (Some(4), 2.0), (Some(5), 1.0), (Some(2), 0.5), (Some(3), 0.5), (Some(4), 1.0), (Some(3), 0.5), (Some(2), 0.5), (Some(4), 1.0), (Some(2), 1.0), (Some(0), 1.0), (Some(2), 1.0), (Some(3), 2.0), (Some(2), 1.0), (Some(0), 1.0), (Some(2), 1.0), (Some(2), 0.5), (Some(4), 0.5), (Some(6), 1.0), (Some(5), 0.5), (Some(4), 0.5), (Some(4), 1.0), (Some(3), 1.0), (Some(2), 1.0), (Some(0), 1.0), (None, 4.0)];
pub static RAIN_A2: Notes = &[(Some(4), 1.5), (Some(3), 0.5), (Some(2), 1.0), (Some(0), 1.0), (Some(2), 1.5), (Some(3), 0.5), (Some(4), 2.0), (Some(5), 1.0), (Some(2), 0.5), (Some(3), 0.5), (Some(4), 1.0), (Some(3), 0.5), (Some(2), 0.5), (Some(4), 1.0), (Some(2), 1.0), (Some(0), 1.0), (Some(5), 1.5), (Some(4), 0.5), (Some(2), 1.0), (Some(0), 1.0), (Some(2), 2.0), (Some(4), 2.0), (Some(5), 2.0), (Some(4), 2.0), (None, 5.0)];
pub static RAIN_B: Notes = &[(Some(5), 2.0), (Some(3), 2.0), (Some(4), 2.0), (Some(2), 2.0), (Some(7), 1.0), (Some(4), 0.5), (Some(5), 0.5), (Some(6), 1.0), (Some(5), 0.5), (Some(4), 0.5), (Some(5), 1.0), (Some(4), 1.0), (Some(2), 2.0), (Some(0), 2.0), (Some(2), 2.0), (None, 12.0)];

pub static HIGH_INTRO: Notes = &[(None, 4.0), (Some(4), 1.0), (Some(5), 1.0), (Some(7), 2.0), (Some(6), 1.0), (Some(4), 1.0), (Some(2), 2.0), (Some(4), 2.0), (Some(0), 2.0)];
pub static HIGH_A: Notes = &[(Some(4), 0.5), (Some(5), 0.5), (Some(7), 1.0), (Some(7), 0.5), (Some(9), 0.5), (Some(7), 1.0), (Some(5), 1.0), (Some(4), 1.0), (Some(2), 2.0), (Some(7), 1.0), (Some(4), 0.5), (Some(5), 0.5), (Some(6), 1.0), (Some(5), 0.5), (Some(4), 0.5), (Some(4), 1.0), (Some(6), 1.0), (Some(7), 2.0), (Some(4), 1.0), (Some(4), 0.5), (Some(6), 0.5), (Some(8), 1.0), (Some(7), 0.5), (Some(6), 0.5), (Some(5), 1.0), (Some(4), 0.5), (Some(2), 0.5), (Some(0), 1.0), (Some(2), 1.0), (Some(4), 2.0), (Some(7), 1.0), (Some(4), 1.0), (None, 4.0)];
pub static HIGH_A2: Notes = &[(Some(4), 0.5), (Some(5), 0.5), (Some(7), 1.0), (Some(7), 0.5), (Some(9), 0.5), (Some(7), 1.0), (Some(5), 1.0), (Some(4), 1.0), (Some(2), 2.0), (Some(7), 1.0), (Some(4), 0.5), (Some(5), 0.5), (Some(6), 1.0), (Some(5), 0.5), (Some(4), 0.5), (Some(4), 1.0), (Some(5), 1.0), (Some(7), 1.0), (Some(9), 1.0), (Some(7), 1.0), (Some(4), 1.0), (Some(4), 0.5), (Some(6), 0.5), (Some(8), 1.0), (Some(7), 0.5), (Some(6), 0.5), (Some(5), 1.0), (Some(7), 1.0), (Some(4), 2.0), (Some(0), 2.0), (None, 5.0)];
pub static HIGH_B: Notes = &[(Some(9), 2.0), (Some(7), 1.0), (Some(5), 1.0), (Some(4), 2.0), (Some(2), 2.0), (Some(5), 1.0), (Some(2), 0.5), (Some(3), 0.5), (Some(4), 1.0), (Some(3), 0.5), (Some(2), 0.5), (Some(4), 1.0), (Some(6), 1.0), (Some(7), 2.0), (Some(5), 2.0), (Some(4), 2.0), (None, 12.0)];

pub static LIGHT_CH_INTRO: &[i32] = &[0, 0, 3, 4];
pub static LIGHT_CH_A: &[i32] = &[0, 5, 3, 4, 0, 5, 1, 4];
pub static LIGHT_CH_A2: &[i32] = &[0, 5, 3, 4, 3, 1, 4, 0];
pub static LIGHT_CH_B: &[i32] = &[1, 4, 0, 5, 3, 4, 2, 99];

pub static DUSK_CH_INTRO: &[i32] = &[0, 0, 5, 4];
pub static DUSK_CH_A: &[i32] = &[0, 5, 3, 4, 0, 5, 3, 4];
pub static DUSK_CH_A2: &[i32] = &[0, 5, 3, 4, 5, 3, 4, 0];
pub static DUSK_CH_B: &[i32] = &[3, 4, 2, 5, 1, 4, 0, 99];

pub static CAVE_CH_INTRO: &[i32] = &[0, 0, 3, 4];
pub static CAVE_CH_A: &[i32] = &[0, 5, 3, 4, 0, 5, 3, 4];
pub static CAVE_CH_A2: &[i32] = &[0, 5, 3, 4, 0, 5, 3, 4];
pub static CAVE_CH_B: &[i32] = &[5, 3, 0, 4, 5, 3, 4, 0];

pub static REEF_CH_INTRO: &[i32] = &[0, 3, 0, 4];
pub static REEF_CH_A: &[i32] = &[0, 2, 3, 4, 0, 2, 1, 4];
pub static REEF_CH_A2: &[i32] = &[0, 2, 3, 4, 5, 1, 4, 0];
pub static REEF_CH_B: &[i32] = &[3, 0, 5, 4, 3, 6, 4, 99];

pub static WIND_CH_INTRO: &[i32] = &[0, 6, 5, 4];
pub static WIND_CH_A: &[i32] = &[0, 6, 5, 4, 0, 6, 3, 4];
pub static WIND_CH_A2: &[i32] = &[0, 6, 5, 4, 2, 3, 4, 0];
pub static WIND_CH_B: &[i32] = &[0, 5, 6, 2, 3, 5, 4, 99];

pub static EMBER_CH_INTRO: &[i32] = &[0, 5, 3, 4];
pub static EMBER_CH_A: &[i32] = &[0, 4, 5, 3, 0, 4, 1, 4];
pub static EMBER_CH_A2: &[i32] = &[0, 4, 5, 3, 5, 1, 4, 0];
pub static EMBER_CH_B: &[i32] = &[5, 3, 0, 4, 5, 6, 4, 99];

pub static FIRST_CH_INTRO: &[i32] = &[0, 5, 3, 4];
pub static FIRST_CH_A: &[i32] = &[0, 4, 5, 3, 0, 4, 1, 4];
pub static FIRST_CH_A2: &[i32] = &[0, 4, 5, 3, 5, 1, 4, 0];
pub static FIRST_CH_B: &[i32] = &[5, 3, 0, 4, 5, 1, 4, 99];

pub static UNDER_CH_INTRO: &[i32] = &[0, 6, 5, 4];
pub static UNDER_CH_A: &[i32] = &[0, 6, 5, 3, 0, 6, 4, 0];
pub static UNDER_CH_A2: &[i32] = &[0, 6, 5, 3, 2, 4, 6, 0];
pub static UNDER_CH_B: &[i32] = &[3, 0, 5, 4, 6, 5, 4, 99];

pub static RAIN_CH_INTRO: &[i32] = &[0, 6, 5, 4];
pub static RAIN_CH_A: &[i32] = &[0, 6, 3, 4, 0, 5, 6, 4];
pub static RAIN_CH_A2: &[i32] = &[0, 6, 3, 4, 5, 1, 4, 0];
pub static RAIN_CH_B: &[i32] = &[5, 3, 0, 4, 6, 5, 4, 99];

pub static HIGH_CH_INTRO: &[i32] = &[0, 4, 5, 0];
pub static HIGH_CH_A: &[i32] = &[0, 4, 5, 3, 0, 4, 1, 4];
pub static HIGH_CH_A2: &[i32] = &[0, 4, 5, 3, 5, 1, 4, 0];
pub static HIGH_CH_B: &[i32] = &[4, 0, 5, 3, 4, 1, 4, 99];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scale { Major, Minor }

#[derive(Clone, Copy, Debug)]
pub struct Song {
    pub name: &'static str,
    pub root: i32,
    pub mode: Scale,
    pub bpm: f64,
    pub whim: bool,
    pub form: &'static [u8],
    pub bkey_off: i32,
    pub bkey_mode: Option<Scale>,
    pub breg: i32,
    pub lead: &'static [&'static str],
    pub verb: f64,
    pub rt: f64,
    pub swing: f64,
    pub perc: f64,
    pub pad: f64,
    pub jungle: bool,
    pub lift: i32,
    pub bounce: f64,
    pub cave: bool,
    pub bigintro: bool,
    pub mel_intro: Notes,
    pub mel_a: Notes,
    pub mel_a2: Notes,
    pub mel_b: Notes,
    pub ch_intro: &'static [i32],
    pub ch_a: &'static [i32],
    pub ch_a2: &'static [i32],
    pub ch_b: &'static [i32],
}

impl Song {
    pub fn mel(&self, sect: &str) -> Notes {
        match sect {
            "intro" => self.mel_intro,
            "A" => self.mel_a,
            "A2" => self.mel_a2,
            "B" => self.mel_b,
            _ => self.mel_a,
        }
    }
    pub fn ch(&self, sect: &str) -> &'static [i32] {
        match sect {
            "intro" => self.ch_intro,
            "A" => self.ch_a,
            "A2" => self.ch_a2,
            "B" => self.ch_b,
            _ => self.ch_a,
        }
    }
}

pub static SONGS: &[Song] = &[
    Song {
        name: "windward",
        root: 64,
        mode: Scale::Minor,
        bpm: 108.0,
        whim: false,
        form: &[0, 1, 3, 2],
        bkey_off: 7,
        bkey_mode: Some(Scale::Minor),
        breg: 0,
        lead: &["steel+flute", "steel/flute", "steel+flute/steel", "piano/flute", "x"],
        verb: 0.32,
        rt: 2.4,
        swing: 0.1,
        perc: 0.9,
        pad: 0.6,
        jungle: true,
        lift: 0,
        bounce: 1.0,
        cave: false,
        bigintro: true,
        mel_intro: WIND_INTRO,
        mel_a: WIND_A,
        mel_a2: WIND_A2,
        mel_b: WIND_B,
        ch_intro: WIND_CH_INTRO,
        ch_a: WIND_CH_A,
        ch_a2: WIND_CH_A2,
        ch_b: WIND_CH_B,
    },
    Song {
        name: "lighttide",
        root: 62,
        mode: Scale::Major,
        bpm: 117.0,
        whim: true,
        form: &[0, 1, 2, 3, 2],
        bkey_off: 5,
        bkey_mode: Some(Scale::Major),
        breg: 0,
        lead: &["piano", "box+kal/steel+box", "steel+box/box+kal", "piano/steel+box", "x"],
        verb: 0.26,
        rt: 1.8,
        swing: 0.09,
        perc: 1.0,
        pad: 0.5,
        jungle: true,
        lift: 0,
        bounce: 1.0,
        cave: false,
        bigintro: false,
        mel_intro: LIGHT_INTRO,
        mel_a: LIGHT_A,
        mel_a2: LIGHT_A2,
        mel_b: LIGHT_B,
        ch_intro: LIGHT_CH_INTRO,
        ch_a: LIGHT_CH_A,
        ch_a2: LIGHT_CH_A2,
        ch_b: LIGHT_CH_B,
    },
    Song {
        name: "dusktide",
        root: 57,
        mode: Scale::Minor,
        bpm: 84.0,
        whim: false,
        form: &[0, 1, 3, 2],
        bkey_off: 3,
        bkey_mode: Some(Scale::Major),
        breg: 0,
        lead: &["piano", "piano/flute", "flute/piano+flute", "piano/steel+piano", "x"],
        verb: 0.42,
        rt: 3.2,
        swing: 0.07,
        perc: 0.5,
        pad: 0.9,
        jungle: false,
        lift: 0,
        bounce: 0.55,
        cave: false,
        bigintro: false,
        mel_intro: DUSK_INTRO,
        mel_a: DUSK_A,
        mel_a2: DUSK_A2,
        mel_b: DUSK_B,
        ch_intro: DUSK_CH_INTRO,
        ch_a: DUSK_CH_A,
        ch_a2: DUSK_CH_A2,
        ch_b: DUSK_CH_B,
    },
    Song {
        name: "brightreef",
        root: 65,
        mode: Scale::Major,
        bpm: 128.0,
        whim: true,
        form: &[0, 1, 2, 3, 2],
        bkey_off: 9,
        bkey_mode: Some(Scale::Minor),
        breg: 0,
        lead: &["glock", "marimba+glock/steel", "steel+marimba/marimba+glock", "piano/marimba", "x"],
        verb: 0.24,
        rt: 1.6,
        swing: 0.08,
        perc: 1.0,
        pad: 0.4,
        jungle: true,
        lift: 0,
        bounce: 1.0,
        cave: false,
        bigintro: false,
        mel_intro: REEF_INTRO,
        mel_a: REEF_A,
        mel_a2: REEF_A2,
        mel_b: REEF_B,
        ch_intro: REEF_CH_INTRO,
        ch_a: REEF_CH_A,
        ch_a2: REEF_CH_A2,
        ch_b: REEF_CH_B,
    },
    Song {
        name: "emberglow",
        root: 63,
        mode: Scale::Major,
        bpm: 90.0,
        whim: false,
        form: &[0, 1, 3, 2],
        bkey_off: -3,
        bkey_mode: Some(Scale::Minor),
        breg: 0,
        lead: &["piano", "ocarina/piano", "piano+ocarina/ocarina", "piano/steel+piano", "x"],
        verb: 0.38,
        rt: 2.6,
        swing: 0.06,
        perc: 0.45,
        pad: 1.0,
        jungle: false,
        lift: 0,
        bounce: 0.5,
        cave: false,
        bigintro: false,
        mel_intro: EMBER_INTRO,
        mel_a: EMBER_A,
        mel_a2: EMBER_A2,
        mel_b: EMBER_B,
        ch_intro: EMBER_CH_INTRO,
        ch_a: EMBER_CH_A,
        ch_a2: EMBER_CH_A2,
        ch_b: EMBER_CH_B,
    },
    Song {
        name: "cave",
        root: 57,
        mode: Scale::Minor,
        bpm: 72.0,
        whim: false,
        form: &[0, 1, 3],
        bkey_off: 0,
        bkey_mode: None,
        breg: -12,
        lead: &["piano", "kalimba/ocarina", "x", "piano/ocarina", "x"],
        verb: 0.6,
        rt: 5.0,
        swing: 0.0,
        perc: 0.2,
        pad: 0.6,
        jungle: false,
        lift: 0,
        bounce: 1.0,
        cave: true,
        bigintro: false,
        mel_intro: CAVE_INTRO,
        mel_a: CAVE_A,
        mel_a2: CAVE_A2,
        mel_b: CAVE_B,
        ch_intro: CAVE_CH_INTRO,
        ch_a: CAVE_CH_A,
        ch_a2: CAVE_CH_A2,
        ch_b: CAVE_CH_B,
    },
    Song {
        name: "firstlight",
        root: 60,
        mode: Scale::Major,
        bpm: 92.0,
        whim: false,
        form: &[0, 1, 3, 2],
        bkey_off: 5,
        bkey_mode: Some(Scale::Major),
        breg: 0,
        lead: &["piano", "ocarina/piano", "piano+ocarina/ocarina", "piano/steel+piano", "x"],
        verb: 0.34,
        rt: 2.8,
        swing: 0.05,
        perc: 0.35,
        pad: 0.9,
        jungle: false,
        lift: 0,
        bounce: 0.5,
        cave: false,
        bigintro: false,
        mel_intro: FIRST_INTRO,
        mel_a: FIRST_A,
        mel_a2: FIRST_A2,
        mel_b: FIRST_B,
        ch_intro: FIRST_CH_INTRO,
        ch_a: FIRST_CH_A,
        ch_a2: FIRST_CH_A2,
        ch_b: FIRST_CH_B,
    },
    Song {
        name: "undertide",
        root: 54,
        mode: Scale::Minor,
        bpm: 66.0,
        whim: false,
        form: &[0, 1, 3, 2],
        bkey_off: 3,
        bkey_mode: Some(Scale::Major),
        breg: 0,
        lead: &["flute", "ocarina/flute", "flute+ocarina/ocarina", "piano/flute", "x"],
        verb: 0.62,
        rt: 5.5,
        swing: 0.0,
        perc: 0.15,
        pad: 1.2,
        jungle: false,
        lift: 0,
        bounce: 0.4,
        cave: false,
        bigintro: false,
        mel_intro: UNDER_INTRO,
        mel_a: UNDER_A,
        mel_a2: UNDER_A2,
        mel_b: UNDER_B,
        ch_intro: UNDER_CH_INTRO,
        ch_a: UNDER_CH_A,
        ch_a2: UNDER_CH_A2,
        ch_b: UNDER_CH_B,
    },
    Song {
        name: "rainwake",
        root: 55,
        mode: Scale::Minor,
        bpm: 78.0,
        whim: false,
        form: &[0, 1, 3, 2],
        bkey_off: 4,
        bkey_mode: Some(Scale::Major),
        breg: 0,
        lead: &["piano", "kalimba/piano", "piano+kalimba/kalimba", "ocarina/piano", "x"],
        verb: 0.48,
        rt: 3.8,
        swing: 0.04,
        perc: 0.3,
        pad: 1.0,
        jungle: false,
        lift: 0,
        bounce: 0.55,
        cave: false,
        bigintro: false,
        mel_intro: RAIN_INTRO,
        mel_a: RAIN_A,
        mel_a2: RAIN_A2,
        mel_b: RAIN_B,
        ch_intro: RAIN_CH_INTRO,
        ch_a: RAIN_CH_A,
        ch_a2: RAIN_CH_A2,
        ch_b: RAIN_CH_B,
    },
    Song {
        name: "highmere",
        root: 69,
        mode: Scale::Major,
        bpm: 114.0,
        whim: true,
        form: &[0, 1, 2, 3, 2],
        bkey_off: 7,
        bkey_mode: Some(Scale::Minor),
        breg: 0,
        lead: &["steel+box", "glock/steel", "steel+glock/marimba", "piano/steel", "x"],
        verb: 0.25,
        rt: 1.7,
        swing: 0.08,
        perc: 0.9,
        pad: 0.45,
        jungle: true,
        lift: 0,
        bounce: 1.0,
        cave: false,
        bigintro: false,
        mel_intro: HIGH_INTRO,
        mel_a: HIGH_A,
        mel_a2: HIGH_A2,
        mel_b: HIGH_B,
        ch_intro: HIGH_CH_INTRO,
        ch_a: HIGH_CH_A,
        ch_a2: HIGH_CH_A2,
        ch_b: HIGH_CH_B,
    },
];

pub fn song(name: &str) -> Option<&'static Song> {
    SONGS.iter().find(|s| s.name == name)
}

pub const FORM_NAME: [&str; 5] = ["intro", "A", "A2", "B", "A"];
pub const DAY_SONGS: [&str; 4] = ["lighttide", "brightreef", "emberglow", "highmere"];
pub const ALL_SONGS: [&str; 10] = [
    "windward",
    "lighttide",
    "dusktide",
    "brightreef",
    "emberglow",
    "cave",
    "firstlight",
    "undertide",
    "rainwake",
    "highmere",
];
