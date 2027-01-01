//! Layered item icons. Every inventory item id has a bespoke drawing.

use super::paint::{self, disc, ellipse, fill_poly, spec_line, stroke, Outline, Tier, HI};

pub fn raster_item(id: u16) -> Vec<u8> {
    let hi = raster_item_hi(id);
    let mut cell = paint::downsample_ssaa(&hi);
    if item_glows(id) {
        paint::bloom(&mut cell, glow_tint(id), 6, 0.32);
    }
    paint::finish_icon(&mut cell, outline_for(id));
    cell
}

#[cfg(test)]
pub fn has_bespoke(id: u16) -> bool {
    matches!(id, 256..=334)
}

pub fn outline_for(id: u16) -> Outline {
    match id {
        257 | 260 | 263 | 264 => Outline::Glow,
        258 | 259 | 265 | 272 | 273 => Outline::Metal,
        274..=294 | 311 => Outline::Metal,
        266..=271 | 295..=310 | 316..=318 => Outline::Food,
        312..=315 => Outline::Plant,
        319..=334 => Outline::Cloth,
        261 | 262 => Outline::Cloth,
        _ => Outline::Earth,
    }
}

fn item_glows(id: u16) -> bool {
    matches!(id, 260 | 263 | 264 | 290 | 291 | 292 | 293 | 302 | 310)
}

fn glow_tint(id: u16) -> [f32; 3] {
    match id {
        264 => [0.55, 0.32, 0.78],
        263 | 302 | 310 => [0.98, 0.86, 0.40],
        _ => [0.78, 0.52, 1.0],
    }
}

fn raster_item_hi(id: u16) -> Vec<u8> {
    let mut img = vec![0u8; (HI * HI * 4) as usize];
    match id {
        256 => draw_stick(&mut img),
        257 => draw_chunk(&mut img, Tier::Emberite, 7),
        258 => draw_ingot(&mut img, Tier::Verdigris),
        259 => draw_ingot(&mut img, Tier::Silverine),
        260 => draw_chunk(&mut img, Tier::Aetherite, 5),
        261 => draw_fluff(&mut img),
        262 => draw_plume(&mut img),
        263 => draw_glimmer(&mut img),
        264 => draw_gloom(&mut img),
        265 => draw_brick_item(&mut img),
        266 => draw_berries(&mut img),
        267 => draw_hopmeat(&mut img, false),
        268 => draw_hopmeat(&mut img, true),
        269 => draw_egg(&mut img),
        270 => draw_pie(&mut img),
        271 => draw_stew(&mut img),
        272 => draw_pail(&mut img, false),
        273 => draw_pail(&mut img, true),
        274 => draw_tool(&mut img, Tool::Pick, Tier::Wood),
        275 => draw_tool(&mut img, Tool::Hatchet, Tier::Wood),
        276 => draw_tool(&mut img, Tool::Spade, Tier::Wood),
        277 => draw_tool(&mut img, Tool::Blade, Tier::Wood),
        278 => draw_tool(&mut img, Tool::Pick, Tier::Stone),
        279 => draw_tool(&mut img, Tool::Hatchet, Tier::Stone),
        280 => draw_tool(&mut img, Tool::Spade, Tier::Stone),
        281 => draw_tool(&mut img, Tool::Blade, Tier::Stone),
        282 => draw_tool(&mut img, Tool::Pick, Tier::Verdigris),
        283 => draw_tool(&mut img, Tool::Hatchet, Tier::Verdigris),
        284 => draw_tool(&mut img, Tool::Spade, Tier::Verdigris),
        285 => draw_tool(&mut img, Tool::Blade, Tier::Verdigris),
        286 => draw_tool(&mut img, Tool::Pick, Tier::Silverine),
        287 => draw_tool(&mut img, Tool::Hatchet, Tier::Silverine),
        288 => draw_tool(&mut img, Tool::Spade, Tier::Silverine),
        289 => draw_tool(&mut img, Tool::Blade, Tier::Silverine),
        290 => draw_tool(&mut img, Tool::Pick, Tier::Aetherite),
        291 => draw_tool(&mut img, Tool::Hatchet, Tier::Aetherite),
        292 => draw_tool(&mut img, Tool::Spade, Tier::Aetherite),
        293 => draw_tool(&mut img, Tool::Blade, Tier::Aetherite),
        294 => draw_rod(&mut img),
        295 => draw_fish(&mut img, Fish::Minnow, false),
        296 => draw_fish(&mut img, Fish::Silverfin, false),
        297 => draw_fish(&mut img, Fish::Duskperch, false),
        298 => draw_fish(&mut img, Fish::Saltskipper, false),
        299 => draw_fish(&mut img, Fish::Eel, false),
        300 => draw_fish(&mut img, Fish::Frostfin, false),
        301 => draw_fish(&mut img, Fish::Koi, false),
        302 => draw_fish(&mut img, Fish::Glimmerfin, false),
        303 => draw_fish(&mut img, Fish::Minnow, true),
        304 => draw_fish(&mut img, Fish::Silverfin, true),
        305 => draw_fish(&mut img, Fish::Duskperch, true),
        306 => draw_fish(&mut img, Fish::Saltskipper, true),
        307 => draw_fish(&mut img, Fish::Eel, true),
        308 => draw_fish(&mut img, Fish::Frostfin, true),
        309 => draw_fish(&mut img, Fish::Koi, true),
        310 => draw_fish(&mut img, Fish::Glimmerfin, true),
        311 => draw_tool(&mut img, Tool::Hoe, Tier::Wood),
        312 => draw_seeds(&mut img, Seed::Grain),
        313 => draw_seeds(&mut img, Seed::Root),
        314 => draw_seeds(&mut img, Seed::Berry),
        315 => draw_wheat(&mut img),
        316 => draw_loaf(&mut img),
        317 => draw_sweetroot(&mut img, false),
        318 => draw_sweetroot(&mut img, true),
        319 => draw_dye(&mut img, 0),
        320 => draw_dye(&mut img, 1),
        321 => draw_dye(&mut img, 2),
        322 => draw_dye(&mut img, 3),
        323 => draw_dye(&mut img, 4),
        324 => draw_dye(&mut img, 5),
        325 => draw_dye(&mut img, 6),
        326 => draw_dye(&mut img, 7),
        327 => draw_dye(&mut img, 8),
        328 => draw_dye(&mut img, 9),
        329 => draw_dye(&mut img, 10),
        330 => draw_dye(&mut img, 11),
        331 => draw_dye(&mut img, 12),
        332 => draw_dye(&mut img, 13),
        333 => draw_dye(&mut img, 14),
        334 => draw_dye(&mut img, 15),
        _ => {}
    }
    img
}

