//! The wanderer, copied from `tidewake/models.py` `wanderer`.
//!
//! Plain unclothed base figure. Feet at y = 0, face toward local -z, back toward +z.
//! The glutes are stepped boxes sunk into the recessed pelvis. The front of the
//! hips stays the smooth pelvis prism: no genitals and no frontal bulge.

use tidewake_mesh::{CpuMesh, Vert};
use tidewake_core::hex;
use tidewake_core::mob_ai::BehaviorState;
use tidewake_core::mobs::MobPose;

const SKIN: [f32; 3] = [0.90, 0.74, 0.62];
const HAIR: [f32; 3] = [0.28, 0.20, 0.18];

/// Rig a creature from the interpolated AI pose so hops, banks, and pulses stay jitter-free.
pub fn mob_mesh_pose(kind: &str, name: Option<&str>, pose: &MobPose) -> CpuMesh {
    let mut mesh = if kind == "guide" {
        guide(guide_color(name.unwrap_or("Willow")), pose.t)
    } else {
        creature_pose(kind, pose)
    };
    apply_body_tells(kind, pose, &mut mesh);
    apply_head_look(kind, pose.head_yaw_offset, &mut mesh);
    apply_persona_look(pose, &mut mesh);
    apply_hurt_and_death(pose, &mut mesh);
    let s: f32 = match kind {
        "brute" => 1.7,
        "skywhale" => 3.4,
        "mossturtle" => 1.25,
        "skyjelly" => 1.35,
        "cloudray" => 2.1,
        _ => 1.0,
    } * pose.size_mul;
    if (s - 1.0).abs() > 0.001 {
        for v in &mut mesh.verts {
            v.pos[0] *= s;
            v.pos[1] *= s;
            v.pos[2] *= s;
        }
    }
    mesh
}

fn apply_hurt_and_death(pose: &MobPose, mesh: &mut CpuMesh) {
    if pose.hurt > 0.0 {
        for v in &mut mesh.verts {
            v.col[0] = (v.col[0] * 1.0).clamp(0.05, 1.0);
            v.col[1] = (v.col[1] * 0.55).clamp(0.05, 1.0);
            v.col[2] = (v.col[2] * 0.55).clamp(0.05, 1.0);
        }
    }
    let fade = pose.fade.clamp(0.0, 1.0);
    if fade < 0.999 {
        for v in &mut mesh.verts {
            v.col[0] *= fade;
            v.col[1] *= fade;
            v.col[2] *= fade;
        }
    }
}

fn apply_persona_look(pose: &MobPose, mesh: &mut CpuMesh) {
    let value = 1.0 + pose.tint_value;
    let hue = pose.tint_hue;
    for v in &mut mesh.verts {
        v.col[0] = (v.col[0] * value + hue).clamp(0.05, 1.0);
        v.col[1] = (v.col[1] * value).clamp(0.05, 1.0);
        v.col[2] = (v.col[2] * value - hue * 0.6).clamp(0.05, 1.0);
    }
}

/// Rotate only head/neck vertices so a glance never yaws the whole body.
fn apply_head_look(kind: &str, head_yaw: f32, mesh: &mut CpuMesh) {
    if head_yaw.abs() < 1e-4 {
        return;
    }
    let (y0, z_cut) = match kind {
        "woolhop" => (0.52, -0.18),
        "pebblebeak" => (0.46, -0.08),
        "mossback" | "mossturtle" => (0.14, -0.38),
        "gloomling" | "brute" => (0.50, -0.08),
        "skywhale" => (0.28, -1.05),
        "fairy" => (0.08, 0.04),
        "skyjelly" => (0.48, 0.20),
        "cloudray" => (0.10, -0.48),
        "crystalbeetle" => (0.12, -0.08),
        "islekit" => (0.20, -0.10),
        "guide" => (1.02, 0.22),
        _ => (0.50, -0.10),
    };
    let (s, c) = (head_yaw.sin(), head_yaw.cos());
    for v in &mut mesh.verts {
        if v.pos[1] >= y0 && v.pos[2] <= z_cut {
            let (x, z) = (v.pos[0], v.pos[2]);
            v.pos[0] = x * c - z * s;
            v.pos[2] = x * s + z * c;
            let (nx, nz) = (v.nrm[0], v.nrm[2]);
            v.nrm[0] = nx * c - nz * s;
            v.nrm[2] = nx * s + nz * c;
        }
    }
}

