//! Realistic 3D Minecraft Voxel VFX & Physics Engine for DYTON PRO+ v2.1.
//!
//! Combines Blender-exported Minecraft-scale blocky voxel models (`crate::features::vfx_models`,
//! 1 pixel = 1/16 block) with realistic physics, character kinematics, and time-of-day sunlight
//! shading while keeping a subtle, pale, ghostly translucent finish ("soluk şekilde"):
//!
//! - **Full 3D Euler Kinematics (`rot_x`, `rot_y`, `rot_z`):** Head cosmetics pitch & yaw with
//!   the player's actual look direction; wings follow realistic spring-lagged torso `body_yaw`,
//!   crouch forward lean, sprint aerodynamic sweepback, and asymmetric downstroke/upstroke flap.
//! - **Spring-Damper Pet Flight:** `voxel_pet` flies with real velocity, drag, and turn banking.
//! - **Block-Collision Particle Physics:** `hit_particles` bounce off solid Minecraft floors &
//!   walls (`level.block`), tumble in 3D, and lose kinetic energy realistically.
//! - **Landing Dust & Ground-Snapped Ripples:** `jump_circles` & `footstep_rings` snap to solid
//!   block surfaces and emit soft mist puffs on takeoff and high-speed landings.
//! - **Time-of-Day Directional Sunlight:** Reads `level.day_time(host)` to compute real sun/moon
//!   lighting per cube face with warm sunset/sunrise tinting and pale moonlit night shading.
//! - **Realistic Atmospheric Sky (`custom_sky`):** Multi-band shimmering Aurora, 26.7° axially
//!   tilted Saturn with Cassini ring gap, polar-jet Black Hole, and depth-layered twinkling Nebula.

use crate::features::vfx_models::{
    MeshQuad, CAT_EARS_MESH, CHINA_HAT_MESH, CROWN_MESH, CYBER_VISOR_MESH, DEVIL_HORNS_MESH,
    HALO_MESH, SPIRIT_PET_MESH, SPIRIT_PET_WING_RIGHT_MESH, WING_RIGHT_MESH,
};
use crate::math::{angle_diff, wrap_degrees, Vec3d};
use crate::state::DytonState;
#[allow(unused_imports)]
use mod_api::prelude::*;
use mod_api::{
    BlockKey, CameraType, ClientHost, CrosshairTarget, EntityRef, Hand, LevelRef,
    RenderLevelStage, RenderLevelStageEvent, WorldDepth, WorldLine, WorldQuad,
};
use std::collections::{HashMap, VecDeque};
use std::f64::consts::TAU;
use std::sync::{Mutex, OnceLock};

const MAX_JUMP_CIRCLES: usize = 10;
const MAX_FOOTSTEP_RINGS: usize = 16;
const MAX_HIT_PARTICLES: usize = 120;
const MAX_KILL_EFFECTS: usize = 6;
const MAX_WORLD_PARTICLES: usize = 64;
const MAX_RIBBON_POINTS: usize = 72;
const MAX_CACHED_HOLES: usize = 36;

/// Realistic surface opacities (opaque PBR solids + glossy translucent glass/wings).
const SOLID_FILL_ALPHA: f64 = 250.0;
const TRANSLUCENT_FILL_ALPHA: f64 = 168.0;

/// Physical surface material parameters for real-time Blinn-Phong specular + Fresnel PBR shading.
#[derive(Debug, Clone, Copy)]
struct PbrMaterial {
    albedo: u32,
    alpha: f64,
    roughness: f32,
    metallic: f32,
    emissive: f32,
}

impl PbrMaterial {
    #[inline]
    const fn new(albedo: u32, alpha: f64, roughness: f32, metallic: f32, emissive: f32) -> Self {
        Self {
            albedo,
            alpha,
            roughness,
            metallic,
            emissive,
        }
    }
}

/// Semantic model identity used for authentic multi-material realistic PBR shading.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ModelKind {
    ChinaHat,
    VoxelPet,
    WingsAngel,
    WingsDemon,
    WingsCyber,
    WingsCrystal,
    Crown,
    Halo,
    DevilHorns,
    CatEars,
    CyberVisor,
    #[allow(dead_code)]
    Saturn,
}