#[derive(Clone, Copy)]
enum Tool {
    Pick,
    Hatchet,
    Spade,
    Blade,
    Hoe,
}

#[derive(Clone, Copy)]
enum Fish {
    Minnow,
    Silverfin,
    Duskperch,
    Saltskipper,
    Eel,
    Frostfin,
    Koi,
    Glimmerfin,
}

#[derive(Clone, Copy)]
enum Seed {
    Grain,
    Root,
    Berry,
}

fn draw_handle(img: &mut [u8], tier: Tier) {
    stroke(
        img,
        74.0,
        206.0,
        158.0,
        92.0,
        18.0,
        [0.42, 0.28, 0.16, 1.0],
        true,
    );
    stroke(
        img,
        78.0,
        200.0,
        154.0,
        96.0,
        8.0,
        [0.62, 0.44, 0.26, 1.0],
        true,
    );
    if matches!(
        tier,
        Tier::Verdigris | Tier::Silverine | Tier::Aetherite | Tier::Emberite
    ) {
        disc(img, 150.0, 100.0, 8.0, tier.accent());
    }
}

fn draw_tool(img: &mut [u8], tool: Tool, tier: Tier) {
    draw_handle(img, tier);
    let metal = tier.metal();
    let accent = tier.accent();
    let shiny = !matches!(tier, Tier::Wood | Tier::Stone);
    match tool {
        Tool::Pick => {
            fill_poly(
                img,
                &[
                    [108.0, 82.0],
                    [168.0, 40.0],
                    [224.0, 68.0],
                    [200.0, 96.0],
                    [146.0, 90.0],
                ],
                metal,
                shiny,
            );
            fill_poly(
                img,
                &[[146.0, 90.0], [200.0, 96.0], [190.0, 128.0], [136.0, 116.0]],
                metal,
                shiny,
            );
            stroke(img, 168.0, 48.0, 214.0, 72.0, 6.0, accent, false);
        }
        Tool::Hatchet => {
            fill_poly(
                img,
                &[
                    [136.0, 46.0],
                    [222.0, 56.0],
                    [228.0, 126.0],
                    [166.0, 138.0],
                    [130.0, 98.0],
                ],
                metal,
                shiny,
            );
            fill_poly(
                img,
                &[[168.0, 68.0], [212.0, 72.0], [214.0, 114.0], [170.0, 118.0]],
                accent,
                shiny,
            );
        }
        Tool::Spade => {
            fill_poly(
                img,
                &[[146.0, 32.0], [214.0, 54.0], [200.0, 132.0], [136.0, 112.0]],
                metal,
                shiny,
            );
            stroke(img, 156.0, 48.0, 202.0, 66.0, 5.0, accent, false);
        }
        Tool::Blade => {
            fill_poly(
                img,
                &[[176.0, 28.0], [206.0, 58.0], [148.0, 138.0], [122.0, 112.0]],
                metal,
                shiny,
            );
            spec_line(img, 168.0, 48.0, 142.0, 112.0, 4.0);
            fill_poly(
                img,
                &[
                    [128.0, 118.0],
                    [156.0, 142.0],
                    [142.0, 156.0],
                    [114.0, 132.0],
                ],
                [0.38, 0.24, 0.16, 1.0],
                false,
            );
        }
        Tool::Hoe => {
            fill_poly(
                img,
                &[
                    [148.0, 58.0],
                    [214.0, 50.0],
                    [218.0, 78.0],
                    [168.0, 92.0],
                    [140.0, 84.0],
                ],
                metal,
                shiny,
            );
            fill_poly(
                img,
                &[[168.0, 88.0], [188.0, 86.0], [176.0, 124.0], [156.0, 122.0]],
                metal,
                shiny,
            );
        }
    }
    match tier {
        Tier::Wood => {
            stroke(
                img,
                150.0,
                64.0,
                200.0,
                100.0,
                3.0,
                [0.52, 0.36, 0.20, 1.0],
                true,
            );
            disc(img, 168.0, 78.0, 5.0, [0.58, 0.40, 0.22, 1.0]);
        }
        Tier::Stone => {
            disc(img, 162.0, 70.0, 6.0, [0.42, 0.46, 0.54, 1.0]);
            disc(img, 188.0, 92.0, 5.0, [0.70, 0.74, 0.82, 1.0]);
            disc(img, 176.0, 84.0, 4.0, [0.50, 0.54, 0.62, 1.0]);
        }
        Tier::Emberite => {
            disc(img, 176.0, 78.0, 9.0, [1.0, 0.88, 0.36, 0.95]);
            stroke(
                img,
                154.0,
                66.0,
                198.0,
                96.0,
                3.0,
                [1.0, 0.72, 0.28, 1.0],
                false,
            );
        }
        Tier::Verdigris => {
            stroke(img, 148.0, 66.0, 204.0, 100.0, 4.0, accent, false);
            disc(img, 170.0, 76.0, 6.0, [0.74, 0.52, 0.28, 1.0]);
        }
        Tier::Silverine => {
            spec_line(img, 150.0, 58.0, 202.0, 92.0, 5.0);
            spec_line(img, 160.0, 70.0, 190.0, 100.0, 3.0);
        }
        Tier::Aetherite => {
            disc(img, 168.0, 72.0, 7.0, [0.98, 0.62, 0.88, 0.95]);
            disc(img, 188.0, 90.0, 6.0, [0.92, 0.70, 1.0, 0.9]);
            disc(img, 156.0, 88.0, 4.0, [0.98, 0.78, 0.96, 0.85]);
        }
    }
}