fn apply_body_tells(kind: &str, pose: &MobPose, mesh: &mut CpuMesh) {
    let squash = pose.squash.clamp(0.55, 1.35);
    if (squash - 1.0).abs() > 0.01 {
        let xz = 1.0 / squash.sqrt();
        for v in &mut mesh.verts {
            v.pos[0] *= xz;
            v.pos[1] *= squash;
            v.pos[2] *= xz;
        }
    }
    if kind == "mossturtle" && pose.tuck_amount > 0.05 {
        let tuck = pose.tuck_amount.clamp(0.0, 1.0);
        for v in &mut mesh.verts {
            // Pull the head, neck, and legs inward toward the shell.
            if v.pos[1] < 0.22 || v.pos[2] < -0.35 {
                v.pos[0] *= 1.0 - 0.72 * tuck;
                v.pos[2] *= 1.0 - 0.55 * tuck;
                v.pos[1] = v.pos[1] * (1.0 - 0.35 * tuck) + 0.18 * tuck;
            }
        }
    }
    if kind == "skyjelly" {
        let contract = 1.0 - 0.22 * (1.0 - (pose.pulse_phase * std::f32::consts::TAU).cos()) * 0.5;
        let expand = 1.0 + 0.10 * pose.pulse_phase.sin().abs();
        let bell = if pose.pulse_phase < 0.28 { contract } else { expand };
        for v in &mut mesh.verts {
            if v.pos[1] > 0.30 {
                v.pos[0] *= bell;
                v.pos[2] *= bell;
                v.pos[1] = 0.30 + (v.pos[1] - 0.30) * (2.0 - bell);
            }
        }
    }
    if kind == "brute" && pose.behavior_state == BehaviorState::Windup {
        for v in &mut mesh.verts {
            if v.pos[1] > 0.45 {
                v.pos[1] -= 0.08;
            }
            // Eye flare: warm the eye prisms during the stomp telegraph.
            if v.col[0] > 0.9 && v.col[1] > 0.7 {
                v.col = [1.0, 0.55, 0.18];
            }
        }
    }
    if kind == "crystalbeetle" && pose.behavior_state == BehaviorState::Flee {
        let glow = 0.15 + 0.15 * (pose.wing_phase * 8.0).sin().abs();
        for v in &mut mesh.verts {
            v.col[0] = (v.col[0] + glow).min(1.0);
            v.col[2] = (v.col[2] + glow * 0.6).min(1.0);
        }
    }
}

fn guide_color(name: &str) -> [f32; 3] {
    match name {
        "Bram" => [0.55, 0.62, 0.48],
        "Tess" => [0.78, 0.58, 0.62],
        "Cole" => [0.70, 0.50, 0.40],
        "Mira" => [0.62, 0.70, 0.78],
        "Finn" => [0.50, 0.68, 0.72],
        "Sela" => [0.62, 0.58, 0.40],
        "Lumen" => [0.92, 0.78, 0.48],
        _ => [0.86, 0.72, 0.58],
    }
}

/// A clothed lesson-island person. Feet at y = 0, face toward -z. From `models.guide`.
pub fn guide(color: [f32; 3], time: f32) -> CpuMesh {
    let bob = (time * 2.2).sin() * 0.015;
    let cloth = scale(color, 0.92);
    let hair = [color[0] * 0.55 + 0.15, color[1] * 0.55 + 0.10, color[2] * 0.55 + 0.12];
    let mut mesh = CpuMesh { verts: Vec::new(), idx: Vec::new() };
    prisms(&mut mesh, &[-0.09, 0.09], &[0.02, 0.02], 0.0, 0.42, 0.07, scale(cloth, 0.8), scale(cloth, 0.8));
    prisms(&mut mesh, &[0.0], &[0.02], 0.40, 1.05 + bob, 0.22, cloth, scale(cloth, 0.9));
    prisms(&mut mesh, &[0.0], &[0.00], 1.05 + bob, 1.32 + bob, 0.16, SKIN, scale(SKIN, 0.92));
    prisms(&mut mesh, &[0.0], &[0.08], 1.24 + bob, 1.42 + bob, 0.17, hair, hair);
    prisms(&mut mesh, &[-0.065, 0.065], &[-0.145, -0.145], 1.18 + bob, 1.25 + bob, 0.042, [0.95, 0.93, 0.90], [0.95, 0.93, 0.90]);
    prisms(&mut mesh, &[-0.065, 0.065], &[-0.16, -0.16], 1.19 + bob, 1.24 + bob, 0.022, [0.10, 0.08, 0.08], [0.10, 0.08, 0.08]);
    prisms(&mut mesh, &[0.0], &[-0.16], 1.10 + bob, 1.135 + bob, 0.03, [0.55, 0.32, 0.30], [0.55, 0.32, 0.30]);
    prisms(&mut mesh, &[-0.28, 0.28], &[0.02, 0.02], 0.70 + bob, 1.00 + bob, 0.06, cloth, scale(cloth, 0.9));
    mesh
}

