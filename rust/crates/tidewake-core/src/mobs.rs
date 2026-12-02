//! Creature behaviour from `entities.py`.
//!
//! Ground animals walk, shy away, and step up. Fliers cruise. Gloomlings fade
//! when the tide is light and fall away below the cloud sea.

use crate::config::{CLOUD_SEA, LAYER};
use crate::hex::cell_at;
use crate::materials::{self, id};
use crate::player::Cells;

const FLYING: &[&str] = &["skywhale", "fairy", "skyjelly", "cloudray"];

pub struct Mob {
    pub kind: &'static str,
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub yaw: f32,
    pub vx: f64,
    pub vy: f64,
    pub vz: f64,
    pub hp: f32,
    pub speed: f32,
    pub radius: f32,
    pub height: f32,
    pub scale: f32,
    pub hostile: bool,
    pub think: f32,
    pub walking: bool,
    pub on_ground: bool,
    pub t: f32,
    pub fade: f32,
    pub panic: f32,
    pub seed: f32,
    pub home: (f64, f64, f64),
    pub cruise_y: f64,
    pub tether: Option<f64>,
    pub alive: bool,
    pub name: Option<&'static str>,
    pub line: Option<&'static str>,
}

pub fn kind_stats(kind: &str) -> (f32, f32, f32, f32, bool) {
    match kind {
        "woolhop" => (8.0, 1.6, 0.45, 1.05, false),
        "pebblebeak" => (4.0, 1.9, 0.25, 0.80, false),
        "mossback" => (14.0, 0.8, 0.55, 0.56, false),
        "gloomling" => (10.0, 2.9, 0.40, 0.84, true),
        "brute" => (26.0, 2.2, 0.65, 1.40, true),
        "skywhale" => (40.0, 0.55, 2.20, 1.60, false),
        "fairy" => (2.0, 1.35, 0.16, 0.28, false),
        "skyjelly" => (6.0, 0.65, 0.48, 0.72, false),
        "cloudray" => (10.0, 0.95, 0.85, 0.36, false),
        "mossturtle" => (16.0, 0.55, 0.62, 0.64, false),
        "crystalbeetle" => (5.0, 2.4, 0.22, 0.28, false),
        "islekit" => (4.0, 2.2, 0.22, 0.42, false),
        "guide" => (20.0, 0.0, 0.4, 1.66, false),
        _ => (6.0, 1.0, 0.4, 1.0, false),
    }
}

fn shy_radius(kind: &str) -> Option<f32> {
    match kind {
        "islekit" => Some(8.0),
        "crystalbeetle" => Some(4.5),
        "mossturtle" => Some(5.5),
        _ => None,
    }
}

fn scale_of(kind: &str) -> f32 {
    match kind {
        "brute" => 1.7,
        "skywhale" => 3.4,
        "mossturtle" => 1.25,
        "skyjelly" => 1.35,
        "cloudray" => 2.1,
        _ => 1.0,
    }
}

impl Mob {
    pub fn new(kind: &'static str, x: f64, y: f64, z: f64, yaw: f32) -> Self {
        let (hp, speed, radius, height, hostile) = kind_stats(kind);
        Self {
            kind, x, y, z, yaw, vx: 0.0, vy: 0.0, vz: 0.0, hp, speed, radius, height,
            scale: scale_of(kind), hostile, think: 0.4, walking: false, on_ground: true,
            t: 0.0, fade: 1.0, panic: 0.0, seed: 0.37, home: (x, y, z), cruise_y: y,
            tether: None, alive: true, name: None, line: None,
        }
    }

    pub fn guide(name: &'static str, line: &'static str, x: f64, y: f64, z: f64) -> Self {
        let mut mob = Self::new("guide", x, y, z, 0.0);
        mob.name = Some(name);
        mob.line = Some(line);
        mob
    }

    fn roll(&mut self) -> f32 {
        self.seed = (self.seed * 1.37 + 0.13).fract();
        self.seed
    }