fn draw_stick(img: &mut [u8]) {
    stroke(
        img,
        78.0,
        206.0,
        178.0,
        52.0,
        16.0,
        [0.50, 0.34, 0.20, 1.0],
        true,
    );
    stroke(
        img,
        86.0,
        196.0,
        170.0,
        60.0,
        6.0,
        [0.68, 0.50, 0.30, 1.0],
        true,
    );
    disc(img, 176.0, 54.0, 8.0, [0.58, 0.40, 0.24, 1.0]);
}

fn draw_ingot(img: &mut [u8], tier: Tier) {
    let c = tier.metal();
    fill_poly(
        img,
        &[[62.0, 158.0], [194.0, 158.0], [176.0, 112.0], [80.0, 112.0]],
        c,
        true,
    );
    fill_poly(
        img,
        &[[80.0, 112.0], [176.0, 112.0], [162.0, 86.0], [94.0, 86.0]],
        [c[0] * 1.08, c[1] * 1.08, c[2] * 1.08, 1.0],
        true,
    );
    spec_line(img, 96.0, 120.0, 160.0, 120.0, 5.0);
    if matches!(tier, Tier::Verdigris) {
        stroke(img, 88.0, 140.0, 170.0, 140.0, 4.0, tier.accent(), false);
    }
    if matches!(tier, Tier::Silverine) {
        spec_line(img, 100.0, 100.0, 150.0, 100.0, 4.0);
    }
}