fn creature_pose(kind: &str, pose: &MobPose) -> CpuMesh {
    let time = pose.t * pose.gait_mul + pose.anim_phase;
    let walking = pose.walking;
    let swing = if walking { (time * 9.0).sin() * 0.09 * pose.bob_mul } else { 0.0 };
    let mut mesh = CpuMesh { verts: Vec::new(), idx: Vec::new() };
    match kind {
        "woolhop" => woolhop(&mut mesh, swing, walking, time),
        "pebblebeak" => pebblebeak(&mut mesh, time, walking, pose),
        "mossback" => mossback(&mut mesh, swing, [0.46, 0.68, 0.42], [0.72, 0.66, 0.50], false, pose.head_yaw_offset),
        "mossturtle" => mossback(&mut mesh, swing, [0.40, 0.62, 0.38], [0.74, 0.68, 0.50], true, pose.head_yaw_offset),
        "gloomling" | "brute" => {
            gloom(&mut mesh, time, walking);
            let squash = 1.0 + if walking { 0.18 * (time * 7.0).sin() } else { 0.05 * (time * 2.0).sin() };
            for v in &mut mesh.verts {
                v.pos[1] *= squash;
            }
        }
        "skywhale" => skywhale(&mut mesh, pose.wing_phase.max(time * 0.9)),
        "fairy" => fairy(&mut mesh, pose.wing_phase.max(time * 18.0)),
        "skyjelly" => skyjelly(&mut mesh, time),
        "cloudray" => cloudray(&mut mesh, pose.wing_phase.max(time * 1.8)),
        "crystalbeetle" => beetle(&mut mesh, time, walking, pose.wing_phase),
        "islekit" => islekit(&mut mesh, time, walking, pose),
        "guide" => return guide(guide_color("Willow"), time),
        _ => woolhop(&mut mesh, swing, walking, time),
    }
    mesh
}

fn woolhop(mesh: &mut CpuMesh, swing: f32, walking: bool, time: f32) {
    let fluff = [0.99, 0.95, 0.90];
    let face = [0.40, 0.32, 0.36];
    let bob = if walking { (time * 9.0).sin().abs() * 0.025 } else { 0.0 }; // 2.5 cm walk bob
    let legs = [(-0.22, -0.25, swing), (0.22, -0.25, -swing), (-0.22, 0.25, -swing), (0.22, 0.25, swing)];
    for (x, z, s) in legs {
        prisms(mesh, &[x], &[z], s.max(0.0), 0.36 + s, 0.08, face, face);
    }
    prisms(mesh, &[0.0], &[0.02], 0.32 + bob, 0.86 + bob, 0.50, fluff, scale(fluff, 0.92));
    prisms(mesh, &[0.0], &[0.02], 0.86 + bob, 0.96 + bob, 0.36, fluff, scale(fluff, 0.92));
    prisms(mesh, &[0.0], &[-0.52], 0.58 + bob, 0.98 + bob, 0.22, face, face);
    prisms(mesh, &[0.0], &[-0.48], 0.98 + bob, 1.06 + bob, 0.18, fluff, fluff);
    prisms(mesh, &[-0.1, 0.1], &[-0.71, -0.71], 0.80 + bob, 0.86 + bob, 0.035, [0.1, 0.1, 0.1], [0.1, 0.1, 0.1]);
}

fn pebblebeak(mesh: &mut CpuMesh, time: f32, walking: bool, pose: &MobPose) {
    let c = [0.98, 0.86, 0.70];
    let leg = [0.95, 0.62, 0.30];
    let peck = pose.behavior_state == BehaviorState::Graze;
    let dart = matches!(pose.behavior_state, BehaviorState::Dart | BehaviorState::Flee);
    let bob = if peck {
        -0.06 * ((time * 14.0).sin().max(0.0))
    } else if walking {
        (time * 9.0).sin().abs() * 0.03
    } else {
        0.0
    };
    let flare = if dart { 0.10 + 0.06 * (pose.wing_phase * 2.0).sin().abs() } else { 0.0 };
    prisms(mesh, &[-0.08, 0.08], &[0.0, 0.0], 0.0, 0.22 + bob, 0.035, leg, leg);
    prisms(mesh, &[0.0], &[0.04], 0.2 + bob, 0.52 + bob, 0.24, c, scale(c, 0.92));
    prisms(mesh, &[0.0], &[0.22], 0.42 + bob, 0.60 + bob, 0.12, scale(c, 0.9), scale(c, 0.85));
    prisms(mesh, &[0.0], &[-0.18], 0.50 + bob, 0.76 + bob, 0.13, c, scale(c, 0.95));
    prisms(mesh, &[0.0], &[-0.33], 0.58 + bob, 0.64 + bob, 0.05, leg, leg);
    prisms(mesh, &[0.0], &[-0.16], 0.76 + bob, 0.82 + bob, 0.06, [0.95, 0.45, 0.45], [0.95, 0.45, 0.45]);
    prisms(mesh, &[-0.07, 0.07], &[-0.28, -0.28], 0.66 + bob, 0.70 + bob, 0.025, [0.1, 0.1, 0.1], [0.1, 0.1, 0.1]);
    if flare > 0.0 {
        prisms(mesh, &[-0.22 - flare, 0.22 + flare], &[0.02, 0.02], 0.34 + bob, 0.46 + bob, 0.08, scale(c, 0.9), c);
    }
}

