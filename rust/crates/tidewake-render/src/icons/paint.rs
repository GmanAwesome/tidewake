//! Shared raster helpers for inventory icons: hashing, lighting, and 2D drawing.

pub const CELL: u32 = 128;
pub const SSAA: u32 = 2;
pub const HI: u32 = CELL * SSAA;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outline {
    Earth,
    Crystal,
    Metal,
    Food,
    Plant,
    Cloth,
    Glow,
}

pub fn hash_u32(mut x: u32) -> u32 {
    x ^= x >> 16;
    x = x.wrapping_mul(0x7feb_352d);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846c_a68b);
    x ^= x >> 16;
    x
}

pub fn hash3(x: f32, y: f32, z: f32) -> f32 {
    let ix = x.to_bits();
    let iy = y.to_bits();
    let iz = z.to_bits();
    hash_u32(ix ^ iy.rotate_left(11) ^ iz.rotate_left(22)) as f32 / u32::MAX as f32
}

pub fn hash_i(x: i32, y: i32, z: i32) -> f32 {
    hash_u32(
        (x as u32).wrapping_mul(374761393)
            ^ (y as u32).wrapping_mul(668265263)
            ^ (z as u32).wrapping_mul(1440662683),
    ) as f32
        / u32::MAX as f32
}

pub fn value_noise(x: f32, y: f32, z: f32) -> f32 {
    let x0 = x.floor() as i32;
    let y0 = y.floor() as i32;
    let z0 = z.floor() as i32;
    let fx = fade(x - x0 as f32);
    let fy = fade(y - y0 as f32);
    let fz = fade(z - z0 as f32);
    let mut acc = 0.0;
    for dz in 0..2 {
        for dy in 0..2 {
            for dx in 0..2 {
                let w = (if dx == 0 { 1.0 - fx } else { fx })
                    * (if dy == 0 { 1.0 - fy } else { fy })
                    * (if dz == 0 { 1.0 - fz } else { fz });
                acc += w * hash_i(x0 + dx, y0 + dy, z0 + dz);
            }
        }
    }
    acc
}

fn fade(t: f32) -> f32 {
    t * t * (3.0 - 2.0 * t)
}

pub fn mix3(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    let t = t.clamp(0.0, 1.0);
    [
        a[0] + (b[0] - a[0]) * t,
        a[1] + (b[1] - a[1]) * t,
        a[2] + (b[2] - a[2]) * t,
    ]
}

pub fn mul3(a: [f32; 3], k: f32) -> [f32; 3] {
    [a[0] * k, a[1] * k, a[2] * k]
}

pub fn add3(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

pub fn clamp3(c: [f32; 3]) -> [f32; 3] {
    [
        c[0].clamp(0.0, 1.0),
        c[1].clamp(0.0, 1.0),
        c[2].clamp(0.0, 1.0),
    ]
}

pub fn luma(c: [f32; 3]) -> f32 {
    0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2]
}

#[cfg(test)]
pub fn chroma(c: [f32; 3]) -> f32 {
    let max = c[0].max(c[1]).max(c[2]);
    let min = c[0].min(c[1]).min(c[2]);
    max - min
}

#[cfg(test)]
pub fn hue(c: [f32; 3]) -> f32 {
    let max = c[0].max(c[1]).max(c[2]);
    let min = c[0].min(c[1]).min(c[2]);
    let d = max - min;
    if d < 1e-5 {
        return 0.0;
    }
    let h = if (max - c[0]).abs() < 1e-5 {
        ((c[1] - c[2]) / d).rem_euclid(6.0)
    } else if (max - c[1]).abs() < 1e-5 {
        (c[2] - c[0]) / d + 2.0
    } else {
        (c[0] - c[1]) / d + 4.0
    };
    h / 6.0
}

/// Top-left key light. Dark faces stay readable and never fall near black.
pub fn studio(albedo: [f32; 3], n: [f32; 3], emit: f32) -> [f32; 3] {
    let key = norm([-0.58, 0.74, 0.34]);
    let fill = norm([0.48, 0.28, 0.42]);
    let rim = norm([0.18, 0.32, -0.82]);
    let ndk = (n[0] * key[0] + n[1] * key[1] + n[2] * key[2]).max(0.0);
    let ndf = (n[0] * fill[0] + n[1] * fill[1] + n[2] * fill[2]).max(0.0);
    let ndr = (n[0] * rim[0] + n[1] * rim[1] + n[2] * rim[2]).max(0.0);
    let mut k = 0.50 + 0.42 * ndk + 0.16 * ndf + 0.12 * ndr + emit * 0.28;
    k = k.max(0.52);
    let mut rgb = [albedo[0] * k, albedo[1] * k, albedo[2] * k];
    // Dark faces stay readable: lift toward a floor without going near black.
    let l = luma(rgb);
    if l < 0.22 {
        let lift = 0.22 / l.max(0.04);
        rgb = [rgb[0] * lift, rgb[1] * lift, rgb[2] * lift];
    }
    clamp3(rgb)
}

