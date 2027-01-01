//! Bitmap text and buttons. A button is both the quad that is drawn and the
//! rectangle that is clicked, so the two cannot drift apart.
//!
//! This crate does not use wgpu. `present` turns a `UiInput` into a `UiFrame`.

mod inventory;
mod screens;

pub use inventory::book_page_rows;

pub use screens::{present, to_logical, Bearing, IconSpot, PlayPrefs, Screen, UiAction, UiFrame, UiInput, UiModel, UiPathNode, UiRecipe, UiSlot};

use std::collections::HashMap;

use fontdue::{Font, FontSettings};

pub const ATLAS: u32 = 512;

#[derive(Clone, Copy)]
pub struct Glyph {
    pub u0: f32,
    pub v0: f32,
    pub u1: f32,
    pub v1: f32,
    pub w: f32,
    pub h: f32,
    pub advance: f32,
    pub xmin: f32,
    pub ymin: f32,
}

pub struct Fonts {
    title: Font,
    body: Font,
    bold: Font,
    pub pixels: Vec<u8>,
    glyphs: HashMap<(u8, char), Glyph>,
    pen_x: u32,
    pen_y: u32,
    row_h: u32,
    pub dirty: bool,
}

impl Fonts {
    pub fn load() -> Self {
        let settings = FontSettings { scale: 40.0, ..FontSettings::default() };
        let title = Font::from_bytes(
            include_bytes!("../../../../assets/fonts/TidewakeTitle.ttf") as &[u8],
            settings,
        )
        .expect("title font");
        let body = Font::from_bytes(
            include_bytes!("../../../../assets/fonts/TidewakeBody.ttf") as &[u8],
            settings,
        )
        .expect("body font");
        let bold = Font::from_bytes(
            include_bytes!("../../../../assets/fonts/TidewakeBold.ttf") as &[u8],
            settings,
        )
        .expect("bold font");
        let mut pixels = vec![0u8; (ATLAS * ATLAS) as usize];
        pixels[0] = 255; // 1×1 white texel for solid rectangles
        Self {
            title,
            body,
            bold,
            pixels,
            glyphs: HashMap::new(),
            pen_x: 2,
            pen_y: 1,
            row_h: 1,
            dirty: true,
        }
    }

    fn font(&self, which: u8) -> &Font {
        match which {
            0 => &self.title,
            2 => &self.bold,
            _ => &self.body,
        }
    }

    pub fn glyph(&mut self, which: u8, ch: char, px: f32) -> Glyph {
        if let Some(g) = self.glyphs.get(&(which, ch)) {
            let scale = px / 40.0;
            return Glyph {
                w: g.w * scale,
                h: g.h * scale,
                advance: g.advance * scale,
                xmin: g.xmin * scale,
                ymin: g.ymin * scale,
                ..*g
            };
        }
        let (metrics, bitmap) = self.font(which).rasterize(ch, 40.0);
        let gw = metrics.width as u32;
        let gh = metrics.height as u32;
        if self.pen_x + gw + 1 >= ATLAS {
            self.pen_x = 2;
            self.pen_y += self.row_h + 1;
            self.row_h = 1;
        }
        if gh > self.row_h {
            self.row_h = gh;
        }
        for row in 0..gh {
            let dst = ((self.pen_y + row) * ATLAS + self.pen_x) as usize;
            let src = (row * gw) as usize;
            if dst + gw as usize <= self.pixels.len() && !bitmap.is_empty() {
                self.pixels[dst..dst + gw as usize].copy_from_slice(&bitmap[src..src + gw as usize]);
            }
        }
        let g = Glyph {
            u0: self.pen_x as f32 / ATLAS as f32,
            v0: self.pen_y as f32 / ATLAS as f32,
            u1: (self.pen_x + gw) as f32 / ATLAS as f32,
            v1: (self.pen_y + gh) as f32 / ATLAS as f32,
            w: gw as f32,
            h: gh as f32,
            advance: metrics.advance_width,
            xmin: metrics.xmin as f32,
            ymin: metrics.ymin as f32,
        };
        self.pen_x += gw + 1;
        self.glyphs.insert((which, ch), g);
        self.dirty = true;
        let scale = px / 40.0;
        Glyph {
            w: g.w * scale,
            h: g.h * scale,
            advance: g.advance * scale,
            xmin: g.xmin * scale,
            ymin: g.ymin * scale,
            ..g
        }
    }

