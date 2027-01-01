//! Lighttide and Dusktide lighting from `tidewake/tide.py`.
//!
//! The core crate's `atmosphere` carries the sky colours. Sun direction, moon,
//! ambients and glow live here so the renderer matches the Python table even
//! when the frame only forwards those colours.

#[derive(Clone, Copy)]
pub struct Light {
    pub dusk: f32,
    pub amb_top: [f32; 3],
    pub amb_bot: [f32; 3],
    pub glow: f32,
    pub sun_dir: [f32; 3],
    pub moon_dir: [f32; 3],
    pub light_dir: [f32; 3],
    /// Sun colour already scaled by `(1 - 0.45 * dusk)`, as `renderer.py` does.
    pub sun_col: [f32; 3],
}

/// `(dusk, zenith, horizon, sun, amb_top, amb_bot, cloud, deep, glow)` from `tide.py`.
const KEYS: &[(f32, [f32; 3], [f32; 3], [f32; 3], [f32; 3], [f32; 3], [f32; 3], [f32; 3], f32)] = &[
    (0.00, [0.46, 0.66, 0.94], [0.96, 0.89, 0.86], [1.00, 0.93, 0.82], [0.56, 0.62, 0.76], [0.46, 0.41, 0.44], [1.00, 0.97, 0.96], [0.78, 0.76, 0.90], 0.55),
    (0.50, [0.36, 0.40, 0.70], [1.00, 0.66, 0.52], [1.00, 0.66, 0.42], [0.46, 0.42, 0.60], [0.40, 0.30, 0.36], [1.00, 0.80, 0.70], [0.66, 0.48, 0.66], 1.0),
    (1.00, [0.07, 0.08, 0.22], [0.38, 0.28, 0.50], [0.30, 0.32, 0.58], [0.24, 0.24, 0.42], [0.20, 0.15, 0.28], [0.52, 0.48, 0.74], [0.20, 0.16, 0.34], 1.7),
];

pub fn dusk_amount(time: f32) -> f32 {
    let phase = (time / 720.0).rem_euclid(1.0);
    0.5 - 0.5 * (std::f32::consts::TAU * phase).cos()
}

fn mix3(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t]
}

fn norm(v: [f32; 3]) -> [f32; 3] {
    let l = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt().max(1e-6);
    [v[0] / l, v[1] / l, v[2] / l]
}

/// Full lighting for `time` seconds, matching `tide.atmosphere`.
pub fn light(time: f32) -> Light {
    let phase = (time / 720.0).rem_euclid(1.0);
    let d = 0.5 - 0.5 * (std::f32::consts::TAU * phase).cos();
    let mut i = 0;
    for k in 0..KEYS.len() - 1 {
        if KEYS[k].0 <= d && d <= KEYS[k + 1].0 {
            i = k;
            break;
        }
    }
    let a = KEYS[i];
    let b = KEYS[i + 1];
    let t = if (b.0 - a.0).abs() < 1e-5 { 0.0 } else { (d - a.0) / (b.0 - a.0) };
    let sun_col = mix3(a.3, b.3, t);
    let amb_top = mix3(a.4, b.4, t);
    let amb_bot = mix3(a.5, b.5, t);
    let glow = a.8 + (b.8 - a.8) * t;
    let elev = (62.0 - 54.0 * d).to_radians();
    let az = std::f32::consts::TAU * phase * 0.5 + 0.6;
    let sun_dir = [elev.cos() * az.cos(), elev.sin(), elev.cos() * az.sin()];
    let moon_elev = 0.7_f32;
    let moon_az = az + 0.9;
    let moon_dir = [-moon_elev.cos() * moon_az.cos(), moon_elev.sin(), -moon_elev.cos() * moon_az.sin()];
    let light_dir = norm([
        sun_dir[0] * (1.0 - d) + moon_dir[0] * d,
        sun_dir[1] * (1.0 - d) + moon_dir[1] * d,
        sun_dir[2] * (1.0 - d) + moon_dir[2] * d,
    ]);
    let scale = 1.0 - 0.45 * d;
    Light {
        dusk: d,
        amb_top,
        amb_bot,
        glow,
        sun_dir: norm(sun_dir),
        moon_dir: norm(moon_dir),
        light_dir,
        sun_col: [sun_col[0] * scale, sun_col[1] * scale, sun_col[2] * scale],
    }
}

/// World-space height of the cloud sea (`CLOUD_SEA * LAYER`).
pub const CLOUD_WORLD_Y: f32 = 12.0 * 0.85;
/// Mid-altitude broken cumulus the player climbs through.
pub const CLOUD_MID_Y: f32 = 280.0;
/// High cirrus streaks near the top of the sky.
pub const CLOUD_HIGH_Y: f32 = 820.0;