fn mossback(mesh: &mut CpuMesh, swing: f32, shell: [f32; 3], skin: [f32; 3], turtle: bool, head_yaw: f32) {
    for (x, z) in [(-0.3, -0.3), (0.3, -0.3), (-0.3, 0.3), (0.3, 0.3)] {
        let h = if turtle { 0.16 } else { 0.2 };
        prisms(mesh, &[x], &[z], 0.0, h, if turtle { 0.08 } else { 0.09 }, skin, skin);
    }
    let moss = if turtle { [0.46, 0.72, 0.40] } else { scale(shell, 1.05) };
    prisms(mesh, &[0.0], &[0.0], if turtle { 0.12 } else { 0.14 }, if turtle { 0.40 } else { 0.42 }, if turtle { 0.58 } else { 0.55 }, shell, scale(shell, 0.8));
    prisms(mesh, &[0.0], &[0.0], if turtle { 0.40 } else { 0.42 }, 0.56, if turtle { 0.42 } else { 0.38 }, moss, scale(shell, 0.85));
    let neck = if turtle { -0.62 - swing * 0.4 } else { -0.58 - swing * 0.5 };
    let look = head_yaw.sin() * 0.12;
    prisms(mesh, &[look], &[neck], if turtle { 0.16 } else { 0.18 }, if turtle { 0.36 } else { 0.38 }, 0.16, skin, skin);
    prisms(mesh, &[-0.07 + look, 0.07 + look], &[if turtle { -0.76 } else { -0.72 }, if turtle { -0.76 } else { -0.72 }], if turtle { 0.28 } else { 0.30 }, if turtle { 0.32 } else { 0.34 }, 0.025, [0.1, 0.1, 0.1], [0.1, 0.1, 0.1]);
    if turtle {
        prisms(mesh, &[-0.16, 0.14], &[0.10, -0.08], 0.56, 0.78, 0.05, [0.40, 0.70, 0.38], [0.40, 0.70, 0.38]);
        prisms(mesh, &[0.08], &[0.06], 0.74, 0.86, 0.05, [0.92, 0.55, 0.70], scale([0.92, 0.55, 0.70], 0.85));
    }
}

fn gloom(mesh: &mut CpuMesh, _time: f32, _walking: bool) {
    let c = [0.30, 0.22, 0.46];
    let eye = [1.0, 0.86, 0.50];
    prisms(mesh, &[0.0], &[0.0], 0.0, 0.55, 0.40, c, scale(c, 0.8));
    prisms(mesh, &[0.0], &[0.0], 0.55, 0.68, 0.28, scale(c, 1.1), scale(c, 0.9));
    prisms(mesh, &[-0.14, 0.14], &[-0.37, -0.37], 0.32, 0.44, 0.07, eye, eye);
    prisms(mesh, &[-0.24, 0.24], &[0.0, 0.0], 0.68, 0.84, 0.06, scale(c, 1.2), c);
}

fn skywhale(mesh: &mut CpuMesh, time: f32) {
    let tail = (time * 1.4).sin() * 0.16;
    let flap = (time * 0.9).sin() * 0.06;
    let skin = [0.78, 0.88, 0.94];
    let belly = [0.94, 0.96, 0.98];
    let mark = [0.62, 0.74, 0.86];
    let eye = [0.12, 0.16, 0.22];
    prisms(mesh, &[0.0], &[-1.35], 0.38, 0.78, 0.18, skin, belly);
    prisms(mesh, &[0.0], &[-1.55], 0.48, 0.68, 0.10, scale(skin, 0.96), belly);
    prisms(mesh, &[-0.16, 0.16], &[-1.38, -1.38], 0.62, 0.70, 0.035, eye, eye);
    prisms(mesh, &[0.0], &[-0.85], 0.32, 0.84, 0.26, skin, belly);
    prisms(mesh, &[0.0], &[-0.15], 0.28, 0.86, 0.32, skin, belly);
    prisms(mesh, &[0.0], &[-0.20], 0.20, 0.42, 0.22, belly, belly);
    prisms(mesh, &[0.0], &[0.50], 0.34, 0.80, 0.22, skin, mark);
    prisms(mesh, &[0.0], &[0.95 + tail * 0.4], 0.40, 0.72, 0.12, skin, mark);
    prisms(mesh, &[-0.42, 0.42], &[1.28 + tail, 1.28 + tail], 0.52, 0.64, 0.10, mark, skin);
    prisms(mesh, &[0.0], &[1.42 + tail], 0.50, 0.66, 0.08, mark, skin);
    prisms(mesh, &[-0.55, 0.55], &[-0.15, -0.15], 0.40 + flap, 0.50 + flap, 0.16, mark, skin);
    prisms(mesh, &[-0.78, 0.78], &[0.05, 0.05], 0.38 + flap, 0.46 + flap, 0.10, mark, skin);
    prisms(mesh, &[0.0], &[-0.10], 0.84, 0.98, 0.06, mark, mark);
}