    pub fn width(&mut self, which: u8, text: &str, px: f32) -> f32 {
        let mut chars = text.chars();
        let Some(first) = chars.next() else { return 0.0 };
        let g0 = self.glyph(which, first, px);
        // Include left side-bearing so a leading "T" is not clipped by a tight pill.
        let mut w = g0.advance.max(g0.xmin + g0.w) - g0.xmin.min(0.0);
        for ch in chars {
            w += self.glyph(which, ch, px).advance;
        }
        w
    }

    /// Left edge of the first inked pixel, relative to the text origin.
    pub fn ink_left(&mut self, which: u8, text: &str, px: f32) -> f32 {
        text.chars().next().map(|ch| self.glyph(which, ch, px).xmin).unwrap_or(0.0)
    }
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub struct UiVert {
    pub pos: [f32; 2],
    pub uv: [f32; 2],
    pub col: [f32; 4],
}

pub struct Writer<'a> {
    pub fonts: &'a mut Fonts,
    /// Glyphs and solid shapes. Drawn with the font atlas.
    pub verts: &'a mut Vec<UiVert>,
    /// Textured item and journal icons. A separate list so a later pass can bind another texture.
    pub icons: &'a mut Vec<UiVert>,
    /// Block icons the renderer paints from the isometric atlas.
    pub spots: &'a mut Vec<IconSpot>,
    /// Counts and durability, drawn after the icon atlas so they sit on top of the pictures.
    pub front: &'a mut Vec<crate::UiVert>,
    pub w: f32,
    pub h: f32,
}