fn draw_chunk(img: &mut [u8], tier: Tier, sides: i32) {
    let c = tier.metal();
    let cx = 128.0;
    let cy = 132.0;
    let r = 52.0;
    let mut pts = Vec::new();
    for i in 0..sides {
        let a = i as f32 / sides as f32 * std::f32::consts::TAU - 0.4;
        let rr = r * (0.78 + 0.22 * ((i * 3) % 5) as f32 / 5.0);
        pts.push([cx + a.cos() * rr, cy + a.sin() * rr * 0.86]);
    }
    fill_poly(img, &pts, c, true);
    disc(img, 112.0, 114.0, 10.0, tier.accent());
    if matches!(tier, Tier::Emberite) {
        disc(img, 136.0, 128.0, 12.0, [1.0, 0.86, 0.30, 0.9]);
    }
    if matches!(tier, Tier::Aetherite) {
        disc(img, 140.0, 120.0, 6.0, [0.98, 0.64, 0.88, 0.9]);
        disc(img, 118.0, 146.0, 5.0, [0.92, 0.58, 0.96, 0.85]);
    }
}

fn draw_fluff(img: &mut [u8]) {
    disc(img, 128.0, 136.0, 50.0, [0.96, 0.93, 0.88, 1.0]);
    disc(img, 100.0, 124.0, 30.0, [0.99, 0.97, 0.94, 1.0]);
    disc(img, 156.0, 126.0, 28.0, [0.93, 0.90, 0.86, 1.0]);
    disc(img, 128.0, 108.0, 24.0, [1.0, 0.98, 0.96, 1.0]);
}

fn draw_plume(img: &mut [u8]) {
    fill_poly(
        img,
        &[
            [128.0, 42.0],
            [168.0, 96.0],
            [150.0, 188.0],
            [128.0, 210.0],
            [106.0, 188.0],
            [88.0, 96.0],
        ],
        [0.94, 0.90, 0.82, 1.0],
        false,
    );
    stroke(
        img,
        128.0,
        50.0,
        128.0,
        206.0,
        4.0,
        [0.72, 0.58, 0.40, 1.0],
        false,
    );
    stroke(
        img,
        128.0,
        90.0,
        156.0,
        120.0,
        3.0,
        [0.86, 0.80, 0.70, 1.0],
        false,
    );
    stroke(
        img,
        128.0,
        110.0,
        100.0,
        140.0,
        3.0,
        [0.86, 0.80, 0.70, 1.0],
        false,
    );
}

fn draw_glimmer(img: &mut [u8]) {
    disc(img, 128.0, 128.0, 70.0, [0.98, 0.86, 0.36, 0.18]);
    fill_poly(
        img,
        &[[128.0, 48.0], [176.0, 128.0], [128.0, 208.0], [80.0, 128.0]],
        [0.98, 0.86, 0.38, 1.0],
        false,
    );
    disc(img, 116.0, 112.0, 10.0, [1.0, 0.98, 0.86, 0.7]);
}

fn draw_gloom(img: &mut [u8]) {
    ellipse(img, 128.0, 156.0, 58.0, 28.0, [0.28, 0.18, 0.40, 1.0]);
    disc(img, 108.0, 140.0, 16.0, [0.40, 0.26, 0.55, 1.0]);
    disc(img, 146.0, 136.0, 14.0, [0.34, 0.22, 0.50, 1.0]);
    disc(img, 128.0, 124.0, 12.0, [0.50, 0.34, 0.66, 1.0]);
}

fn draw_brick_item(img: &mut [u8]) {
    fill_poly(
        img,
        &[[70.0, 150.0], [186.0, 150.0], [170.0, 100.0], [86.0, 100.0]],
        [0.78, 0.40, 0.32, 1.0],
        false,
    );
    fill_poly(
        img,
        &[[86.0, 100.0], [170.0, 100.0], [158.0, 78.0], [98.0, 78.0]],
        [0.88, 0.50, 0.40, 1.0],
        false,
    );
    stroke(
        img,
        90.0,
        124.0,
        166.0,
        124.0,
        3.0,
        [0.62, 0.30, 0.24, 1.0],
        false,
    );
}

fn draw_berries(img: &mut [u8]) {
    disc(img, 96.0, 132.0, 26.0, [0.58, 0.14, 0.36, 1.0]);
    disc(img, 132.0, 118.0, 30.0, [0.72, 0.18, 0.42, 1.0]);
    disc(img, 120.0, 154.0, 24.0, [0.50, 0.12, 0.32, 1.0]);
    disc(img, 150.0, 148.0, 20.0, [0.66, 0.16, 0.40, 1.0]);
    disc(img, 124.0, 108.0, 8.0, [0.96, 0.70, 0.80, 0.7]);
    disc(img, 128.0, 82.0, 12.0, [0.28, 0.56, 0.26, 1.0]);
}