fn fairy(mesh: &mut CpuMesh, time: f32) {
    let flutter = (time * 18.0).sin() * 0.06;
    let glow = [1.0, 0.86, 0.55];
    let wing = [0.85, 0.95, 1.0];
    let core = [1.0, 0.95, 0.80];
    prisms(mesh, &[0.0], &[0.0], 0.04, 0.22, 0.07, glow, core);
    prisms(mesh, &[0.0], &[0.0], 0.10, 0.18, 0.04, core, core);
    prisms(mesh, &[-0.16, 0.16], &[0.0, 0.0], 0.10 + flutter, 0.20 + flutter, 0.05, wing, wing);
}

fn skyjelly(mesh: &mut CpuMesh, time: f32) {
    let pulse = 0.02 * (time * 2.2).sin();
    let trail = (time * 2.4).sin() * 0.06;
    let bell = [0.72, 0.88, 1.0];
    let glow = [0.95, 0.80, 1.0];
    let tent = [0.80, 0.70, 0.95];
    prisms(mesh, &[0.0], &[0.0], 0.42 + pulse, 0.78 + pulse, 0.32, bell, scale(bell, 0.85));
    prisms(mesh, &[0.0], &[0.0], 0.34 + pulse, 0.50 + pulse, 0.22, glow, glow);
    prisms(mesh, &[0.0], &[0.0], 0.70 + pulse, 0.84 + pulse, 0.18, scale(bell, 1.05), glow);
    for (x, z, s) in [(-0.16, -0.08, 1.0), (0.16, -0.08, -1.0), (-0.08, 0.16, 1.0), (0.08, 0.16, -1.0), (0.0, -0.18, 0.5)] {
        prisms(mesh, &[x], &[z], 0.0, 0.42 + trail * s, 0.035, tent, tent);
    }
}

fn cloudray(mesh: &mut CpuMesh, time: f32) {
    let flap = (time * 1.8).sin() * 0.08;
    let glide = (time * 0.9).sin() * 0.04;
    let skin = [0.90, 0.94, 0.98];
    let shade = [0.70, 0.80, 0.90];
    let belly = [0.96, 0.98, 1.0];
    let eye = [0.16, 0.18, 0.24];
    prisms(mesh, &[0.0], &[-0.72], 0.18 + glide, 0.32 + glide, 0.08, skin, shade);
    prisms(mesh, &[0.0], &[-0.42], 0.14 + glide, 0.36 + glide, 0.14, skin, belly);
    prisms(mesh, &[0.0], &[0.05], 0.12 + glide, 0.36 + glide, 0.18, skin, belly);
    prisms(mesh, &[0.0], &[0.50 + flap * 0.2], 0.16 + glide, 0.30 + glide, 0.10, shade, skin);
    prisms(mesh, &[0.0], &[0.82 + flap * 0.3], 0.18 + glide, 0.26 + glide, 0.05, shade, skin);
    prisms(mesh, &[-0.40, 0.40], &[-0.05, -0.05], 0.16 + flap, 0.28 + flap, 0.22, shade, skin);
    prisms(mesh, &[-0.78, 0.78], &[0.08, 0.08], 0.14 + flap, 0.26 + flap, 0.26, shade, belly);
    prisms(mesh, &[-1.12, 1.12], &[0.18, 0.18], 0.16 + flap, 0.24 + flap, 0.16, skin, shade);
    prisms(mesh, &[-0.06, 0.06], &[-0.78, -0.78], 0.24 + glide, 0.30 + glide, 0.03, eye, eye);
}

fn beetle(mesh: &mut CpuMesh, time: f32, walking: bool, wing_phase: f32) {
    let cycle = if walking { wing_phase.max(time * 18.0) } else { time * 4.0 };
    let bob = if walking { cycle.sin().abs() * 0.02 } else { 0.0 };
    let car = [0.55, 0.78, 0.92];
    let shine = [0.80, 0.92, 1.0];
    let leg = [0.30, 0.34, 0.42];
    let skitter = cycle.sin() * 0.04;
    prisms(mesh, &[-0.16, 0.16, -0.16, 0.16], &[-0.10 + skitter, -0.10 - skitter, 0.12 - skitter, 0.12 + skitter], 0.0, 0.10 + bob, 0.03, leg, leg);
    prisms(mesh, &[0.0], &[0.02], 0.08 + bob, 0.26 + bob, 0.18, car, scale(car, 0.8));
    prisms(mesh, &[0.0], &[-0.16], 0.14 + bob, 0.24 + bob, 0.08, shine, car);
    prisms(mesh, &[-0.05, 0.05], &[-0.28, -0.28], 0.20 + bob, 0.34 + bob, 0.015, shine, shine);
}