impl Writer<'_> {
    fn clip(&self, x: f32, y: f32) -> [f32; 2] {
        [x / self.w * 2.0 - 1.0, 1.0 - y / self.h * 2.0]
    }

    pub fn circle(&mut self, cx: f32, cy: f32, r: f32, col: [f32; 4]) {
        let uv = 0.5 / ATLAS as f32;
        let n = 12;
        for i in 0..n {
            let a0 = i as f32 / n as f32 * std::f32::consts::TAU;
            let a1 = (i + 1) as f32 / n as f32 * std::f32::consts::TAU;
            for p in [
                self.clip(cx, cy),
                self.clip(cx + a0.cos() * r, cy + a0.sin() * r),
                self.clip(cx + a1.cos() * r, cy + a1.sin() * r),
            ] {
                self.verts.push(UiVert { pos: p, uv: [uv, uv], col });
            }
        }
    }

    pub fn hexagon(&mut self, cx: f32, cy: f32, r: f32, col: [f32; 4]) {
        let uv = 0.5 / ATLAS as f32;
        for i in 0..6 {
            let a0 = i as f32 * std::f32::consts::FRAC_PI_3 - std::f32::consts::FRAC_PI_6;
            let a1 = a0 + std::f32::consts::FRAC_PI_3;
            let tri = [
                self.clip(cx, cy),
                self.clip(cx + a0.cos() * r, cy + a0.sin() * r),
                self.clip(cx + a1.cos() * r, cy + a1.sin() * r),
            ];
            for p in tri {
                self.verts.push(UiVert { pos: p, uv: [uv, uv], col });
            }
        }
    }

    pub fn rect(&mut self, x: f32, y: f32, w: f32, h: f32, col: [f32; 4]) {
        let uv = 0.5 / ATLAS as f32;
        self.quad(x, y, w, h, uv, uv, uv, uv, col);
    }

    /// A filled rounded rectangle. Each corner is only its outer quarter-circle,
    /// so a translucent fill does not stack on itself and bloom at the caps.
    pub fn round_rect(&mut self, x: f32, y: f32, w: f32, h: f32, radius: f32, col: [f32; 4]) {
        self.round_rect_into(x, y, w, h, radius, col, false);
    }

    /// Rounded rect on the front layer, above item icons.
    pub fn round_rect_front(&mut self, x: f32, y: f32, w: f32, h: f32, radius: f32, col: [f32; 4]) {
        self.round_rect_into(x, y, w, h, radius, col, true);
    }

    fn round_rect_into(&mut self, x: f32, y: f32, w: f32, h: f32, radius: f32, col: [f32; 4], front: bool) {
        let r = radius.max(0.0).min(w * 0.5).min(h * 0.5);
        if r < 0.5 {
            if front {
                self.rect_front(x, y, w, h, col);
            } else {
                self.rect(x, y, w, h, col);
            }
            return;
        }
        let rect = |ui: &mut Self, x, y, w, h, col| {
            if front {
                ui.rect_front(x, y, w, h, col);
            } else {
                ui.rect(x, y, w, h, col);
            }
        };
        rect(self, x + r, y, w - r * 2.0, h, col);
        rect(self, x, y + r, r, h - r * 2.0, col);
        rect(self, x + w - r, y + r, r, h - r * 2.0, col);
        // Screen y grows downward: 0 is right, π/2 is down.
        self.corner_into(x + r, y + r, r, std::f32::consts::PI, col, front);
        self.corner_into(x + w - r, y + r, r, std::f32::consts::PI * 1.5, col, front);
        self.corner_into(x + w - r, y + h - r, r, 0.0, col, front);
        self.corner_into(x + r, y + h - r, r, std::f32::consts::FRAC_PI_2, col, front);
    }

    /// A quarter-circle fan. `start` is the first edge, sweeping a right angle clockwise in screen space.
    fn corner_into(&mut self, cx: f32, cy: f32, r: f32, start: f32, col: [f32; 4], front: bool) {
        let uv = 0.5 / ATLAS as f32;
        let n = 6;
        let sweep = std::f32::consts::FRAC_PI_2;
        for i in 0..n {
            let a0 = start + sweep * i as f32 / n as f32;
            let a1 = start + sweep * (i + 1) as f32 / n as f32;
            for p in [
                self.clip(cx, cy),
                self.clip(cx + a0.cos() * r, cy + a0.sin() * r),
                self.clip(cx + a1.cos() * r, cy + a1.sin() * r),
            ] {
                let dest = if front { &mut *self.front } else { &mut *self.verts };
                dest.push(UiVert { pos: p, uv: [uv, uv], col });
            }
        }
    }

    /// A stroked segment, for the reticle and wayfinder ticks.
    pub fn line(&mut self, x0: f32, y0: f32, x1: f32, y1: f32, thickness: f32, col: [f32; 4]) {
        let dx = x1 - x0;
        let dy = y1 - y0;
        let len = (dx * dx + dy * dy).sqrt().max(0.001);
        let t = thickness.max(1.0) * 0.5;
        let px = -dy / len * t;
        let py = dx / len * t;
        let uv = 0.5 / ATLAS as f32;
        let p = [
            self.clip(x0 + px, y0 + py),
            self.clip(x1 + px, y1 + py),
            self.clip(x1 - px, y1 - py),
            self.clip(x0 - px, y0 - py),
        ];
        for i in [0, 1, 2, 0, 2, 3] {
            self.verts.push(UiVert { pos: p[i], uv: [uv, uv], col });
        }
    }

    /// A rectangular outline of `thickness` pixels.
    pub fn border(&mut self, x: f32, y: f32, w: f32, h: f32, thickness: f32, col: [f32; 4]) {
        let t = thickness.max(1.0);
        self.rect(x, y, w, t, col);
        self.rect(x, y + h - t, w, t, col);
        self.rect(x, y, t, h, col);
        self.rect(x + w - t, y, t, h, col);
    }

    /// A textured quad. `uv` is (u0, v0, u1, v1) in the icon atlas.
    pub fn icon(&mut self, x: f32, y: f32, w: f32, h: f32, uv: [f32; 4], col: [f32; 4]) {
        let p = [
            self.clip(x, y),
            self.clip(x + w, y),
            self.clip(x + w, y + h),
            self.clip(x, y + h),
        ];
        let uvs = [[uv[0], uv[1]], [uv[2], uv[1]], [uv[2], uv[3]], [uv[0], uv[3]]];
        for i in [0, 1, 2, 0, 2, 3] {
            self.icons.push(UiVert { pos: p[i], uv: uvs[i], col });
        }
    }

    pub fn text_front(&mut self, which: u8, text: &str, x: f32, y: f32, px: f32, col: [f32; 4], center: bool) {
        self.write_text(which, text, x, y, px, col, center, true);
    }

    pub fn rect_front(&mut self, x: f32, y: f32, w: f32, h: f32, col: [f32; 4]) {
        let uv = 0.5 / ATLAS as f32;
        self.quad_into(x, y, w, h, uv, uv, uv, uv, col, true);
    }

    pub fn text(&mut self, which: u8, text: &str, x: f32, y: f32, px: f32, col: [f32; 4], center: bool) {
        self.write_text(which, text, x, y, px, col, center, false);
    }

    fn write_text(&mut self, which: u8, text: &str, mut x: f32, y: f32, px: f32, col: [f32; 4], center: bool, front: bool) {
        if center {
            x -= self.fonts.width(which, text, px) * 0.5;
        }
        for ch in text.chars() {
            let g = self.fonts.glyph(which, ch, px);
            let gy = y - g.ymin - g.h;
            if g.w > 0.0 && g.h > 0.0 {
                self.quad_into(x + g.xmin, gy, g.w, g.h, g.u0, g.v0, g.u1, g.v1, col, front);
            }
            x += g.advance;
        }
    }

    fn quad(&mut self, x: f32, y: f32, w: f32, h: f32, u0: f32, v0: f32, u1: f32, v1: f32, col: [f32; 4]) {
        self.quad_into(x, y, w, h, u0, v0, u1, v1, col, false);
    }

    fn quad_into(&mut self, x: f32, y: f32, w: f32, h: f32, u0: f32, v0: f32, u1: f32, v1: f32, col: [f32; 4], front: bool) {
        let p = [
            self.clip(x, y),
            self.clip(x + w, y),
            self.clip(x + w, y + h),
            self.clip(x, y + h),
        ];
        let uv = [[u0, v0], [u1, v0], [u1, v1], [u0, v1]];
        let idx = [0, 1, 2, 0, 2, 3];
        let dest = if front { &mut *self.front } else { &mut *self.verts };
        for i in idx {
            dest.push(UiVert { pos: p[i], uv: uv[i], col });
        }
    }
}

#[derive(Clone, Copy)]
pub struct Button {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Button {
    pub fn hit(&self, mx: f32, my: f32) -> bool {
        mx >= self.x && mx <= self.x + self.w && my >= self.y && my <= self.y + self.h
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rounded_corners_do_not_redraw_a_full_disc() {
        let mut fonts = Fonts::load();
        let mut verts = Vec::new();
        let mut icons = Vec::new();
        let mut spots = Vec::new();
        let mut front = Vec::new();
        let mut ui = Writer { fonts: &mut fonts, verts: &mut verts, icons: &mut icons, spots: &mut spots, front: &mut front, w: 200.0, h: 200.0 };
        ui.round_rect(10.0, 10.0, 80.0, 40.0, 12.0, [1.0, 1.0, 1.0, 0.4]);
        // 3 body rects (18 verts) + 4 quarter fans of 6 triangles (72 verts).
        // A full disc on each corner is 12*3*4 = 144 verts and blooms where it overlaps the body.
        assert_eq!(verts.len(), 18 + 72);
    }
}