fn draw_hopmeat(img: &mut [u8], roast: bool) {
    if roast {
        ellipse(img, 128.0, 136.0, 62.0, 40.0, [0.72, 0.38, 0.20, 1.0]);
        ellipse(img, 128.0, 128.0, 48.0, 28.0, [0.84, 0.50, 0.26, 1.0]);
        stroke(
            img,
            96.0,
            124.0,
            160.0,
            132.0,
            3.0,
            [0.48, 0.24, 0.12, 1.0],
            false,
        );
        stroke(
            img,
            100.0,
            140.0,
            156.0,
            146.0,
            3.0,
            [0.48, 0.24, 0.12, 1.0],
            false,
        );
    } else {
        ellipse(img, 128.0, 136.0, 60.0, 42.0, [0.86, 0.46, 0.48, 1.0]);
        ellipse(img, 120.0, 128.0, 28.0, 18.0, [0.94, 0.62, 0.62, 1.0]);
        disc(img, 150.0, 140.0, 10.0, [0.78, 0.32, 0.36, 1.0]);
    }
}

fn draw_egg(img: &mut [u8]) {
    ellipse(img, 128.0, 136.0, 40.0, 52.0, [0.95, 0.90, 0.80, 1.0]);
    disc(img, 116.0, 116.0, 12.0, [1.0, 0.98, 0.94, 0.6]);
    disc(img, 140.0, 148.0, 4.0, [0.62, 0.48, 0.36, 1.0]);
    disc(img, 122.0, 156.0, 3.5, [0.58, 0.44, 0.32, 1.0]);
    disc(img, 136.0, 128.0, 3.0, [0.66, 0.50, 0.38, 1.0]);
}

fn draw_pie(img: &mut [u8]) {
    ellipse(img, 128.0, 150.0, 70.0, 28.0, [0.72, 0.42, 0.22, 1.0]);
    disc(img, 128.0, 124.0, 58.0, [0.90, 0.62, 0.32, 1.0]);
    stroke(
        img,
        86.0,
        124.0,
        170.0,
        124.0,
        4.0,
        [0.78, 0.48, 0.24, 1.0],
        false,
    );
    stroke(
        img,
        128.0,
        82.0,
        128.0,
        166.0,
        4.0,
        [0.78, 0.48, 0.24, 1.0],
        false,
    );
    disc(img, 128.0, 124.0, 10.0, [0.62, 0.16, 0.34, 1.0]);
}

fn draw_stew(img: &mut [u8]) {
    ellipse(img, 128.0, 158.0, 64.0, 30.0, [0.38, 0.26, 0.20, 1.0]);
    ellipse(img, 128.0, 140.0, 52.0, 24.0, [0.32, 0.70, 0.58, 1.0]);
    disc(img, 112.0, 136.0, 10.0, [0.62, 0.92, 0.80, 1.0]);
    disc(img, 146.0, 142.0, 8.0, [0.50, 0.86, 0.74, 1.0]);
    stroke(
        img,
        150.0,
        96.0,
        168.0,
        70.0,
        4.0,
        [0.86, 0.90, 0.92, 0.45],
        false,
    );
}

fn draw_pail(img: &mut [u8], water: bool) {
    fill_poly(
        img,
        &[[80.0, 100.0], [176.0, 100.0], [162.0, 196.0], [94.0, 196.0]],
        [0.52, 0.56, 0.62, 1.0],
        true,
    );
    stroke(
        img,
        88.0,
        100.0,
        168.0,
        100.0,
        7.0,
        [0.74, 0.76, 0.80, 1.0],
        false,
    );
    stroke(
        img,
        96.0,
        78.0,
        160.0,
        78.0,
        5.0,
        [0.70, 0.72, 0.76, 1.0],
        false,
    );
    stroke(
        img,
        96.0,
        78.0,
        88.0,
        100.0,
        4.0,
        [0.62, 0.64, 0.70, 1.0],
        false,
    );
    stroke(
        img,
        160.0,
        78.0,
        168.0,
        100.0,
        4.0,
        [0.62, 0.64, 0.70, 1.0],
        false,
    );
    if water {
        fill_poly(
            img,
            &[[86.0, 108.0], [170.0, 108.0], [158.0, 180.0], [98.0, 180.0]],
            [0.18, 0.50, 0.88, 0.96],
            false,
        );
        disc(img, 116.0, 126.0, 12.0, [0.72, 0.90, 1.0, 0.7]);
        stroke(
            img,
            104.0,
            142.0,
            154.0,
            136.0,
            4.0,
            [0.82, 0.94, 1.0, 0.75],
            false,
        );
    } else {
        fill_poly(
            img,
            &[
                [96.0, 120.0],
                [160.0, 120.0],
                [154.0, 150.0],
                [102.0, 150.0],
            ],
            [0.32, 0.34, 0.38, 1.0],
            false,
        );
        stroke(
            img,
            108.0,
            134.0,
            148.0,
            134.0,
            3.0,
            [0.22, 0.24, 0.28, 1.0],
            false,
        );
    }
}