/// Resolves realistic PBR material properties `(albedo, alpha, roughness, metallic, emissive)`
/// for a smooth Blender `MeshQuad` material slot.
fn resolve_pbr_material(
    kind: ModelKind,
    mat: u8,
    cmode: &str,
    phase: f32,
    theme_accent: u32,
) -> PbrMaterial {
    let mut m = match (kind, mat) {
        // Curved Woven Bamboo / Straw Kasa Hat
        (ModelKind::ChinaHat, 0) => PbrMaterial::new(0xFFD6_B46E, SOLID_FILL_ALPHA, 0.78, 0.0, 0.0),
        (ModelKind::ChinaHat, 1) => PbrMaterial::new(0xFFBC_9552, SOLID_FILL_ALPHA, 0.82, 0.0, 0.0),
        (ModelKind::ChinaHat, 2) => PbrMaterial::new(0xFF4B_2F1B, SOLID_FILL_ALPHA, 0.36, 0.05, 0.0),
        (ModelKind::ChinaHat, 3) => PbrMaterial::new(0xFFC0_2A2C, SOLID_FILL_ALPHA, 0.28, 0.08, 0.05),
        (ModelKind::ChinaHat, _) => PbrMaterial::new(0xFFD6_B46E, SOLID_FILL_ALPHA, 0.78, 0.0, 0.0),

        // Smooth Ethereal Fairy / Wisp Spirit Companion
        (ModelKind::VoxelPet, 0) => PbrMaterial::new(0xFFCA_E6F8, SOLID_FILL_ALPHA, 0.26, 0.05, 0.08),
        (ModelKind::VoxelPet, 1) => PbrMaterial::new(0xFF8C_BBE0, SOLID_FILL_ALPHA, 0.42, 0.0, 0.04),
        (ModelKind::VoxelPet, 2) => PbrMaterial::new(0xFF3E_5A7E, SOLID_FILL_ALPHA, 0.38, 0.15, 0.0),
        (ModelKind::VoxelPet, 4) => PbrMaterial::new(0xFF0A_0E18, SOLID_FILL_ALPHA, 0.08, 0.10, 0.0),
        (ModelKind::VoxelPet, 5) => PbrMaterial::new(0xFFF6_FCFF, 255.0, 0.12, 0.0, 1.0),
        (ModelKind::VoxelPet, 6) => PbrMaterial::new(0xFFD4_F2FF, 162.0, 0.18, 0.05, 0.32),
        (ModelKind::VoxelPet, _) => PbrMaterial::new(0xFFCA_E6F8, SOLID_FILL_ALPHA, 0.28, 0.0, 0.05),

        // Sculpted Curved Feathered Angel Wings
        (ModelKind::WingsAngel, 0) => PbrMaterial::new(0xFFF0_EAE0, SOLID_FILL_ALPHA, 0.54, 0.0, 0.0),
        (ModelKind::WingsAngel, 1) => PbrMaterial::new(0xFFD8_D0C0, SOLID_FILL_ALPHA, 0.60, 0.0, 0.0),
        (ModelKind::WingsAngel, 2) => PbrMaterial::new(0xFFB4_A48A, SOLID_FILL_ALPHA, 0.46, 0.10, 0.0),
        (ModelKind::WingsAngel, 3) => PbrMaterial::new(0xFFE6_C06A, SOLID_FILL_ALPHA, 0.26, 0.52, 0.06),
        (ModelKind::WingsAngel, _) => PbrMaterial::new(0xFFF0_EAE0, SOLID_FILL_ALPHA, 0.54, 0.0, 0.0),

        // Volcanic Obsidian Demon Wings
        (ModelKind::WingsDemon, 0) => PbrMaterial::new(0xFF24_1C22, SOLID_FILL_ALPHA, 0.32, 0.18, 0.0),
        (ModelKind::WingsDemon, 1) => PbrMaterial::new(0xFF3C_2226, SOLID_FILL_ALPHA, 0.38, 0.12, 0.0),
        (ModelKind::WingsDemon, 2) => PbrMaterial::new(0xFF16_1218, SOLID_FILL_ALPHA, 0.26, 0.25, 0.0),
        (ModelKind::WingsDemon, 3) => PbrMaterial::new(0xFFE0_4226, SOLID_FILL_ALPHA, 0.22, 0.10, 0.72),
        (ModelKind::WingsDemon, _) => PbrMaterial::new(0xFF24_1C22, SOLID_FILL_ALPHA, 0.32, 0.18, 0.0),

        // Brushed Titanium Cyber Wings
        (ModelKind::WingsCyber, 0) => PbrMaterial::new(0xFF96_A2B4, SOLID_FILL_ALPHA, 0.24, 0.78, 0.0),
        (ModelKind::WingsCyber, 1) => PbrMaterial::new(0xFF4C_5668, SOLID_FILL_ALPHA, 0.30, 0.65, 0.0),
        (ModelKind::WingsCyber, 2) => PbrMaterial::new(0xFF22_2834, SOLID_FILL_ALPHA, 0.36, 0.48, 0.0),
        (ModelKind::WingsCyber, 3) => PbrMaterial::new(0xFF42_DCFF, 245.0, 0.14, 0.15, 0.90),
        (ModelKind::WingsCyber, _) => PbrMaterial::new(0xFF96_A2B4, SOLID_FILL_ALPHA, 0.24, 0.78, 0.0),

        // Translucent Ice-Crystal Wings
        (ModelKind::WingsCrystal, 2) => PbrMaterial::new(0xFF7A_B4DC, 215.0, 0.16, 0.22, 0.08),
        (ModelKind::WingsCrystal, 3) => PbrMaterial::new(0xFFE2_F8FF, 210.0, 0.10, 0.10, 0.55),
        (ModelKind::WingsCrystal, _) => PbrMaterial::new(0xFFA8_E4FA, 168.0, 0.12, 0.12, 0.18),

        // Royal Gold & Gemmed Crown
        (ModelKind::Crown, 0) => PbrMaterial::new(0xFFE8_BC3C, SOLID_FILL_ALPHA, 0.20, 0.90, 0.0),
        (ModelKind::Crown, 2) => PbrMaterial::new(0xFF7A_141E, SOLID_FILL_ALPHA, 0.88, 0.0, 0.0),
        (ModelKind::Crown, 3) => PbrMaterial::new(0xFFE4_2236, SOLID_FILL_ALPHA, 0.08, 0.12, 0.40),
        (ModelKind::Crown, 5) => PbrMaterial::new(0xFF28_74F0, SOLID_FILL_ALPHA, 0.08, 0.12, 0.45),
        (ModelKind::Crown, _) => PbrMaterial::new(0xFFE8_BC3C, SOLID_FILL_ALPHA, 0.20, 0.90, 0.0),

        // Smooth Circular Brushed-Gold Torus Halo
        (ModelKind::Halo, 5) => PbrMaterial::new(0xFFFF_F2BA, 252.0, 0.16, 0.65, 0.58),
        (ModelKind::Halo, _) => PbrMaterial::new(0xFFF2_CC58, SOLID_FILL_ALPHA, 0.20, 0.88, 0.24),

        // Organic Curved Obsidian-to-Ember Devil Horns
        (ModelKind::DevilHorns, 4) => PbrMaterial::new(0xFF1C_181E, SOLID_FILL_ALPHA, 0.28, 0.12, 0.0),
        (ModelKind::DevilHorns, 2) => PbrMaterial::new(0xFF4E_2224, SOLID_FILL_ALPHA, 0.34, 0.08, 0.08),
        (ModelKind::DevilHorns, 3) => PbrMaterial::new(0xFFDC_3C22, SOLID_FILL_ALPHA, 0.22, 0.05, 0.72),
        (ModelKind::DevilHorns, _) => PbrMaterial::new(0xFF2C_2024, SOLID_FILL_ALPHA, 0.32, 0.10, 0.0),

        // Sculpted Plush Two-Tone Cat Ears
        (ModelKind::CatEars, 3) => PbrMaterial::new(0xFFE6_9CAE, SOLID_FILL_ALPHA, 0.74, 0.0, 0.0),
        (ModelKind::CatEars, 2) => PbrMaterial::new(0xFF44_3C48, SOLID_FILL_ALPHA, 0.78, 0.0, 0.0),
        (ModelKind::CatEars, _) => PbrMaterial::new(0xFF28_222C, SOLID_FILL_ALPHA, 0.80, 0.0, 0.0),

        // Contoured Wrap-Around Smoked Cyber Visor
        (ModelKind::CyberVisor, 4) => PbrMaterial::new(0xFF24_2A36, SOLID_FILL_ALPHA, 0.32, 0.72, 0.0),
        (ModelKind::CyberVisor, 5) => PbrMaterial::new(0xFF4E_ECFF, 252.0, 0.10, 0.10, 0.96),
        (ModelKind::CyberVisor, 6) => PbrMaterial::new(0xFF1E_546C, TRANSLUCENT_FILL_ALPHA, 0.08, 0.28, 0.06),
        (ModelKind::CyberVisor, _) => PbrMaterial::new(0xFF24_2A36, SOLID_FILL_ALPHA, 0.32, 0.72, 0.0),

        // Smooth Banded Gas Giant Saturn & Cassini Icy Rings
        (ModelKind::Saturn, 0) => PbrMaterial::new(0xFFD8_B47A, SOLID_FILL_ALPHA, 0.72, 0.0, 0.0),
        (ModelKind::Saturn, 1) => PbrMaterial::new(0xFFEF_DFC0, SOLID_FILL_ALPHA, 0.70, 0.0, 0.0),
        (ModelKind::Saturn, 2) => PbrMaterial::new(0xFFA4_7C50, SOLID_FILL_ALPHA, 0.76, 0.0, 0.0),
        (ModelKind::Saturn, 6) => PbrMaterial::new(0xFFE0_D6C2, 178.0, 0.45, 0.05, 0.08),
        (ModelKind::Saturn, _) => PbrMaterial::new(0xFFD8_B47A, SOLID_FILL_ALPHA, 0.72, 0.0, 0.0),
    };

    if mat == 4 || mat == 5 {
        return m;
    }

    let tint_mix = match cmode {
        "rainbow" | "astolfo" => 0.40,
        "sunset" | "cyber" | "crimson" => 0.28,
        _ => 0.0,
    };
    if tint_mix > 0.01 {
        let pal = vfx_palette_color(cmode, phase, theme_accent);
        m.albedo = lerp_rgb(m.albedo, pal, tint_mix);
    }
    m
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum HoleKind {
    Bedrock,
    Mixed,
    Obsidian,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum HoleBlockClass {
    Air,
    Bedrock,
    Obsidian,
    Other,
}

#[derive(Debug, Clone)]
struct JumpCircle {
    pos: [f64; 3],
    born_ms: u64,
    duration_ms: u64,
    max_radius: f64,
}

#[derive(Debug, Clone)]
struct FootstepRing {
    pos: [f64; 3],
    born_ms: u64,
    max_radius: f64,
}

#[derive(Debug, Clone)]
struct PhysicsParticle {
    pos: [f64; 3],
    vel: [f64; 3],
    rot: [f64; 3],
    ang_vel: [f64; 3],
    born_ms: u64,
    life_ms: u64,
    size: f64,
    hue_offset: f32,
    gravity_scale: f64,
    is_dust: bool,
}

#[derive(Debug, Clone)]
struct KillEffectInstance {
    pos: [f64; 3],
    born_ms: u64,
    seed: u32,
}

#[derive(Debug, Clone)]
struct AmbientParticle {
    pos: [f64; 3],
    phase: f64,
    size: f64,
    tumble: [f64; 3],
}

#[derive(Debug, Default)]
struct VfxRuntime {
    rng_state: u64,
    last_update_ms: u64,
    was_grounded: bool,
    prev_vy: f64,
    smooth_body_yaw: Option<f32>,
    smooth_crouch: f64,
    smooth_sprint_sweep: f64,
    last_jump_spawn_ms: u64,
    last_hit_marker_ms: u64,
    last_target_hp: Option<(u32, f32)>,
    last_step_pos: Option<[f64; 3]>,
    step_side: f64,
    pet_pos: Option<[f64; 3]>,
    pet_vel: [f64; 3],
    pet_bank: f64,
    jump_circles: VecDeque<JumpCircle>,
    footsteps: VecDeque<FootstepRing>,
    particles: Vec<PhysicsParticle>,
    kill_effects: VecDeque<KillEffectInstance>,
    pending_kills: Vec<[f64; 3]>,
    ambient: Vec<AmbientParticle>,
    ribbon_points: VecDeque<([f64; 3], u64)>,
    hole_block_cache: HashMap<BlockKey, HoleBlockClass>,
    cached_holes: Vec<([i32; 3], HoleKind)>,
    last_hole_scan_tick: u64,
}

impl VfxRuntime {
    fn next_u32(&mut self) -> u32 {
        if self.rng_state == 0 {
            self.rng_state = 0x9E37_79B9_7F4A_7C15;
        }
        let mut x = self.rng_state;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.rng_state = x;
        (x >> 32) as u32
    }

    fn next_f64(&mut self) -> f64 {
        (self.next_u32() as f64) / (u32::MAX as f64)
    }

    fn next_signed(&mut self) -> f64 {
        self.next_f64() * 2.0 - 1.0
    }
}

static VFX_RT: OnceLock<Mutex<VfxRuntime>> = OnceLock::new();

fn runtime() -> &'static Mutex<VfxRuntime> {
    VFX_RT.get_or_init(|| Mutex::new(VfxRuntime::default()))
}

/// Real-world sunlight/moonlight lighting state computed from `LevelRef::day_time`.
#[derive(Debug, Clone, Copy)]
pub struct WorldLighting {
    /// Normalized direction vector toward the active light source (Sun by day, Moon by night).
    pub light_dir: [f64; 3],
    /// Ambient floor brightness (`0.42` at night up to `0.68` at noon).
    pub ambient: f32,
    /// Directional diffuse strength (`0.22` at night up to `0.42` at noon).
    pub diffuse: f32,
    /// Subtle atmospheric tint (`warm gold-rose` at sunrise/sunset, `cool mist` at night, `neutral` by day).
    pub env_tint: u32,
    /// Blend weight of `env_tint` (`0.0..0.38`).
    pub tint_mix: f32,
}

/// Computes realistic directional sunlight & atmospheric tint from Minecraft's `day_time` (0..24000).
pub fn compute_world_lighting(day_time: i64) -> WorldLighting {
    let t = (day_time.rem_euclid(24000)) as f64;
    // 0 = sunrise (+X), 6000 = noon (+Y), 12000 = sunset (-X), 18000 = midnight (-Y)
    let sun_angle = (t / 24000.0) * TAU;
    let sun_x = sun_angle.cos();
    let sun_y = sun_angle.sin();
    let sun_z = 0.24; // slight realistic northern solar tilt
    let sun_len = (sun_x * sun_x + sun_y * sun_y + sun_z * sun_z).sqrt().max(1e-6);

    if sun_y >= -0.05 {
        // Daytime / Golden Hour
        let golden = (1.0 - (sun_y / 0.30).clamp(0.0, 1.0)) as f32;
        let light_dir = [sun_x / sun_len, sun_y.max(0.08) / sun_len, sun_z / sun_len];
        WorldLighting {
            light_dir,
            ambient: 0.62 - golden * 0.08,
            diffuse: 0.38 + golden * 0.06,
            env_tint: 0xFFFF_D6B0, // soft warm golden-hour tint
            tint_mix: golden * 0.34,
        }
    } else {
        // Nighttime: gentle moonlight opposite the sun
        let light_dir = [-sun_x / sun_len, (-sun_y).max(0.12) / sun_len, -sun_z / sun_len];
        WorldLighting {
            light_dir,
            ambient: 0.48,
            diffuse: 0.24,
            env_tint: 0xFFB8_CCEC, // cool pale moonlit mist
            tint_mix: 0.28,
        }
    }
}

/// Computes exact live Minecraft horizontal facing yaw (degrees) for the local player.
#[inline]
pub fn live_player_facing_yaw(
    cam_type: CameraType,
    cam_yaw: f32,
    ent_rot_yaw: Option<f32>,
) -> f32 {
    match cam_type {
        CameraType::ThirdPersonBack => cam_yaw,
        CameraType::ThirdPersonFront => cam_yaw + 180.0,
        CameraType::FirstPerson => ent_rot_yaw.unwrap_or(cam_yaw),
    }
}

/// Computes live Minecraft vertical head pitch (degrees, negative = looking up).
#[inline]
pub fn live_player_head_pitch(
    cam_type: CameraType,
    cam_pitch: f32,
    ent_rot_pitch: Option<f32>,
) -> f32 {
    match cam_type {
        CameraType::ThirdPersonBack => cam_pitch.clamp(-85.0, 85.0),
        CameraType::ThirdPersonFront => (-cam_pitch).clamp(-85.0, 85.0),
        CameraType::FirstPerson => ent_rot_pitch.unwrap_or(cam_pitch).clamp(-85.0, 85.0),
    }
}

/// Smoothly updates realistic torso `body_yaw` toward `head_yaw` (clamping max neck twist to ±45°
/// and aligning smoothly with horizontal velocity while walking, matching Minecraft's real `yBodyRot`).
pub fn step_realistic_body_yaw(
    current: Option<f32>,
    head_yaw: f32,
    vel: [f64; 3],
    dt: f64,
) -> f32 {
    let cur = current.unwrap_or(head_yaw);
    let horiz_sq = vel[0] * vel[0] + vel[2] * vel[2];
    let target = if horiz_sq > 0.0025 {
        // Align torso smoothly toward travel direction while walking/sprinting
        let move_yaw = (vel[2].atan2(vel[0]).to_degrees() - 90.0) as f32;
        let diff_to_head = angle_diff(head_yaw, move_yaw);
        if diff_to_head.abs() > 100.0 {
            // Walking backward: keep torso facing head instead of flipping backwards
            head_yaw
        } else {
            wrap_degrees(head_yaw + diff_to_head * 0.45)
        }
    } else {
        head_yaw
    };

    let delta = angle_diff(cur, target);
    let follow = (dt * 11.0).clamp(0.12, 0.55) as f32;
    let mut next = wrap_degrees(cur + delta * follow);

    // Realistic neck twist clamp (±42° max lag behind head_yaw so torso never falls behind fast turns)
    let neck = angle_diff(next, head_yaw);
    if neck.abs() > 42.0 {
        next = wrap_degrees(head_yaw - neck.signum() * 42.0);
    }
    next
}

/// Queues a 3D blocky kill effect at world position `pos` (safe from server `living_death`).
pub fn queue_kill_effect(pos: [f64; 3]) {
    if !pos.iter().all(|v| v.is_finite()) {
        return;
    }
    if let Ok(mut rt) = runtime().lock() {
        if rt.pending_kills.len() < 8 {
            rt.pending_kills.push(pos);
        }
    }
}

fn is_solid_world_block(host: &dyn ClientHost, level: LevelRef, bp: [i32; 3]) -> bool {
    let Some(bk) = level.block(host, bp) else {
        return false;
    };
    let id = bk.id(host);
    if id.is_empty() {
        return false;
    }
    let lower = id.to_ascii_lowercase();
    !(lower.ends_with(":air")
        || lower.ends_with(":cave_air")
        || lower.ends_with(":void_air")
        || lower.ends_with(":water")
        || lower.ends_with(":lava")
        || lower.ends_with(":short_grass")
        || lower.ends_with(":tall_grass")
        || lower.ends_with(":fern"))
}

/// Snaps `pos[1]` cleanly onto the top face of the solid block directly beneath `(pos[0], pos[2])`
/// (within 0.6 blocks downward) so footsteps and jump rings never float in air over edges.
fn snap_to_ground_y(host: &dyn ClientHost, level: LevelRef, pos: [f64; 3]) -> Option<f64> {
    let bx = pos[0].floor() as i32;
    let bz = pos[2].floor() as i32;
    let start_y = pos[1].floor() as i32;
    for dy in 0..=1 {
        let by = start_y - dy;
        if is_solid_world_block(host, level, [bx, by, bz]) {
            return Some((by + 1) as f64 + 0.015);
        }
    }
    None
}

/// Per-tick realistic VFX physics & kinematics updater wired from `Hooks::client_tick_pre`.
pub fn on_client_tick(host: &dyn ClientHost, state: &DytonState) {
    if !host.playing() {
        return;
    }
    let now = host.millis();
    let Some(lp) = host.local_player() else {
        return;
    };
    let self_ent = lp.entity();
    let Some(pos) = self_ent.position(host) else {
        return;
    };
    let level_opt = lp.level(host);
    let vel = self_ent.velocity(host).unwrap_or([0.0; 3]);
    let cam = host.camera();
    let cam_yaw = cam.as_ref().map(|c| c.yaw).unwrap_or(0.0);
    let ent_yaw = self_ent.rotation(host).map(|r| r[0]);
    let live_yaw = live_player_facing_yaw(host.camera_type(), cam_yaw, ent_yaw);
    let grounded = state
        .local_server_snapshot
        .on_ground
        .unwrap_or_else(|| vel[1].abs() < 0.08);
    let crouching = state.move_state.sneak;
    let horiz_speed = (vel[0] * vel[0] + vel[2] * vel[2]).sqrt();

    let target_pos: Option<([f64; 3], u32, f32)> = state.last_target.as_ref().and_then(|t| {
        if now.saturating_sub(t.updated_ms) > 3500 {
            return None;
        }
        let ent = host.entity(t.entity_id)?;
        let p = ent.position(host)?;
        let hp = state
            .server_entity_cache
            .get(&t.entity_id)
            .map(|m| m.health)
            .unwrap_or(t.health);
        Some(([p[0], p[1] + 1.0, p[2]], t.entity_id, hp))
    });

    let Ok(mut rt) = runtime().lock() else {
        return;
    };

    let dt = if rt.last_update_ms == 0 || now <= rt.last_update_ms {
        0.05
    } else {
        ((now - rt.last_update_ms) as f64 / 1000.0).clamp(0.01, 0.12)
    };
    rt.last_update_ms = now;

    // Smooth torso kinematics: body_yaw lag, crouch forward lean, and sprint wing sweepback.
    rt.smooth_body_yaw = Some(step_realistic_body_yaw(rt.smooth_body_yaw, live_yaw, vel, dt));
    let crouch_goal = if crouching { 1.0 } else { 0.0 };
    rt.smooth_crouch += (crouch_goal - rt.smooth_crouch) * (dt * 12.0).clamp(0.1, 0.6);
    let sweep_goal = (horiz_speed * 2.4).clamp(0.0, 1.0);
    rt.smooth_sprint_sweep += (sweep_goal - rt.smooth_sprint_sweep) * (dt * 8.0).clamp(0.08, 0.45);

    // 1. Drain server-queued kill positions & spawn rising ionized ash particles!
    if state.is_enabled("kill_effects") {
        let queued: Vec<[f64; 3]> = rt.pending_kills.drain(..).collect();
        for kp in queued {
            let seed = rt.next_u32();
            if rt.kill_effects.len() >= MAX_KILL_EFFECTS {
                rt.kill_effects.pop_front();
            }
            rt.kill_effects.push_back(KillEffectInstance {
                pos: kp,
                born_ms: now,
                seed,
            });
            // Spawn gentle rising ionized ember/ash cubes at impact site
            for _ in 0..10 {
                if rt.particles.len() >= MAX_HIT_PARTICLES {
                    rt.particles.remove(0);
                }
                let a = rt.next_f64() * TAU;
                let r = 0.25 + rt.next_f64() * 0.7;
                let px = kp[0] + a.cos() * r;
                let py = kp[1] + 0.15 + rt.next_f64() * 0.6;
                let pz = kp[2] + a.sin() * r;
                let vx = a.cos() * (0.4 + rt.next_f64() * 0.8);
                let vy = 1.1 + rt.next_f64() * 1.6;
                let vz = a.sin() * (0.4 + rt.next_f64() * 0.8);
                let size = 0.045 + rt.next_f64() * 0.04;
                let hue = rt.next_f64() as f32;
                let av = [rt.next_signed() * 3.0, rt.next_signed() * 3.0, rt.next_signed() * 3.0];
                rt.particles.push(PhysicsParticle {
                    pos: [px, py, pz],
                    vel: [vx, vy, vz],
                    rot: [0.0; 3],
                    ang_vel: av,
                    born_ms: now,
                    life_ms: 900,
                    size,
                    hue_offset: hue,
                    gravity_scale: -0.25, // gentle buoyant rise!
                    is_dust: true,
                });
            }
        }
    } else {
        rt.pending_kills.clear();
    }

    // 2. Spring-Damper Flight Physics for `voxel_pet` (real velocity, inertia & turn banking).
    if state.is_enabled("voxel_pet") {
        let body_yaw = rt.smooth_body_yaw.unwrap_or(live_yaw);
        let yr = (body_yaw as f64).to_radians();
        let fwd = [-yr.sin(), 0.0, yr.cos()];
        let left = [yr.cos(), 0.0, yr.sin()];
        let bob = (now as f64 * 0.0028).sin() * 0.12 + (now as f64 * 0.0051).cos() * 0.03;
        let goal = [
            pos[0] + left[0] * 0.88 - fwd[0] * 0.36,
            pos[1] + 1.68 + bob - rt.smooth_crouch * 0.22,
            pos[2] + left[2] * 0.88 - fwd[2] * 0.36,
        ];
        let cur = rt.pet_pos.unwrap_or(goal);
        // Second-order spring-damper (stiffness = 28, damping = 7.5)
        let k = 28.0;
        let d = 7.5;
        let mut next_pos = cur;
        for axis in 0..3 {
            let acc = (goal[axis] - cur[axis]) * k - rt.pet_vel[axis] * d;
            rt.pet_vel[axis] = (rt.pet_vel[axis] + acc * dt).clamp(-9.0, 9.0);
            next_pos[axis] = cur[axis] + rt.pet_vel[axis] * dt;
        }
        // Compute realistic banking roll from lateral velocity component
        let lateral_v = rt.pet_vel[0] * left[0] + rt.pet_vel[2] * left[2];
        let bank_target = (lateral_v * 0.14).clamp(-0.42, 0.42);
        rt.pet_bank += (bank_target - rt.pet_bank) * (dt * 10.0).clamp(0.1, 0.5);
        rt.pet_pos = Some(next_pos);
    } else {
        rt.pet_pos = None;
        rt.pet_vel = [0.0; 3];
        rt.pet_bank = 0.0;
    }

    // 3. Throttled Corz Hole ESP scanner.
    if state.is_enabled("hole_esp")
        && state.client_tick_count.saturating_sub(rt.last_hole_scan_tick) >= 12
    {
        rt.last_hole_scan_tick = state.client_tick_count;
        if let Some(level) = level_opt {
            let radius = state.get_int("hole_esp", "radius", 10).clamp(6, 12) as i32;
            scan_safe_holes(host, level, pos, radius, &mut rt);
        }
    } else if !state.is_enabled("hole_esp") && !rt.cached_holes.is_empty() {
        rt.cached_holes.clear();
    }

    // 4. Jump Circles + Realistic Landing Impact Dust Puffs!
    if state.is_enabled("jump_circles") {
        let jumped = (rt.was_grounded && !grounded && vel[1] > 0.18)
            || (rt.was_grounded && state.move_state.jump && vel[1] > 0.12);
        if jumped && now.saturating_sub(rt.last_jump_spawn_ms) >= 260 {
            rt.last_jump_spawn_ms = now;
            let ground_y = level_opt
                .and_then(|lv| snap_to_ground_y(host, lv, pos))
                .unwrap_or(pos[1] + 0.02);
            let max_r = state.get_float("jump_circles", "radius", 1.55).clamp(0.8, 2.6);
            if rt.jump_circles.len() >= MAX_JUMP_CIRCLES {
                rt.jump_circles.pop_front();
            }
            rt.jump_circles.push_back(JumpCircle {
                pos: [pos[0], ground_y, pos[2]],
                born_ms: now,
                duration_ms: 950,
                max_radius: max_r,
            });
            // Subtle takeoff mist/dust ring puff
            spawn_dust_puff(&mut rt, [pos[0], ground_y + 0.04, pos[2]], 6, 1.1, now);
        }

        // Landing impact dust burst proportional to fall velocity!
        let landed_hard = !rt.was_grounded && grounded && rt.prev_vy < -0.28;
        if landed_hard {
            let ground_y = level_opt
                .and_then(|lv| snap_to_ground_y(host, lv, pos))
                .unwrap_or(pos[1] + 0.02);
            let intensity = ((-rt.prev_vy) * 2.2).clamp(0.8, 2.4);
            let count = (6.0 * intensity).round().clamp(5.0, 14.0) as usize;
            spawn_dust_puff(&mut rt, [pos[0], ground_y + 0.04, pos[2]], count, intensity, now);
        }
    }
    rt.was_grounded = grounded;
    rt.prev_vy = vel[1];
    rt.jump_circles
        .retain(|c| now.saturating_sub(c.born_ms) <= c.duration_ms);

    // 5. Ground-snapped Footstep Rings generator.
    if state.is_enabled("footstep_rings") && grounded {
        let should_step = match rt.last_step_pos {
            Some(prev) => {
                let dx = pos[0] - prev[0];
                let dz = pos[2] - prev[2];
                (dx * dx + dz * dz) >= 0.90
            }
            None => true,
        };
        if should_step {
            rt.last_step_pos = Some(pos);
            rt.step_side = if rt.step_side >= 0.0 { -1.0 } else { 1.0 };
            let body_yaw = rt.smooth_body_yaw.unwrap_or(live_yaw);
            let yaw_rad = (body_yaw as f64).to_radians();
            let side_x = yaw_rad.cos() * 0.18 * rt.step_side;
            let side_z = yaw_rad.sin() * 0.18 * rt.step_side;
            let step_xz = [pos[0] + side_x, pos[1], pos[2] + side_z];
            // Only spawn footstep on actual solid ground (never floating over a cliff edge!)
            if let Some(gy) = level_opt
                .and_then(|lv| snap_to_ground_y(host, lv, step_xz))
                .or(Some(pos[1] + 0.015))
            {
                let r = state.get_float("footstep_rings", "radius", 0.48).clamp(0.25, 0.85);
                if rt.footsteps.len() >= MAX_FOOTSTEP_RINGS {
                    rt.footsteps.pop_front();
                }
                rt.footsteps.push_back(FootstepRing {
                    pos: [step_xz[0], gy, step_xz[2]],
                    born_ms: now,
                    max_radius: r,
                });
            }
        }
    }
    rt.footsteps
        .retain(|f| now.saturating_sub(f.born_ms) <= 680);

    // 6. Hit Particles burst detector + real 3D block-collision bounce physics!
    let mut spawn_hit_burst_at: Option<[f64; 3]> = None;
    if state.is_enabled("hit_particles") {
        if state.hit_marker_until_ms > rt.last_hit_marker_ms && state.hit_marker_until_ms > now {
            rt.last_hit_marker_ms = state.hit_marker_until_ms;
            if let Some((tp, _, _)) = target_pos {
                spawn_hit_burst_at = Some(tp);
            } else if let Some(CrosshairTarget::Entity { point, .. }) = host.crosshair_target() {
                spawn_hit_burst_at = Some(point);
            }
        }
        if let Some((tp, tid, hp)) = target_pos {
            if let Some((prev_id, prev_hp)) = rt.last_target_hp {
                if prev_id == tid && hp + 0.05 < prev_hp {
                    spawn_hit_burst_at = Some(tp);
                }
                if prev_id == tid && prev_hp > 0.0 && hp <= 0.0 && state.is_enabled("kill_effects") {
                    let seed = rt.next_u32();
                    if rt.kill_effects.len() >= MAX_KILL_EFFECTS {
                        rt.kill_effects.pop_front();
                    }
                    rt.kill_effects.push_back(KillEffectInstance {
                        pos: [tp[0], tp[1] - 0.9, tp[2]],
                        born_ms: now,
                        seed,
                    });
                }
            }
            rt.last_target_hp = Some((tid, hp));
        }

        if let Some(origin) = spawn_hit_burst_at {
            let amount = state.get_int("hit_particles", "amount", 18).clamp(6, 28) as usize;
            for _ in 0..amount {
                if rt.particles.len() >= MAX_HIT_PARTICLES {
                    rt.particles.remove(0);
                }
                let theta = rt.next_f64() * TAU;
                let elev = rt.next_f64() * 1.05 - 0.15;
                let spd = 1.6 + rt.next_f64() * 3.4;
                let vx = theta.cos() * elev.cos() * spd;
                let vy = elev.sin() * spd + 1.5;
                let vz = theta.sin() * elev.cos() * spd;
                let size = 0.048 + rt.next_f64() * 0.055;
                let hue_offset = rt.next_f64() as f32;
                let life_ms = 680 + (rt.next_u32() % 520) as u64;
                let px = origin[0] + rt.next_signed() * 0.14;
                let py = origin[1] + rt.next_signed() * 0.18;
                let pz = origin[2] + rt.next_signed() * 0.14;
                let av = [
                    rt.next_signed() * 7.5,
                    rt.next_signed() * 7.5,
                    rt.next_signed() * 7.5,
                ];
                let rot = [rt.next_f64() * TAU, rt.next_f64() * TAU, rt.next_f64() * TAU];
                rt.particles.push(PhysicsParticle {
                    pos: [px, py, pz],
                    vel: [vx, vy, vz],
                    rot,
                    ang_vel: av,
                    born_ms: now,
                    life_ms,
                    size,
                    hue_offset,
                    gravity_scale: 1.0,
                    is_dust: false,
                });
            }
        }
    }

    // Step realistic 3D particle physics (gravity + air drag + Minecraft block bounce + tumble!)
    for p in &mut rt.particles {
        step_particle_physics(p, dt, |bp| {
            level_opt
                .map(|lv| is_solid_world_block(host, lv, bp))
                .unwrap_or(false)
        });
    }
    rt.particles
        .retain(|p| now.saturating_sub(p.born_ms) <= p.life_ms);

    rt.kill_effects
        .retain(|k| now.saturating_sub(k.born_ms) <= 1150);

    // 7. Ribbon Trail (only emits while moving; gently drifts like slipstream mist!).
    if state.is_enabled("ribbon_trail") {
        let max_len = (state.get_int("ribbon_trail", "length", 48).clamp(16, 72) as usize)
            .min(MAX_RIBBON_POINTS);
        let need_push = match rt.ribbon_points.back() {
            Some((last, _)) => {
                let dx = pos[0] - last[0];
                let dy = pos[1] - last[1];
                let dz = pos[2] - last[2];
                dx * dx + dy * dy + dz * dz >= 0.04
            }
            None => true,
        };
        if need_push {
            while rt.ribbon_points.len() >= max_len {
                rt.ribbon_points.pop_front();
            }
            rt.ribbon_points.push_back((pos, now));
        }
        // Gentle upward atmospheric slipstream drift on older points
        for (pt, _) in &mut rt.ribbon_points {
            pt[1] += 0.035 * dt;
        }
        rt.ribbon_points
            .retain(|(_, ts)| now.saturating_sub(*ts) <= 2100);
    } else if !rt.ribbon_points.is_empty() {
        rt.ribbon_points.clear();
    }

    // 8. Ambient World Particles with turbulent wind field, 3D tumble & block avoidance.
    if state.is_enabled("world_particles") {
        let density = (state.get_int("world_particles", "density", 40).clamp(16, 64) as usize)
            .min(MAX_WORLD_PARTICLES);
        let ptype = state.get_str("world_particles", "type", "firefly");
        while rt.ambient.len() < density {
            let rx = pos[0] + rt.next_signed() * 14.0;
            let ry = pos[1] + rt.next_signed() * 7.0 + 1.5;
            let rz = pos[2] + rt.next_signed() * 14.0;
            let phase = rt.next_f64() * TAU;
            let size = 0.042 + rt.next_f64() * 0.042;
            let tumble = [rt.next_f64() * TAU, rt.next_f64() * TAU, rt.next_f64() * TAU];
            rt.ambient.push(AmbientParticle {
                pos: [rx, ry, rz],
                phase,
                size,
                tumble,
            });
        }
        rt.ambient.truncate(density);

        let t_sec = now as f64 * 0.001;
        let wind_x = (t_sec * 0.25).sin() * 0.45 + 0.25;
        let wind_z = (t_sec * 0.19).cos() * 0.35;
        for i in 0..rt.ambient.len() {
            let phase = rt.ambient[i].phase;
            let gust = (t_sec * 0.9 + phase + rt.ambient[i].pos[1] * 0.2).sin() * 0.45;
            match ptype {
                "snow" => {
                    rt.ambient[i].pos[0] += (wind_x + gust * 0.6) * dt;
                    rt.ambient[i].pos[1] -= 1.15 * dt;
                    rt.ambient[i].pos[2] += (wind_z + (t_sec * 0.6 + phase).cos() * 0.4) * dt;
                    rt.ambient[i].tumble[0] += 1.4 * dt;
                    rt.ambient[i].tumble[1] += 1.9 * dt;
                }
                "sakura" => {
                    rt.ambient[i].pos[0] += (wind_x * 1.4 + (t_sec * 1.3 + phase).sin() * 0.85) * dt;
                    rt.ambient[i].pos[1] -= (0.62 + (t_sec * 1.8 + phase).cos() * 0.18) * dt;
                    rt.ambient[i].pos[2] += (wind_z * 1.2 + (t_sec * 1.0 + phase).cos() * 0.75) * dt;
                    rt.ambient[i].tumble[0] += 2.6 * dt;
                    rt.ambient[i].tumble[2] += 2.1 * dt;
                }
                "ember" => {
                    rt.ambient[i].pos[0] += (wind_x * 0.8 + gust) * dt;
                    rt.ambient[i].pos[1] += 1.15 * dt;
                    rt.ambient[i].pos[2] += (wind_z * 0.8 + (t_sec * 1.3 + phase).cos() * 0.45) * dt;
                    rt.ambient[i].tumble[1] += 3.0 * dt;
                }
                "matrix" => {
                    rt.ambient[i].pos[1] -= 2.1 * dt;
                }
                _ => {
                    // firefly: lazy organic figure-8 hover
                    rt.ambient[i].pos[0] += (t_sec * 0.75 + phase).sin() * 0.55 * dt;
                    rt.ambient[i].pos[1] += (t_sec * 1.15 + phase * 1.7).cos() * 0.28 * dt;
                    rt.ambient[i].pos[2] += (t_sec * 0.65 + phase * 1.3).cos() * 0.55 * dt;
                }
            }

            let bp = [
                rt.ambient[i].pos[0].floor() as i32,
                rt.ambient[i].pos[1].floor() as i32,
                rt.ambient[i].pos[2].floor() as i32,
            ];
            let inside_solid = level_opt
                .map(|lv| is_solid_world_block(host, lv, bp))
                .unwrap_or(false);
            let dx = rt.ambient[i].pos[0] - pos[0];
            let dy = rt.ambient[i].pos[1] - pos[1];
            let dz = rt.ambient[i].pos[2] - pos[2];
            if inside_solid || dx * dx + dy * dy + dz * dz > 240.0 || dy.abs() > 11.0 {
                let rx = pos[0] + rt.next_signed() * 14.0;
                let ry = match ptype {
                    "snow" | "sakura" | "matrix" => pos[1] + 5.0 + rt.next_f64() * 5.0,
                    "ember" => pos[1] - 2.0 + rt.next_f64() * 2.5,
                    _ => pos[1] + rt.next_signed() * 5.0 + 1.5,
                };
                let rz = pos[2] + rt.next_signed() * 14.0;
                rt.ambient[i].pos = [rx, ry, rz];
            }
        }
    } else if !rt.ambient.is_empty() {
        rt.ambient.clear();
    }
}

fn spawn_dust_puff(rt: &mut VfxRuntime, origin: [f64; 3], count: usize, intensity: f64, now: u64) {
    for _ in 0..count {
        if rt.particles.len() >= MAX_HIT_PARTICLES {
            rt.particles.remove(0);
        }
        let a = rt.next_f64() * TAU;
        let spd = (0.55 + rt.next_f64() * 0.95) * intensity;
        let px = origin[0] + a.cos() * 0.16;
        let py = origin[1];
        let pz = origin[2] + a.sin() * 0.16;
        let size = 0.045 + rt.next_f64() * 0.035;
        let hue = rt.next_f64() as f32;
        let av = [rt.next_signed() * 3.0, rt.next_signed() * 3.0, rt.next_signed() * 3.0];
        let vy = (0.35 + rt.next_f64() * 0.45) * intensity;
        rt.particles.push(PhysicsParticle {
            pos: [px, py, pz],
            vel: [a.cos() * spd, vy, a.sin() * spd],
            rot: [0.0; 3],
            ang_vel: av,
            born_ms: now,
            life_ms: 520,
            size,
            hue_offset: hue,
            gravity_scale: 0.35,
            is_dust: true,
        });
    }
}

/// Steps one 3D voxel particle with real gravity, air drag, solid block bounce, and angular tumble.
fn step_particle_physics<F: Fn([i32; 3]) -> bool>(p: &mut PhysicsParticle, dt: f64, is_solid: F) {
    let next_x = p.pos[0] + p.vel[0] * dt;
    let next_y = p.pos[1] + p.vel[1] * dt;
    let next_z = p.pos[2] + p.vel[2] * dt;

    let by = p.pos[1].floor() as i32;
    let bz = p.pos[2].floor() as i32;
    if is_solid([next_x.floor() as i32, by, bz]) {
        p.vel[0] = -p.vel[0] * 0.42;
    } else {
        p.pos[0] = next_x;
    }

    let bx = p.pos[0].floor() as i32;
    if is_solid([bx, next_y.floor() as i32, bz]) {
        if p.vel[1] < 0.0 {
            // Bounce softly off floor + apply ground friction!
            p.vel[1] = -p.vel[1] * 0.45;
            if p.vel[1].abs() < 0.35 {
                p.vel[1] = 0.0;
            }
            p.vel[0] *= 0.72;
            p.vel[2] *= 0.72;
            p.ang_vel[0] *= 0.65;
            p.ang_vel[1] *= 0.65;
            p.ang_vel[2] *= 0.65;
        } else {
            p.vel[1] = -p.vel[1] * 0.35;
        }
    } else {
        p.pos[1] = next_y;
    }

    let by2 = p.pos[1].floor() as i32;
    if is_solid([bx, by2, next_z.floor() as i32]) {
        p.vel[2] = -p.vel[2] * 0.42;
    } else {
        p.pos[2] = next_z;
    }

    p.vel[0] *= 0.96;
    p.vel[1] = p.vel[1] * 0.97 - 6.8 * p.gravity_scale * dt;
    p.vel[2] *= 0.96;

    for i in 0..3 {
        p.rot[i] += p.ang_vel[i] * dt;
        p.ang_vel[i] *= 0.96;
    }
}

fn classify_hole_block(
    host: &dyn ClientHost,
    key: BlockKey,
    cache: &mut HashMap<BlockKey, HoleBlockClass>,
) -> HoleBlockClass {
    if let Some(&c) = cache.get(&key) {
        return c;
    }
    let id = key.id(host);
    let lower = id.to_ascii_lowercase();
    let cls = if lower.is_empty()
        || lower.ends_with(":air")
        || lower.ends_with(":cave_air")
        || lower.ends_with(":void_air")
    {
        HoleBlockClass::Air
    } else if lower.ends_with("bedrock") {
        HoleBlockClass::Bedrock
    } else if lower.ends_with("obsidian") {
        HoleBlockClass::Obsidian
    } else {
        HoleBlockClass::Other
    };
    cache.insert(key, cls);
    cls
}

fn scan_safe_holes(
    host: &dyn ClientHost,
    level: LevelRef,
    pos: [f64; 3],
    radius: i32,
    rt: &mut VfxRuntime,
) {
    rt.cached_holes.clear();
    let px = pos[0].floor() as i32;
    let py = pos[1].floor() as i32;
    let pz = pos[2].floor() as i32;
    let mut probes = 0usize;

    for dy in -4..=3 {
        for dx in -radius..=radius {
            for dz in -radius..=radius {
                if rt.cached_holes.len() >= MAX_CACHED_HOLES || probes >= 2200 {
                    return;
                }
                probes += 1;
                let bp = [px + dx, py + dy, pz + dz];
                let Some(bk) = level.block(host, bp) else {
                    continue;
                };
                if classify_hole_block(host, bk, &mut rt.hole_block_cache) != HoleBlockClass::Air {
                    continue;
                }
                if let Some(bk_up) = level.block(host, [bp[0], bp[1] + 1, bp[2]]) {
                    if classify_hole_block(host, bk_up, &mut rt.hole_block_cache)
                        != HoleBlockClass::Air
                    {
                        continue;
                    }
                }
                let checks = [
                    [bp[0], bp[1] - 1, bp[2]],
                    [bp[0] + 1, bp[1], bp[2]],
                    [bp[0] - 1, bp[1], bp[2]],
                    [bp[0], bp[1], bp[2] + 1],
                    [bp[0], bp[1], bp[2] - 1],
                ];
                let mut bedrock_cnt = 0u8;
                let mut safe = true;
                for cpos in checks {
                    let Some(cbk) = level.block(host, cpos) else {
                        safe = false;
                        break;
                    };
                    match classify_hole_block(host, cbk, &mut rt.hole_block_cache) {
                        HoleBlockClass::Bedrock => bedrock_cnt += 1,
                        HoleBlockClass::Obsidian => {}
                        _ => {
                            safe = false;
                            break;
                        }
                    }
                }
                if safe {
                    let kind = if bedrock_cnt == 5 {
                        HoleKind::Bedrock
                    } else if bedrock_cnt > 0 {
                        HoleKind::Mixed
                    } else {
                        HoleKind::Obsidian
                    };
                    rt.cached_holes.push((bp, kind));
                }
            }
        }
    }
}

/// Primary 3D Realistic Minecraft Voxel VFX rendering hook wired from `Hooks::render_level_stage`.
/// - `RenderLevelStage::AfterSky`: Full 360° seamless procedural sky dome (`custom_sky`: Aurora / Nebula / Plasma / Saturn / Black Hole).
/// - `RenderLevelStage::AfterTranslucentBlocks`: Solid multi-material Blender cosmetics, physics particles, and tactical overlays.
pub fn on_render_level_stage(
    host: &dyn ClientHost,
    event: &mut RenderLevelStageEvent<'_>,
    state: &DytonState,
) {
    if state.konami_stealth {
        return;
    }

    // Stage A: Full 360° Seamless Procedural Sky Dome (renders right after vanilla sky, behind all terrain & trees!)
    if event.stage == RenderLevelStage::AfterSky {
        if state.is_enabled("custom_sky") {
            let usage = event.draw.usage();
            let max_lines = usage.line_capacity.saturating_sub(usage.lines).min(2048) as usize;
            let max_quads = usage.quad_capacity.saturating_sub(usage.quads).min(4200) as usize;
            if max_quads >= 64 {
                let t_sec = host.millis() as f64 * 0.001;
                let theme = state.current_theme();
                let cam = host.camera();
                let cam_pos = cam.as_ref().map(|c| c.position).unwrap_or(event.view.camera);
                let cam_far = cam.as_ref().map(|c| c.far as f64).unwrap_or(256.0);
                let day_time = host
                    .local_player()
                    .and_then(|p| p.level(host))
                    .and_then(|lv| lv.day_time(host))
                    .unwrap_or(6000);
                let lighting = compute_world_lighting(day_time);
                let mut sky_lines: Vec<WorldLine> = Vec::with_capacity(64);
                let mut sky_quads: Vec<WorldQuad> = Vec::with_capacity(2048);
                render_custom_sky_voxel(
                    &mut sky_lines,
                    &mut sky_quads,
                    cam_pos,
                    cam_far,
                    t_sec,
                    theme.accent,
                    lighting,
                    state,
                    max_lines,
                    max_quads,
                );
                if !sky_quads.is_empty() {
                    let _ = event.draw.quads(&sky_quads);
                }
                if !sky_lines.is_empty() {
                    let _ = event.draw.lines(&sky_lines);
                }
            }
        }
        return;
    }

    if event.stage != RenderLevelStage::AfterTranslucentBlocks {
        return;
    }

    let any_vfx = state.is_enabled("china_hat")
        || state.is_enabled("jump_circles")
        || state.is_enabled("target_esp")
        || state.is_enabled("hit_particles")
        || state.is_enabled("kill_effects")
        || state.is_enabled("halo_ring")
        || state.is_enabled("player_wings")
        || state.is_enabled("orbit_aura")
        || state.is_enabled("world_particles")
        || state.is_enabled("ribbon_trail")
        || state.is_enabled("footstep_rings")
        || state.is_enabled("pearl_predict")
        || state.is_enabled("hole_esp")
        || state.is_enabled("head_cosmetic")
        || state.is_enabled("voxel_pet")
        || state.is_enabled("loot_esp")
        || state.is_enabled("capes_library")
        || state.is_enabled("pearl_catch")
        || state.is_enabled("hand_glow")
        || state.is_enabled("pvp_bot")
        || state.is_enabled("path_bot")
        || state.is_enabled("fake_player")
        || state.is_enabled("ghost_replay")
        || state.is_enabled("totem_pop_vfx")
        || state.is_enabled("mob_esp")
        || state.is_enabled("item_esp")
        || state.is_enabled("tracers")
        || state.is_enabled("hitboxes")
        || (state.is_enabled("weather_control")
            && !state.is_enabled("no_weather")
            && state.get_str("weather_control", "weather", "clear") != "clear");
    if !any_vfx {
        return;
    }

    // Adaptive FPS Governor: halve GPU VFX batch cap when FPS drops below 35 on low-power laptops.
    let low_fps_mode = state.is_enabled("fps_governor") && state.current_fps > 0 && state.current_fps < 35;
    let usage = event.draw.usage();
    let max_lines = usage
        .line_capacity
        .saturating_sub(usage.lines)
        .min(if low_fps_mode { 2200 } else { 5500 }) as usize;
    let max_quads = usage
        .quad_capacity
        .saturating_sub(usage.quads)
        .min(if low_fps_mode { 1200 } else { 3200 }) as usize;
    if max_lines < 64 && max_quads < 32 {
        return;
    }

    let now = host.millis();
    let t_sec = now as f64 * 0.001;
    let theme = state.current_theme();
    let cam_type = host.camera_type();
    let is_first_person = matches!(cam_type, CameraType::FirstPerson);

    let cam = host.camera();
    let cam_pos = cam.as_ref().map(|c| c.position).unwrap_or(event.view.camera);
    let cam_yaw = cam.as_ref().map(|c| c.yaw).unwrap_or(0.0);
    let cam_pitch = cam.as_ref().map(|c| c.pitch).unwrap_or(0.0);

    let lp = host.local_player();
    let self_ent = lp.map(|p| p.entity());
    let player_pos = self_ent.and_then(|e| e.position(host));
    let player_eye = self_ent.and_then(|e| e.eye_position(host));
    let ent_rot = self_ent.and_then(|e| e.rotation(host));
    let live_yaw = live_player_facing_yaw(cam_type, cam_yaw, ent_rot.map(|r| r[0]));
    let live_pitch = live_player_head_pitch(cam_type, cam_pitch, ent_rot.map(|r| r[1]));
    let player_vel = self_ent.and_then(|e| e.velocity(host)).unwrap_or([0.0; 3]);

    // Real Minecraft world time-of-day sunlight vector & atmospheric tint!
    let day_time = lp
        .and_then(|p| p.level(host))
        .and_then(|lv| lv.day_time(host))
        .unwrap_or(6000);
    let lighting = compute_world_lighting(day_time);

    // Read smooth torso kinematics from runtime
    let (body_yaw, crouch_t, sprint_sweep, pet_bank) = runtime()
        .lock()
        .map(|rt| {
            (
                rt.smooth_body_yaw.unwrap_or(live_yaw),
                rt.smooth_crouch,
                rt.smooth_sprint_sweep,
                rt.pet_bank,
            )
        })
        .unwrap_or((live_yaw, 0.0, 0.0, 0.0));

    let mut lines: Vec<WorldLine> = Vec::with_capacity(1024);
    let mut quads: Vec<WorldQuad> = Vec::with_capacity(768);

    // 2. Realistic Head-Pitched Solid Bamboo China Hat (follows head yaw + pitch tilt!)
    if state.is_enabled("china_hat") {
        let show_fp = state.get_bool("china_hat", "first_person", false);
        if !is_first_person || show_fp {
            if let Some(eye) = player_eye {
                render_china_hat_voxel(
                    &mut lines,
                    &mut quads,
                    cam_pos,
                    eye,
                    live_yaw,
                    live_pitch,
                    t_sec,
                    theme.accent,
                    lighting,
                    state,
                    max_lines,
                    max_quads,
                );
            }
        }
    }

    // 3. Realistic Head-Pitched Cosmetics (Devil Horns / Cat Ears / Cyber Visor — yaw + pitch!)
    if state.is_enabled("head_cosmetic") && !is_first_person {
        if let Some(eye) = player_eye {
            render_head_cosmetic_voxel(
                &mut lines,
                &mut quads,
                cam_pos,
                eye,
                live_yaw,
                live_pitch,
                t_sec,
                theme.accent,
                lighting,
                state,
                max_lines,
                max_quads,
            );
        }
    }

    // 4. Realistic Floating Halo / Royal Crown
    if state.is_enabled("halo_ring") && !is_first_person {
        if let Some(eye) = player_eye {
            render_halo_voxel(
                &mut lines,
                &mut quads,
                cam_pos,
                eye,
                live_yaw,
                t_sec,
                theme.accent,
                lighting,
                state,
                max_lines,
                max_quads,
            );
        }
    }

    // 5. Realistic Sculpted Multi-Layered 3D Wings (smooth body_yaw + crouch lean + sprint sweep + asymmetric flap!)
    if state.is_enabled("player_wings") && !is_first_person {
        if let Some(p) = player_pos {
            let speed_mag = (player_vel[0] * player_vel[0] + player_vel[2] * player_vel[2]).sqrt();
            let airborne = !state.local_server_snapshot.on_ground.unwrap_or(true);
            render_player_wings_voxel(
                &mut lines,
                &mut quads,
                cam_pos,
                p,
                body_yaw,
                crouch_t,
                sprint_sweep,
                t_sec,
                speed_mag,
                airborne,
                theme.accent,
                lighting,
                state,
                max_lines,
                max_quads,
            );
        }
    }

    // 5b. DYTON 3D Physics Capes Library (6 selectable cloth themes billowing with velocity)
    if state.is_enabled("capes_library") && !is_first_person {
        if let Some(p) = player_pos {
            let speed_mag = (player_vel[0] * player_vel[0] + player_vel[2] * player_vel[2]).sqrt();
            render_dyton_cape_3d(
                &mut lines,
                &mut quads,
                p,
                body_yaw,
                crouch_t,
                t_sec,
                speed_mag,
                theme.accent,
                state,
                max_lines,
                max_quads,
            );
        }
    }

    // 5c. 3D Hand Glow / Prism Weapon Aura
    if state.is_enabled("hand_glow") && !is_first_person {
        if let Some(p) = player_pos {
            if !state.local_gear_slots[4].is_empty() && !state.local_gear_slots[4].ends_with("air") {
                render_hand_glow_3d(
                    &mut quads,
                    cam_pos,
                    p,
                    body_yaw,
                    crouch_t,
                    t_sec,
                    theme.accent,
                    lighting,
                    state,
                    max_quads,
                );
            }
        }
    }

    // 8b. Pearl Catch: incoming Ender Pearl landing detector + pulsing 3D warning ring
    if state.is_enabled("pearl_catch") {
        if let (Some(player), Some(p)) = (lp, player_pos) {
            if let Some(level) = player.level(host) {
                render_pearl_catch_3d(
                    host,
                    level,
                    p,
                    t_sec,
                    now,
                    state,
                    &mut lines,
                    &mut quads,
                    max_lines,
                    max_quads,
                );
            }
        }
    }

    // 8c. Autonomous PvP Bot 3D Tactical Strafe Ring & Approach Vector
    crate::features::pvp_bot::render_pvp_bot_3d(
        state,
        player_pos,
        &mut lines,
        &mut quads,
        max_lines,
        max_quads,
    );

    // 8d. 3D A* Pathfinder & Autonomous Ore Miner Neon Spline
    crate::features::path_bot::render_path_bot_3d(
        state,
        &mut lines,
        &mut quads,
        max_lines,
        max_quads,
    );

    // 8e. 3D Holographic FakePlayer Clone (for visual/ESP testing)
    if state.is_enabled("fake_player") {
        if let Some(fp) = state.fake_player_pos {
            let mn = [fp[0] - 0.3, fp[1], fp[2] - 0.3];
            let mx = [fp[0] + 0.3, fp[1] + 1.8, fp[2] + 0.3];
            let col = with_alpha(theme.accent, 0xEE);
            let fill = with_alpha(theme.accent, 0x42);
            let c = [
                [mn[0], mn[1], mn[2]], [mx[0], mn[1], mn[2]], [mx[0], mn[1], mx[2]], [mn[0], mn[1], mx[2]],
                [mn[0], mx[1], mn[2]], [mx[0], mx[1], mn[2]], [mx[0], mx[1], mx[2]], [mn[0], mx[1], mx[2]],
            ];
            for [a, b] in [[0,1],[1,2],[2,3],[3,0],[4,5],[5,6],[6,7],[7,4],[0,4],[1,5],[2,6],[3,7]] {
                push_line(&mut lines, max_lines, c[a], c[b], col, 2.0, WorldDepth::ThroughWalls);
            }
            if quads.len() + 2 <= max_quads {
                quads.push(WorldQuad::new([c[0], c[1], c[5], c[4]], fill, WorldDepth::Tested));
                quads.push(WorldQuad::new([c[2], c[3], c[7], c[6]], fill, WorldDepth::Tested));
            }
        }
    }

    // 8f. DYTON v5.0 3D VFX (Ghost Replay, Breadcrumbs, Totem Pop, Mob/Item ESP, Tracers, Hitboxes)
    crate::features::apex_v5::render_3d(host, cam_pos, state, now, theme.accent, &mut lines, &mut quads, max_lines, max_quads);

    // 6. Realistic Orbit Aura
    if state.is_enabled("orbit_aura") {
        if let Some(p) = player_pos {
            render_orbit_aura_voxel(
                &mut lines,
                &mut quads,
                cam_pos,
                p,
                t_sec,
                theme.accent,
                lighting,
                state,
                max_lines,
                max_quads,
            );
        }
    }

    // 7. Realistic Target VFX
    if state.is_enabled("target_esp") {
        if let Some((_ent, bounds_opt, pos)) = resolve_vfx_target(host, state, now) {
            render_target_vfx_voxel(
                &mut lines,
                &mut quads,
                cam_pos,
                pos,
                bounds_opt,
                t_sec,
                theme.accent,
                lighting,
                state,
                max_lines,
                max_quads,
            );
        }
    }

    // 8. Corz Pearl / Bow / Trident Ballistic Prediction
    if state.is_enabled("pearl_predict") {
        if let (Some(player), Some(eye)) = (lp, player_eye) {
            render_pearl_prediction_voxel(
                host,
                player,
                cam_pos,
                eye,
                live_yaw,
                live_pitch,
                t_sec,
                theme.accent,
                lighting,
                state,
                &mut lines,
                &mut quads,
                max_lines,
                max_quads,
            );
        }
    }

    // 9. Corz Loot ESP
    if state.is_enabled("loot_esp") {
        if let (Some(player), Some(p)) = (lp, player_pos) {
            if let Some(level) = player.level(host) {
                render_loot_esp_voxel(
                    host,
                    level,
                    player.entity().id(),
                    cam_pos,
                    p,
                    t_sec,
                    theme.accent,
                    lighting,
                    state,
                    &mut lines,
                    &mut quads,
                    max_lines,
                    max_quads,
                );
            }
        }
    }

    // 10–17. Stateful Physics VFX
    if let Ok(rt) = runtime().lock() {
        // Spring-damped banking Smooth Ethereal Spirit Companion + Gossamer Flapping Wings!
        if state.is_enabled("voxel_pet") {
            if let Some(pet_pos) = rt.pet_pos {
                let cmode = state.get_str("voxel_pet", "color_mode", "theme");
                let rot_y = (body_yaw as f64).to_radians();
                let pitch_tilt = (rt.pet_vel[1] * -0.10).clamp(-0.28, 0.28);
                push_smooth_mesh(
                    &mut quads,
                    max_quads,
                    cam_pos,
                    SPIRIT_PET_MESH,
                    pet_pos,
                    [0.0; 3],
                    [1.0, 1.0, 1.0],
                    [pitch_tilt, rot_y, pet_bank],
                    false,
                    ModelKind::VoxelPet,
                    cmode,
                    t_sec,
                    theme.accent,
                    lighting,
                    WorldDepth::Tested,
                    true,
                );
                // High-frequency fluttering curved translucent gossamer fairy wings!
                let wing_flap = (t_sec * 13.5).sin() * 0.48 + 0.22;
                for &(mirror, sign) in &[(false, 1.0_f64), (true, -1.0_f64)] {
                    push_smooth_mesh(
                        &mut quads,
                        max_quads,
                        cam_pos,
                        SPIRIT_PET_WING_RIGHT_MESH,
                        pet_pos,
                        [0.0; 3],
                        [1.0, 1.0, 1.0],
                        [pitch_tilt, rot_y + wing_flap * sign, pet_bank],
                        mirror,
                        ModelKind::VoxelPet,
                        cmode,
                        t_sec,
                        theme.accent,
                        lighting,
                        WorldDepth::Tested,
                        false,
                    );
                }
            }
        }

        // Smooth Circular Glowing Safe Hole ESP (Bedrock / Mixed / Obsidian)
        if state.is_enabled("hole_esp") {
            for &(bp, kind) in &rt.cached_holes {
                let col = match kind {
                    HoleKind::Bedrock => 0xFF34_F0A8,
                    HoleKind::Mixed => 0xFF8C_94FF,
                    HoleKind::Obsidian => 0xFFF2_5C84,
                };
                let center = [bp[0] as f64 + 0.5, bp[1] as f64 + 0.025, bp[2] as f64 + 0.5];
                push_smooth_ring(
                    &mut quads,
                    max_quads,
                    center,
                    0.34,
                    0.46,
                    20,
                    [0.0; 3],
                    with_alpha(col, 168),
                    WorldDepth::Tested,
                );
                push_smooth_ring(
                    &mut quads,
                    max_quads,
                    [center[0], center[1] + 0.01, center[2]],
                    0.02,
                    0.34,
                    20,
                    [0.0; 3],
                    with_alpha(col, 68),
                    WorldDepth::Tested,
                );
            }
        }

        if state.is_enabled("jump_circles") {
            let cmode = state.get_str("jump_circles", "color_mode", "theme");
            for jc in &rt.jump_circles {
                let prog =
                    (now.saturating_sub(jc.born_ms) as f64 / jc.duration_ms as f64).clamp(0.0, 1.0);
                render_jump_ring_voxel(
                    &mut lines,
                    &mut quads,
                    jc,
                    prog,
                    t_sec,
                    cmode,
                    theme.accent,
                    lighting,
                    max_lines,
                    max_quads,
                );
            }
        }

        if state.is_enabled("footstep_rings") {
            let cmode = state.get_str("footstep_rings", "color_mode", "theme");
            for fs in &rt.footsteps {
                let prog = (now.saturating_sub(fs.born_ms) as f64 / 680.0).clamp(0.0, 1.0);
                render_footstep_square_voxel(
                    &mut lines,
                    &mut quads,
                    fs,
                    prog,
                    t_sec,
                    cmode,
                    theme.accent,
                    lighting,
                    max_lines,
                    max_quads,
                );
            }
        }

        // Bouncing 3D Hit Sparks + Landing Dust + Kill Ash Particles
        if state.is_enabled("hit_particles")
            || state.is_enabled("jump_circles")
            || state.is_enabled("kill_effects")
        {
            let cmode = state.get_str("hit_particles", "color_mode", "rainbow");
            for hp in &rt.particles {
                let prog =
                    (now.saturating_sub(hp.born_ms) as f64 / hp.life_ms as f64).clamp(0.0, 1.0);
                render_physics_particle_voxel(
                    &mut lines,
                    &mut quads,
                    cam_pos,
                    hp,
                    prog,
                    t_sec,
                    cmode,
                    theme.accent,
                    lighting,
                    max_lines,
                    max_quads,
                );
            }
        }

        if state.is_enabled("kill_effects") {
            let style = state.get_str("kill_effects", "style", "lightning");
            let cmode = state.get_str("kill_effects", "color_mode", "theme");
            for ke in &rt.kill_effects {
                let prog = (now.saturating_sub(ke.born_ms) as f64 / 1150.0).clamp(0.0, 1.0);
                render_kill_effect_voxel(
                    &mut lines,
                    &mut quads,
                    cam_pos,
                    ke,
                    prog,
                    t_sec,
                    style,
                    cmode,
                    theme.accent,
                    lighting,
                    max_lines,
                    max_quads,
                );
            }
        }

        if state.is_enabled("ribbon_trail") && rt.ribbon_points.len() >= 2 {
            let height = state.get_float("ribbon_trail", "height", 1.35).clamp(0.4, 1.9);
            let cmode = state.get_str("ribbon_trail", "color_mode", "rainbow");
            render_ribbon_trail_pale(
                &mut lines,
                &mut quads,
                &rt.ribbon_points,
                height,
                t_sec,
                cmode,
                theme.accent,
                max_lines,
                max_quads,
            );
        }

        if state.is_enabled("world_particles") {
            let ptype = state.get_str("world_particles", "type", "firefly");
            render_world_particles_voxel(
                &mut quads,
                &rt.ambient,
                cam_pos,
                t_sec,
                ptype,
                lighting,
                max_quads,
            );
        }
    }

    // Painter's algorithm back-to-front depth sorting from camera (farthest first, closest last!)
    // so solid shaded voxel models and sky layers NEVER bleed through or Z-glitch!
    if quads.len() > 1 {
        quads.sort_unstable_by(|a, b| {
            let a_over = matches!(a.depth, WorldDepth::ThroughWalls);
            let b_over = matches!(b.depth, WorldDepth::ThroughWalls);
            a_over
                .cmp(&b_over)
                .then_with(|| quad_dist_sq(b, cam_pos).total_cmp(&quad_dist_sq(a, cam_pos)))
        });
    }

    if state.is_enabled("weather_control") && !state.is_enabled("no_weather") {
        let wm = state.get_str("weather_control", "weather", "clear");
        if wm != "clear" {
            render_client_weather_3d(&mut lines, cam_pos, t_sec, wm, max_lines);
        }
    }

    if !quads.is_empty() {
        let _ = event.draw.quads(&quads);
    }
    if !lines.is_empty() {
        let _ = event.draw.lines(&lines);
    }
}

/// Pure client-side 3D falling rain, storm lightning, or drifting snow around the camera.
/// Works 100% on multiplayer servers without requiring server-side weather permissions.
fn render_client_weather_3d(
    lines: &mut Vec<WorldLine>,
    cam_pos: [f64; 3],
    t_sec: f64,
    mode: &str,
    max_lines: usize,
) {
    let is_snow = mode == "snow";
    let is_thunder = mode == "thunder";
    let count = if is_thunder { 220 } else if is_snow { 150 } else { 180 };
    let fall_speed = if is_snow { 2.6 } else if is_thunder { 24.0 } else { 18.0 };
    let streak_len = if is_snow { 0.14 } else if is_thunder { 1.15 } else { 0.85 };
    let wind_x = if is_thunder { 2.4 } else if is_snow { 0.6 } else { 1.1 };
    let col = if is_snow {
        0xD8F8_FAFC
    } else if is_thunder {
        0xB893_C5FD
    } else {
        0xA860_A5FA
    };

    let height_span = 22.0_f64;
    let base_y = cam_pos[1] - 6.0;

    for i in 0..count {
        if lines.len() >= max_lines {
            break;
        }
        let fi = i as f64;
        // Deterministic quasi-random cylinder distribution (2.2m .. 15.5m from camera)
        let h1 = (fi * 0.6180339887).fract();
        let h2 = (fi * 0.3819660113).fract();
        let h3 = (fi * 0.7548776662).fract();
        let radius = 2.2 + h1.sqrt() * 13.5;
        let angle = h2 * std::f64::consts::TAU;
        let phase = (h3 + (t_sec * fall_speed / height_span)).fract();
        let y = base_y + (1.0 - phase) * height_span;
        let drift_x = if is_snow {
            (t_sec * 1.4 + fi * 0.9).sin() * 0.45
        } else {
            wind_x * (1.0 - phase) * 0.35
        };
        let x = cam_pos[0] + radius * angle.cos() + drift_x;
        let z = cam_pos[2] + radius * angle.sin();
        let p0 = [x, y, z];
        let p1 = [
            x - if is_snow { 0.04 } else { wind_x * 0.05 },
            y + streak_len,
            z,
        ];
        push_line(lines, max_lines, p0, p1, col, if is_snow { 2.2 } else { 1.35 }, WorldDepth::Tested);
    }

    // Periodic 3D forked lightning bolt on `thunder`
    if is_thunder {
        let cycle = (t_sec * 0.28).fract();
        if cycle < 0.09 {
            let seed = (t_sec * 0.28).floor();
            let az = (seed * 2.399963).rem_euclid(std::f64::consts::TAU);
            let dist = 34.0 + ((seed * 0.618).fract()) * 22.0;
            let mut bx = cam_pos[0] + dist * az.cos();
            let mut bz = cam_pos[2] + dist * az.sin();
            let top_y = cam_pos[1] + 46.0;
            let bot_y = cam_pos[1] - 4.0;
            let segs = 10usize;
            for s in 0..segs {
                if lines.len() >= max_lines {
                    break;
                }
                let t0 = s as f64 / segs as f64;
                let t1 = (s + 1) as f64 / segs as f64;
                let y0 = top_y + (bot_y - top_y) * t0;
                let y1 = top_y + (bot_y - top_y) * t1;
                let nx = bx + ((seed * 7.1 + s as f64 * 3.7).sin()) * 2.4;
                let nz = bz + ((seed * 5.3 + s as f64 * 4.1).cos()) * 2.4;
                push_line(lines, max_lines, [bx, y0, bz], [nx, y1, nz], 0xFFF0_F9FF, 3.2, WorldDepth::Tested);
                bx = nx;
                bz = nz;
            }
        }
    }
}

// ============================================================================
// Realistic Blocky Minecraft Voxel Builders
// ============================================================================

/// Ultra-fast 3D celestial sky overlay drawn during `RenderLevelStage::AfterSky`.
/// The seamless 1920x1080 per-pixel Nebula / Aurora / Plasma / Realistic sky dome is rendered
/// directly on the Vulkan GPU by `dyton_realistic_pro.hshader` (`sky.wgsl`, synced live via
/// `ComputeFogColorEvent`) with ZERO blocky quad grid artifacts and full FPS!
/// This pass adds optional smooth 3D PBR Saturn / Black Hole / Shooting Meteors on top.
#[allow(clippy::too_many_arguments)]
fn render_custom_sky_voxel(
    lines: &mut Vec<WorldLine>,
    quads: &mut Vec<WorldQuad>,
    cam_pos: [f64; 3],
    cam_far: f64,
    t_sec: f64,
    theme_accent: u32,
    lighting: WorldLighting,
    state: &DytonState,
    max_lines: usize,
    max_quads: usize,
) {
    let style = state.get_str("custom_sky", "style", "amber_caustics");
    let dome_r = (cam_far * 0.72).clamp(85.0, 220.0);
    let _ = (theme_accent, lighting);

    let sph = |az: f64, el: f64, r: f64| -> [f64; 3] {
        let ce = el.cos();
        [
            cam_pos[0] + r * ce * az.cos(),
            cam_pos[1] + r * el.sin(),
            cam_pos[2] + r * ce * az.sin(),
        ]
    };

    // Amber / Golden Silk Caustics 3D Sky Dome (works even with shaders OFF at 60+ FPS!)
    if style == "amber_caustics" {
        let az_segs = 28usize;
        let el_segs = 11usize;
        let r = dome_r * 0.96;
        let flow = t_sec * 0.16;

        let caustic_color = |az: f64, el: f64| -> u32 {
            // Smooth domain-warped silk caustic filaments across the entire sky hemisphere
            let u = az * 2.0 + (el * 3.8 + flow).sin() * 0.75;
            let v = el * 4.5 + (az * 3.0 - flow * 0.85).cos() * 0.65;
            let w1 = (u.sin() * (v * 1.15 + flow).cos() + (u * 0.7 - v * 0.9).sin()).abs();
            let w2 = ((u * 1.6 + v * 1.3 - flow * 1.2).sin() * 0.5 + (v * 2.1 + u.cos()).cos() * 0.5).abs();
            let ridge1 = (1.0 - w1.clamp(0.0, 1.0)).powf(2.2);
            let ridge2 = (1.0 - w2.clamp(0.0, 1.0)).powf(2.6);
            let glow = (ridge1 * 0.68 + ridge2 * 0.52).clamp(0.0, 1.0);
            // Rich burnt-bronze base -> warm caramel amber -> luminous honey-gold caustic highlights
            let horizon_warm = (1.0 - (el / 1.45).clamp(0.0, 1.0)) * 0.18;
            let t = (glow + horizon_warm).clamp(0.0, 1.0);
            let r_ch = (42.0 + t * 212.0).clamp(0.0, 255.0) as u32;
            let g_ch = (18.0 + t.powf(1.25) * 176.0).clamp(0.0, 255.0) as u32;
            let b_ch = (5.0 + t.powf(2.1) * 104.0).clamp(0.0, 255.0) as u32;
            0xFF00_0000 | (r_ch << 16) | (g_ch << 8) | b_ch
        };

        for ei in 0..el_segs {
            let el0 = -0.06 + (ei as f64 / el_segs as f64) * (std::f64::consts::FRAC_PI_2 + 0.04);
            let el1 = -0.06 + ((ei + 1) as f64 / el_segs as f64) * (std::f64::consts::FRAC_PI_2 + 0.04);
            let el_mid = (el0 + el1) * 0.5;
            for ai in 0..az_segs {
                if quads.len() >= max_quads {
                    break;
                }
                let az0 = std::f64::consts::TAU * (ai as f64 / az_segs as f64);
                let az1 = std::f64::consts::TAU * ((ai + 1) as f64 / az_segs as f64);
                let az_mid = (az0 + az1) * 0.5;
                let col = caustic_color(az_mid, el_mid);
                let p00 = sph(az0, el0, r);
                let p10 = sph(az1, el0, r);
                let p11 = sph(az1, el1, r);
                let p01 = sph(az0, el1, r);
                quads.push(WorldQuad::new([p00, p10, p11, p01], col, WorldDepth::Tested));
            }
        }
        return;
    }

    // If no DYTON WGSL shaderpack is active, render a clean lightweight 3D twinkling starfield
    // (no floating wavy ribbon lines) so shaderless CustomSky stays sharp and fast.
    if !crate::ui_scale::is_dyton_wgsl_sky_active() {
        let star_r = dome_r * 0.94;
        for i in 0..40usize {
            let fi = i as f64;
            let az = (fi * 2.399963) + t_sec * 0.008;
            let el = 0.14 + ((fi * 0.618033).fract()) * 1.18;
            let tw = (0.55 + 0.45 * (t_sec * 2.4 + fi * 1.7).sin()).clamp(0.25, 1.0);
            let a = (tw * 210.0) as u32;
            let p0 = sph(az, el, star_r);
            let p1 = sph(az + 0.004, el + 0.004, star_r);
            push_line(lines, max_lines, p0, p1, with_alpha(0xFFFF_FAF5, a), 2.0, WorldDepth::Tested);
        }
    }

    // 3. Periodic Shooting Star Meteor for cosmic GPU skies (stars themselves are rendered per-pixel by GPU shader!)
    if matches!(
        style,
        "saturn" | "black_hole" | "blood_eclipse" | "solar_system" | "milky_way" | "supernova" | "pulsar" | "wormhole"
    ) {
        let star_r = dome_r * 0.92;
        let meteor_cycle = (t_sec * 0.22).fract();
        if meteor_cycle < 0.28 {
            let mp = meteor_cycle / 0.28;
            let m_ang = (t_sec * 0.22).floor() * 2.1 + mp * 0.52;
            let head = sph(m_ang, 0.44 - mp * 0.16, star_r);
            let tail = sph(m_ang - 0.12, 0.44 - (mp - 0.12).max(0.0) * 0.16, star_r);
            let m_alpha = ((1.0 - (mp - 0.5).abs() * 2.0).clamp(0.0, 1.0) * 235.0) as u32;
            push_line(lines, max_lines, tail, head, with_alpha(0xFFFF_FAF0, m_alpha), 2.4, WorldDepth::Tested);
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn render_china_hat_voxel(
    lines: &mut Vec<WorldLine>,
    quads: &mut Vec<WorldQuad>,
    cam_pos: [f64; 3],
    eye: [f64; 3],
    head_yaw: f32,
    head_pitch: f32,
    t_sec: f64,
    theme_accent: u32,
    lighting: WorldLighting,
    state: &DytonState,
    max_lines: usize,
    max_quads: usize,
) {
    let radius = state.get_float("china_hat", "radius", 0.62).clamp(0.35, 1.05);
    let height = state.get_float("china_hat", "height", 0.34).clamp(0.16, 0.65);
    let spin = state.get_float("china_hat", "spin_speed", 1.5).clamp(0.0, 5.0);
    let cmode = state.get_str("china_hat", "color_mode", "theme");

    let sx = (radius / 0.62).clamp(0.65, 1.50);
    let sy = (height / 0.34).clamp(0.65, 1.50);
    let spin_rad = if spin > 3.0 {
        t_sec * (spin - 3.0) * 0.45
    } else {
        0.0
    };
    let rot_y = (head_yaw as f64).to_radians() + spin_rad;
    let rot_x = (head_pitch as f64 * 0.72).to_radians();

    push_smooth_mesh(
        quads,
        max_quads,
        cam_pos,
        CHINA_HAT_MESH,
        eye,
        [0.0, 0.255 / sy, 0.0],
        [sx, sy, sx],
        [rot_x, rot_y, 0.0],
        false,
        ModelKind::ChinaHat,
        cmode,
        t_sec,
        theme_accent,
        lighting,
        WorldDepth::Tested,
        true,
    );

    // 3-Layer Optical Neon Bloom Rim Halo around ChinaHat base (smooth quad rings, zero wireframe!)
    let rim_r = radius * 1.01;
    let rim_center = [eye[0], eye[1] + 0.255, eye[2]];
    let rim_col = vfx_palette_color(cmode, t_sec as f32 * 0.22, theme_accent);
    let _ = (lines, max_lines);
    push_smooth_ring(quads, max_quads, rim_center, (rim_r - 0.09).max(0.02), rim_r + 0.05, 28, [rot_x, rot_y, 0.0], with_alpha(rim_col, 0x44), WorldDepth::Tested);
    push_smooth_ring(quads, max_quads, rim_center, (rim_r - 0.035).max(0.02), rim_r + 0.015, 28, [rot_x, rot_y, 0.0], with_alpha(rim_col, 0xB8), WorldDepth::Tested);
    push_smooth_ring(quads, max_quads, [rim_center[0], rim_center[1] + 0.004, rim_center[2]], (rim_r - 0.012).max(0.02), rim_r + 0.004, 28, [rot_x, rot_y, 0.0], 0xAAFF_FFFF, WorldDepth::Tested);
}

#[allow(clippy::too_many_arguments)]
fn render_head_cosmetic_voxel(
    _lines: &mut Vec<WorldLine>,
    quads: &mut Vec<WorldQuad>,
    cam_pos: [f64; 3],
    eye: [f64; 3],
    head_yaw: f32,
    head_pitch: f32,
    t_sec: f64,
    theme_accent: u32,
    lighting: WorldLighting,
    state: &DytonState,
    _max_lines: usize,
    max_quads: usize,
) {
    let style = state.get_str("head_cosmetic", "style", "horns");
    let cmode = state.get_str("head_cosmetic", "color_mode", "theme");
    let rot_y = (head_yaw as f64).to_radians();
    let rot_x = (head_pitch as f64).to_radians();

    let (model, kind, cull) = match style {
        "cat_ears" => (CAT_EARS_MESH, ModelKind::CatEars, true),
        "cyber_visor" => (CYBER_VISOR_MESH, ModelKind::CyberVisor, false),
        _ => (DEVIL_HORNS_MESH, ModelKind::DevilHorns, true),
    };

    push_smooth_mesh(
        quads,
        max_quads,
        cam_pos,
        model,
        eye,
        [0.0, 0.24, 0.0],
        [1.0, 1.0, 1.0],
        [rot_x, rot_y, 0.0],
        false,
        kind,
        cmode,
        t_sec,
        theme_accent,
        lighting,
        WorldDepth::Tested,
        cull,
    );
}

#[allow(clippy::too_many_arguments)]
fn render_halo_voxel(
    _lines: &mut Vec<WorldLine>,
    quads: &mut Vec<WorldQuad>,
    cam_pos: [f64; 3],
    eye: [f64; 3],
    head_yaw: f32,
    t_sec: f64,
    theme_accent: u32,
    lighting: WorldLighting,
    state: &DytonState,
    _max_lines: usize,
    max_quads: usize,
) {
    let radius = state.get_float("halo_ring", "radius", 0.38).clamp(0.24, 0.65);
    let style = state.get_str("halo_ring", "style", "angel");
    let cmode = state.get_str("halo_ring", "color_mode", "gold");

    let is_crown = style == "crown";
    let bob = if is_crown { 0.0 } else { (t_sec * 2.1).sin() * 0.032 };
    let sway_x = if is_crown { 0.0 } else { (t_sec * 1.4).sin() * 0.05 };
    let sway_z = if is_crown { 0.0 } else { (t_sec * 1.1).cos() * 0.04 };
    let anchor = if is_crown {
        [eye[0], eye[1] + 0.25, eye[2]]
    } else {
        [eye[0], eye[1] + 0.56 + bob, eye[2]]
    };
    let scale = if is_crown {
        (radius / 0.34).clamp(0.75, 1.35)
    } else {
        radius / 0.32
    };
    let rot_y = (head_yaw as f64).to_radians() + if is_crown { 0.0 } else { t_sec * 0.45 };
    let (model, kind) = if is_crown {
        (CROWN_MESH, ModelKind::Crown)
    } else {
        (HALO_MESH, ModelKind::Halo)
    };

    push_smooth_mesh(
        quads,
        max_quads,
        cam_pos,
        model,
        anchor,
        [0.0; 3],
        [scale, scale, scale],
        [sway_x, rot_y, sway_z],
        false,
        kind,
        cmode,
        t_sec,
        theme_accent,
        lighting,
        WorldDepth::Tested,
        true,
    );
}

/// Renders Blender-sculpted smooth anatomically arched feathered 3D wings with PBR specular/Fresnel
/// shading and realistic torso kinematics (`body_yaw` lag, crouch lean, sprint sweep, asymmetric flap).
#[allow(clippy::too_many_arguments)]
fn render_player_wings_voxel(
    _lines: &mut Vec<WorldLine>,
    quads: &mut Vec<WorldQuad>,
    cam_pos: [f64; 3],
    pos: [f64; 3],
    body_yaw_deg: f32,
    crouch_t: f64,
    sprint_sweep: f64,
    t_sec: f64,
    speed_mag: f64,
    airborne: bool,
    theme_accent: u32,
    lighting: WorldLighting,
    state: &DytonState,
    _max_lines: usize,
    max_quads: usize,
) {
    let scale = state.get_float("player_wings", "scale", 1.0).clamp(0.5, 1.8);
    let style = state.get_str("player_wings", "style", "angel");
    let cmode = state.get_str("player_wings", "color_mode", "theme");
    let kind = match style {
        "demon" => ModelKind::WingsDemon,
        "cyber" => ModelKind::WingsCyber,
        "crystal" => ModelKind::WingsCrystal,
        _ => ModelKind::WingsAngel,
    };

    let flap_freq = if airborne { 5.4 } else if speed_mag > 0.16 { 3.8 } else { 1.6 };
    let phase = t_sec * flap_freq;
    let raw_wave = phase.sin() + 0.22 * (phase * 2.0).sin();
    let flap_amp = if airborne { 0.40 } else if speed_mag > 0.16 { 0.24 } else { 0.10 };
    let rest_sweep = 0.14 + sprint_sweep * 0.28;
    let flap = rest_sweep + raw_wave * flap_amp;

    let yaw_rad = (body_yaw_deg as f64).to_radians();
    let fwd = [-yaw_rad.sin(), 0.0, yaw_rad.cos()];
    let back_anchor = [
        pos[0] - fwd[0] * (0.18 + crouch_t * 0.08),
        pos[1] + 1.24 - crouch_t * 0.24,
        pos[2] - fwd[2] * (0.18 + crouch_t * 0.08),
    ];
    let crouch_pitch = crouch_t * 0.42;

    for &(mirror, flap_sign) in &[(false, 1.0_f64), (true, -1.0_f64)] {
        let wing_rot_y = yaw_rad + flap * flap_sign;
        let wing_roll = (raw_wave * 0.09) * flap_sign;
        push_smooth_mesh(
            quads,
            max_quads,
            cam_pos,
            WING_RIGHT_MESH,
            back_anchor,
            [0.0; 3],
            [scale, scale, scale],
            [crouch_pitch, wing_rot_y, wing_roll],
            mirror,
            kind,
            cmode,
            t_sec,
            theme_accent,
            lighting,
            WorldDepth::Tested,
            !matches!(kind, ModelKind::WingsCrystal),
        );
    }
}

#[allow(clippy::too_many_arguments)]
fn render_pearl_prediction_voxel(
    host: &dyn ClientHost,
    player: mod_api::PlayerRef,
    cam_pos: [f64; 3],
    eye: [f64; 3],
    yaw_deg: f32,
    pitch_deg: f32,
    t_sec: f64,
    theme_accent: u32,
    lighting: WorldLighting,
    state: &DytonState,
    lines: &mut Vec<WorldLine>,
    quads: &mut Vec<WorldQuad>,
    max_lines: usize,
    max_quads: usize,
) {
    let cmode = state.get_str("pearl_predict", "color_mode", "theme");
    let Some(level) = player.level(host) else {
        return;
    };

    let held_id = host
        .living(player.entity())
        .and_then(|liv| {
            liv.hand_item(host, Hand::Main)
                .or_else(|| liv.hand_item(host, Hand::Off))
        })
        .map(|s| s.item().id(host).to_ascii_lowercase())
        .unwrap_or_default();

    let params = if held_id.contains("ender_pearl")
        || held_id.contains("snowball")
        || held_id.contains("egg")
        || held_id.contains("experience_bottle")
    {
        Some((1.5_f64, 0.03_f64, 0.99_f64))
    } else if held_id.contains("splash_potion") || held_id.contains("lingering_potion") {
        Some((0.50_f64, 0.05_f64, 0.99_f64))
    } else if held_id.contains("wind_charge") {
        Some((1.5_f64, 0.00_f64, 1.00_f64))
    } else if held_id.contains("crossbow") {
        Some((3.15, 0.05, 0.99))
    } else if held_id.contains("bow") {
        let charge = host
            .local_item_use()
            .map(|u| {
                let f = (u.ticks_used.max(1) as f64 / 20.0).min(1.0);
                ((f * f + f * 2.0) / 3.0).clamp(0.25, 1.0)
            })
            .unwrap_or(1.0);
        Some((charge * 3.0, 0.05, 0.99))
    } else if held_id.contains("trident") {
        Some((2.5, 0.05, 0.99))
    } else {
        None
    };

    if let Some((speed, gravity, drag)) = params {
        let dir = Vec3d::forward_from_angles(yaw_deg, pitch_deg);
        let mut p = [eye[0] + dir.x * 0.35, eye[1] - 0.1 + dir.y * 0.35, eye[2] + dir.z * 0.35];
        let mut v = [dir.x * speed, dir.y * speed, dir.z * speed];
        let mut hit_pos = p;

        for step in 0..64 {
            let next = [p[0] + v[0], p[1] + v[1], p[2] + v[2]];
            let col = vfx_palette_color(cmode, (step as f32 / 64.0) + (t_sec * 0.25) as f32, theme_accent);
            if step % 3 == 0 {
                push_smooth_orb(quads, max_quads, cam_pos, next, 0.042, [0.0, t_sec, 0.0], col, 185.0, 0.65, lighting, WorldDepth::Tested);
            }
            push_line(lines, max_lines, p, next, with_alpha(col, 0xA8), 1.8, WorldDepth::Tested);

            let bp = [next[0].floor() as i32, next[1].floor() as i32, next[2].floor() as i32];
            if is_solid_world_block(host, level, bp) {
                hit_pos = [next[0], (bp[1] + 1) as f64 + 0.025, next[2]];
                break;
            }
            p = next;
            hit_pos = next;
            v[0] *= drag;
            v[1] = v[1] * drag - gravity;
            v[2] *= drag;
        }

        let col = vfx_palette_color(cmode, (t_sec * 0.25) as f32, theme_accent);
        push_smooth_ring(quads, max_quads, hit_pos, 0.34, 0.48, 24, [0.0; 3], with_alpha(col, 215), WorldDepth::ThroughWalls);
        push_smooth_ring(quads, max_quads, hit_pos, 0.12, 0.20, 20, [0.0; 3], with_alpha(0xFFFF_FFFF, 185), WorldDepth::ThroughWalls);
    }
}

#[inline]
fn lerp_argb(a: u32, b: u32, t: f32) -> u32 {
    let t = t.clamp(0.0, 1.0);
    let mix = |ca: u32, cb: u32| -> u32 {
        (ca as f32 + (cb as f32 - ca as f32) * t).round().clamp(0.0, 255.0) as u32
    };
    let aa = mix((a >> 24) & 0xFF, (b >> 24) & 0xFF);
    let rr = mix((a >> 16) & 0xFF, (b >> 16) & 0xFF);
    let gg = mix((a >> 8) & 0xFF, (b >> 8) & 0xFF);
    let bb = mix(a & 0xFF, b & 0xFF);
    (aa << 24) | (rr << 16) | (gg << 8) | bb
}

/// DYTON 3D Physics Cape (`capes_library`): 6-segment cloth mesh billowing behind the player's back.
#[allow(clippy::too_many_arguments)]
fn render_dyton_cape_3d(
    lines: &mut Vec<WorldLine>,
    quads: &mut Vec<WorldQuad>,
    player_pos: [f64; 3],
    body_yaw_deg: f32,
    crouch_t: f64,
    t_sec: f64,
    speed_mag: f64,
    theme_accent: u32,
    state: &DytonState,
    max_lines: usize,
    max_quads: usize,
) {
    let style = state.get_str("capes_library", "style", "dyton_cyber");
    let audio_boost = if state.is_enabled("audio_reactive") && state.get_bool("audio_reactive", "affect_vfx", true) {
        let sens = state.get_float("audio_reactive", "sensitivity", 1.4) as f32;
        (crate::features::audio_reactive::bass_pulse(sens) as f64) * 1.35
    } else {
        0.0
    };
    let wave_amp = (state.get_float("capes_library", "wave_amp", 1.0) + audio_boost).clamp(0.2, 3.2);
    let yaw_rad = (body_yaw_deg as f64).to_radians();
    // Forward vector of body_yaw; cape hangs behind (-fwd).
    let fwd_x = -yaw_rad.sin();
    let fwd_z = yaw_rad.cos();
    let back_x = -fwd_x;
    let back_z = -fwd_z;
    let right_x = fwd_z;
    let right_z = -fwd_x;

    let shoulder_y = player_pos[1] + 1.38 - crouch_t * 0.24;
    let anchor_x = player_pos[0] + back_x * 0.17;
    let anchor_z = player_pos[2] + back_z * 0.17;

    let segs = 6usize;
    let cape_len = 0.98_f64;
    let half_w = 0.27_f64;
    let speed_lift = (speed_mag * 2.4).clamp(0.0, 0.72);

    let mut row_l = [[0.0_f64; 3]; 7];
    let mut row_r = [[0.0_f64; 3]; 7];

    for i in 0..=segs {
        let u = i as f64 / segs as f64;
        let billow = (0.09 + speed_lift * 0.55) * u * u
            + (t_sec * 4.2 - u * 3.1).sin() * 0.045 * u * wave_amp;
        let sway = (t_sec * 2.7 - u * 2.4).cos() * 0.025 * u * wave_amp;
        let drop = cape_len * u * (1.0 - speed_lift * 0.28);
        let cx = anchor_x + back_x * billow + right_x * sway;
        let cy = shoulder_y - drop;
        let cz = anchor_z + back_z * billow + right_z * sway;
        let w_u = half_w * (1.0 + u * 0.08);
        row_l[i] = [cx - right_x * w_u, cy, cz - right_z * w_u];
        row_r[i] = [cx + right_x * w_u, cy, cz + right_z * w_u];
    }

    let (top_col, bot_col, trim_col) = match style {
        "obsidian_prism" => (0xEE0F_141E, 0xEE1A_1030, with_alpha(theme_accent, 0xEE)),
        "aurora_wave" => (0xEE0C_3B4A, 0xEE18_C29C, 0xEE56_F086),
        "sakura_gold" => (0xEE38_142A, 0xEEF4_72B6, 0xEEFF_D166),
        "crimson_pulse" => (0xEE24_0912, 0xEEEF_4444, 0xEEFF_7A90),
        "void_starfield" => (0xEE09_0B14, 0xEE3B_1F78, 0xEEA8_55F7),
        _ => (0xEE0C_121C, with_alpha(theme_accent, 0xDD), 0xEE00_F5D4),
    };

    for i in 0..segs {
        if quads.len() >= max_quads {
            break;
        }
        let u = (i as f32 + 0.5) / segs as f32;
        let wave_t = ((t_sec as f32 * 0.9 - u * 1.4).sin() * 0.12 + u).clamp(0.0, 1.0);
        let seg_col = lerp_argb(top_col, bot_col, wave_t);
        quads.push(WorldQuad::new(
            [row_l[i], row_r[i], row_r[i + 1], row_l[i + 1]],
            seg_col,
            WorldDepth::Tested,
        ));
        // Backface so the cape stays solid from every camera angle
        if quads.len() < max_quads {
            quads.push(WorldQuad::new(
                [row_r[i], row_l[i], row_l[i + 1], row_r[i + 1]],
                seg_col,
                WorldDepth::Tested,
            ));
        }
        // Crisp neon prism trim lines along both edges
        push_line(lines, max_lines, row_l[i], row_l[i + 1], trim_col, 1.8, WorldDepth::Tested);
        push_line(lines, max_lines, row_r[i], row_r[i + 1], trim_col, 1.8, WorldDepth::Tested);
    }
    // Bottom hem neon bar
    push_line(lines, max_lines, row_l[segs], row_r[segs], trim_col, 2.2, WorldDepth::Tested);
}

#[allow(clippy::too_many_arguments)]
fn render_hand_glow_3d(
    quads: &mut Vec<WorldQuad>,
    cam_pos: [f64; 3],
    player_pos: [f64; 3],
    body_yaw_deg: f32,
    crouch_t: f64,
    t_sec: f64,
    theme_accent: u32,
    lighting: WorldLighting,
    state: &DytonState,
    max_quads: usize,
) {
    let col = match state.get_str("hand_glow", "style", "prism") {
        "flame" => 0xFFFF_6B35,
        "cyan" => 0xFF00_F0FF,
        "gold" => 0xFFFF_C83D,
        _ => theme_accent,
    };
    let yaw_rad = (body_yaw_deg as f64).to_radians();
    let fwd_x = -yaw_rad.sin();
    let fwd_z = yaw_rad.cos();
    let right_x = fwd_z;
    let right_z = -fwd_x;
    let hand_base = [
        player_pos[0] + right_x * 0.36 + fwd_x * 0.28,
        player_pos[1] + 0.96 - crouch_t * 0.22,
        player_pos[2] + right_z * 0.36 + fwd_z * 0.28,
    ];
    let orb_r = if state.is_enabled("audio_reactive") && state.get_bool("audio_reactive", "affect_vfx", true) {
        let sens = state.get_float("audio_reactive", "sensitivity", 1.4) as f32;
        0.036 + (crate::features::audio_reactive::bass_pulse(sens) as f64) * 0.04
    } else {
        0.036
    };
    for k in 0..3 {
        let ang = t_sec * 3.8 + (k as f64) * 2.094;
        let orb_pos = [
            hand_base[0] + ang.cos() * 0.14,
            hand_base[1] + (ang * 1.4).sin() * 0.08,
            hand_base[2] + ang.sin() * 0.14,
        ];
        push_smooth_orb(quads, max_quads, cam_pos, orb_pos, orb_r, [0.0, t_sec, 0.0], col, 195.0, 0.75, lighting, WorldDepth::Tested);
    }
}

#[allow(clippy::too_many_arguments)]
fn render_pearl_catch_3d(
    host: &dyn ClientHost,
    level: LevelRef,
    player_pos: [f64; 3],
    t_sec: f64,
    now_ms: u64,
    state: &DytonState,
    lines: &mut Vec<WorldLine>,
    quads: &mut Vec<WorldQuad>,
    max_lines: usize,
    max_quads: usize,
) {
    let alert_r = state.get_float("pearl_catch", "alert_radius", 14.0).clamp(4.0, 32.0);
    let draw_ring = state.get_bool("pearl_catch", "ground_ring", true);
    let box_min = [player_pos[0] - 48.0, player_pos[1] - 32.0, player_pos[2] - 48.0];
    let box_max = [player_pos[0] + 48.0, player_pos[1] + 48.0, player_pos[2] + 48.0];
    let Some(ents) = level.entities_in(host, box_min, box_max) else {
        return;
    };
    let mut nearest_dist = f64::MAX;

    for ent in ents {
        let kind = ent
            .kind(host)
            .map(|k| k.id(host).to_ascii_lowercase())
            .unwrap_or_default();
        if !kind.contains("ender_pearl") {
            continue;
        }
        let (Some(mut p), Some(mut v)) = (ent.position(host), ent.velocity(host)) else {
            continue;
        };
        let mut land = p;
        for _ in 0..48 {
            let next = [p[0] + v[0], p[1] + v[1], p[2] + v[2]];
            let bp = [next[0].floor() as i32, next[1].floor() as i32, next[2].floor() as i32];
            if is_solid_world_block(host, level, bp) {
                land = [next[0], (bp[1] + 1) as f64 + 0.04, next[2]];
                break;
            }
            p = next;
            land = next;
            v[0] *= 0.99;
            v[1] = v[1] * 0.99 - 0.03;
            v[2] *= 0.99;
        }
        let dx = land[0] - player_pos[0];
        let dy = land[1] - player_pos[1];
        let dz = land[2] - player_pos[2];
        let dist = (dx * dx + dy * dy + dz * dz).sqrt();
        if dist <= alert_r {
            if dist < nearest_dist {
                nearest_dist = dist;
            }
            if draw_ring {
                let pulse = (t_sec * 6.0).sin() * 0.14;
                push_smooth_ring(
                    quads,
                    max_quads,
                    land,
                    0.55 + pulse,
                    0.78 + pulse,
                    24,
                    [0.0; 3],
                    0xDDFF_4D6D,
                    WorldDepth::ThroughWalls,
                );
                push_line(
                    lines,
                    max_lines,
                    [land[0], land[1], land[2]],
                    [land[0], land[1] + 3.0, land[2]],
                    0xEEFF_4D6D,
                    2.2,
                    WorldDepth::ThroughWalls,
                );
            }
        }
    }

    if nearest_dist < f64::MAX {
        crate::features::render::record_incoming_pearl_alert(nearest_dist, now_ms);
    }
}

#[allow(clippy::too_many_arguments)]
fn render_loot_esp_voxel(
    host: &dyn ClientHost,
    level: LevelRef,
    self_id: u32,
    cam_pos: [f64; 3],
    center: [f64; 3],
    t_sec: f64,
    theme_accent: u32,
    lighting: WorldLighting,
    state: &DytonState,
    lines: &mut Vec<WorldLine>,
    quads: &mut Vec<WorldQuad>,
    max_lines: usize,
    max_quads: usize,
) {
    let dist = state.get_float("loot_esp", "max_distance", 36.0).clamp(12.0, 64.0);
    let cmode = state.get_str("loot_esp", "color_mode", "gold");
    let min = [center[0] - dist, center[1] - dist, center[2] - dist];
    let max = [center[0] + dist, center[1] + dist, center[2] + dist];
    let Some(entities) = level.entities_in(host, min, max) else {
        return;
    };

    let mut drawn = 0usize;
    for ent in entities {
        if drawn >= 24 || ent.id() == self_id {
            break;
        }
        let is_item = if let Some(meta) = state.server_entity_cache.get(&ent.id()) {
            meta.kind_id.eq_ignore_ascii_case("minecraft:item")
        } else {
            let n = ent.name(host).unwrap_or_default().to_ascii_lowercase();
            let tiny_bb = ent.bounding_box(host).map(|bb| {
                let w = (bb[1][0] - bb[0][0]).abs();
                let h = (bb[1][1] - bb[0][1]).abs();
                w <= 0.30 && h <= 0.30
            }).unwrap_or(false);
            tiny_bb || n.contains("item") || n.contains("eşya")
        };
        if !is_item {
            continue;
        }
        let Some(pos) = ent.position(host) else {
            continue;
        };
        drawn += 1;
        let col = vfx_palette_color(cmode, (drawn as f32 * 0.1) + (t_sec * 0.2) as f32, theme_accent);
        push_smooth_ring(
            quads,
            max_quads,
            [pos[0], pos[1] + 0.04, pos[2]],
            0.22,
            0.30,
            18,
            [0.0; 3],
            with_alpha(col, 175),
            WorldDepth::ThroughWalls,
        );
        push_smooth_orb(
            quads,
            max_quads,
            cam_pos,
            [pos[0], pos[1] + 0.35 + (t_sec * 3.0 + drawn as f64).sin() * 0.06, pos[2]],
            0.085,
            [0.0, t_sec * 1.4, 0.0],
            col,
            210.0,
            0.75,
            lighting,
            WorldDepth::ThroughWalls,
        );
        push_line(
            lines,
            max_lines,
            [pos[0], pos[1] + 0.45, pos[2]],
            [pos[0], pos[1] + 1.65, pos[2]],
            with_alpha(col, 0x62),
            1.4,
            WorldDepth::ThroughWalls,
        );
    }
}

#[allow(clippy::too_many_arguments)]
fn render_orbit_aura_voxel(
    _lines: &mut Vec<WorldLine>,
    quads: &mut Vec<WorldQuad>,
    cam_pos: [f64; 3],
    pos: [f64; 3],
    t_sec: f64,
    theme_accent: u32,
    lighting: WorldLighting,
    state: &DytonState,
    _max_lines: usize,
    max_quads: usize,
) {
    let orbs = state.get_int("orbit_aura", "orbs", 3).clamp(2, 6) as usize;
    let radius = state.get_float("orbit_aura", "radius", 1.15).clamp(0.7, 1.8);
    let style = state.get_str("orbit_aura", "style", "helix");
    let cmode = state.get_str("orbit_aura", "color_mode", "astolfo");

    match style {
        "runes" => {
            let anchor = [pos[0], pos[1] + 0.04, pos[2]];
            let col = vfx_palette_color(cmode, (t_sec * 0.15) as f32, theme_accent);
            push_smooth_ring(quads, max_quads, anchor, radius - 0.06, radius + 0.06, 32, [0.0; 3], with_alpha(col, 165), WorldDepth::Tested);
            push_smooth_ring(quads, max_quads, anchor, radius * 0.65 - 0.03, radius * 0.65 + 0.03, 28, [0.0; 3], with_alpha(0xFFFF_FFFF, 120), WorldDepth::Tested);
        }
        "helix" => {
            let steps = 16usize;
            for strand in 0..2 {
                let s_off = strand as f64 * std::f64::consts::PI;
                for i in 0..steps {
                    let u = i as f64 / steps as f64;
                    let ang = u * TAU * 1.4 + t_sec * 1.9 + s_off;
                    let r = radius * (0.72 + 0.28 * (u * std::f64::consts::PI).sin());
                    let p = [pos[0] + ang.cos() * r, pos[1] + 0.12 + u * 1.8, pos[2] + ang.sin() * r];
                    let col = vfx_palette_color(cmode, (u + t_sec * 0.2 + strand as f64 * 0.5) as f32, theme_accent);
                    push_smooth_orb(quads, max_quads, cam_pos, p, 0.064, [ang * 0.4, ang, 0.0], col, 210.0, 0.72, lighting, WorldDepth::Tested);
                }
            }
        }
        _ => {
            for o in 0..orbs {
                let base_ang = (o as f64 / orbs as f64) * TAU + t_sec * 1.8;
                let col = vfx_palette_color(cmode, (o as f32 / orbs as f32) + (t_sec * 0.2) as f32, theme_accent);
                for s in 0..5 {
                    let ang = base_ang - s as f64 * 0.20;
                    let y = pos[1] + 0.98 + (ang * 1.4).sin() * 0.48;
                    let p = [pos[0] + ang.cos() * radius, y, pos[2] + ang.sin() * radius];
                    let sz = 0.095 - s as f64 * 0.015;
                    let alpha = (230.0 - s as f64 * 42.0).max(40.0);
                    push_smooth_orb(quads, max_quads, cam_pos, p, sz, [ang * 0.4, ang, ang * 0.3], col, alpha, 0.78, lighting, WorldDepth::Tested);
                }
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn render_target_vfx_voxel(
    _lines: &mut Vec<WorldLine>,
    quads: &mut Vec<WorldQuad>,
    cam_pos: [f64; 3],
    pos: [f64; 3],
    bounds: Option<[[f64; 3]; 2]>,
    t_sec: f64,
    theme_accent: u32,
    lighting: WorldLighting,
    state: &DytonState,
    _max_lines: usize,
    max_quads: usize,
) {
    let style = state.get_str("target_esp", "style", "soul");
    let speed = state.get_float("target_esp", "speed", 1.4).clamp(0.4, 3.5);
    let cmode = state.get_str("target_esp", "color_mode", "theme");

    let (cx, cz, min_y, height, radius) = match bounds {
        Some(bb) => {
            let cx = (bb[0][0] + bb[1][0]) * 0.5;
            let cz = (bb[0][2] + bb[1][2]) * 0.5;
            let min_y = bb[0][1].min(bb[1][1]);
            let h = (bb[1][1] - bb[0][1]).abs().max(0.8);
            let r = ((bb[1][0] - bb[0][0]).abs().max((bb[1][2] - bb[0][2]).abs()) * 0.72).max(0.58);
            (cx, cz, min_y, h, r)
        }
        None => (pos[0], pos[2], pos[1], 1.85, 0.68),
    };

    match style {
        "circle" => {
            let phase = (t_sec * speed * 1.6).sin();
            let ring_y = min_y + (phase * 0.5 + 0.5) * height;
            let col = vfx_palette_color(cmode, (t_sec * 0.25) as f32, theme_accent);
            push_smooth_ring(quads, max_quads, [cx, ring_y, cz], radius * 0.88, radius * 1.06, 28, [0.0; 3], with_alpha(col, 220), WorldDepth::ThroughWalls);
            push_smooth_ring(quads, max_quads, [cx, ring_y, cz], radius * 0.72, radius * 0.90, 28, [0.0; 3], with_alpha(col, 72), WorldDepth::ThroughWalls);
        }
        "marker" => {
            let anchor = [cx, min_y + height * 0.5, cz];
            let col = vfx_palette_color(cmode, (t_sec * 0.25) as f32, theme_accent);
            let tilt1 = [0.45, t_sec * speed * 0.9, 0.35];
            let tilt2 = [-0.45, -t_sec * speed * 0.8, -0.35];
            push_smooth_ring(quads, max_quads, anchor, radius * 1.05, radius * 1.18, 28, tilt1, with_alpha(col, 210), WorldDepth::ThroughWalls);
            push_smooth_ring(quads, max_quads, anchor, radius * 0.92, radius * 1.02, 28, tilt2, with_alpha(0xFFFF_FFFF, 165), WorldDepth::ThroughWalls);
        }
        _ => {
            for orb in 0..3 {
                let base_ang = (orb as f64 / 3.0) * TAU + t_sec * speed * 2.1;
                let col = vfx_palette_color(cmode, (orb as f32 * 0.33) + (t_sec * 0.22) as f32, theme_accent);
                for s in 0..5 {
                    let ang = base_ang - s as f64 * 0.20;
                    let y_norm = ((ang * 0.85 + orb as f64 * 2.1).sin() * 0.5 + 0.5).clamp(0.08, 0.92);
                    let p = [
                        cx + ang.cos() * (radius * 1.08),
                        min_y + y_norm * height,
                        cz + ang.sin() * (radius * 1.08),
                    ];
                    let sz = 0.095 - s as f64 * 0.015;
                    let alpha = (235.0 - s as f64 * 42.0).max(45.0);
                    push_smooth_orb(quads, max_quads, cam_pos, p, sz, [ang * 0.5, ang, 0.0], col, alpha, 0.82, lighting, WorldDepth::ThroughWalls);
                }
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn render_jump_ring_voxel(
    lines: &mut Vec<WorldLine>,
    quads: &mut Vec<WorldQuad>,
    jc: &JumpCircle,
    prog: f64,
    t_sec: f64,
    cmode: &str,
    theme_accent: u32,
    _lighting: WorldLighting,
    max_lines: usize,
    max_quads: usize,
) {
    let ease = 1.0 - (1.0 - prog).powi(3);
    let fade = (1.0 - prog).clamp(0.0, 1.0);
    let r = (0.20 + jc.max_radius * ease).max(0.20);
    let col = vfx_palette_color(cmode, (t_sec * 0.25 + prog * 0.4) as f32, theme_accent);
    // 3-Layer Optical Neon Shockwave + Rotating Geometric Rune Star!
    let band = (0.14 * (1.0 - prog * 0.4)).max(0.04);
    push_smooth_ring(quads, max_quads, jc.pos, (r - band * 1.8).max(0.02), r + band * 0.5, 32, [0.0; 3], with_alpha(col, (fade * 88.0) as u32), WorldDepth::Tested);
    push_smooth_ring(quads, max_quads, [jc.pos[0], jc.pos[1] + 0.004, jc.pos[2]], (r - band * 0.45).max(0.02), r, 32, [0.0; 3], with_alpha(col, (fade * 215.0) as u32), WorldDepth::Tested);
    push_smooth_ring(quads, max_quads, [jc.pos[0], jc.pos[1] + 0.008, jc.pos[2]], (r * 0.58 - 0.03).max(0.01), r * 0.58, 24, [0.0; 3], with_alpha(0xFFFF_FFFF, (fade * 125.0) as u32), WorldDepth::Tested);

    // Bright outer neon core + rotating 6-point hexagram rune
    let y_rune = jc.pos[1] + 0.012;
    let spin = t_sec * 1.4 + prog * 2.2;
    for tri in 0..2usize {
        let base_a = spin + (tri as f64) * std::f64::consts::FRAC_PI_3;
        for k in 0..3usize {
            let a0 = base_a + (k as f64) * (std::f64::consts::TAU / 3.0);
            let a1 = base_a + ((k + 1) as f64) * (std::f64::consts::TAU / 3.0);
            let p0 = [jc.pos[0] + r * 0.96 * a0.cos(), y_rune, jc.pos[2] + r * 0.96 * a0.sin()];
            let p1 = [jc.pos[0] + r * 0.96 * a1.cos(), y_rune, jc.pos[2] + r * 0.96 * a1.sin()];
            push_line(lines, max_lines, p0, p1, with_alpha(col, (fade * 170.0) as u32), 2.4, WorldDepth::Tested);
            push_line(lines, max_lines, p0, p1, with_alpha(0xFFFF_FFFF, (fade * 150.0) as u32), 1.1, WorldDepth::Tested);
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn render_footstep_square_voxel(
    _lines: &mut Vec<WorldLine>,
    quads: &mut Vec<WorldQuad>,
    fs: &FootstepRing,
    prog: f64,
    t_sec: f64,
    cmode: &str,
    theme_accent: u32,
    _lighting: WorldLighting,
    _max_lines: usize,
    max_quads: usize,
) {
    let ease = 1.0 - (1.0 - prog).powi(2);
    let fade = (1.0 - prog).clamp(0.0, 1.0);
    let r = 0.08 + fs.max_radius * ease;
    let col = vfx_palette_color(cmode, (t_sec * 0.2 + prog) as f32, theme_accent);
    push_smooth_ring(quads, max_quads, fs.pos, (r - 0.08).max(0.01), r, 22, [0.0; 3], with_alpha(col, (fade * 145.0) as u32), WorldDepth::Tested);
}

#[allow(clippy::too_many_arguments)]
fn render_physics_particle_voxel(
    lines: &mut Vec<WorldLine>,
    quads: &mut Vec<WorldQuad>,
    cam_pos: [f64; 3],
    hp: &PhysicsParticle,
    prog: f64,
    t_sec: f64,
    cmode: &str,
    theme_accent: u32,
    lighting: WorldLighting,
    max_lines: usize,
    max_quads: usize,
) {
    let fade = (1.0 - prog).clamp(0.0, 1.0);
    let col = if hp.is_dust {
        0xFFE4_EBF4
    } else {
        match cmode {
            "blood" => 0xFFD8_2E42,
            "gold" => 0xFFFF_CE58,
            _ => vfx_palette_color(cmode, hp.hue_offset + (t_sec * 0.2) as f32, theme_accent),
        }
    };
    // Velocity-stretched glowing spark motion trail (gives real energy bloom to HitParticles!)
    if !hp.is_dust {
        let tail = [
            hp.pos[0] - hp.vel[0] * 1.6,
            hp.pos[1] - hp.vel[1] * 1.6,
            hp.pos[2] - hp.vel[2] * 1.6,
        ];
        push_line(lines, max_lines, tail, hp.pos, with_alpha(col, (fade * 195.0) as u32), 2.8, WorldDepth::Tested);
        push_line(lines, max_lines, tail, hp.pos, with_alpha(0xFFFF_FFFF, (fade * 175.0) as u32), 1.1, WorldDepth::Tested);
    }
    let s = hp.size * (0.45 + 0.55 * fade);
    let alpha = if hp.is_dust { fade * 135.0 } else { fade * 225.0 };
    let em = if hp.is_dust { 0.15 } else { 0.72 };
    push_smooth_orb(quads, max_quads, cam_pos, hp.pos, s, hp.rot, col, alpha, em, lighting, WorldDepth::Tested);
}

#[allow(clippy::too_many_arguments)]
fn render_kill_effect_voxel(
    _lines: &mut Vec<WorldLine>,
    quads: &mut Vec<WorldQuad>,
    cam_pos: [f64; 3],
    ke: &KillEffectInstance,
    prog: f64,
    t_sec: f64,
    style: &str,
    cmode: &str,
    theme_accent: u32,
    lighting: WorldLighting,
    _max_lines: usize,
    max_quads: usize,
) {
    let fade = (1.0 - prog).clamp(0.0, 1.0);
    let col = vfx_palette_color(cmode, (t_sec * 0.25 + prog) as f32, theme_accent);

    match style {
        "soul_burst" => {
            for k in 0..10 {
                let ang = (k as f64 / 10.0) * TAU + prog * 3.6;
                let rad = 0.2 + prog * 1.7;
                let y = ke.pos[1] + 0.25 + prog * 3.5 + (k as f64 % 3.0) * 0.35;
                let sp = [ke.pos[0] + ang.cos() * rad, y, ke.pos[2] + ang.sin() * rad];
                let sc = vfx_palette_color(cmode, (k as f32 / 10.0) + prog as f32, theme_accent);
                push_smooth_orb(quads, max_quads, cam_pos, sp, 0.11 * fade + 0.04, [ang, ang * 0.6, 0.0], sc, fade * 230.0, 0.85, lighting, WorldDepth::Tested);
            }
        }
        "shockwave" => {
            let r = 0.35 + prog * 3.4;
            push_smooth_ring(quads, max_quads, [ke.pos[0], ke.pos[1] + 0.04, ke.pos[2]], (r - 0.32).max(0.02), r, 32, [0.0; 3], with_alpha(col, (fade * 220.0) as u32), WorldDepth::Tested);
            push_smooth_ring(quads, max_quads, [ke.pos[0], ke.pos[1] + 0.05, ke.pos[2]], (r * 0.65 - 0.18).max(0.02), r * 0.65, 28, [0.0; 3], with_alpha(0xFFFF_FFFF, (fade * 160.0) as u32), WorldDepth::Tested);
        }
        _ => {
            // Realistic High-Voltage Forked Plasma Lightning Bolt + Smooth Ground Blast Wave!
            let flash_mul = if prog < 0.18 { 1.35 } else { 0.88 };
            let bolt_col = if prog < 0.18 { 0xFFFA_FEFF } else { col };
            let segs = 12usize;
            let mut h = ke.seed.wrapping_mul(1664525).wrapping_add(1013904223);
            let mut prev = [ke.pos[0], ke.pos[1], ke.pos[2]];
            for i in 0..segs {
                let u = (i + 1) as f64 / segs as f64;
                h = h.wrapping_mul(1664525).wrapping_add(1013904223);
                let jx = if i == 0 { 0.0 } else { (((h >> 16) as f64 / 65535.0) - 0.5) * 1.15 };
                h = h.wrapping_mul(1664525).wrapping_add(1013904223);
                let jz = if i == 0 { 0.0 } else { (((h >> 16) as f64 / 65535.0) - 0.5) * 1.15 };
                let p = [ke.pos[0] + jx, ke.pos[1] + u * 13.5, ke.pos[2] + jz];
                let w = 0.16 * (1.0 - prog * 0.45);
                push_smooth_plasma_bolt(quads, max_quads, cam_pos, prev, p, w, bolt_col, (fade * flash_mul).min(1.0), WorldDepth::Tested);
                if i % 3 == 1 && i < segs - 1 {
                    let b_end = [p[0] + jx * 1.35, p[1] - 1.1, p[2] + jz * 1.35];
                    push_smooth_plasma_bolt(quads, max_quads, cam_pos, p, b_end, w * 0.55, col, fade * 0.72, WorldDepth::Tested);
                }
                prev = p;
            }
            let r = 0.25 + prog * 2.6;
            push_smooth_ring(quads, max_quads, [ke.pos[0], ke.pos[1] + 0.03, ke.pos[2]], (r - 0.24).max(0.02), r, 28, [0.0; 3], with_alpha(col, (fade * 195.0) as u32), WorldDepth::Tested);
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn render_ribbon_trail_pale(
    lines: &mut Vec<WorldLine>,
    quads: &mut Vec<WorldQuad>,
    points: &VecDeque<([f64; 3], u64)>,
    height: f64,
    t_sec: f64,
    cmode: &str,
    theme_accent: u32,
    max_lines: usize,
    max_quads: usize,
) {
    let n = points.len();
    for i in 0..n - 1 {
        let (p0, _) = points[i];
        let (p1, _) = points[i + 1];
        let u = (i + 1) as f64 / n as f64;
        let col = vfx_palette_color(cmode, (u + t_sec * 0.2) as f32, theme_accent);
        let q_alpha = (u * u * 40.0) as u32;
        let l_alpha = (u * 80.0) as u32;

        let b0 = [p0[0], p0[1] + 0.06, p0[2]];
        let b1 = [p1[0], p1[1] + 0.06, p1[2]];
        let t0 = [p0[0], p0[1] + 0.06 + height, p0[2]];
        let t1 = [p1[0], p1[1] + 0.06 + height, p1[2]];

        push_quad(quads, max_quads, [b0, b1, t1, t0], with_alpha(col, q_alpha), WorldDepth::Tested);
        push_quad(quads, max_quads, [t0, t1, b1, b0], with_alpha(col, q_alpha), WorldDepth::Tested);
        push_line(lines, max_lines, t0, t1, with_alpha(col, l_alpha), 1.35, WorldDepth::Tested);
        push_line(lines, max_lines, b0, b1, with_alpha(col, l_alpha), 1.35, WorldDepth::Tested);
    }
}

#[allow(clippy::too_many_arguments)]
fn render_world_particles_voxel(
    quads: &mut Vec<WorldQuad>,
    particles: &[AmbientParticle],
    cam_pos: [f64; 3],
    t_sec: f64,
    ptype: &str,
    lighting: WorldLighting,
    max_quads: usize,
) {
    for p in particles {
        let dx = p.pos[0] - cam_pos[0];
        let dy = p.pos[1] - cam_pos[1];
        let dz = p.pos[2] - cam_pos[2];
        let dist_sq = dx * dx + dy * dy + dz * dz;
        if dist_sq < 0.8 || dist_sq > 256.0 {
            continue;
        }
        let dist_fade = (1.0 - (dist_sq.sqrt() / 16.0)).clamp(0.0, 1.0);
        let twinkle = ((t_sec * 2.4 + p.phase).sin() * 0.3 + 0.7).clamp(0.25, 1.0);
        let (base_rgb, em) = match ptype {
            "snow" => (0xFFF0_F7FF, 0.25),
            "sakura" => (0xFFF8_BED8, 0.18),
            "ember" => (0xFFFF_8C42, 0.90),
            "matrix" => (0xFF56_F4A4, 0.85),
            _ => (0xFFE8_FA94, 0.88),
        };
        let alpha = dist_fade * twinkle * 210.0;
        push_smooth_orb(quads, max_quads, cam_pos, p.pos, p.size * 1.1, p.tumble, base_rgb, alpha, em, lighting, WorldDepth::Tested);
    }
}

// ============================================================================
// Realistic Smooth 3D PBR Mesh Renderer (Blinn-Phong Specular + Fresnel Rim)
// ============================================================================

#[inline]
fn rotate_euler_yxz(v: [f64; 3], rot: [f64; 3]) -> [f64; 3] {
    // Apply Z (roll), then X (pitch), then Y (Minecraft yaw: +Z -> (-sin(y), 0, cos(y)))
    let (sx, cx) = rot[0].sin_cos();
    let (sy, cy) = rot[1].sin_cos();
    let (sz, cz) = rot[2].sin_cos();

    let x1 = v[0] * cz - v[1] * sz;
    let y1 = v[0] * sz + v[1] * cz;
    let z1 = v[2];

    let x2 = x1;
    let y2 = y1 * cx - z1 * sx;
    let z2 = y1 * sx + z1 * cx;

    [x2 * cy - z2 * sy, y2, x2 * sy + z2 * cy]
}

/// Squared distance from `cam_pos` to a quad's centroid (used for painter's back-to-front sorting).
#[inline]
fn quad_dist_sq(q: &WorldQuad, cam_pos: [f64; 3]) -> f64 {
    let cx = (q.corners[0][0] + q.corners[1][0] + q.corners[2][0] + q.corners[3][0]) * 0.25 - cam_pos[0];
    let cy = (q.corners[0][1] + q.corners[1][1] + q.corners[2][1] + q.corners[3][1]) * 0.25 - cam_pos[1];
    let cz = (q.corners[0][2] + q.corners[1][2] + q.corners[2][2] + q.corners[3][2]) * 0.25 - cam_pos[2];
    cx * cx + cy * cy + cz * cz
}

/// Real-time Blinn-Phong PBR + Fresnel Rim + Hemisphere Sky/Ground + Baked AO surface shader!
#[inline]
fn shade_pbr_quad(
    mat: PbrMaterial,
    wn: [f64; 3],
    view_dir: [f64; 3],
    ao: f32,
    lighting: WorldLighting,
) -> u32 {
    if mat.emissive >= 0.95 {
        return mat.albedo;
    }

    let env_albedo = if lighting.tint_mix > 0.01 {
        lerp_rgb(mat.albedo, lighting.env_tint, lighting.tint_mix * 0.65)
    } else {
        mat.albedo
    };

    let ndotl = (wn[0] * lighting.light_dir[0]
        + wn[1] * lighting.light_dir[1]
        + wn[2] * lighting.light_dir[2])
        .max(0.0) as f32;
    let ndotv = (wn[0] * view_dir[0] + wn[1] * view_dir[1] + wn[2] * view_dir[2]).clamp(0.0, 1.0) as f32;

    // Blinn-Phong half-vector specular highlight (gleams dynamically on gold, gems, eyes, visor glass!)
    let hx = lighting.light_dir[0] + view_dir[0];
    let hy = lighting.light_dir[1] + view_dir[1];
    let hz = lighting.light_dir[2] + view_dir[2];
    let hlen = (hx * hx + hy * hy + hz * hz).sqrt().max(1e-6);
    let ndoth = ((wn[0] * hx + wn[1] * hy + wn[2] * hz) / hlen).max(0.0) as f32;
    let smoothness = (1.0 - mat.roughness).clamp(0.06, 0.96);
    let shininess = smoothness * smoothness * 88.0 + 4.0;
    let spec = ndoth.powf(shininess) * smoothness * (0.32 + mat.metallic * 0.72) * (0.45 + 0.55 * ndotl);

    // Fresnel grazing atmospheric sky rim sheen (gives silky organic 3D edge depth!)
    let fresnel = (1.0 - ndotv).powi(3) * (0.14 + smoothness * 0.22);

    // Hemisphere ambient: soft sky illumination from above, warm ground bounce from below
    let sky_t = (wn[1] * 0.5 + 0.5).clamp(0.0, 1.0) as f32;
    let hemi = 0.74 * (1.0 - sky_t) + 1.08 * sky_t;
    let diffuse_scale = (ao * hemi * (lighting.ambient * (0.82 - mat.metallic * 0.22) + lighting.diffuse * 1.18 * ndotl))
        .clamp(0.36, 1.12);

    let ar = ((env_albedo >> 16) & 0xFF) as f32;
    let ag = ((env_albedo >> 8) & 0xFF) as f32;
    let ab = (env_albedo & 0xFF) as f32;

    // Metals tint specular reflection toward albedo; dielectrics reflect warm sunlight white
    let sr = 255.0 * (1.0 - mat.metallic) + ar * mat.metallic;
    let sg = 248.0 * (1.0 - mat.metallic) + ag * mat.metallic;
    let sb = 236.0 * (1.0 - mat.metallic) + ab * mat.metallic;

    // Sky rim tint (cool sky blue by day, warm gold at sunset, cool mist at night)
    let rim_col = if lighting.tint_mix > 0.12 { lighting.env_tint } else { 0xFFC8_E2FF };
    let rr = ((rim_col >> 16) & 0xFF) as f32;
    let rg = ((rim_col >> 8) & 0xFF) as f32;
    let rb = (rim_col & 0xFF) as f32;

    let lit_r = ar * diffuse_scale + sr * spec + rr * fresnel;
    let lit_g = ag * diffuse_scale + sg * spec + rg * fresnel;
    let lit_b = ab * diffuse_scale + sb * spec + rb * fresnel;

    // Blend in emissive self-glow for gems, lantern cores, ember tips, HUD arcs
    let em = mat.emissive.clamp(0.0, 1.0);
    let er = ((mat.albedo >> 16) & 0xFF) as f32;
    let eg = ((mat.albedo >> 8) & 0xFF) as f32;
    let eb = (mat.albedo & 0xFF) as f32;
    let fr = (lit_r * (1.0 - em) + er * em).clamp(0.0, 255.0) as u32;
    let fg = (lit_g * (1.0 - em) + eg * em).clamp(0.0, 255.0) as u32;
    let fb = (lit_b * (1.0 - em) + eb * em).clamp(0.0, 255.0) as u32;

    0xFF00_0000 | (fr << 16) | (fg << 8) | fb
}

/// Renders a Blender-sculpted smooth 3D `MeshQuad` array with real PBR specular/Fresnel lighting,
/// baked Blender AO, exact mirrored CCW winding, and camera back-face culling.
#[allow(clippy::too_many_arguments)]
fn push_smooth_mesh(
    quads: &mut Vec<WorldQuad>,
    max_quads: usize,
    cam_pos: [f64; 3],
    mesh: &[MeshQuad],
    anchor: [f64; 3],
    local_offset: [f64; 3],
    scale: [f64; 3],
    rot: [f64; 3],
    mirror_x: bool,
    kind: ModelKind,
    cmode: &str,
    t_sec: f64,
    theme_accent: u32,
    lighting: WorldLighting,
    depth: WorldDepth,
    cull_backfaces: bool,
) {
    let total = mesh.len().max(1) as f32;
    for (idx, mq) in mesh.iter().enumerate() {
        let phase = (idx as f32 / total) + (t_sec * 0.12) as f32;
        let pbr = resolve_pbr_material(kind, mq.mat, cmode, phase, theme_accent);
        let fill_a = pbr.alpha.clamp(0.0, 255.0) as u32;
        if fill_a == 0 {
            continue;
        }

        let mut world = [[0.0_f64; 3]; 4];
        for (i, v) in mq.v.iter().enumerate() {
            let lx = (v[0] as f64 + local_offset[0]) * scale[0] * if mirror_x { -1.0 } else { 1.0 };
            let ly = (v[1] as f64 + local_offset[1]) * scale[1];
            let lz = (v[2] as f64 + local_offset[2]) * scale[2];
            let r = rotate_euler_yxz([lx, ly, lz], rot);
            world[i] = [anchor[0] + r[0], anchor[1] + r[1], anchor[2] + r[2]];
        }
        // Mirroring X flips winding order, so reverse to preserve outward CCW normal!
        if mirror_x {
            world.swap(1, 3);
        }

        let ln = [
            mq.n[0] as f64 * if mirror_x { -1.0 } else { 1.0 },
            mq.n[1] as f64,
            mq.n[2] as f64,
        ];
        let wn_raw = rotate_euler_yxz(ln, rot);
        let wn_len = (wn_raw[0] * wn_raw[0] + wn_raw[1] * wn_raw[1] + wn_raw[2] * wn_raw[2]).sqrt().max(1e-6);
        let wn = [wn_raw[0] / wn_len, wn_raw[1] / wn_len, wn_raw[2] / wn_len];

        let fc = [
            (world[0][0] + world[1][0] + world[2][0] + world[3][0]) * 0.25,
            (world[0][1] + world[1][1] + world[2][1] + world[3][1]) * 0.25,
            (world[0][2] + world[1][2] + world[2][2] + world[3][2]) * 0.25,
        ];
        let vx = cam_pos[0] - fc[0];
        let vy = cam_pos[1] - fc[1];
        let vz = cam_pos[2] - fc[2];
        let vlen = (vx * vx + vy * vy + vz * vz).sqrt().max(1e-6);
        let view_dir = [vx / vlen, vy / vlen, vz / vlen];

        let facing = wn[0] * view_dir[0] + wn[1] * view_dir[1] + wn[2] * view_dir[2];
        if cull_backfaces && mq.mat != 6 && facing <= -0.025 {
            continue;
        }
        let eff_n = if facing < 0.0 { [-wn[0], -wn[1], -wn[2]] } else { wn };
        let shaded = shade_pbr_quad(pbr, eff_n, view_dir, mq.ao, lighting);
        push_quad(quads, max_quads, world, with_alpha(shaded, fill_a), depth);
    }
}

/// Pushes a smooth circular 3D double-sided ring (`segs` curved quads, ZERO square blocks!).
#[allow(clippy::too_many_arguments)]
fn push_smooth_ring(
    quads: &mut Vec<WorldQuad>,
    max_quads: usize,
    center: [f64; 3],
    r_in: f64,
    r_out: f64,
    segs: usize,
    rot: [f64; 3],
    argb: u32,
    depth: WorldDepth,
) {
    if (argb >> 24) == 0 || r_out <= r_in || segs < 6 {
        return;
    }
    let has_rot = rot[0].abs() > 1e-5 || rot[1].abs() > 1e-5 || rot[2].abs() > 1e-5;
    for i in 0..segs {
        let a0 = (i as f64 / segs as f64) * TAU;
        let a1 = ((i + 1) as f64 / segs as f64) * TAU;
        let (s0, c0) = a0.sin_cos();
        let (s1, c1) = a1.sin_cos();
        let mut pts = [
            [r_in * c0, 0.0, r_in * s0],
            [r_out * c0, 0.0, r_out * s0],
            [r_out * c1, 0.0, r_out * s1],
            [r_in * c1, 0.0, r_in * s1],
        ];
        for p in &mut pts {
            if has_rot {
                *p = rotate_euler_yxz(*p, rot);
            }
            p[0] += center[0];
            p[1] += center[1];
            p[2] += center[2];
        }
        push_quad(quads, max_quads, pts, argb, depth);
        push_quad(quads, max_quads, [pts[0], pts[3], pts[2], pts[1]], argb, depth);
    }
}

/// Pushes a smooth faceted geodesic/octahedral luminous orb shaded with PBR specular & Fresnel!
#[allow(clippy::too_many_arguments)]
fn push_smooth_orb(
    quads: &mut Vec<WorldQuad>,
    max_quads: usize,
    cam_pos: [f64; 3],
    center: [f64; 3],
    radius: f64,
    rot: [f64; 3],
    rgb: u32,
    alpha: f64,
    emissive: f32,
    lighting: WorldLighting,
    depth: WorldDepth,
) {
    let a = alpha.clamp(0.0, 255.0) as u32;
    if a == 0 || radius <= 0.002 {
        return;
    }
    let mat = PbrMaterial::new(rgb, alpha, 0.16, 0.15, emissive);
    // 6-segment x 3-ring smooth rounded geodesic jewel sphere (18 tiny curved quads, zero square block look!)
    let segs = 6usize;
    let phis = [-1.42_f64, -0.48, 0.48, 1.42];
    for j in 0..3 {
        let p0 = phis[j];
        let p1 = phis[j + 1];
        let pm = (p0 + p1) * 0.5;
        let (y0, r0) = (p0.sin() * radius, p0.cos() * radius);
        let (y1, r1) = (p1.sin() * radius, p1.cos() * radius);
        for i in 0..segs {
            let a0 = (i as f64 / segs as f64) * TAU;
            let a1 = ((i + 1) as f64 / segs as f64) * TAU;
            let am = (a0 + a1) * 0.5;
            let local = [
                [r0 * a0.cos(), y0, r0 * a0.sin()],
                [r0 * a1.cos(), y0, r0 * a1.sin()],
                [r1 * a1.cos(), y1, r1 * a1.sin()],
                [r1 * a0.cos(), y1, r1 * a0.sin()],
            ];
            let mut world = [[0.0_f64; 3]; 4];
            for k in 0..4 {
                let r = rotate_euler_yxz(local[k], rot);
                world[k] = [center[0] + r[0], center[1] + r[1], center[2] + r[2]];
            }
            let ln = [pm.cos() * am.cos(), pm.sin(), pm.cos() * am.sin()];
            let wn = rotate_euler_yxz(ln, rot);
            let vx = cam_pos[0] - center[0];
            let vy = cam_pos[1] - center[1];
            let vz = cam_pos[2] - center[2];
            let vlen = (vx * vx + vy * vy + vz * vz).sqrt().max(1e-6);
            let vd = [vx / vlen, vy / vlen, vz / vlen];
            if wn[0] * vd[0] + wn[1] * vd[1] + wn[2] * vd[2] <= -0.05 {
                continue;
            }
            let shaded = shade_pbr_quad(mat, wn, vd, 0.96, lighting);
            push_quad(quads, max_quads, [world[0], world[3], world[2], world[1]], with_alpha(shaded, a), depth);
        }
    }
}

/// Pushes a camera-facing multi-layer glowing plasma lightning/beam segment (outer bloom + hot core!).
#[allow(clippy::too_many_arguments)]
fn push_smooth_plasma_bolt(
    quads: &mut Vec<WorldQuad>,
    max_quads: usize,
    cam_pos: [f64; 3],
    from: [f64; 3],
    to: [f64; 3],
    width: f64,
    rgb: u32,
    fade: f64,
    depth: WorldDepth,
) {
    let fade = fade.clamp(0.0, 1.0);
    if fade <= 0.02 {
        return;
    }
    let tx = to[0] - from[0];
    let ty = to[1] - from[1];
    let tz = to[2] - from[2];
    let mx = (from[0] + to[0]) * 0.5;
    let my = (from[1] + to[1]) * 0.5;
    let mz = (from[2] + to[2]) * 0.5;
    let vx = cam_pos[0] - mx;
    let vy = cam_pos[1] - my;
    let vz = cam_pos[2] - mz;
    // Perpendicular billboard ribbon axis
    let sx = ty * vz - tz * vy;
    let sy = tz * vx - tx * vz;
    let sz = tx * vy - ty * vx;
    let slen = (sx * sx + sy * sy + sz * sz).sqrt().max(1e-6);
    let ux = sx / slen;
    let uy = sy / slen;
    let uz = sz / slen;

    for &(w_mul, col, a_mul) in &[
        (2.4, rgb, 78.0),
        (1.0, rgb, 175.0),
        (0.42, 0xFFF4_FEFF, 255.0),
    ] {
        let hw = width * w_mul;
        let p0 = [from[0] - ux * hw, from[1] - uy * hw, from[2] - uz * hw];
        let p1 = [to[0] - ux * hw, to[1] - uy * hw, to[2] - uz * hw];
        let p2 = [to[0] + ux * hw, to[1] + uy * hw, to[2] + uz * hw];
        let p3 = [from[0] + ux * hw, from[1] + uy * hw, from[2] + uz * hw];
        let argb = with_alpha(col, (fade * a_mul) as u32);
        push_quad(quads, max_quads, [p0, p1, p2, p3], argb, depth);
        push_quad(quads, max_quads, [p0, p3, p2, p1], argb, depth);
    }
}

fn resolve_vfx_target(
    host: &dyn ClientHost,
    state: &DytonState,
    now: u64,
) -> Option<(EntityRef, Option<[[f64; 3]; 2]>, [f64; 3])> {
    let self_id = host.local_player().map(|lp| lp.entity().id()).unwrap_or(0);
    if let Some(ref snap) = state.last_target {
        if now.saturating_sub(snap.updated_ms) <= 3500 && snap.entity_id != self_id {
            if let Some(ent) = host.entity(snap.entity_id) {
                if let Some(pos) = ent.position(host) {
                    return Some((ent, ent.bounding_box(host), pos));
                }
            }
        }
    }
    if let Some(CrosshairTarget::Entity { entity, .. }) = host.crosshair_target() {
        if entity.id() != self_id {
            if let Some(pos) = entity.position(host) {
                return Some((entity, entity.bounding_box(host), pos));
            }
        }
    }
    None
}

#[inline]
fn with_alpha(argb: u32, alpha: u32) -> u32 {
    ((alpha.min(255)) << 24) | (argb & 0x00FF_FFFF)
}

/// Desaturates and softens any color toward muted natural pastel.
#[inline]
fn pale_tint(argb: u32) -> u32 {
    let r = ((argb >> 16) & 0xFF) as f32;
    let g = ((argb >> 8) & 0xFF) as f32;
    let b = (argb & 0xFF) as f32;
    let pr = (r * 0.50 + 214.0 * 0.50).clamp(0.0, 255.0) as u32;
    let pg = (g * 0.50 + 220.0 * 0.50).clamp(0.0, 255.0) as u32;
    let pb = (b * 0.50 + 228.0 * 0.50).clamp(0.0, 255.0) as u32;
    0xFF00_0000 | (pr << 16) | (pg << 8) | pb
}

#[inline]
fn push_line(
    out: &mut Vec<WorldLine>,
    budget: usize,
    from: [f64; 3],
    to: [f64; 3],
    color: u32,
    width: f32,
    depth: WorldDepth,
) {
    if out.len() >= budget || (color >> 24) == 0 {
        return;
    }
    if from.iter().all(|v| v.is_finite()) && to.iter().all(|v| v.is_finite()) && width.is_finite() {
        out.push(WorldLine::new(from, to, color, width.clamp(1.0, 5.0), depth));
    }
}

#[inline]
fn push_quad(
    out: &mut Vec<WorldQuad>,
    budget: usize,
    corners: [[f64; 3]; 4],
    color: u32,
    depth: WorldDepth,
) {
    if out.len() >= budget || (color >> 24) == 0 {
        return;
    }
    if corners.iter().all(|p| p.iter().all(|v| v.is_finite())) {
        out.push(WorldQuad::new(corners, color, depth));
    }
}

/// Computes soft, pale/muted pastel ARGB colors matching the Blender translucent voxel aesthetic.
pub fn vfx_palette_color(mode: &str, phase: f32, theme_accent: u32) -> u32 {
    let p = phase.rem_euclid(1.0);
    let raw = match mode {
        "rainbow" => hsv_to_argb(p * 360.0, 0.42, 0.92),
        "astolfo" => {
            let w = (p * std::f32::consts::TAU).sin() * 0.5 + 0.5;
            lerp_rgb(0xFFEA_A8D2, 0xFFA4_E4EE, w)
        }
        "sunset" => {
            let w = (p * std::f32::consts::TAU).sin() * 0.5 + 0.5;
            lerp_rgb(0xFFEB_AF9E, 0xFFC8_A8EB, w)
        }
        "cyber" => {
            let w = (p * std::f32::consts::TAU).sin() * 0.5 + 0.5;
            lerp_rgb(0xFF9E_E6DC, 0xFFBC_B2EB, w)
        }
        "crimson" => {
            let w = (p * std::f32::consts::TAU).sin() * 0.5 + 0.5;
            lerp_rgb(0xFFE6_9EA8, 0xFFEB_C4A8, w)
        }
        "gold" => {
            let w = (p * std::f32::consts::TAU).sin() * 0.5 + 0.5;
            lerp_rgb(0xFFEC_E2B4, 0xFFF5_F2DC, w)
        }
        _ => {
            let w = (p * std::f32::consts::TAU).sin() * 0.25 + 0.25;
            lerp_rgb(pale_tint(theme_accent), 0xFFE6_ECF4, w)
        }
    };
    pale_tint(raw)
}

fn lerp_rgb(a: u32, b: u32, t: f32) -> u32 {
    let t = t.clamp(0.0, 1.0);
    let r = (((a >> 16) & 0xFF) as f32 * (1.0 - t) + ((b >> 16) & 0xFF) as f32 * t) as u32;
    let g = (((a >> 8) & 0xFF) as f32 * (1.0 - t) + ((b >> 8) & 0xFF) as f32 * t) as u32;
    let bl = ((a & 0xFF) as f32 * (1.0 - t) + (b & 0xFF) as f32 * t) as u32;
    0xFF00_0000 | (r << 16) | (g << 8) | bl
}

fn hsv_to_argb(h_deg: f32, s: f32, v: f32) -> u32 {
    let h = h_deg.rem_euclid(360.0) / 60.0;
    let c = v * s;
    let x = c * (1.0 - ((h % 2.0) - 1.0).abs());
    let m = v - c;
    let (r, g, b) = match h as i32 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    let ri = ((r + m) * 255.0).clamp(0.0, 255.0) as u32;
    let gi = ((g + m) * 255.0).clamp(0.0, 255.0) as u32;
    let bi = ((b + m) * 255.0).clamp(0.0, 255.0) as u32;
    0xFF00_0000 | (ri << 16) | (gi << 8) | bi
}

#[cfg(test)]
mod tests {
    use super::*;
    use mod_api::{DrawError, WorldDrawContext, WorldDrawUsage, WorldRenderView};

    struct MockWorldDraw {
        lines: usize,
        quads: usize,
    }
    impl WorldDrawContext for MockWorldDraw {
        fn lines(&mut self, batch: &[WorldLine]) -> Result<(), DrawError> {
            self.lines += batch.len();
            Ok(())
        }
        fn quads(&mut self, batch: &[WorldQuad]) -> Result<(), DrawError> {
            self.quads += batch.len();
            Ok(())
        }
        fn usage(&self) -> WorldDrawUsage {
            WorldDrawUsage {
                lines: 0,
                line_capacity: 65536,
                quads: 0,
                quad_capacity: 16384,
                instances_used: 0,
                instances_capacity: 4096,
            }
        }
    }

    struct MockClient;
    impl mod_api::Host for MockClient {}
    impl ClientHost for MockClient {
        fn millis(&self) -> u64 {
            2500
        }
        fn playing(&self) -> bool {
            true
        }
        fn camera_type(&self) -> CameraType {
            CameraType::ThirdPersonBack
        }
    }

    #[test]
    fn test_wings_stay_behind_player_across_all_yaw_directions() {
        let st = DytonState::new();
        let pos = [0.0, 64.0, 0.0];
        let lighting = compute_world_lighting(6000);

        for yaw_deg in [0.0_f32, 90.0, 180.0, -90.0, 45.0, -135.0] {
            let mut lines = Vec::new();
            let mut quads = Vec::new();
            let cam_pos = [0.0, 66.0, -4.0];
            render_player_wings_voxel(
                &mut lines,
                &mut quads,
                cam_pos,
                pos,
                yaw_deg,
                0.0,
                0.0,
                0.0,
                0.0,
                false,
                0xFF00_F5D4,
                lighting,
                &st,
                4000,
                2000,
            );
            assert!(!quads.is_empty());
            assert!(lines.is_empty(), "Solid realistic wings should not emit wireframe lines");

            let yr = (yaw_deg as f64).to_radians();
            let fwd = [-yr.sin(), yr.cos()];
            let mut avg_x = 0.0;
            let mut avg_z = 0.0;
            let mut n = 0.0;
            for q in &quads {
                for c in q.corners {
                    avg_x += c[0];
                    avg_z += c[2];
                    n += 1.0;
                }
            }
            avg_x /= n;
            avg_z /= n;
            let dot_fwd = avg_x * fwd[0] + avg_z * fwd[1];
            assert!(
                dot_fwd < -0.15,
                "Wings must stay strictly behind player at yaw={yaw_deg}: dot_fwd={dot_fwd:.3}"
            );
        }

        assert_eq!(live_player_facing_yaw(CameraType::ThirdPersonBack, 90.0, Some(0.0)), 90.0);
        assert_eq!(live_player_facing_yaw(CameraType::ThirdPersonFront, 90.0, Some(0.0)), 270.0);
    }

    #[test]
    fn test_realistic_lighting_body_yaw_and_particle_floor_bounce() {
        // 1. Time-of-day sunlight & golden-hour/night lighting
        let noon = compute_world_lighting(6000);
        let sunset = compute_world_lighting(12000);
        let midnight = compute_world_lighting(18000);
        assert!(noon.light_dir[1] > 0.9, "Noon sun must be overhead");
        assert!(sunset.tint_mix > 0.25, "Sunset must apply warm golden-hour tint");
        assert!(midnight.ambient < noon.ambient, "Midnight ambient must be darker than noon");

        // 2. Smooth body_yaw clamping within ±42 degrees of head_yaw
        let body = step_realistic_body_yaw(Some(0.0), 120.0, [0.0; 3], 0.05);
        assert!(
            angle_diff(body, 120.0).abs() <= 42.1,
            "Torso body_yaw must stay clamped within realistic neck twist"
        );

        // 3. Particle floor bounce physics (solid floor at y < 64)
        let mut p = PhysicsParticle {
            pos: [0.5, 64.05, 0.5],
            vel: [1.0, -3.0, 0.0],
            rot: [0.0; 3],
            ang_vel: [4.0, 0.0, 0.0],
            born_ms: 0,
            life_ms: 1000,
            size: 0.05,
            hue_offset: 0.0,
            gravity_scale: 1.0,
            is_dust: false,
        };
        step_particle_physics(&mut p, 0.05, |bp| bp[1] < 64);
        assert!(p.vel[1] > 0.5, "Particle hitting solid floor must bounce upward (vy={})", p.vel[1]);
        assert!(p.vel[0] < 1.0, "Floor friction must slow horizontal slide");
    }

    #[test]
    fn test_vfx_geometry_builders_and_corz_pack_emit_clean_voxels() {
        let mut st = DytonState::new();
        for id in [
            "china_hat",
            "halo_ring",
            "player_wings",
            "orbit_aura",
            "target_esp",
            "jump_circles",
            "kill_effects",
            "custom_sky",
            "head_cosmetic",
        ] {
            st.set_enabled(id, true, 100);
        }

        let lighting = compute_world_lighting(11800); // golden hour!
        let mut lines = Vec::new();
        let mut quads = Vec::new();
        let eye = [0.0, 65.62, 0.0];
        let cam_pos = [0.0, 66.2, -3.5];
        let pos = [0.0, 64.0, 0.0];

        render_china_hat_voxel(&mut lines, &mut quads, cam_pos, eye, 0.0, -25.0, 1.5, 0xFF00_F5D4, lighting, &st, 5000, 3000);
        assert!(lines.is_empty(), "Smooth curved bamboo China Hat must have zero wireframe lines");
        assert!(!quads.is_empty() && quads.len() < CHINA_HAT_MESH.len() + 90, "Back-face culling + 3-layer bloom rim must stay within budget");
        assert!(quads.iter().any(|q| (q.color >> 24) >= 230), "Solid realistic China Hat must emit opaque PBR shaded quads");

        // Verify PBR specular gleam: glossy gold facing halfway between sun and camera must be brighter than matte shadow!
        let noon = compute_world_lighting(6000);
        let gold = PbrMaterial::new(0xFFE8_BC3C, 250.0, 0.18, 0.90, 0.0);
        let lit_top = shade_pbr_quad(gold, [0.0, 1.0, 0.0], [0.0, 0.98, 0.2], 1.0, noon);
        let dark_bot = shade_pbr_quad(gold, [0.0, -1.0, 0.0], [0.0, -0.98, 0.2], 1.0, noon);
        assert!(((lit_top >> 16) & 0xFF) > ((dark_bot >> 16) & 0xFF) + 40, "PBR specular & directional shading must produce real contrast");

        // Verify Amber Caustics 3D sky dome renders cleanly even without a shaderpack
        let mut sky_quads = Vec::new();
        render_custom_sky_voxel(&mut lines, &mut sky_quads, eye, 256.0, 1.5, 0xFF00_F5D4, lighting, &st, 5000, 4500);
        assert!(!sky_quads.is_empty(), "amber_caustics must emit smooth 3D golden caustic dome quads");

        for style_name in ["saturn", "black_hole", "blood_eclipse", "solar_system"] {
            if let Some(m) = st.get_module_mut("custom_sky") {
                if let Some(s) = m.settings.iter_mut().find(|s| s.key == "style") {
                    s.value.set_enum(style_name);
                }
            }
            let mut cosmic_quads = Vec::new();
            render_custom_sky_voxel(&mut lines, &mut cosmic_quads, eye, 256.0, 1.5, 0xFF00_F5D4, lighting, &st, 5000, 4500);
            assert!(cosmic_quads.is_empty(), "{style_name} must delegate cleanly to GPU WGSL sky shader");
        }

        render_head_cosmetic_voxel(&mut lines, &mut quads, cam_pos, eye, 90.0, 20.0, 1.5, 0xFF00_F5D4, lighting, &st, 5000, 4000);
        render_halo_voxel(&mut lines, &mut quads, cam_pos, eye, 0.0, 1.5, 0xFFFF_D95A, lighting, &st, 5000, 4000);
        render_orbit_aura_voxel(&mut lines, &mut quads, cam_pos, pos, 1.5, 0xFF00_F5D4, lighting, &st, 5000, 4000);
        render_target_vfx_voxel(&mut lines, &mut quads, cam_pos, [3.0, 64.0, 3.0], None, 1.5, 0xFF00_F5D4, lighting, &st, 5000, 4000);

        let jc = JumpCircle {
            pos,
            born_ms: 1000,
            duration_ms: 950,
            max_radius: 1.5,
        };
        render_jump_ring_voxel(&mut lines, &mut quads, &jc, 0.4, 1.5, "rainbow", 0xFF00_F5D4, lighting, 5000, 4000);

        let ke = KillEffectInstance {
            pos: [3.0, 64.0, 3.0],
            born_ms: 1000,
            seed: 42,
        };
        render_kill_effect_voxel(&mut lines, &mut quads, cam_pos, &ke, 0.3, 1.5, "lightning", "theme", 0xFF00_F5D4, lighting, 5000, 4000);

        assert!(quads.len() > 500);

        let host = MockClient;
        let view = WorldRenderView {
            camera: [0.0, 65.0, 0.0],
            partial_tick: 0.5,
            game_time: 100,
        };
        let mut wd = MockWorldDraw { lines: 0, quads: 0 };
        let mut ev = RenderLevelStageEvent {
            stage: RenderLevelStage::AfterTranslucentBlocks,
            view: &view,
            draw: &mut wd,
        };
        on_render_level_stage(&host, &mut ev, &st);
    }

    #[test]
    fn test_vfx_palettes_produce_pale_muted_colors() {
        for mode in ["rainbow", "astolfo", "sunset", "cyber", "crimson", "gold", "theme"] {
            let c = vfx_palette_color(mode, 0.37, 0xFF00_F5D4);
            assert_eq!(c >> 24, 0xFF);
            let r = (c >> 16) & 0xFF;
            let g = (c >> 8) & 0xFF;
            let b = c & 0xFF;
            assert!(r >= 100 && g >= 100 && b >= 100);
        }
    }
}