    pub fn update<W: Cells + ?Sized>(&mut self, dt: f32, world: &W, px: f64, py: f64, pz: f64, dusk: f32, peaceful: bool) {
        if !self.alive {
            return;
        }
        let _ = py;
        self.t += dt;
        self.think -= dt;
        self.panic = (self.panic - dt).max(0.0);
        if FLYING.contains(&self.kind) {
            self.fly(dt, world, dusk);
            return;
        }
        let dx = px - self.x;
        let dz = pz - self.z;
        let dist = dx.hypot(dz);
        let mut want = 0.0;
        if self.hostile {
            if dusk < 0.25 || peaceful {
                self.fade -= dt * 0.6;
                if self.fade <= 0.0 {
                    self.alive = false;
                    return;
                }
            }
            if dist < 18.0 && !peaceful {
                self.yaw = dx.atan2(-dz) as f32;
                want = if dist > 0.9 { self.speed } else { 0.0 };
            } else if self.think <= 0.0 {
                self.think = 2.0 + self.roll() * 3.0;
                self.yaw = self.roll() * std::f32::consts::TAU;
                self.walking = self.roll() < 0.5;
            }
            if dist >= 18.0 && self.walking {
                want = self.speed * 0.4;
            }
        } else if let Some(shy) = shy_radius(self.kind) {
            if dist < shy as f64 {
                self.yaw = (-dx).atan2(dz) as f32 + (self.t * 4.0).sin() * 18.0_f32.to_radians();
                want = self.speed * if self.kind == "islekit" { 1.8 } else { 1.35 };
            } else {
                self.wander_into(&mut want);
            }
        } else if self.panic > 0.0 {
            self.yaw = (-dx).atan2(dz) as f32 + (self.t * 3.0).sin() * 25.0_f32.to_radians();
            want = self.speed * 2.0;
        } else {
            self.wander_into(&mut want);
        }
        let (fx, fz) = (self.yaw.sin() as f64, -self.yaw.cos() as f64);
        let k = (8.0 * dt as f64).min(1.0);
        self.vx += (fx * want as f64 - self.vx) * k;
        self.vz += (fz * want as f64 - self.vz) * k;
        self.walking = want > 0.05;
        if self.walking && self.on_ground {
            let ax = self.x + fx * (self.radius as f64 + 0.6);
            let az = self.z + fz * (self.radius as f64 + 0.6);
            let supported = (1..=3).any(|k| solid_at(world, ax, self.y - LAYER * k as f64 - 0.01, az));
            if !supported {
                self.vx = 0.0;
                self.vz = 0.0;
                self.yaw = (self.yaw + 150.0_f32.to_radians()).rem_euclid(std::f32::consts::TAU);
                self.think = 1.0;
            }
        }
        if !self.on_ground {
            self.vy = (self.vy - 24.0 * dt as f64).max(-30.0);
        } else {
            self.vy = self.vy.min(0.0);
        }
        self.step(world, dt);
        if self.y < CLOUD_SEA as f64 * LAYER - 4.0 {
            self.alive = false;
        }
    }

    fn wander_into(&mut self, want: &mut f32) {
        if self.think <= 0.0 {
            self.think = 1.5 + self.roll() * 3.5;
            self.walking = self.roll() < 0.55;
            let turn = (self.roll() - 0.5) * 240.0_f32.to_radians();
            self.yaw = (self.yaw + turn).rem_euclid(std::f32::consts::TAU);
            if let Some(tether) = self.tether {
                let (hx, _, hz) = self.home;
                if (self.x - hx).hypot(self.z - hz) > tether {
                    self.yaw = (hx - self.x).atan2(-(hz - self.z)) as f32;
                    self.walking = true;
                }
            }
        }
        *want = if self.walking { self.speed } else { 0.0 };
    }

    fn fly<W: Cells + ?Sized>(&mut self, dt: f32, world: &W, dusk: f32) {
        let (fx, fz) = (self.yaw.sin() as f64, -self.yaw.cos() as f64);
        let (hx, hy, hz) = self.home;
        if self.kind == "skywhale" || self.kind == "cloudray" {
            if self.think <= 0.0 {
                self.think = if self.kind == "skywhale" { 8.0 + self.roll() * 12.0 } else { 4.0 + self.roll() * 6.0 };
                self.yaw = (self.yaw + (self.roll() - 0.5) * 1.6).rem_euclid(std::f32::consts::TAU);
                self.cruise_y = (CLOUD_SEA as f64 * LAYER + 8.0).max(self.cruise_y + (self.roll() as f64 - 0.5) * 5.0);
            }
            let want = self.speed as f64;
            let k = (if self.kind == "skywhale" { 1.1 } else { 2.2 } * dt as f64).min(1.0);
            self.vx += (fx * want - self.vx) * k;
            self.vz += (fz * want - self.vz) * k;
            let bob = if self.kind == "skywhale" { (self.t * 0.18).sin() as f64 * 1.4 } else { (self.t * 0.55).sin() as f64 * 1.1 };
            let tgt = self.cruise_y + bob;
            let gain = if self.kind == "skywhale" { 0.25 } else { 0.45 };
            self.vy += ((tgt - self.y) * gain - self.vy) * (if self.kind == "skywhale" { 1.8 } else { 2.4 } * dt as f64).min(1.0);
        } else if self.kind == "skyjelly" {
            if self.think <= 0.0 {
                self.think = 2.0 + self.roll() * 3.0;
                self.yaw = (self.yaw + (self.roll() - 0.5) * 3.4).rem_euclid(std::f32::consts::TAU);
                if (self.x - hx).hypot(self.z - hz) > 14.0 {
                    self.yaw = (hx - self.x).atan2(-(hz - self.z)) as f32;
                }
            }
            let k = (2.0 * dt as f64).min(1.0);
            self.vx += (fx * self.speed as f64 - self.vx) * k;
            self.vz += (fz * self.speed as f64 - self.vz) * k;
            let bob = hy + (self.t * 0.7 + self.seed * 6.0).sin() as f64 * 1.6;
            self.vy += ((bob - self.y) * 0.8 - self.vy) * (2.0 * dt as f64).min(1.0);
        } else {
            if self.think <= 0.0 {
                self.think = 0.7 + self.roll() * 1.7;
                self.yaw = (self.yaw + (self.roll() - 0.5) * 4.8).rem_euclid(std::f32::consts::TAU);
                if (self.x - hx).hypot(self.z - hz) > 4.5 {
                    self.yaw = (hx - self.x).atan2(-(hz - self.z)) as f32;
                }
            }
            let mut dart = 1.35 + if dusk > 0.35 { 0.7 } else { 0.0 };
            if self.think < 0.35 {
                dart *= 1.0;
            }
            let want = self.speed as f64 * dart as f64 * (0.55 + 0.45 * if self.think < 0.35 { 1.0 } else { 0.0 });
            let k = (6.0 * dt as f64).min(1.0);
            self.vx += (fx * want - self.vx) * k;
            self.vz += (fz * want - self.vz) * k;
            let mut bob = hy + 0.55 + (self.t * 2.6 + self.seed * 8.0).sin() as f64 * 0.28;
            if dusk > 0.35 {
                bob += 0.15;
            }
            self.vy += ((bob - self.y) * 2.4 - self.vy) * k;
        }
        self.x += self.vx * dt as f64;
        self.y += self.vy * dt as f64;
        self.z += self.vz * dt as f64;
        self.walking = true;
        self.on_ground = false;
        let floor = CLOUD_SEA as f64 * LAYER + if self.kind == "skywhale" { 4.0 } else if self.kind == "cloudray" { 3.0 } else { 2.0 };
        if self.y < floor {
            self.vy = self.vy.abs() + 0.5;
            self.y = floor;
        }
        if solid_at(world, self.x, self.y, self.z) {
            self.vy = self.vy.max(1.8);
            self.yaw = (self.yaw + 0.5).rem_euclid(std::f32::consts::TAU);
        }
        if self.y < CLOUD_SEA as f64 * LAYER - 2.0 {
            self.alive = false;
        }
    }