pub fn norm(v: [f32; 3]) -> [f32; 3] {
    let l = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt().max(1e-5);
    [v[0] / l, v[1] / l, v[2] / l]
}

pub fn outline_rgb(kind: Outline) -> [u8; 3] {
    match kind {
        Outline::Earth => [46, 32, 24],
        Outline::Crystal => [42, 18, 64],
        Outline::Metal => [12, 12, 14],
        Outline::Food => [62, 28, 22],
        Outline::Plant => [22, 40, 24],
        Outline::Cloth => [38, 24, 36],
        Outline::Glow => [48, 22, 58],
    }
}

pub fn downsample_ssaa(hi: &[u8]) -> Vec<u8> {
    downsample_premul(hi, HI, HI, SSAA)
}

pub fn downsample_premul(src: &[u8], w: u32, h: u32, factor: u32) -> Vec<u8> {
    let nw = (w / factor).max(1);
    let nh = (h / factor).max(1);
    let mut dst = vec![0u8; (nw * nh * 4) as usize];
    let n = factor * factor;
    for y in 0..nh {
        for x in 0..nw {
            let mut pr = 0u32;
            let mut pg = 0u32;
            let mut pb = 0u32;
            let mut pa = 0u32;
            for dy in 0..factor {
                for dx in 0..factor {
                    let sx = (x * factor + dx).min(w - 1);
                    let sy = (y * factor + dy).min(h - 1);
                    let i = ((sy * w + sx) * 4) as usize;
                    let a = src[i + 3] as u32;
                    pr += src[i] as u32 * a;
                    pg += src[i + 1] as u32 * a;
                    pb += src[i + 2] as u32 * a;
                    pa += a;
                }
            }
            let o = ((y * nw + x) * 4) as usize;
            if pa == 0 {
                continue;
            }
            dst[o] = (pr / pa) as u8;
            dst[o + 1] = (pg / pa) as u8;
            dst[o + 2] = (pb / pa) as u8;
            dst[o + 3] = (pa / n) as u8;
        }
    }
    dst
}

pub fn downsample_rgba(src: &[u8], w: u32, h: u32) -> Vec<u8> {
    downsample_premul(src, w, h, 2)
}

pub fn finish_icon(cell: &mut [u8], outline: Outline) {
    let src = cell.to_vec();
    let ink = outline_rgb(outline);
    for y in 0..CELL as i32 {
        for x in 0..CELL as i32 {
            let i = ((y as u32 * CELL + x as u32) * 4) as usize;
            if src[i + 3] > 12 {
                continue;
            }
            let mut shade = 0u8;
            for (dx, dy, w) in [(1, 2, 70u8), (2, 2, 40), (1, 1, 50), (0, 2, 36)] {
                let sx = x - dx;
                let sy = y - dy;
                if sx >= 0 && sy >= 0 && sx < CELL as i32 && sy < CELL as i32 {
                    let s = ((sy as u32 * CELL + sx as u32) * 4) as usize;
                    if src[s + 3] > 40 {
                        shade = shade.max(w);
                    }
                }
            }
            if shade > 0 {
                cell[i] = 28;
                cell[i + 1] = 18;
                cell[i + 2] = 16;
                cell[i + 3] = shade;
            }
        }
    }
    let shaded = cell.to_vec();
    for y in 0..CELL as i32 {
        for x in 0..CELL as i32 {
            let i = ((y as u32 * CELL + x as u32) * 4) as usize;
            if shaded[i + 3] > 80 {
                continue;
            }
            let mut edge = false;
            for (dx, dy) in [
                (-1, 0),
                (1, 0),
                (0, -1),
                (0, 1),
                (-1, -1),
                (1, -1),
                (-1, 1),
                (1, 1),
            ] {
                let sx = x + dx;
                let sy = y + dy;
                if sx >= 0 && sy >= 0 && sx < CELL as i32 && sy < CELL as i32 {
                    let s = ((sy as u32 * CELL + sx as u32) * 4) as usize;
                    if src[s + 3] > 90 {
                        edge = true;
                        break;
                    }
                }
            }
            if edge {
                cell[i] = ink[0];
                cell[i + 1] = ink[1];
                cell[i + 2] = ink[2];
                cell[i + 3] = cell[i + 3].max(210);
            }
        }
    }
}