fn draw_rod(img: &mut [u8]) {
    stroke(
        img,
        64.0,
        210.0,
        196.0,
        46.0,
        9.0,
        [0.52, 0.36, 0.20, 1.0],
        true,
    );
    stroke(
        img,
        196.0,
        46.0,
        210.0,
        78.0,
        2.0,
        [0.82, 0.84, 0.88, 1.0],
        false,
    );
    disc(img, 210.0, 84.0, 7.0, [0.78, 0.22, 0.22, 1.0]);
    disc(img, 92.0, 176.0, 10.0, [0.70, 0.72, 0.76, 1.0]);
}

fn draw_fish(img: &mut [u8], kind: Fish, roast: bool) {
    let (body, belly, len, tall) = match kind {
        Fish::Minnow => ([0.46, 0.70, 0.52, 1.0], [0.78, 0.88, 0.70, 1.0], 70.0, 22.0),
        Fish::Silverfin => ([0.78, 0.82, 0.90, 1.0], [0.94, 0.95, 0.98, 1.0], 90.0, 26.0),
        Fish::Duskperch => ([0.46, 0.32, 0.62, 1.0], [0.70, 0.58, 0.78, 1.0], 80.0, 30.0),
        Fish::Saltskipper => ([0.78, 0.62, 0.36, 1.0], [0.92, 0.82, 0.58, 1.0], 76.0, 24.0),
        Fish::Eel => (
            [0.32, 0.52, 0.30, 1.0],
            [0.50, 0.68, 0.40, 1.0],
            100.0,
            16.0,
        ),
        Fish::Frostfin => ([0.48, 0.74, 0.96, 1.0], [0.78, 0.90, 1.0, 1.0], 78.0, 30.0),
        Fish::Koi => ([0.94, 0.62, 0.28, 1.0], [0.98, 0.90, 0.78, 1.0], 88.0, 32.0),
        Fish::Glimmerfin => ([0.42, 0.70, 0.92, 1.0], [0.86, 0.92, 1.0, 1.0], 84.0, 28.0),
    };
    let body = if roast {
        [
            body[0] * 0.55 + 0.40,
            body[1] * 0.40 + 0.22,
            body[2] * 0.30 + 0.10,
            1.0,
        ]
    } else {
        body
    };
    let belly = if roast {
        [
            belly[0] * 0.50 + 0.42,
            belly[1] * 0.40 + 0.24,
            belly[2] * 0.28 + 0.12,
            1.0,
        ]
    } else {
        belly
    };
    let cy = if roast { 140.0 } else { 128.0 };
    if matches!(kind, Fish::Eel) {
        stroke(img, 48.0, cy + 10.0, 200.0, cy - 8.0, tall, body, false);
        stroke(
            img,
            56.0,
            cy + 12.0,
            190.0,
            cy - 4.0,
            tall * 0.45,
            belly,
            false,
        );
    } else {
        ellipse(img, 128.0, cy, len, tall, body);
        ellipse(img, 128.0, cy + 6.0, len * 0.7, tall * 0.45, belly);
        fill_poly(
            img,
            &[
                [128.0 - len, cy],
                [128.0 - len - 28.0, cy - 22.0],
                [128.0 - len - 28.0, cy + 22.0],
            ],
            body,
            false,
        );
        if matches!(kind, Fish::Silverfin | Fish::Frostfin) {
            fill_poly(
                img,
                &[
                    [128.0, cy - tall],
                    [148.0, cy - tall - 22.0],
                    [160.0, cy - tall + 4.0],
                ],
                body,
                false,
            );
        }
        if matches!(kind, Fish::Koi) {
            disc(img, 140.0, cy - 4.0, 10.0, [0.96, 0.90, 0.82, 1.0]);
            disc(img, 112.0, cy + 2.0, 8.0, [0.86, 0.28, 0.22, 1.0]);
        }
        if matches!(kind, Fish::Duskperch) {
            stroke(
                img,
                110.0,
                cy - 16.0,
                110.0,
                cy + 16.0,
                3.0,
                [0.28, 0.18, 0.40, 1.0],
                false,
            );
            stroke(
                img,
                136.0,
                cy - 16.0,
                136.0,
                cy + 16.0,
                3.0,
                [0.28, 0.18, 0.40, 1.0],
                false,
            );
        }
        if matches!(kind, Fish::Saltskipper) {
            disc(img, 120.0, cy - 4.0, 4.0, [0.42, 0.30, 0.18, 1.0]);
            disc(img, 144.0, cy + 2.0, 3.5, [0.42, 0.30, 0.18, 1.0]);
        }
        disc(
            img,
            128.0 + len * 0.55,
            cy - 4.0,
            5.0,
            [0.10, 0.10, 0.12, 1.0],
        );
    }
    if roast {
        stroke(
            img,
            90.0,
            cy - 6.0,
            160.0,
            cy - 2.0,
            3.0,
            [0.42, 0.22, 0.12, 1.0],
            false,
        );
        stroke(
            img,
            92.0,
            cy + 8.0,
            158.0,
            cy + 12.0,
            3.0,
            [0.42, 0.22, 0.12, 1.0],
            false,
        );
        ellipse(img, 128.0, 188.0, 70.0, 12.0, [0.42, 0.62, 0.30, 1.0]);
    }
}