fn islekit(mesh: &mut CpuMesh, time: f32, walking: bool, pose: &MobPose) {
    let pounce = pose.behavior_state == BehaviorState::Dart;
    let wag_hz = if pose.behavior_state == BehaviorState::Flee { 16.0 } else { 11.0 };
    let dart = if walking || pounce { (time * wag_hz).sin() * 0.07 } else { (time * 4.0).sin() * 0.03 };
    let crouch = if pounce { -0.05 } else { 0.0 };
    let fur = [0.86, 0.78, 0.62];
    let ear = [0.78, 0.62, 0.48];
    let nose = [0.40, 0.28, 0.28];
    prisms(mesh, &[-0.10, 0.10], &[-0.10 + dart, 0.10 - dart], 0.0, 0.16 + crouch, 0.04, ear, ear);
    prisms(mesh, &[0.0], &[0.02], 0.14 + crouch, 0.34 + crouch, 0.16, fur, scale(fur, 0.9));
    prisms(mesh, &[0.0], &[-0.18], 0.22 + crouch, 0.40 + crouch, 0.11, fur, scale(fur, 0.92));
    prisms(mesh, &[-0.07, 0.07], &[-0.16, -0.16], 0.38 + crouch, 0.52 + crouch, 0.04, ear, ear);
    prisms(mesh, &[0.0], &[-0.28], 0.26 + crouch, 0.30 + crouch, 0.03, nose, nose);
    prisms(mesh, &[-0.05, 0.05], &[-0.26, -0.26], 0.32 + crouch, 0.36 + crouch, 0.02, [0.1, 0.1, 0.1], [0.1, 0.1, 0.1]);
    prisms(mesh, &[dart * 1.4], &[0.22], 0.18 + crouch, 0.26 + crouch, 0.035, fur, scale(fur, 0.9));
}

pub fn wanderer(time: f32, walking: bool) -> CpuMesh {
    let bob = (time * 2.2).sin() * 0.015;
    let swing = if walking { (time * 8.0).sin() * 0.12 } else { 0.0 };
    let mut mesh = CpuMesh { verts: Vec::new(), idx: Vec::new() };
    let skin = SKIN;
    let side = scale(skin, 0.96);
    // legs
    prisms(&mut mesh, &[-0.09, 0.09], &[0.02 + swing * 0.15, 0.02 - swing * 0.15], 0.0, 0.48, 0.07, skin, side);
    // upper torso (back near z 0.24), pelvis, recessed hips
    prisms(&mut mesh, &[0.0], &[0.02], 0.72 + bob, 1.10 + bob, 0.22, skin, side);
    prisms(&mut mesh, &[0.0], &[0.02], 0.62 + bob, 0.78 + bob, 0.20, skin, side);
    prisms(&mut mesh, &[0.0], &[-0.02], 0.46 + bob, 0.72 + bob, 0.18, skin, side);
    // Hip hexes sit inside the pelvis so their points do not flare into a skirt.
    prisms(&mut mesh, &[-0.14, 0.14], &[0.02], 0.48 + bob, 0.70 + bob, 0.08, skin, side);
    // head, hair, eyes, mouth
    prisms(&mut mesh, &[0.0], &[0.00], 1.10 + bob, 1.36 + bob, 0.16, skin, scale(skin, 0.92));
    prisms(&mut mesh, &[0.0], &[0.08], 1.26 + bob, 1.46 + bob, 0.17, HAIR, HAIR);
    prisms(&mut mesh, &[-0.065, 0.065], &[-0.145, -0.145], 1.235 + bob, 1.305 + bob, 0.042, [0.95, 0.93, 0.90], [0.95, 0.93, 0.90]);
    prisms(&mut mesh, &[-0.065, 0.065], &[-0.16, -0.16], 1.245 + bob, 1.295 + bob, 0.022, [0.10, 0.08, 0.08], [0.10, 0.08, 0.08]);
    prisms(&mut mesh, &[0.0], &[-0.16], 1.155 + bob, 1.19 + bob, 0.03, [0.55, 0.32, 0.30], [0.55, 0.32, 0.30]);
    // arms
    prisms(&mut mesh, &[-0.30, 0.30], &[0.02 + swing, 0.02 - swing], 0.72 + bob, 1.05 + bob, 0.06, skin, side);
    // glutes: stepped boxes per side, sunk into the pelvis. A gap at x = 0 is
    // the cleft. Lower boxes taper into the thighs. Nothing else is added in front.
    prisms(&mut mesh, &[-0.06, 0.06], &[0.18, 0.18], 0.60 + bob, 0.73 + bob, 0.08, scale(skin, 1.05), scale(skin, 1.00));
    prisms(&mut mesh, &[-0.07, 0.07], &[0.17, 0.17], 0.52 + bob, 0.68 + bob, 0.09, scale(skin, 1.02), scale(skin, 0.96));
    prisms(&mut mesh, &[-0.065, 0.065], &[0.12, 0.12], 0.46 + bob, 0.56 + bob, 0.07, scale(skin, 0.93), scale(skin, 0.88));
    prisms(&mut mesh, &[0.0], &[0.12], 0.52 + bob, 0.70 + bob, 0.035, scale(skin, 0.86), scale(skin, 0.84));
    mesh
}

