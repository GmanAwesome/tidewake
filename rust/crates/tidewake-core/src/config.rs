//! Tuning constants from `tidewake/config.py`.

pub const HEX: f64 = 1.0;
pub const LAYER: f64 = 0.85;
pub const SQ3: f64 = 1.7320508075688772;
pub const CHUNK: i32 = 16;
/// Column height. 704 layers × 0.85 m ≈ 598 m, with surfaces up to layer 700.
pub const LAYERS: i32 = 704;
/// 16-layer mesh sections covering `LAYERS` (704 / 16 = 44).
pub const SECTION_H: i32 = 16;
pub const SECTION_COUNT: usize = (LAYERS / SECTION_H) as usize;
pub const CLOUD_SEA: i32 = 12;
/// 1.4.6 column height. Classic sky structures keep this ceiling so recorded sites match.
pub const CLASSIC_LAYERS: i32 = 500;

/// Lowlands: classic dense Tidewake meadows, groves, and fen pools.
pub const LOWLAND_LO: i32 = 24;
pub const LOWLAND_HI: i32 = 280;
/// Mid-sky mist shelf: terraced floating archipelagos.
pub const MID_SKY_LO: i32 = 280;
pub const MID_SKY_HI: i32 = 460;
/// High-sky crown: rare aether-spire and crystal-peak sanctuaries.
pub const HIGH_SKY_LO: i32 = 460;
pub const HIGH_SKY_HI: i32 = 700;
/// Highest layer a generated island surface may occupy.
pub const SURFACE_CAP: i32 = HIGH_SKY_HI;

/// Full-detail radius, in chunks. Python `World` defaults to 8.
pub const VIEW_DISTANCE: i32 = 8;
/// Far terrain radius, in chunks. Python `far_distance` defaults to 16.
pub const FAR_DISTANCE: i32 = 16;
/// Highest detail and far radii the settings screen will accept.
pub const VIEW_DISTANCE_MAX: i32 = 45;
pub const FAR_DISTANCE_MAX: i32 = 45;
/// Lowest radii the settings screen will accept.
pub const VIEW_DISTANCE_MIN: i32 = 3;
/// World units per view-distance chunk. `CHUNK * 1.5`, Python `CHUNK_SPAN`.
pub const CHUNK_SPAN: f64 = 24.0;

pub const WINDOW_W: u32 = 1280;
pub const WINDOW_H: u32 = 720;
pub const FOV_DEG: f32 = 70.0;

pub const RADIUS: f64 = 0.32;
pub const HEIGHT: f64 = 1.66;
pub const EYE: f64 = 1.48;
pub const CROUCH_HEIGHT: f64 = 1.25;
pub const CROUCH_EYE: f64 = 1.05;
pub const CROUCH_SPEED: f64 = 1.55;
pub const WALK: f64 = 4.6;
pub const HURRY: f64 = 7.4;
pub const DRIFT_SPEED: f64 = 13.0;
pub const GRAVITY: f64 = 24.0;
pub const JUMP: f64 = 8.6;
pub const GLIDE_FALL: f64 = 2.2;
pub const REACH: f64 = 8.0;

pub const VERSION: &str = "2.1";

pub const TOP_MIN: i32 = CLOUD_SEA + 12;
/// v6 column ceiling. Classic Python samples stay below this; skerries and
/// high columns may continue up through the 704-layer sky.
pub const TOP_MAX_V6: i32 = 698;
/// Sky-tier altitude ceiling. Islands keep the same stacked look and continue
/// through the high sky instead of stopping near layer 470.
pub const ALT_HI: f64 = 690.0;