fn draw_seeds(img: &mut [u8], kind: Seed) {
    match kind {
        Seed::Grain => {
            for (x, y, r) in [
                (100.0, 120.0, 11.0),
                (132.0, 108.0, 12.0),
                (158.0, 126.0, 10.0),
                (114.0, 148.0, 11.0),
                (146.0, 152.0, 10.0),
            ] {
                ellipse(img, x, y, r, r * 0.7, [0.86, 0.74, 0.32, 1.0]);
            }
        }
        Seed::Root => {
            for (x, y) in [
                (104.0, 118.0),
                (136.0, 110.0),
                (156.0, 132.0),
                (118.0, 150.0),
                (148.0, 156.0),
            ] {
                fill_poly(
                    img,
                    &[[x, y - 12.0], [x + 8.0, y], [x, y + 14.0], [x - 8.0, y]],
                    [0.62, 0.40, 0.24, 1.0],
                    false,
                );
            }
        }
        Seed::Berry => {
            for (x, y) in [
                (102.0, 122.0),
                (130.0, 110.0),
                (156.0, 126.0),
                (116.0, 148.0),
                (146.0, 152.0),
            ] {
                disc(img, x, y, 9.0, [0.42, 0.14, 0.32, 1.0]);
                disc(img, x - 2.0, y - 2.0, 3.0, [0.72, 0.32, 0.48, 0.7]);
            }
        }
    }
}

fn draw_wheat(img: &mut [u8]) {
    stroke(
        img,
        128.0,
        210.0,
        128.0,
        64.0,
        8.0,
        [0.70, 0.58, 0.24, 1.0],
        true,
    );
    for i in 0..6 {
        let y = 70.0 + i as f32 * 16.0;
        ellipse(img, 110.0, y, 12.0, 8.0, [0.92, 0.78, 0.30, 1.0]);
        ellipse(img, 146.0, y + 6.0, 12.0, 8.0, [0.86, 0.72, 0.26, 1.0]);
    }
}

fn draw_loaf(img: &mut [u8]) {
    ellipse(img, 128.0, 140.0, 70.0, 40.0, [0.86, 0.62, 0.30, 1.0]);
    ellipse(img, 128.0, 124.0, 62.0, 32.0, [0.94, 0.74, 0.40, 1.0]);
    stroke(
        img,
        96.0,
        118.0,
        160.0,
        118.0,
        3.0,
        [0.78, 0.52, 0.26, 1.0],
        false,
    );
    disc(img, 112.0, 112.0, 8.0, [0.98, 0.90, 0.70, 0.5]);
}

fn draw_sweetroot(img: &mut [u8], roast: bool) {
    let col = if roast {
        [0.78, 0.46, 0.22, 1.0]
    } else {
        [0.90, 0.62, 0.36, 1.0]
    };
    fill_poly(
        img,
        &[[112.0, 78.0], [150.0, 86.0], [142.0, 200.0], [108.0, 196.0]],
        col,
        false,
    );
    if roast {
        stroke(
            img,
            118.0,
            110.0,
            140.0,
            114.0,
            3.0,
            [0.48, 0.26, 0.12, 1.0],
            false,
        );
        stroke(
            img,
            116.0,
            140.0,
            138.0,
            144.0,
            3.0,
            [0.48, 0.26, 0.12, 1.0],
            false,
        );
    } else {
        disc(img, 128.0, 70.0, 16.0, [0.36, 0.62, 0.28, 1.0]);
        stroke(
            img,
            128.0,
            70.0,
            118.0,
            48.0,
            4.0,
            [0.32, 0.56, 0.24, 1.0],
            false,
        );
    }
}