/// Move the figure so its feet sit on the player and its face (-z) looks along `yaw`.
/// Vertices come out camera-relative, matching the terrain shader with a zero offset.
pub fn place(mesh: &CpuMesh, yaw: f32, feet: [f64; 3], cam: [f64; 3]) -> CpuMesh {
    place_posed(mesh, yaw, 0.0, 0.0, feet, cam)
}

/// Yaw, then bank-roll around the facing axis. Head look is applied on the mesh, not here.
pub fn place_posed(mesh: &CpuMesh, yaw: f32, bank_roll: f32, head_yaw: f32, feet: [f64; 3], cam: [f64; 3]) -> CpuMesh {
    let _ = head_yaw;
    // yaw 0 looks along -z, which is the face. Matches Python `models.rot_matrix`
    // (yaw about Y with the sign flipped so positive yaw turns toward +x).
    let ang = yaw;
    let (s, c) = (ang.sin(), ang.cos());
    let (rs, rc) = (bank_roll.sin(), bank_roll.cos());
    let mut out = CpuMesh { verts: Vec::with_capacity(mesh.verts.len()), idx: mesh.idx.clone() };
    for v in &mesh.verts {
        let (x0, y0, z) = (v.pos[0], v.pos[1], v.pos[2]);
        let (nx0, ny0, nz) = (v.nrm[0], v.nrm[1], v.nrm[2]);
        let x = x0 * rc - y0 * rs;
        let y = x0 * rs + y0 * rc;
        let nx = nx0 * rc - ny0 * rs;
        let ny = nx0 * rs + ny0 * rc;
        let wx = x * c - z * s;
        let wz = x * s + z * c;
        let nwx = nx * c - nz * s;
        let nwz = nx * s + nz * c;
        out.verts.push(Vert {
            pos: [
                wx + (feet[0] - cam[0]) as f32,
                y + (feet[1] - cam[1]) as f32,
                wz + (feet[2] - cam[2]) as f32,
            ],
            nrm: [nwx, ny, nwz],
            col: v.col,
            uv: [0.0, 0.0],
            tex: [-1.0, 0.0],
        });
    }
    out
}

fn scale(c: [f32; 3], k: f32) -> [f32; 3] {
    [c[0] * k, c[1] * k, c[2] * k]
}

fn prisms(mesh: &mut CpuMesh, xs: &[f32], zs: &[f32], y0: f32, y1: f32, rad: f32, top: [f32; 3], side: [f32; 3]) {
    let n = xs.len().max(zs.len());
    let corners = hex::corners();
    for i in 0..n {
        let x = xs[if xs.len() == 1 { 0 } else { i }];
        let z = zs[if zs.len() == 1 { 0 } else { i }];
        one_prism(mesh, &corners, x, z, y0, y1, rad, top, side);
    }
}

fn one_prism(mesh: &mut CpuMesh, corners: &[(f64, f64); 6], cx: f32, cz: f32, y0: f32, y1: f32, rad: f32, top: [f32; 3], side: [f32; 3]) {
    let mut ring = [[0.0f32; 3]; 6];
    for (i, (dx, dz)) in corners.iter().enumerate() {
        ring[i] = [cx + (*dx as f32) * rad, 0.0, cz + (*dz as f32) * rad];
    }
    cap(mesh, &ring, y1, true, top);
    // underside is the side colour, darkened the way models.prisms does
    cap(mesh, &ring, y0, false, scale(side, 0.85 * 0.8));
    let bot = scale(side, 0.85 * 0.80);
    for d in 0..6 {
        let a = ring[(d + 5) % 6];
        let b = ring[d];
        let bottom_a = [a[0], y0, a[2]];
        let bottom_b = [b[0], y0, b[2]];
        let top_a = [a[0], y1, a[2]];
        let top_b = [b[0], y1, b[2]];
        let n = side_normal(bottom_a, bottom_b, cx, cz);
        // same corner order as mesher._faces_side, which faces outward
        tri(mesh, bottom_a, top_b, bottom_b, n, bot, side, side);
        tri(mesh, bottom_a, top_a, top_b, n, bot, side, side);
    }
}

fn side_normal(a: [f32; 3], b: [f32; 3], cx: f32, cz: f32) -> [f32; 3] {
    let ex = b[0] - a[0];
    let ez = b[2] - a[2];
    let len = (ex * ex + ez * ez).sqrt().max(1e-5);
    let mut n = [ez / len, 0.0, -ex / len];
    let mid_x = (a[0] + b[0]) * 0.5 - cx;
    let mid_z = (a[2] + b[2]) * 0.5 - cz;
    if n[0] * mid_x + n[2] * mid_z < 0.0 {
        n = [-n[0], 0.0, -n[2]];
    }
    n
}