pub fn fog_color(horizon: [f32; 3], zenith: [f32; 3]) -> [f32; 3] {
    [
        horizon[0] * 0.9 + zenith[0] * 0.1,
        horizon[1] * 0.9 + zenith[1] * 0.1,
        horizon[2] * 0.9 + zenith[2] * 0.1,
    ]
}

/// Camera-relative cloud height used by `fogged()` (`+ 1.5`, then minus the camera).
pub fn cloud_y(cam_y: f32) -> f32 {
    CLOUD_WORLD_Y + 1.5 - cam_y
}

/// Python `renderer.draw`: fog begins at 45% of `fog_end`.
pub fn fog_start(fog_end: f32) -> f32 {
    fog_end * 0.45
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Downward-looking height haze. Softened at high altitude so islands stay readable.
    fn downward_haze(cam_y: f32, look_down: f32, drop: f32) -> f32 {
        let alt = smoothstep(90.0, 620.0, cam_y);
        let haze = alt * look_down.clamp(0.0, 1.0) * (1.0 - (-drop.max(0.0) * 0.0042).exp());
        haze * 0.42
    }

    /// Mid/high cloud veil when looking down from a high camera.
    fn downward_cloud_veil(cam_y: f32, cloud_below: f32) -> f32 {
        let high = smoothstep(620.0, 860.0, cam_y);
        let below = (cloud_below / 80.0).clamp(0.0, 1.0);
        1.0 - 0.42 * high * below
    }

    fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
        let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
        t * t * (3.0 - 2.0 * t)
    }

    #[test]
    fn lighttide_is_warm_and_the_sun_is_high() {
        let lit = light(0.0);
        assert!(lit.dusk < 0.01, "{}", lit.dusk);
        assert!(lit.sun_dir[1] > 0.8, "sun elevation {}", lit.sun_dir[1]);
        assert!(lit.amb_top[0] < 0.7, "ambient stays darker than the old flat sky");
        assert!((lit.glow - 0.55).abs() < 1e-3);
        let dusk = light(360.0);
        assert!(dusk.dusk > 0.99, "{}", dusk.dusk);
        assert!(dusk.glow > 1.6);
        assert!(dusk.sun_col[2] > dusk.sun_col[0]);
    }

    #[test]
    fn cloud_decks_sit_at_sea_mid_and_cirrus_heights() {
        assert!((CLOUD_WORLD_Y - 10.2).abs() < 1e-4);
        assert!((CLOUD_MID_Y - 280.0).abs() < 1e-4);
        assert!((CLOUD_HIGH_Y - 820.0).abs() < 1e-4);
        assert!(CLOUD_MID_Y > 240.0 && CLOUD_MID_Y < 340.0);
        assert!(CLOUD_HIGH_Y > 760.0 && CLOUD_HIGH_Y < 860.0);
    }

    #[test]
    fn fog_matches_python_start_end_and_dusk_colour() {
        let end = 16.0 * 24.0 * 0.98;
        assert!((fog_start(end) - end * 0.45).abs() < 1e-4);
        let factor = |dist: f32| {
            let start = fog_start(end);
            let t = ((dist - start) / (end - start).max(1e-3)).clamp(0.0, 1.0);
            t * t * (3.0 - 2.0 * t)
        };
        assert!(factor(end * 0.2) < 0.01);
        assert!((factor(end) - 1.0).abs() < 1e-4);
        let mid = factor(end * 0.72);
        assert!(mid > 0.2 && mid < 0.8, "mid fog {mid}");
        let lit = fog_color([0.96, 0.89, 0.86], [0.46, 0.66, 0.94]);
        assert!(lit[0] > lit[2], "lighttide fog stays warm {lit:?}");
        let dusk = fog_color([0.38, 0.28, 0.50], [0.07, 0.08, 0.22]);
        assert!(dusk[2] > dusk[0] * 0.7, "dusktide fog keeps the violet horizon {dusk:?}");
    }

    #[test]
    fn high_altitude_downward_haze_stays_readable() {
        // From 850 m the drop is long, but haze must stay a soft veil, not a wall.
        let haze = downward_haze(850.0, 1.0, 700.0);
        assert!(haze < 0.46, "downward haze {haze} still washes out lower islands");
        assert!(haze > 0.18, "downward haze {haze} lost the cloud-sea veil");
        let mid = downward_haze(400.0, 1.0, 280.0);
        assert!(mid > 0.08 && mid < 0.40, "mid-sky downward haze {mid}");
        let level = downward_haze(850.0, 0.0, 700.0);
        assert!(level < 0.01, "horizontal vistas stay crisp, haze {level}");
        let veil = downward_cloud_veil(850.0, 570.0);
        assert!(veil < 0.70 && veil > 0.45, "high cumulus veil {veil}");
        assert!((downward_cloud_veil(80.0, 370.0) - 1.0).abs() < 1e-5);
    }
}