    fn step<W: Cells + ?Sized>(&mut self, world: &W, dt: f32) {
        let nx = self.x + self.vx * dt as f64;
        let nz = self.z + self.vz * dt as f64;
        if !blocked(world, self, nx, self.y, nz) {
            self.x = nx;
            self.z = nz;
        } else if self.on_ground {
            self.think = 0.0;
        }
        let ny = self.y + self.vy * dt as f64;
        if self.vy <= 0.0 && blocked(world, self, self.x, ny, self.z) {
            let (q, r) = cell_at(self.x, self.z);
            let ly = (self.y / LAYER).floor() as i32;
            let mut top = None;
            for k in (ly - 3..=ly).rev() {
                if materials::is_solid(world.get(q, r, k)) {
                    let surface = (k + 1) as f64 * LAYER;
                    if surface <= self.y + 0.2 {
                        top = Some(surface);
                        break;
                    }
                }
            }
            if let Some(top) = top {
                self.y = top + 0.001;
            }
            self.vy = 0.0;
            self.on_ground = true;
        } else {
            self.y = ny;
            self.on_ground = false;
        }
    }
}

fn solid_at<W: Cells + ?Sized>(world: &W, x: f64, y: f64, z: f64) -> bool {
    let (q, r) = cell_at(x, z);
    let ly = (y / LAYER).floor() as i32;
    let idn = world.get(q, r, ly);
    idn != 0 && materials::is_solid(idn) && idn != id::WATER
}

fn blocked<W: Cells + ?Sized>(world: &W, mob: &Mob, x: f64, y: f64, z: f64) -> bool {
    let h = mob.height * mob.scale;
    for oy in [0.05, h as f64 * 0.5, h as f64 - 0.05] {
        if solid_at(world, x, y + oy, z) {
            return true;
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Empty;
    impl Cells for Empty {
        fn get(&self, _q: i64, _r: i64, _y: i32) -> u8 {
            0
        }
    }

    #[test]
    fn gloomlings_fade_in_the_light_and_woolhops_stay_gentle() {
        let mut m = Mob::new("gloomling", 0.0, 40.0, 0.0, 0.0);
        m.update(1.0, &Empty, 0.0, 40.0, 0.0, 0.0, false);
        assert!(m.fade < 0.5, "{}", m.fade);
        assert!(m.alive);
        m.update(1.0, &Empty, 0.0, 40.0, 0.0, 0.0, false);
        assert!(!m.alive);
        let (hp, speed, _, _, hostile) = kind_stats("woolhop");
        assert!(!hostile && hp == 8.0 && (speed - 1.6).abs() < 1e-3);
        let mut hop = Mob::new("islekit", 0.0, 40.0, 0.0, 0.0);
        hop.update(0.2, &Empty, 1.0, 40.0, 0.0, 0.0, false);
        assert!(hop.walking, "an islekit bolts when you stand inside its shy radius");
    }
}