pub fn bloom(cell: &mut [u8], tint: [f32; 3], radius: i32, strength: f32) {
    let src = cell.to_vec();
    let w = CELL as i32;
    for y in 0..w {
        for x in 0..w {
            let i = ((y as u32 * CELL + x as u32) * 4) as usize;
            if src[i + 3] > 40 {
                continue;
            }
            let mut acc = 0.0f32;
            for dy in -radius..=radius {
                for dx in -radius..=radius {
                    let sx = x + dx;
                    let sy = y + dy;
                    if sx < 0 || sy < 0 || sx >= w || sy >= w {
                        continue;
                    }
                    let s = ((sy as u32 * CELL + sx as u32) * 4) as usize;
                    if src[s + 3] < 80 {
                        continue;
                    }
                    let d = ((dx * dx + dy * dy) as f32).sqrt();
                    if d > radius as f32 {
                        continue;
                    }
                    acc += (1.0 - d / radius as f32) * (src[s + 3] as f32 / 255.0);
                }
            }
            if acc <= 0.02 {
                continue;
            }
            let a = (acc * strength).clamp(0.0, 0.55);
            cell[i] = (tint[0] * 255.0) as u8;
            cell[i + 1] = (tint[1] * 255.0) as u8;
            cell[i + 2] = (tint[2] * 255.0) as u8;
            cell[i + 3] = (a * 255.0) as u8;
        }
    }
}

pub fn put(img: &mut [u8], x: i32, y: i32, col: [f32; 4], alpha: f32) {
    if x < 0 || y < 0 || x >= HI as i32 || y >= HI as i32 {
        return;
    }
    let i = ((y as u32 * HI + x as u32) * 4) as usize;
    let a = alpha.clamp(0.0, 1.0);
    let da = img[i + 3] as f32 / 255.0;
    let out_a = a + da * (1.0 - a);
    if out_a <= 0.0 {
        return;
    }
    for c in 0..3 {
        let src = col[c].clamp(0.0, 1.0);
        let dst = img[i + c] as f32 / 255.0;
        img[i + c] = (((src * a + dst * da * (1.0 - a)) / out_a) * 255.0) as u8;
    }
    img[i + 3] = (out_a * 255.0) as u8;
}

pub fn disc(img: &mut [u8], cx: f32, cy: f32, r: f32, col: [f32; 4]) {
    let minx = (cx - r - 1.0).floor().max(0.0) as i32;
    let maxx = (cx + r + 1.0).ceil().min(HI as f32 - 1.0) as i32;
    let miny = (cy - r - 1.0).floor().max(0.0) as i32;
    let maxy = (cy + r + 1.0).ceil().min(HI as f32 - 1.0) as i32;
    for y in miny..=maxy {
        for x in minx..=maxx {
            let dx = x as f32 + 0.5 - cx;
            let dy = y as f32 + 0.5 - cy;
            let d = (dx * dx + dy * dy).sqrt();
            if d <= r {
                let edge = ((r - d) / 1.4).clamp(0.0, 1.0);
                let shade = 0.82 + 0.18 * ((-dx - dy) / (r * 1.6)).clamp(-1.0, 1.0);
                let mut c = col;
                c[0] = (c[0] * shade).min(1.0);
                c[1] = (c[1] * shade).min(1.0);
                c[2] = (c[2] * shade).min(1.0);
                put(img, x, y, c, col[3] * edge);
            }
        }
    }
}

pub fn ellipse(img: &mut [u8], cx: f32, cy: f32, rx: f32, ry: f32, col: [f32; 4]) {
    let minx = (cx - rx - 1.0).floor().max(0.0) as i32;
    let maxx = (cx + rx + 1.0).ceil().min(HI as f32 - 1.0) as i32;
    let miny = (cy - ry - 1.0).floor().max(0.0) as i32;
    let maxy = (cy + ry + 1.0).ceil().min(HI as f32 - 1.0) as i32;
    for y in miny..=maxy {
        for x in minx..=maxx {
            let dx = (x as f32 + 0.5 - cx) / rx.max(0.5);
            let dy = (y as f32 + 0.5 - cy) / ry.max(0.5);
            let d = (dx * dx + dy * dy).sqrt();
            if d <= 1.0 {
                let edge = ((1.0 - d) * rx.min(ry) / 1.4).clamp(0.0, 1.0);
                put(img, x, y, col, col[3] * edge);
            }
        }
    }
}