fn cap(mesh: &mut CpuMesh, ring: &[[f32; 3]; 6], y: f32, up: bool, col: [f32; 3]) {
    let n = if up { [0.0, 1.0, 0.0] } else { [0.0, -1.0, 0.0] };
    let mut x = 0.0;
    let mut z = 0.0;
    for p in ring {
        x += p[0];
        z += p[2];
    }
    let c = [x / 6.0, y, z / 6.0];
    for i in 0..6 {
        let a = i;
        let b = (i + 1) % 6;
        // Same winding as the terrain caps: upward faces are counter-clockwise from above.
        let (a, b) = if up { (b, a) } else { (a, b) };
        tri(mesh, c, [ring[a][0], y, ring[a][2]], [ring[b][0], y, ring[b][2]], n, col, col, col);
    }
}

fn tri(mesh: &mut CpuMesh, a: [f32; 3], b: [f32; 3], c: [f32; 3], n: [f32; 3], ca: [f32; 3], cb: [f32; 3], cc: [f32; 3]) {
    let base = mesh.verts.len() as u32;
    mesh.verts.push(Vert::plain(a, n, ca));
    mesh.verts.push(Vert::plain(b, n, cb));
    mesh.verts.push(Vert::plain(c, n, cc));
    mesh.idx.extend([base, base + 1, base + 2]);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn front_of_the_hips_stays_smooth() {
        let mesh = wanderer(0.0, false);
        assert!(mesh.verts.len() > 100);
        // Pelvis front is about z = -0.20. A frontal bulge would pass -0.25.
        // The glutes reach past z = 0.22 on the back.
        let mut front = 0.0f32;
        let mut saw_back = false;
        for v in &mesh.verts {
            let y = v.pos[1];
            let z = v.pos[2];
            if (0.40..0.80).contains(&y) {
                front = front.min(z);
            }
            if z > 0.22 && (0.50..0.73).contains(&y) {
                saw_back = true;
            }
        }
        assert!(saw_back, "rounded glutes sit on the back (+z)");
        assert!(front >= -0.25, "hips stick forward to {front}");
    }

    #[test]
    fn creatures_are_not_the_same_grey_box() {
        let idle = |kind: &str, walking: bool| {
            let pose = MobPose {
                x: 0.0, y: 0.0, z: 0.0, yaw: 0.0, t: 0.2, squash: 1.0, bank_roll: 0.0,
                head_yaw_offset: 0.0, wing_phase: 1.8, tuck_amount: 0.0, pulse_phase: 0.1,
                state_timer: 0.0, behavior_state: BehaviorState::Idle, walking,
                size_mul: 1.0, tint_value: 0.0, tint_hue: 0.0, gait_mul: 1.0, bob_mul: 1.0, anim_phase: 0.0,
                hurt: 0.0, death_t: 0.0, fade: 1.0,
            };
            mob_mesh_pose(kind, None, &pose)
        };
        let whale = idle("skywhale", false);
        let ray = idle("cloudray", false);
        let kit = idle("islekit", true);
        let guide_mesh = guide([0.55, 0.62, 0.48], 0.0);
        assert!(whale.verts.iter().any(|v| v.pos[0].abs() > 0.7), "whale has pectoral fins");
        assert!(ray.verts.iter().any(|v| v.pos[0].abs() > 1.0), "ray has a wing sheet");
        assert!(kit.verts.len() > 40);
        assert!(guide_mesh.verts.len() > 80);
        let cloth = guide_mesh.verts.iter().any(|v| (v.col[1] - 0.57).abs() < 0.05);
        assert!(cloth, "Bram's guide wears his own cloth colour");
    }

    #[test]
    fn f5_player_faces_the_look_vector() {
        // Behind-the-player F5 keeps the wanderer's yaw. The face sits on local -z.
        for yaw in [0.0f32, 0.4, 1.2, -0.8, std::f32::consts::FRAC_PI_2, std::f32::consts::PI] {
            let mesh = wanderer(0.0, false);
            let cam = [0.0, 1.5, 4.0];
            let placed = place(&mesh, yaw, [0.0, 0.0, 0.0], cam);
            let face = mesh.verts.iter().enumerate().min_by(|(_, a), (_, b)| {
                a.pos[2].partial_cmp(&b.pos[2]).unwrap()
            }).map(|(i, _)| i).unwrap();
            let p = placed.verts[face].pos;
            let wx = p[0] + cam[0] as f32;
            let wz = p[2] + cam[2] as f32;
            let (fx, fz) = (yaw.sin(), -yaw.cos());
            let len = (wx * wx + wz * wz).sqrt().max(1e-5);
            let dot = (wx / len) * fx + (wz / len) * fz;
            assert!(dot > 0.85, "yaw {yaw} face ({wx}, {wz}) vs look ({fx}, {fz}) dot {dot}");
        }
    }
}