fn draw_dye(img: &mut [u8], idx: u8) {
    let c = dye_rgba(idx);
    // Unique pouch silhouette per dye so colour is not the only difference.
    let w = 36.0 + (idx % 4) as f32 * 6.0;
    let h = 48.0 + (idx % 3) as f32 * 8.0;
    fill_poly(
        img,
        &[
            [128.0 - w, 150.0],
            [128.0 + w, 150.0],
            [128.0 + w * 0.7, 150.0 - h],
            [128.0 - w * 0.7, 150.0 - h],
        ],
        c,
        false,
    );
    ellipse(
        img,
        128.0,
        150.0,
        w + 4.0,
        16.0,
        [c[0] * 0.7, c[1] * 0.7, c[2] * 0.7, 1.0],
    );
    stroke(
        img,
        128.0 - w * 0.4,
        150.0 - h,
        128.0 + w * 0.4,
        150.0 - h,
        5.0,
        [0.42, 0.30, 0.20, 1.0],
        false,
    );
    match idx {
        0 => disc(img, 128.0, 120.0, 8.0, [1.0, 1.0, 1.0, 0.8]),
        1 => ellipse(img, 128.0, 122.0, 12.0, 8.0, [0.96, 0.94, 0.90, 0.8]),
        2 => stroke(
            img,
            112.0,
            118.0,
            144.0,
            118.0,
            3.0,
            [0.3, 0.3, 0.3, 1.0],
            false,
        ),
        3 => disc(img, 128.0, 124.0, 6.0, [0.08, 0.08, 0.10, 1.0]),
        4 => disc(img, 128.0, 118.0, 9.0, [0.96, 0.70, 0.74, 0.8]),
        5 => fill_poly(
            img,
            &[[128.0, 104.0], [140.0, 128.0], [116.0, 128.0]],
            [1.0, 0.78, 0.32, 1.0],
            false,
        ),
        6 => disc(img, 128.0, 120.0, 10.0, [1.0, 0.90, 0.40, 0.9]),
        7 => fill_poly(
            img,
            &[[128.0, 104.0], [142.0, 128.0], [114.0, 128.0]],
            [0.28, 0.62, 0.26, 1.0],
            false,
        ),
        8 => disc(img, 120.0, 122.0, 6.0, [0.22, 0.42, 0.24, 1.0]),
        9 => stroke(
            img,
            110.0,
            124.0,
            146.0,
            116.0,
            3.0,
            [0.7, 0.9, 0.9, 1.0],
            false,
        ),
        10 => disc(img, 128.0, 118.0, 8.0, [0.70, 0.86, 1.0, 0.8]),
        11 => fill_poly(
            img,
            &[[118.0, 128.0], [128.0, 108.0], [138.0, 128.0]],
            [0.2, 0.22, 0.5, 1.0],
            false,
        ),
        12 => disc(img, 128.0, 118.0, 9.0, [0.78, 0.56, 0.96, 0.85]),
        13 => ellipse(img, 128.0, 120.0, 14.0, 8.0, [0.92, 0.62, 0.88, 0.8]),
        14 => disc(img, 128.0, 120.0, 8.0, [1.0, 0.80, 0.84, 0.85]),
        _ => disc(img, 122.0, 122.0, 5.0, [0.32, 0.20, 0.14, 1.0]),
    }
}

fn dye_rgba(i: u8) -> [f32; 4] {
    const D: [[f32; 4]; 16] = [
        [0.95, 0.96, 0.98, 1.0],
        [0.90, 0.88, 0.84, 1.0],
        [0.55, 0.54, 0.52, 1.0],
        [0.18, 0.16, 0.22, 1.0],
        [0.86, 0.32, 0.40, 1.0],
        [0.94, 0.46, 0.20, 1.0],
        [0.94, 0.76, 0.26, 1.0],
        [0.38, 0.72, 0.30, 1.0],
        [0.30, 0.56, 0.34, 1.0],
        [0.24, 0.64, 0.70, 1.0],
        [0.36, 0.68, 0.92, 1.0],
        [0.30, 0.32, 0.74, 1.0],
        [0.58, 0.34, 0.84, 1.0],
        [0.80, 0.40, 0.78, 1.0],
        [0.94, 0.62, 0.70, 1.0],
        [0.52, 0.32, 0.22, 1.0],
    ];
    D[(i as usize) % 16]
}

// silence unused import if HI is only used for buffer size
const _: u32 = HI;