pub fn stroke(
    img: &mut [u8],
    x0: f32,
    y0: f32,
    x1: f32,
    y1: f32,
    w: f32,
    col: [f32; 4],
    grainy: bool,
) {
    let dx = x1 - x0;
    let dy = y1 - y0;
    let len = (dx * dx + dy * dy).sqrt().max(1.0);
    let steps = (len * 1.5) as i32;
    for i in 0..=steps {
        let t = i as f32 / steps as f32;
        let x = x0 + dx * t;
        let y = y0 + dy * t;
        let mut c = col;
        if grainy {
            let n = hash3(x * 0.2, y * 0.2, t * 8.0);
            c[0] *= 0.86 + 0.22 * n;
            c[1] *= 0.86 + 0.22 * n;
            c[2] *= 0.86 + 0.22 * n;
        }
        disc(img, x, y, w * 0.5, c);
    }
}

pub fn fill_poly(img: &mut [u8], pts: &[[f32; 2]], col: [f32; 4], metal: bool) {
    let mut minx = HI as f32;
    let mut miny = HI as f32;
    let mut maxx = 0.0f32;
    let mut maxy = 0.0f32;
    for p in pts {
        minx = minx.min(p[0]);
        miny = miny.min(p[1]);
        maxx = maxx.max(p[0]);
        maxy = maxy.max(p[1]);
    }
    let x0 = minx.floor().max(0.0) as i32;
    let y0 = miny.floor().max(0.0) as i32;
    let x1 = maxx.ceil().min(HI as f32 - 1.0) as i32;
    let y1 = maxy.ceil().min(HI as f32 - 1.0) as i32;
    for y in y0..=y1 {
        for x in x0..=x1 {
            if inside(pts, x as f32 + 0.5, y as f32 + 0.5) {
                let mut c = col;
                let u = (x as f32 - minx) / (maxx - minx + 1.0);
                let v = (y as f32 - miny) / (maxy - miny + 1.0);
                let key = ((1.0 - u) * 0.55 + (1.0 - v) * 0.45).clamp(0.0, 1.0);
                if metal {
                    let spec = (key * 0.7 + (1.0 - v) * 0.3).clamp(0.0, 1.0);
                    c[0] = (c[0] * (0.70 + 0.42 * spec)).min(1.0);
                    c[1] = (c[1] * (0.70 + 0.42 * spec)).min(1.0);
                    c[2] = (c[2] * (0.70 + 0.42 * spec)).min(1.0);
                } else {
                    c[0] = (c[0] * (0.78 + 0.28 * key)).min(1.0);
                    c[1] = (c[1] * (0.78 + 0.28 * key)).min(1.0);
                    c[2] = (c[2] * (0.78 + 0.28 * key)).min(1.0);
                }
                put(img, x, y, c, c[3]);
            }
        }
    }
}

pub fn spec_line(img: &mut [u8], x0: f32, y0: f32, x1: f32, y1: f32, w: f32) {
    stroke(img, x0, y0, x1, y1, w, [1.0, 1.0, 1.0, 0.55], false);
}

fn inside(pts: &[[f32; 2]], x: f32, y: f32) -> bool {
    let mut c = false;
    let mut j = pts.len() - 1;
    for i in 0..pts.len() {
        let pi = pts[i];
        let pj = pts[j];
        if ((pi[1] > y) != (pj[1] > y))
            && (x < (pj[0] - pi[0]) * (y - pi[1]) / (pj[1] - pi[1] + 1e-6) + pi[0])
        {
            c = !c;
        }
        j = i;
    }
    c
}

/// Tier ladder. Luminance rises from wood through aetherite. Only aetherite glows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tier {
    Wood,
    Stone,
    Emberite,
    Verdigris,
    Silverine,
    Aetherite,
}

impl Tier {
    pub fn metal(self) -> [f32; 4] {
        match self {
            Self::Wood => [0.62, 0.44, 0.26, 1.0],
            Self::Stone => [0.50, 0.56, 0.66, 1.0],
            Self::Emberite => [0.96, 0.50, 0.24, 1.0],
            Self::Verdigris => [0.28, 0.82, 0.70, 1.0],
            Self::Silverine => [0.90, 0.93, 0.98, 1.0],
            Self::Aetherite => [0.80, 0.58, 1.00, 1.0],
        }
    }

    pub fn accent(self) -> [f32; 4] {
        match self {
            Self::Wood => [0.82, 0.66, 0.42, 1.0],
            Self::Stone => [0.72, 0.76, 0.84, 1.0],
            Self::Emberite => [1.00, 0.86, 0.32, 1.0],
            Self::Verdigris => [0.74, 0.52, 0.28, 1.0],
            Self::Silverine => [1.00, 1.00, 1.00, 1.0],
            Self::Aetherite => [0.98, 0.62, 0.86, 1.0],
        }
    }
}
