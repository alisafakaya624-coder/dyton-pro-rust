//! CS2 / Valorant-Grade 3D First-Person Knife Engine (`knife_vfx`) for DYTON PRO+.
//!
//! 15 distinct 3D extruded metallic knife models rendered in camera-locked viewmodel space
//! with `WorldDepth::Always` (zero wall clipping), directional specular shading, and real
//! mechanical animations:
//! - **5 Karambits:** `karambit_fade`, `karambit_doppler`, `karambit_lore`, `karambit_reaver`, `karambit_obsidian`
//!   -> Authentic CS2 360° finger-ring spin inspect (`F`), upward draw flourish, diagonal slash.
//! - **5 Butterfly Knives:** `butterfly_fade`, `butterfly_emerald`, `butterfly_crimson`, `butterfly_rgx`, `butterfly_cyber`
//!   -> Real dual-pivoting split-handle Y2K/Zen rollover inspect (`F`) & whip-open pullout.
//! - **5 Bayonets:** `bayonet_m9_crimson`, `bayonet_m9_doppler`, `bayonet_autotronic`, `bayonet_lore`, `bayonet_tactical`
//!   -> Serrated sawback M9 / Autotronic / Tactical silhouettes with CS2 palm-toss 360° flip inspect (`F`).

use crate::config;
use crate::state::DytonState;
use mod_api::{
    CameraType, ClientHost, EquipmentSlot, RenderLevelStage, RenderLevelStageEvent, WorldDepth,
    WorldLine, WorldQuad,
};
use std::collections::HashMap;
use std::f64::consts::{PI, TAU};
use std::fs;
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};

pub const KNIFE_MODELS: [&str; 15] = [
    "karambit_fade",
    "karambit_doppler",
    "karambit_lore",
    "karambit_reaver",
    "karambit_obsidian",
    "butterfly_fade",
    "butterfly_emerald",
    "butterfly_crimson",
    "butterfly_rgx",
    "butterfly_cyber",
    "bayonet_m9_crimson",
    "bayonet_m9_doppler",
    "bayonet_autotronic",
    "bayonet_lore",
    "bayonet_tactical",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum KnifeFamily {
    Karambit,
    Butterfly,
    Bayonet,
}

#[derive(Debug, Clone, Copy)]
struct KnifeSpec {
    family: KnifeFamily,
    blade_base: u32,
    blade_tip: u32,
    edge_glow: u32,
    handle_col: u32,
    guard_col: u32,
    spiky: bool,
    tanto: bool,
    skeleton_core: bool,
}

fn spec_for(id: &str) -> KnifeSpec {
    match id {
        // --- 5 KARAMBITS ---
        "karambit_doppler" => KnifeSpec {
            family: KnifeFamily::Karambit,
            blade_base: 0xFF99_1B1B,
            blade_tip: 0xFFEF_4444,
            edge_glow: 0xFFFF_B4B4,
            handle_col: 0xFF18_181B,
            guard_col: 0xFF3F_3F46,
            spiky: false,
            tanto: false,
            skeleton_core: false,
        },
        "karambit_lore" => KnifeSpec {
            family: KnifeFamily::Karambit,
            blade_base: 0xFFD9_7706,
            blade_tip: 0xFFFD_E047,
            edge_glow: 0xFFFF_FBEB,
            handle_col: 0xFF14_532D,
            guard_col: 0xFF1F_2937,
            spiky: false,
            tanto: false,
            skeleton_core: false,
        },
        "karambit_reaver" => KnifeSpec {
            family: KnifeFamily::Karambit,
            blade_base: 0xFF18_1026,
            blade_tip: 0xFF7C_3AED,
            edge_glow: 0xFFE9_D5FF,
            handle_col: 0xFF11_0E17,
            guard_col: 0xFFA8_55F7,
            spiky: true,
            tanto: false,
            skeleton_core: true,
        },
        "karambit_obsidian" => KnifeSpec {
            family: KnifeFamily::Karambit,
            blade_base: 0xFF0E_0E11,
            blade_tip: 0xFF1E_1E24,
            edge_glow: 0xFFF9_7316,
            handle_col: 0xFF0A_0A0C,
            guard_col: 0xFFF9_7316,
            spiky: false,
            tanto: false,
            skeleton_core: false,
        },
        // default: karambit_fade
        "karambit_fade" => KnifeSpec {
            family: KnifeFamily::Karambit,
            blade_base: 0xFFA8_55F7,
            blade_tip: 0xFFF9_7316,
            edge_glow: 0xFFFD_E047,
            handle_col: 0xFF16_161A,
            guard_col: 0xFF2E_2E36,
            spiky: false,
            tanto: false,
            skeleton_core: false,
        },

        // --- 5 BUTTERFLY KNIVES ---
        "butterfly_fade" => KnifeSpec {
            family: KnifeFamily::Butterfly,
            blade_base: 0xFF93_33EA,
            blade_tip: 0xFFFB_923C,
            edge_glow: 0xFFFE_F08A,
            handle_col: 0xFF18_181D,
            guard_col: 0xFF52_525B,
            spiky: false,
            tanto: false,
            skeleton_core: false,
        },
        "butterfly_emerald" => KnifeSpec {
            family: KnifeFamily::Butterfly,
            blade_base: 0xFF04_7857,
            blade_tip: 0xFF34_D399,
            edge_glow: 0xFFA7_F3D0,
            handle_col: 0xFF12_1518,
            guard_col: 0xFF10_B981,
            spiky: false,
            tanto: false,
            skeleton_core: false,
        },
        "butterfly_crimson" => KnifeSpec {
            family: KnifeFamily::Butterfly,
            blade_base: 0xFF7F_1D1D,
            blade_tip: 0xFFDC_2626,
            edge_glow: 0xFFFCA5A5,
            handle_col: 0xFF15_1518,
            guard_col: 0xFFEF_4444,
            spiky: false,
            tanto: false,
            skeleton_core: false,
        },
        "butterfly_rgx" => KnifeSpec {
            family: KnifeFamily::Butterfly,
            blade_base: 0xFF0E_1018,
            blade_tip: 0xFF2B_3248,
            edge_glow: 0xFFE2_E8F0,
            handle_col: 0xFF10_1114,
            guard_col: 0xFF94_A3B8,
            spiky: false,
            tanto: false,
            skeleton_core: true,
        },
        "butterfly_cyber" => KnifeSpec {
            family: KnifeFamily::Butterfly,
            blade_base: 0xFFE4_E4E7,
            blade_tip: 0xFFFF_FFFF,
            edge_glow: 0xFFF9_7316,
            handle_col: 0xFF14_1418,
            guard_col: 0xFFF9_7316,
            spiky: false,
            tanto: true,
            skeleton_core: false,
        },

        // --- 5 BAYONETS ---
        "bayonet_m9_crimson" => KnifeSpec {
            family: KnifeFamily::Bayonet,
            blade_base: 0xFF7F_1D1D,
            blade_tip: 0xFFDC_2626,
            edge_glow: 0xFFFE_CACA,
            handle_col: 0xFF18_181B,
            guard_col: 0xFF27_272A,
            spiky: true,
            tanto: false,
            skeleton_core: false,
        },
        "bayonet_m9_doppler" => KnifeSpec {
            family: KnifeFamily::Bayonet,
            blade_base: 0xFF1D_4ED8,
            blade_tip: 0xFF38_BDF8,
            edge_glow: 0xFFE0_F2FE,
            handle_col: 0xFF11_1318,
            guard_col: 0xFF3F_3F46,
            spiky: true,
            tanto: false,
            skeleton_core: false,
        },
        "bayonet_autotronic" => KnifeSpec {
            family: KnifeFamily::Bayonet,
            blade_base: 0xFFD4_D4D8,
            blade_tip: 0xFFF4_F4F5,
            edge_glow: 0xFFEF_4444,
            handle_col: 0xFF18_181B,
            guard_col: 0xFFDC_2626,
            spiky: false,
            tanto: false,
            skeleton_core: true,
        },
        "bayonet_lore" => KnifeSpec {
            family: KnifeFamily::Bayonet,
            blade_base: 0xFFB4_5309,
            blade_tip: 0xFFFA_CC15,
            edge_glow: 0xFFFF_FBEB,
            handle_col: 0xFF14_532D,
            guard_col: 0xFF18_181B,
            spiky: true,
            tanto: false,
            skeleton_core: false,
        },
        "bayonet_tactical" => KnifeSpec {
            family: KnifeFamily::Bayonet,
            blade_base: 0xFF11_1114,
            blade_tip: 0xFF20_2026,
            edge_glow: 0xFFF9_7316,
            handle_col: 0xFF0A_0A0C,
            guard_col: 0xFFFF_FFFF,
            spiky: true,
            tanto: true,
            skeleton_core: false,
        },
        _ => spec_for("karambit_fade"),
    }
}

#[derive(Default)]
struct KnifeAnimState {
    inspect_start_ms: u64,
    pullout_start_ms: u64,
    slash_start_ms: u64,
    slash_alt: bool,
    last_slot: Option<usize>,
    last_left_down: bool,
    prev_yaw: f64,
    prev_pitch: f64,
    sway_yaw: f64,
    sway_pitch: f64,
    strafe_roll: f64,
    sprint_blend: f64,
    landing_dip: f64,
    was_grounded: bool,
    walk_phase: f64,
    initialized: bool,
}

static ANIM: OnceLock<Mutex<KnifeAnimState>> = OnceLock::new();

fn anim() -> &'static Mutex<KnifeAnimState> {
    ANIM.get_or_init(|| Mutex::new(KnifeAnimState::default()))
}

/// Triggers the signature Inspect animation (called from `F` key or `/dy knife inspect`).
pub fn trigger_inspect(now_ms: u64) {
    if let Ok(mut a) = anim().lock() {
        a.inspect_start_ms = now_ms;
    }
}

/// Triggers the diagonal Attack / Slash animation + 3D arc trail.
pub fn trigger_slash(now_ms: u64) {
    if let Ok(mut a) = anim().lock() {
        a.slash_start_ms = now_ms;
        a.slash_alt = !a.slash_alt;
        // Slash cancels inspect cleanly (just like CS2/Valorant)
        a.inspect_start_ms = 0;
    }
}

/// Triggers the Pullout / Equip flourish animation.
pub fn trigger_pullout(now_ms: u64) {
    if let Ok(mut a) = anim().lock() {
        a.pullout_start_ms = now_ms;
        a.inspect_start_ms = 0;
    }
}

/// Per-tick animation tracker: detects hotbar slot swaps (pullout), left clicks (slash),
/// walk bob, and camera turn inertia.
pub fn on_client_tick(host: &dyn ClientHost, state: &DytonState) {
    if !state.is_enabled("knife_vfx") || !host.playing() {
        return;
    }
    let now = host.millis();
    let Some(lp) = host.local_player() else {
        return;
    };
    let slot = lp.selected_slot(host);
    let vel = lp.entity().velocity(host).unwrap_or([0.0; 3]);
    let speed = (vel[0] * vel[0] + vel[2] * vel[2]).sqrt();
    let cam = host.camera();
    let yaw = cam.as_ref().map(|c| c.yaw as f64).unwrap_or(0.0);
    let pitch = cam.as_ref().map(|c| c.pitch as f64).unwrap_or(0.0);
    let left_down = state.move_state.mouse_left_down && !state.gui.open;
    let strafe = state.move_state.strafe as f64;
    let sprinting = state.move_state.sprint && speed > 0.12;
    let grounded = state
        .local_server_snapshot
        .on_ground
        .unwrap_or_else(|| vel[1].abs() < 0.06);

    if let Ok(mut a) = anim().lock() {
        if !a.initialized {
            a.prev_yaw = yaw;
            a.prev_pitch = pitch;
            a.last_slot = slot;
            a.pullout_start_ms = now;
            a.was_grounded = grounded;
            a.initialized = true;
            return;
        }
        if slot != a.last_slot {
            a.last_slot = slot;
            a.pullout_start_ms = now;
            a.inspect_start_ms = 0;
        }
        if left_down && !a.last_left_down {
            a.slash_start_ms = now;
            a.slash_alt = !a.slash_alt;
            a.inspect_start_ms = 0;
        }
        a.last_left_down = left_down;

        // Crisp FPS landing dip when hitting ground after a jump!
        if grounded && !a.was_grounded {
            a.landing_dip = 1.0;
        }
        a.was_grounded = grounded;
        a.landing_dip *= 0.72;

        // Smooth strafe bank & tactical sprint tilt
        a.strafe_roll = a.strafe_roll * 0.78 + strafe.clamp(-1.0, 1.0) * 0.22;
        let sprint_goal = if sprinting { 1.0 } else { 0.0 };
        a.sprint_blend = a.sprint_blend * 0.80 + sprint_goal * 0.20;

        let mut dy = yaw - a.prev_yaw;
        while dy > 180.0 {
            dy -= 360.0;
        }
        while dy < -180.0 {
            dy += 360.0;
        }
        let dp = pitch - a.prev_pitch;
        a.prev_yaw = yaw;
        a.prev_pitch = pitch;

        a.sway_yaw = (a.sway_yaw * 0.72 + dy.clamp(-18.0, 18.0) * 0.28).clamp(-14.0, 14.0);
        a.sway_pitch = (a.sway_pitch * 0.72 + dp.clamp(-14.0, 14.0) * 0.28).clamp(-12.0, 12.0);
        a.walk_phase += (0.08 + speed * 1.65).min(0.70);
    }
}

/// Handles `/dy knife ...` chat subcommands.
pub fn handle_command(args: &[&str], state: &mut DytonState, now_ms: u64) -> String {
    let sub = args.first().copied().unwrap_or("list").to_ascii_lowercase();
    match sub.as_str() {
        "inspect" | "f" | "spin" => {
            trigger_inspect(now_ms);
            "Knife Inspect animasyonu tetiklendi.".to_string()
        }
        "next" | "n" => {
            let cur = state.get_str("knife_vfx", "model", "karambit_fade");
            let idx = KNIFE_MODELS.iter().position(|&m| m == cur).unwrap_or(0);
            let next = KNIFE_MODELS[(idx + 1) % KNIFE_MODELS.len()];
            if let Some(m) = state.get_module_mut("knife_vfx") {
                m.enabled = true;
                if let Some(s) = m.setting_mut("model") {
                    s.value.set_enum(next);
                }
            }
            state.dirty_config = true;
            trigger_pullout(now_ms);
            format!("Knife -> {next}")
        }
        "list" => format!("15 Knife Model: {}", KNIFE_MODELS.join(", ")),
        other => {
            if let Some(&found) = KNIFE_MODELS
                .iter()
                .find(|&&m| m.eq_ignore_ascii_case(other) || m.contains(other))
            {
                if let Some(m) = state.get_module_mut("knife_vfx") {
                    m.enabled = true;
                    if let Some(s) = m.setting_mut("model") {
                        s.value.set_enum(found);
                    }
                }
                state.dirty_config = true;
                trigger_pullout(now_ms);
                format!("Knife secildi: {found} (F ile Inspect!)")
            } else {
                format!("Model bulunamadi: {other}. Kullanilabilir: {}", KNIFE_MODELS.join(", "))
            }
        }
    }
}

// ============================================================================
// 3D Vector & Camera-Space Viewmodel Transform Math
// ============================================================================

#[inline]
fn add3(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

#[inline]
fn sub3(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

#[inline]
fn scale3(a: [f64; 3], s: f64) -> [f64; 3] {
    [a[0] * s, a[1] * s, a[2] * s]
}

#[inline]
fn cross3(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

#[inline]
fn dot3(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

#[inline]
fn norm3(a: [f64; 3]) -> [f64; 3] {
    let l = dot3(a, a).sqrt();
    if l > 1e-8 {
        [a[0] / l, a[1] / l, a[2] / l]
    } else {
        [0.0, 1.0, 0.0]
    }
}

#[inline]
fn rot_x(p: [f64; 3], a: f64) -> [f64; 3] {
    let (s, c) = a.sin_cos();
    [p[0], p[1] * c - p[2] * s, p[1] * s + p[2] * c]
}

#[inline]
fn rot_y(p: [f64; 3], a: f64) -> [f64; 3] {
    let (s, c) = a.sin_cos();
    [p[0] * c + p[2] * s, p[1], -p[0] * s + p[2] * c]
}

#[inline]
fn rot_z(p: [f64; 3], a: f64) -> [f64; 3] {
    let (s, c) = a.sin_cos();
    [p[0] * c - p[1] * s, p[0] * s + p[1] * c, p[2]]
}

#[inline]
fn lerp_argb(a: u32, b: u32, t: f64) -> u32 {
    let t = t.clamp(0.0, 1.0);
    let mix = |sh: u32| -> u32 {
        let ca = ((a >> sh) & 0xFF) as f64;
        let cb = ((b >> sh) & 0xFF) as f64;
        (ca + (cb - ca) * t).round().clamp(0.0, 255.0) as u32
    };
    (mix(24) << 24) | (mix(16) << 16) | (mix(8) << 8) | mix(0)
}

#[inline]
fn shade_argb(argb: u32, light: f64) -> u32 {
    let a = (argb >> 24) & 0xFF;
    let mul = |sh: u32| -> u32 {
        let c = ((argb >> sh) & 0xFF) as f64;
        (c * light).round().clamp(0.0, 255.0) as u32
    };
    (a << 24) | (mul(16) << 16) | (mul(8) << 8) | mul(0)
}

#[inline]
fn with_alpha(argb: u32, a: u32) -> u32 {
    (argb & 0x00FF_FFFF) | ((a.min(255)) << 24)
}

struct ViewSpace {
    origin: [f64; 3],
    right: [f64; 3],
    up: [f64; 3],
    fwd: [f64; 3],
    offset: [f64; 3],
    rx: f64,
    ry: f64,
    rz: f64,
    scale: f64,
}

impl ViewSpace {
    #[inline]
    fn to_world(&self, local: [f64; 3]) -> [f64; 3] {
        let mut p = scale3(local, self.scale);
        p = rot_z(p, self.rz);
        p = rot_x(p, self.rx);
        p = rot_y(p, self.ry);
        p = add3(p, self.offset);
        add3(
            self.origin,
            add3(
                add3(scale3(self.right, p[0]), scale3(self.up, p[1])),
                scale3(self.fwd, p[2]),
            ),
        )
    }

    fn push_quad(&self, out: &mut Vec<WorldQuad>, max_q: usize, pts: [[f64; 3]; 4], base_col: u32) {
        if out.len() >= max_q {
            return;
        }
        let w = [
            self.to_world(pts[0]),
            self.to_world(pts[1]),
            self.to_world(pts[2]),
            self.to_world(pts[3]),
        ];
        // Simple metallic directional shading in view space
        let e1 = sub3(pts[1], pts[0]);
        let e2 = sub3(pts[2], pts[0]);
        let n = norm3(cross3(e1, e2));
        let light_dir = norm3([0.35, 0.85, -0.40]);
        let ndl = dot3(n, light_dir).abs();
        let shade = 0.56 + 0.54 * ndl;
        let col = shade_argb(base_col, shade);
        out.push(WorldQuad::new(w, col, WorldDepth::ThroughWalls));
    }

    fn push_line(
        &self,
        out: &mut Vec<WorldLine>,
        max_l: usize,
        a: [f64; 3],
        b: [f64; 3],
        col: u32,
        width: f32,
    ) {
        if out.len() >= max_l {
            return;
        }
        out.push(WorldLine::new(
            self.to_world(a),
            self.to_world(b),
            col,
            width,
            WorldDepth::ThroughWalls,
        ));
    }

    /// Extrudes a 3D box (6 faces) between `[x0..x1]`, `[y0..y1]`, `[z0..z1]`.
    fn push_box(
        &self,
        out: &mut Vec<WorldQuad>,
        max_q: usize,
        x0: f64,
        y0: f64,
        z0: f64,
        x1: f64,
        y1: f64,
        z1: f64,
        col: u32,
    ) {
        let p000 = [x0, y0, z0];
        let p100 = [x1, y0, z0];
        let p110 = [x1, y1, z0];
        let p010 = [x0, y1, z0];
        let p001 = [x0, y0, z1];
        let p101 = [x1, y0, z1];
        let p111 = [x1, y1, z1];
        let p011 = [x0, y1, z1];
        self.push_quad(out, max_q, [p000, p100, p110, p010], col);
        self.push_quad(out, max_q, [p101, p001, p011, p111], col);
        self.push_quad(out, max_q, [p001, p000, p010, p011], col);
        self.push_quad(out, max_q, [p100, p101, p111, p110], col);
        self.push_quad(out, max_q, [p010, p110, p111, p011], col);
        self.push_quad(out, max_q, [p001, p101, p100, p000], col);
    }

    /// Extrudes a general tapered quad segment between front cross-section `a` and back `b`
    /// with thickness `±thick` along local X (for curved Karambit & tapered blades!).
    fn push_blade_strip(
        &self,
        out: &mut Vec<WorldQuad>,
        max_q: usize,
        spine0: [f64; 3],
        edge0: [f64; 3],
        spine1: [f64; 3],
        edge1: [f64; 3],
        thick: f64,
        col: u32,
    ) {
        let s0l = [spine0[0] - thick, spine0[1], spine0[2]];
        let s0r = [spine0[0] + thick, spine0[1], spine0[2]];
        let s1l = [spine1[0] - thick, spine1[1], spine1[2]];
        let s1r = [spine1[0] + thick, spine1[1], spine1[2]];
        let e0 = edge0; // razor-sharp 0-thickness edge!
        let e1 = edge1;
        // Left bevel, Right bevel, Spine back
        self.push_quad(out, max_q, [s0l, s1l, e1, e0], col);
        self.push_quad(out, max_q, [s0r, e0, e1, s1r], col);
        self.push_quad(out, max_q, [s0l, s0r, s1r, s1l], shade_argb(col, 0.72));
    }
}

// ============================================================================
// Pure-Rust Wavefront .OBJ 3D Model Loader & Cache (~/.local/share/horizon/knives/)
// ============================================================================

struct ObjFace {
    pts: [[f64; 3]; 4],
    t_along: f64, // 0.0 (handle) .. 1.0 (blade tip) for skin coloring
}

struct LoadedObjMesh {
    faces: Vec<ObjFace>,
}

static OBJ_CACHE: OnceLock<Mutex<HashMap<String, Option<LoadedObjMesh>>>> = OnceLock::new();

fn obj_cache() -> &'static Mutex<HashMap<String, Option<LoadedObjMesh>>> {
    OBJ_CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

fn knives_dir() -> PathBuf {
    let cfg = config::default_config_path();
    cfg.parent()
        .and_then(|p| p.parent())
        .map(|p| p.join("knives"))
        .unwrap_or_else(|| PathBuf::from("knives"))
}

fn parse_obj_index(tok: &str, v_len: usize) -> Option<usize> {
    let raw = tok.split('/').next()?.trim();
    let idx: isize = raw.parse().ok()?;
    if idx > 0 {
        let u = (idx - 1) as usize;
        (u < v_len).then_some(u)
    } else if idx < 0 {
        let u = (v_len as isize + idx) as usize;
        (u < v_len).then_some(u)
    } else {
        None
    }
}

fn parse_obj_mesh(raw: &str, max_faces: usize) -> Option<LoadedObjMesh> {
    let mut verts: Vec<[f64; 3]> = Vec::with_capacity(1024);
    let mut raw_faces: Vec<[usize; 4]> = Vec::with_capacity(1024);

    for line in raw.lines() {
        let l = line.trim();
        if let Some(rest) = l.strip_prefix("v ") {
            let mut it = rest.split_whitespace();
            let (Some(x), Some(y), Some(z)) = (it.next(), it.next(), it.next()) else {
                continue;
            };
            if let (Ok(x), Ok(y), Ok(z)) = (x.parse::<f64>(), y.parse::<f64>(), z.parse::<f64>()) {
                if x.is_finite() && y.is_finite() && z.is_finite() {
                    verts.push([x, y, z]);
                }
            }
        } else if let Some(rest) = l.strip_prefix("f ") {
            let idxs: Vec<usize> = rest
                .split_whitespace()
                .filter_map(|t| parse_obj_index(t, verts.len()))
                .collect();
            if idxs.len() == 3 {
                raw_faces.push([idxs[0], idxs[1], idxs[2], idxs[2]]);
            } else if idxs.len() >= 4 {
                // Fan triangulate / quad
                raw_faces.push([idxs[0], idxs[1], idxs[2], idxs[3]]);
                for k in 4..idxs.len() {
                    raw_faces.push([idxs[0], idxs[k - 1], idxs[k], idxs[k]]);
                }
            }
        }
    }

    if verts.len() < 4 || raw_faces.is_empty() {
        return None;
    }

    // Compute bounding box to auto-center, auto-orient longest axis to +Y, and scale to 0.34m
    let mut min_v = [f64::INFINITY; 3];
    let mut max_v = [f64::NEG_INFINITY; 3];
    for &v in &verts {
        for ax in 0..3 {
            min_v[ax] = min_v[ax].min(v[ax]);
            max_v[ax] = max_v[ax].max(v[ax]);
        }
    }
    let ext = [max_v[0] - min_v[0], max_v[1] - min_v[1], max_v[2] - min_v[2]];
    let max_ext = ext[0].max(ext[1]).max(ext[2]);
    if !max_ext.is_finite() || max_ext < 1e-6 {
        return None;
    }
    let center = [
        (min_v[0] + max_v[0]) * 0.5,
        (min_v[1] + max_v[1]) * 0.5,
        (min_v[2] + max_v[2]) * 0.5,
    ];
    let scale = 0.34 / max_ext;

    // Identify longest axis (blade length -> +Y) and thinnest axis (blade thickness -> X)
    let mut axes = [0usize, 1, 2];
    axes.sort_by(|&a, &b| ext[a].partial_cmp(&ext[b]).unwrap_or(std::cmp::Ordering::Equal));
    let thin_ax = axes[0]; // -> local X
    let mid_ax = axes[1];  // -> local Z (blade width)
    let long_ax = axes[2]; // -> local Y (blade length)

    let norm_verts: Vec<[f64; 3]> = verts
        .iter()
        .map(|&v| {
            let d = [v[0] - center[0], v[1] - center[1], v[2] - center[2]];
            [d[thin_ax] * scale, d[long_ax] * scale, d[mid_ax] * scale]
        })
        .collect();

    let step = (raw_faces.len() / max_faces.max(64)).max(1);
    let mut faces = Vec::with_capacity(raw_faces.len().min(max_faces + 16));
    for (idx, &[a, b, c, d]) in raw_faces.iter().enumerate() {
        if step > 1 && idx % step != 0 {
            continue;
        }
        let pts = [norm_verts[a], norm_verts[b], norm_verts[c], norm_verts[d]];
        let avg_y = (pts[0][1] + pts[1][1] + pts[2][1] + pts[3][1]) * 0.25;
        let t_along = ((avg_y + 0.17) / 0.34).clamp(0.0, 1.0);
        faces.push(ObjFace { pts, t_along });
        if faces.len() >= max_faces {
            break;
        }
    }

    if faces.is_empty() {
        None
    } else {
        Some(LoadedObjMesh { faces })
    }
}

fn draw_loaded_obj_if_present(
    model_id: &str,
    vs: &ViewSpace,
    spec: KnifeSpec,
    quads: &mut Vec<WorldQuad>,
    max_q: usize,
) -> bool {
    let Ok(mut cache) = obj_cache().lock() else {
        return false;
    };
    let entry = cache.entry(model_id.to_string()).or_insert_with(|| {
        let path = knives_dir().join(format!("{model_id}.obj"));
        let raw = fs::read_to_string(&path).ok()?;
        parse_obj_mesh(&raw, 420)
    });
    let Some(mesh) = entry.as_ref() else {
        return false;
    };
    for face in &mesh.faces {
        if quads.len() >= max_q {
            break;
        }
        let col = if face.t_along < 0.34 {
            spec.handle_col
        } else if face.t_along < 0.40 {
            spec.guard_col
        } else {
            let bt = ((face.t_along - 0.40) / 0.60).clamp(0.0, 1.0);
            lerp_argb(spec.blade_base, spec.blade_tip, bt)
        };
        vs.push_quad(quads, max_q, face.pts, col);
    }
    true
}

// ============================================================================
// Geometry Builders: 5 Karambits, 5 Butterfly Knives, 5 Bayonets
// ============================================================================

fn build_karambit(
    vs: &ViewSpace,
    spec: KnifeSpec,
    quads: &mut Vec<WorldQuad>,
    lines: &mut Vec<WorldLine>,
    max_q: usize,
    max_l: usize,
) {
    // 1. Signature Finger Ring at base (centered at [0, -0.10, -0.02])
    let r_in = 0.022;
    let r_out = 0.032;
    let r_cx = 0.0;
    let r_cy = -0.105;
    let r_cz = -0.015;
    let segs = 12usize;
    for i in 0..segs {
        let a0 = TAU * (i as f64 / segs as f64);
        let a1 = TAU * ((i + 1) as f64 / segs as f64);
        let p_in0 = [r_cx, r_cy + r_in * a0.cos(), r_cz + r_in * a0.sin()];
        let p_out0 = [r_cx, r_cy + r_out * a0.cos(), r_cz + r_out * a0.sin()];
        let p_in1 = [r_cx, r_cy + r_in * a1.cos(), r_cz + r_in * a1.sin()];
        let p_out1 = [r_cx, r_cy + r_out * a1.cos(), r_cz + r_out * a1.sin()];
        vs.push_blade_strip(quads, max_q, p_out0, p_in0, p_out1, p_in1, 0.008, spec.guard_col);
    }

    // 2. Curved Ergonomic Handle (3 segments rising from ring to guard)
    let h_pts: [([f64; 3], [f64; 3]); 4] = [
        ([0.0, -0.075, -0.025], [0.0, -0.075, 0.005]),
        ([0.0, -0.035, -0.020], [0.0, -0.035, 0.012]),
        ([0.0, 0.008, -0.010], [0.0, 0.008, 0.022]),
        ([0.0, 0.045, 0.008], [0.0, 0.045, 0.038]),
    ];
    for i in 0..3 {
        vs.push_blade_strip(
            quads,
            max_q,
            h_pts[i].0,
            h_pts[i].1,
            h_pts[i + 1].0,
            h_pts[i + 1].1,
            0.012,
            spec.handle_col,
        );
    }

    // 3. Curved Crescent Talon Blade (7 smooth sweeping segments!)
    let b_segs = 7usize;
    let mut prev_sp = [0.0, 0.045, 0.008];
    let mut prev_ed = [0.0, 0.045, 0.042];
    for i in 1..=b_segs {
        let t = i as f64 / b_segs as f64;
        let ang = t * 1.48; // dramatic crescent hook!
        let r_sp = 0.145;
        let width = (1.0 - t * 0.88).max(0.02) * 0.036;
        let cy = 0.045 + r_sp * ang.sin();
        let cz = 0.008 + r_sp * (1.0 - ang.cos());
        let sp = [0.0, cy, cz];
        let ed = [
            0.0,
            cy - width * ang.cos(),
            cz + width * ang.sin(),
        ];
        let col = lerp_argb(spec.blade_base, spec.blade_tip, t);
        let thick = 0.009 * (1.0 - t * 0.7);
        vs.push_blade_strip(quads, max_q, prev_sp, prev_ed, sp, ed, thick, col);
        // Razor neon/metallic edge glint line
        vs.push_line(lines, max_l, prev_ed, ed, spec.edge_glow, 2.2);
        if spec.spiky && i % 2 == 0 && i < b_segs {
            let spike = [0.0, sp[1] + 0.012, sp[2] - 0.012];
            vs.push_line(lines, max_l, sp, spike, spec.edge_glow, 2.0);
        }
        prev_sp = sp;
        prev_ed = ed;
    }
}

fn build_butterfly(
    vs: &ViewSpace,
    spec: KnifeSpec,
    handle_a_rad: f64,
    handle_b_rad: f64,
    quads: &mut Vec<WorldQuad>,
    lines: &mut Vec<WorldLine>,
    max_q: usize,
    max_l: usize,
) {
    // 1. Central Balisong Blade (rising along +Y from tang [0, 0, 0] to tip [0, 0.21, 0])
    let b_segs = 5usize;
    let mut prev_sp = [0.0, 0.0, -0.014];
    let mut prev_ed = [0.0, 0.0, 0.014];
    for i in 1..=b_segs {
        let t = i as f64 / b_segs as f64;
        let y = t * 0.215;
        let curve = if spec.tanto {
            if t > 0.78 { (t - 0.78) * 0.06 } else { 0.0 }
        } else {
            (t * PI).sin() * 0.012
        };
        let half_w = 0.016 * (1.0 - t * 0.78).max(0.05);
        let sp = [0.0, y, -half_w + curve];
        let ed = [0.0, y, half_w + curve];
        let col = lerp_argb(spec.blade_base, spec.blade_tip, t);
        vs.push_blade_strip(quads, max_q, prev_sp, prev_ed, sp, ed, 0.006 * (1.0 - t * 0.6), col);
        vs.push_line(lines, max_l, prev_ed, ed, spec.edge_glow, 2.2);
        if spec.skeleton_core && i < b_segs {
            let mid0 = [0.0, prev_sp[1], (prev_sp[2] + prev_ed[2]) * 0.5];
            let mid1 = [0.0, sp[1], (sp[2] + ed[2]) * 0.5];
            vs.push_line(lines, max_l, mid0, mid1, spec.edge_glow, 2.5);
        }
        prev_sp = sp;
        prev_ed = ed;
    }

    // 2. Two Independently Pivoting Split Handles (Safe Handle A & Bite Handle B!)
    let draw_handle = |pivot_z: f64, angle: f64, quads: &mut Vec<WorldQuad>, lines: &mut Vec<WorldLine>| {
        let pivot = [0.0, -0.005, pivot_z];
        let len = 0.165;
        let w = 0.011;
        let t = 0.009;
        // Rotate handle endpoints around X axis at `pivot`!
        let xform = |ly: f64, lz: f64| -> [f64; 3] {
            let r = rot_x([0.0, ly, lz], angle);
            add3(pivot, r)
        };
        let s0 = xform(0.0, -w);
        let e0 = xform(0.0, w);
        let s1 = xform(-len, -w * 0.9);
        let e1 = xform(-len, w * 0.9);
        vs.push_blade_strip(quads, max_q, s0, e0, s1, e1, t, spec.handle_col);
        // Pivot rivet & handle accent stripe
        vs.push_line(lines, max_l, xform(-0.015, 0.0), xform(-len + 0.02, 0.0), spec.guard_col, 2.0);
    };

    draw_handle(-0.013, handle_a_rad, quads, lines);
    draw_handle(0.013, handle_b_rad, quads, lines);
}

fn build_bayonet(
    vs: &ViewSpace,
    spec: KnifeSpec,
    quads: &mut Vec<WorldQuad>,
    lines: &mut Vec<WorldLine>,
    max_q: usize,
    max_l: usize,
) {
    // 1. Military Ribbed Grip + Steel Pommel (y: -0.14 .. 0.0)
    vs.push_box(quads, max_q, -0.012, -0.145, -0.014, 0.012, -0.130, 0.014, spec.guard_col);
    vs.push_box(quads, max_q, -0.011, -0.130, -0.013, 0.011, 0.0, 0.013, spec.handle_col);
    // Grip ribs
    for r in 0..4 {
        let ry = -0.115 + r as f64 * 0.028;
        vs.push_line(lines, max_l, [-0.012, ry, -0.013], [-0.012, ry, 0.013], spec.guard_col, 1.8);
    }

    // 2. Wide M9 Crossguard + Muzzle Ring
    vs.push_box(quads, max_q, -0.014, -0.004, -0.036, 0.014, 0.008, 0.032, spec.guard_col);

    // 3. Broad Tactical M9 / Autotronic Blade (y: 0.008 .. 0.245)
    let b_segs = 6usize;
    let mut prev_sp = [0.0, 0.008, -0.018];
    let mut prev_ed = [0.0, 0.008, 0.020];
    for i in 1..=b_segs {
        let t = i as f64 / b_segs as f64;
        let y = 0.008 + t * 0.24;
        let sp_z = if t > 0.72 {
            -0.018 + (t - 0.72) * 0.075
        } else {
            -0.018
        };
        let ed_z = if spec.tanto && t > 0.80 {
            0.020 - (t - 0.80) * 0.095
        } else if t > 0.72 {
            0.020 - (t - 0.72) * 0.068
        } else {
            0.020
        };
        let sp = [0.0, y, sp_z];
        let ed = [0.0, y, ed_z];
        let col = lerp_argb(spec.blade_base, spec.blade_tip, t);
        vs.push_blade_strip(quads, max_q, prev_sp, prev_ed, sp, ed, 0.0075 * (1.0 - t * 0.55), col);
        vs.push_line(lines, max_l, prev_ed, ed, spec.edge_glow, 2.3);

        // Serrated M9 sawback teeth along spine!
        if spec.spiky && i <= 4 {
            let tooth = [0.0, y - 0.014, sp_z - 0.009];
            vs.push_line(lines, max_l, prev_sp, tooth, spec.guard_col, 2.0);
            vs.push_line(lines, max_l, tooth, sp, spec.guard_col, 2.0);
        }
        // Autotronic glowing crimson/orange core fuller
        if spec.skeleton_core && i <= 4 {
            let f0 = [0.0, prev_sp[1], -0.002];
            let f1 = [0.0, sp[1], -0.002];
            vs.push_line(lines, max_l, f0, f1, spec.edge_glow, 3.0);
        }
        prev_sp = sp;
        prev_ed = ed;
    }
}

/// Renders a sleek CS2/Valorant first-person tactical forearm + fingerless carbon glove
/// gripping the knife handle, plus a left support hand during `F` Inspect!
// ============================================================================
// Blender-Style Cubic-Eased Keyframe Track Evaluator & 2-Bone Arm/Wrist Rig
// ============================================================================

#[derive(Clone, Copy)]
struct RigKeyframe {
    t: f64,
    arm_pos: [f64; 3],
    arm_rot: [f64; 3],   // (rx, ry, rz) radians
    knife_pos: [f64; 3], // local offset from wrist/hand (non-zero during Bayonet toss!)
    knife_rot: [f64; 3], // extra knife rotation relative to hand (Karambit spin / Bayonet flip)
    handle_a: f64,       // Butterfly safe handle pivot (rad)
    handle_b: f64,       // Butterfly bite handle pivot (rad)
}

#[inline]
fn smoothstep(t: f64) -> f64 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

#[inline]
fn lerp_f64(a: f64, b: f64, t: f64) -> f64 {
    a + (b - a) * t
}

#[inline]
fn lerp3(a: [f64; 3], b: [f64; 3], t: f64) -> [f64; 3] {
    [
        lerp_f64(a[0], b[0], t),
        lerp_f64(a[1], b[1], t),
        lerp_f64(a[2], b[2], t),
    ]
}

fn eval_track(keys: &[RigKeyframe], t: f64) -> RigKeyframe {
    if keys.is_empty() {
        return RigKeyframe {
            t: 0.0,
            arm_pos: [0.0; 3],
            arm_rot: [0.0; 3],
            knife_pos: [0.0; 3],
            knife_rot: [0.0; 3],
            handle_a: 0.0,
            handle_b: 0.0,
        };
    }
    if t <= keys[0].t {
        return keys[0];
    }
    for w in keys.windows(2) {
        let (a, b) = (w[0], w[1]);
        if t <= b.t {
            let span = (b.t - a.t).max(1e-5);
            let u = smoothstep((t - a.t) / span);
            return RigKeyframe {
                t,
                arm_pos: lerp3(a.arm_pos, b.arm_pos, u),
                arm_rot: lerp3(a.arm_rot, b.arm_rot, u),
                knife_pos: lerp3(a.knife_pos, b.knife_pos, u),
                knife_rot: lerp3(a.knife_rot, b.knife_rot, u),
                handle_a: lerp_f64(a.handle_a, b.handle_a, u),
                handle_b: lerp_f64(a.handle_b, b.handle_b, u),
            };
        }
    }
    *keys.last().unwrap()
}

/// Renders a clean Minecraft-proportioned 3D Right Arm (sleeve + cuff + hand gripping the knife)
/// parented directly to the animated arm bone so the arm moves in 100% sync with every flip/slash!
fn build_animated_mc_arm(
    arm_vs: &ViewSpace,
    quads: &mut Vec<WorldQuad>,
    lines: &mut Vec<WorldLine>,
    max_q: usize,
    max_l: usize,
) {
    let sleeve = 0xFF14_1418;
    let cuff = 0xFFF9_7316;
    let skin = 0xFFC8_946E;
    let skin_dark = 0xFFA8_7654;

    // 1. Forearm sleeve extending back-down toward right shoulder
    arm_vs.push_box(quads, max_q, -0.042, -0.34, -0.055, 0.042, -0.145, 0.032, sleeve);
    // 2. Crisp flat orange sleeve cuff
    arm_vs.push_box(quads, max_q, -0.044, -0.148, -0.057, 0.044, -0.130, 0.034, cuff);
    // 3. Wrist & Fist gripping the knife handle cleanly
    arm_vs.push_box(quads, max_q, -0.038, -0.130, -0.048, 0.038, -0.036, 0.028, skin);
    // Curled fingers wrapping around the front of the handle
    arm_vs.push_box(quads, max_q, -0.040, -0.108, 0.018, 0.032, -0.046, 0.040, skin_dark);
    // Thumb resting cleanly on upper grip
    arm_vs.push_box(quads, max_q, -0.042, -0.054, -0.022, -0.018, -0.020, 0.022, skin);
    arm_vs.push_line(lines, max_l, [-0.044, -0.139, 0.034], [0.044, -0.139, 0.034], cuff, 2.0);
}

/// Minimal CS2/Valorant FPS 2D overlay: dynamic 4-tick crosshair + bottom-right weapon badge.
pub fn draw_fps_knife_hud(
    draw: &mut dyn mod_api::DrawContext,
    sw: f32,
    sh: f32,
    state: &DytonState,
) {
    if !state.is_enabled("knife_vfx") || !state.get_bool("knife_vfx", "fps_hud", true) {
        return;
    }
    use crate::font::StyledDrawExt;
    use crate::gui_primitives::{draw_rounded_border, draw_rounded_rect};

    let (slash_boost, inspecting) = anim()
        .lock()
        .map(|a| {
            let now = state.last_cam_ms;
            let sb = if a.slash_start_ms > 0 && now >= a.slash_start_ms && now - a.slash_start_ms < 260 {
                (1.0 - (now - a.slash_start_ms) as f32 / 260.0) * 6.0
            } else {
                0.0
            };
            let insp = a.inspect_start_ms > 0 && now >= a.inspect_start_ms && now - a.inspect_start_ms < 2100;
            (sb, insp)
        })
        .unwrap_or((0.0, false));

    // 1. Crisp CS2/Valorant 4-tick dynamic crosshair (pure white + 1px matte black outline)
    let cx = (sw * 0.5).round();
    let cy = (sh * 0.5).round();
    let gap = (3.5 + (state.bps_speed as f32 * 0.45).clamp(0.0, 5.5) + slash_boost).round();
    let len = 5.0_f32;
    let th = 1.5_f32;
    let ticks = [
        [cx - th * 0.5, cy - gap - len, th, len],
        [cx - th * 0.5, cy + gap, th, len],
        [cx - gap - len, cy - th * 0.5, len, th],
        [cx + gap, cy - th * 0.5, len, th],
    ];
    for [rx, ry, rw, rh] in ticks {
        draw.fill([rx - 1.0, ry - 1.0, rw + 2.0, rh + 2.0], 0xD000_0000);
        draw.fill([rx, ry, rw, rh], 0xFFFF_FFFF);
    }
    // Center dot (orange when inspecting, crisp white otherwise)
    draw.fill([cx - 1.5, cy - 1.5, 3.0, 3.0], 0xD000_0000);
    draw.fill([cx - 0.75, cy - 0.75, 1.5, 1.5], if inspecting { 0xFFF9_7316 } else { 0xFFFF_FFFF });

    // 2. Minimal flat Black/White/Orange FPS weapon badge (bottom-right)
    let model_id = state.get_str("knife_vfx", "model", "karambit_fade");
    let display = model_id.replace('_', " ").to_ascii_uppercase();
    let sub = if inspecting { "INSPECTING" } else { "[F] INSPECT" };
    let tw1 = draw.styled_text_width_scaled(&display, 0.86);
    let tw2 = draw.styled_text_width_scaled(sub, 0.74);
    let w = tw1.max(tw2) + 24.0;
    let h = 30.0_f32;
    let x = (sw - w - 14.0).max(8.0);
    let y = (sh - h - 14.0).max(8.0);
    draw_rounded_rect(draw, x, y, w, h, 4.0, 0xE00B_0B0C);
    draw_rounded_border(draw, x, y, w, h, 4.0, 1.0, 0x36FF_FFFF);
    // Solid flat orange indicator bar on right edge
    draw.fill([x + w - 3.0, y + 4.0, 2.0, h - 8.0], 0xFFF9_7316);
    draw.styled_text_scaled(&display, [x + 9.0, y + 5.0], 0xFFFF_FFFF, 0.86, false);
    draw.styled_text_scaled(sub, [x + 9.0, y + 17.0], if inspecting { 0xFFF9_7316 } else { 0xFF8E_8E93 }, 0.74, false);
}

// ============================================================================
// Primary 3D Render Hook (First-Person FPS Viewmodel + Glove + Slash Trail)
// ============================================================================

pub fn on_render_level_stage(
    host: &dyn ClientHost,
    event: &mut RenderLevelStageEvent<'_>,
    state: &DytonState,
) {
    if state.konami_stealth
        || !state.is_enabled("knife_vfx")
        || event.stage != RenderLevelStage::AfterTranslucentBlocks
    {
        return;
    }
    if !matches!(host.camera_type(), CameraType::FirstPerson) {
        return;
    }
    if state.get_bool("knife_vfx", "only_sword", false) {
        let holding_sword = host
            .local_player()
            .and_then(|lp| host.living(lp.entity()))
            .and_then(|liv| liv.equipment(host, EquipmentSlot::MainHand))
            .map(|st| {
                let id = st.item().id(host).to_ascii_lowercase();
                id.contains("sword") || id.contains("axe") || id.contains("trident")
            })
            .unwrap_or(false);
        if !holding_sword {
            return;
        }
    }

    let Some(cam) = host.camera() else {
        return;
    };
    let usage = event.draw.usage();
    let max_q = usage.quad_capacity.saturating_sub(usage.quads).min(460) as usize;
    let max_l = usage.line_capacity.saturating_sub(usage.lines).min(180) as usize;
    if max_q < 40 {
        return;
    }

    let now = host.millis();
    let model_id = state.get_str("knife_vfx", "model", "karambit_fade");
    let spec = spec_for(model_id);
    let user_scale = state.get_float("knife_vfx", "scale", 1.0).clamp(0.65, 1.45);
    let show_trail = state.get_bool("knife_vfx", "slash_trail", true);

    // Compute camera orthonormal basis from yaw & pitch (Minecraft convention)
    let yaw_rad = (cam.yaw as f64).to_radians();
    let pitch_rad = (cam.pitch as f64).to_radians();
    let fwd = norm3([
        -yaw_rad.sin() * pitch_rad.cos(),
        -pitch_rad.sin(),
        yaw_rad.cos() * pitch_rad.cos(),
    ]);
    let world_up = [0.0, 1.0, 0.0];
    let right = norm3(cross3(fwd, world_up));
    let up = norm3(cross3(right, fwd));

    let (inspect_t, pullout_t, slash_t, slash_alt, sway_y, sway_p, strafe_r, sprint_b, land_dip, walk_ph) = {
        let Ok(a) = anim().lock() else {
            return;
        };
        let it = if a.inspect_start_ms > 0 && now >= a.inspect_start_ms {
            let dt = (now - a.inspect_start_ms) as f64 / 2100.0;
            if dt < 1.0 { Some(dt) } else { None }
        } else {
            None
        };
        let pt = if a.pullout_start_ms > 0 && now >= a.pullout_start_ms {
            let dt = (now - a.pullout_start_ms) as f64 / 620.0;
            if dt < 1.0 { Some(dt) } else { None }
        } else {
            None
        };
        let st = if a.slash_start_ms > 0 && now >= a.slash_start_ms {
            let dt = (now - a.slash_start_ms) as f64 / 320.0;
            if dt < 1.0 { Some(dt) } else { None }
        } else {
            None
        };
        (
            it,
            pt,
            st,
            a.slash_alt,
            a.sway_yaw,
            a.sway_pitch,
            a.strafe_roll,
            a.sprint_blend,
            a.landing_dip,
            a.walk_phase,
        )
    };

    let t_sec = now as f64 * 0.001;
    // Base right-hand viewmodel root pose (arm + knife move as ONE unified skeletal rig!)
    let mut arm_off = [
        0.19 + (walk_ph).cos() * 0.011 - sway_y * 0.0036 - sprint_b * 0.035,
        -0.18 + (walk_ph * 2.0).sin() * 0.009 + (t_sec * 2.1).sin() * 0.004 + sway_p * 0.0032
            - land_dip * 0.060
            - sprint_b * 0.030,
        0.38 - sprint_b * 0.02,
    ];
    let mut arm_rx = 0.18 + sprint_b * 0.28;
    let mut arm_ry = -0.26 - sprint_b * 0.20;
    let mut arm_rz = 0.96 - strafe_r * 0.16;

    let mut knife_rel_pos = [0.0_f64; 3];
    let mut knife_rel_rot = [0.0_f64; 3];
    let mut handle_a = 0.0_f64;
    let mut handle_b = 0.0_f64;

    // 1. Pullout Animation (Arm sweeps up + knife snaps into place)
    if let Some(p) = pullout_t {
        let ease = 1.0 - (1.0 - p).powi(3);
        arm_off[1] -= (1.0 - ease) * 0.26;
        arm_rx += (1.0 - ease) * 0.85;
        match spec.family {
            KnifeFamily::Karambit => knife_rel_rot[0] += (1.0 - ease) * TAU,
            KnifeFamily::Butterfly => {
                let open = ((1.0 - p) * PI).sin();
                handle_a = -open * 2.65;
                handle_b = open * 2.65;
                arm_rz += open * 0.45;
                knife_rel_rot[2] += (1.0 - ease) * PI;
            }
            KnifeFamily::Bayonet => knife_rel_rot[0] += (1.0 - ease) * TAU * 0.75,
        }
    }

    // 2. Blender-Style Keyframed Inspect Animations (`F` key!) — ARM + WRIST + KNIFE MOVE TOGETHER!
    if let Some(t) = inspect_t {
        let kf = match spec.family {
            KnifeFamily::Karambit => {
                const KEYS: [RigKeyframe; 5] = [
                    RigKeyframe { t: 0.00, arm_pos: [0.0, 0.0, 0.0], arm_rot: [0.0, 0.0, 0.0], knife_pos: [0.0; 3], knife_rot: [0.0; 3], handle_a: 0.0, handle_b: 0.0 },
                    RigKeyframe { t: 0.16, arm_pos: [-0.07, 0.06, -0.02], arm_rot: [0.22, 0.35, -0.35], knife_pos: [0.0; 3], knife_rot: [0.8, 0.0, 0.0], handle_a: 0.0, handle_b: 0.0 },
                    RigKeyframe { t: 0.62, arm_pos: [-0.09, 0.08, -0.03], arm_rot: [-0.15, 0.55, -0.20], knife_pos: [0.0; 3], knife_rot: [TAU * 2.5, 0.0, 0.0], handle_a: 0.0, handle_b: 0.0 },
                    RigKeyframe { t: 0.84, arm_pos: [-0.06, 0.04, -0.01], arm_rot: [0.18, 0.75, -0.42], knife_pos: [0.0; 3], knife_rot: [TAU * 2.5 + 0.25, 0.0, 0.0], handle_a: 0.0, handle_b: 0.0 },
                    RigKeyframe { t: 1.00, arm_pos: [0.0, 0.0, 0.0], arm_rot: [0.0, 0.0, 0.0], knife_pos: [0.0; 3], knife_rot: [TAU * 2.5, 0.0, 0.0], handle_a: 0.0, handle_b: 0.0 },
                ];
                eval_track(&KEYS, t)
            }
            KnifeFamily::Butterfly => {
                const KEYS: [RigKeyframe; 6] = [
                    RigKeyframe { t: 0.00, arm_pos: [0.0, 0.0, 0.0], arm_rot: [0.0, 0.0, 0.0], knife_pos: [0.0; 3], knife_rot: [0.0; 3], handle_a: 0.0, handle_b: 0.0 },
                    RigKeyframe { t: 0.18, arm_pos: [0.03, 0.05, -0.02], arm_rot: [0.25, 0.20, -0.55], knife_pos: [0.0; 3], knife_rot: [0.0, 0.0, 1.4], handle_a: 2.75, handle_b: -2.75 },
                    RigKeyframe { t: 0.44, arm_pos: [-0.11, 0.08, -0.03], arm_rot: [-0.20, 0.50, 0.45], knife_pos: [0.0; 3], knife_rot: [0.0, 0.0, TAU], handle_a: -2.75, handle_b: 2.75 },
                    RigKeyframe { t: 0.70, arm_pos: [-0.02, 0.06, -0.02], arm_rot: [0.28, 0.35, -0.45], knife_pos: [0.0; 3], knife_rot: [0.0, 0.0, TAU * 1.85], handle_a: 2.4, handle_b: -2.4 },
                    RigKeyframe { t: 0.86, arm_pos: [-0.05, 0.03, -0.01], arm_rot: [0.10, 0.45, -0.15], knife_pos: [0.0; 3], knife_rot: [0.0, 0.0, TAU * 2.0], handle_a: 0.0, handle_b: 0.0 },
                    RigKeyframe { t: 1.00, arm_pos: [0.0, 0.0, 0.0], arm_rot: [0.0, 0.0, 0.0], knife_pos: [0.0; 3], knife_rot: [0.0, 0.0, TAU * 2.0], handle_a: 0.0, handle_b: 0.0 },
                ];
                eval_track(&KEYS, t)
            }
            KnifeFamily::Bayonet => {
                const KEYS: [RigKeyframe; 6] = [
                    RigKeyframe { t: 0.00, arm_pos: [0.0, 0.0, 0.0], arm_rot: [0.0, 0.0, 0.0], knife_pos: [0.0; 3], knife_rot: [0.0; 3], handle_a: 0.0, handle_b: 0.0 },
                    RigKeyframe { t: 0.14, arm_pos: [-0.03, -0.05, 0.0], arm_rot: [0.35, 0.15, -0.10], knife_pos: [0.0; 3], knife_rot: [0.0; 3], handle_a: 0.0, handle_b: 0.0 },
                    RigKeyframe { t: 0.36, arm_pos: [-0.07, 0.06, -0.02], arm_rot: [-0.30, 0.40, -0.25], knife_pos: [0.0, 0.16, 0.0], knife_rot: [PI, 0.0, 0.0], handle_a: 0.0, handle_b: 0.0 },
                    RigKeyframe { t: 0.58, arm_pos: [-0.06, -0.04, -0.01], arm_rot: [0.22, 0.45, -0.20], knife_pos: [0.0, 0.0, 0.0], knife_rot: [TAU, 0.0, 0.0], handle_a: 0.0, handle_b: 0.0 },
                    RigKeyframe { t: 0.80, arm_pos: [-0.06, 0.04, -0.02], arm_rot: [0.10, 0.85, -0.35], knife_pos: [0.0; 3], knife_rot: [TAU, 0.0, 0.0], handle_a: 0.0, handle_b: 0.0 },
                    RigKeyframe { t: 1.00, arm_pos: [0.0, 0.0, 0.0], arm_rot: [0.0, 0.0, 0.0], knife_pos: [0.0; 3], knife_rot: [TAU, 0.0, 0.0], handle_a: 0.0, handle_b: 0.0 },
                ];
                eval_track(&KEYS, t)
            }
        };
        arm_off = add3(arm_off, kf.arm_pos);
        arm_rx += kf.arm_rot[0];
        arm_ry += kf.arm_rot[1];
        arm_rz += kf.arm_rot[2];
        knife_rel_pos = kf.knife_pos;
        knife_rel_rot = kf.knife_rot;
        handle_a = kf.handle_a;
        handle_b = kf.handle_b;
    }

    // 3. Aggressive Diagonal Arm + Wrist Slash Animation (Left Click)
    if let Some(s) = slash_t {
        let arc = (s * PI).sin();
        let dir = if slash_alt { 1.0 } else { -1.0 };
        arm_off[0] -= arc * 0.30 * dir;
        arm_off[1] -= arc * 0.07;
        arm_off[2] += arc * 0.14;
        arm_rx += arc * 1.10;
        arm_rz += arc * 1.25 * dir;
        if spec.family == KnifeFamily::Butterfly {
            handle_a = arc * 0.35;
            handle_b = -arc * 0.35;
        }
    }

    let arm_vs = ViewSpace {
        origin: cam.position,
        right,
        up,
        fwd,
        offset: arm_off,
        rx: arm_rx,
        ry: arm_ry,
        rz: arm_rz,
        scale: user_scale,
    };

    let vs = ViewSpace {
        origin: cam.position,
        right,
        up,
        fwd,
        offset: add3(arm_off, knife_rel_pos),
        rx: arm_rx + knife_rel_rot[0],
        ry: arm_ry + knife_rel_rot[1],
        rz: arm_rz + knife_rel_rot[2],
        scale: user_scale,
    };

    let mut quads = Vec::with_capacity(420);
    let mut lines = Vec::with_capacity(96);

    // 1. Keyframed 3D Minecraft Arm + Wrist (moves 100% in sync with every inspect/pullout/slash!)
    build_animated_mc_arm(&arm_vs, &mut quads, &mut lines, max_q, max_l);

    // 2. Watertight 3D Knife Mesh gripped in the animated hand
    let use_obj = state.get_bool("knife_vfx", "use_custom_obj", false);
    if !use_obj || !draw_loaded_obj_if_present(model_id, &vs, spec, &mut quads, max_q) {
        match spec.family {
            KnifeFamily::Karambit => build_karambit(&vs, spec, &mut quads, &mut lines, max_q, max_l),
            KnifeFamily::Butterfly => build_butterfly(
                &vs, spec, handle_a, handle_b, &mut quads, &mut lines, max_q, max_l,
            ),
            KnifeFamily::Bayonet => build_bayonet(&vs, spec, &mut quads, &mut lines, max_q, max_l),
        }
    }

    // 4. Crisp 3D Slash Arc Trail during Attack!
    if show_trail {
        if let Some(s) = slash_t {
            let alpha = ((1.0 - s) * 215.0).clamp(0.0, 215.0) as u32;
            let trail_col = with_alpha(spec.edge_glow, alpha);
            let dir = if slash_alt { 1.0 } else { -1.0 };
            let cam_vs = ViewSpace {
                origin: cam.position,
                right,
                up,
                fwd,
                offset: [0.0, -0.04, 0.56],
                rx: 0.0,
                ry: 0.0,
                rz: 0.0,
                scale: 1.0,
            };
            let arc_segs = 8usize;
            for i in 0..arc_segs {
                let u0 = i as f64 / arc_segs as f64;
                let u1 = (i + 1) as f64 / arc_segs as f64;
                let a0 = (-0.9 + u0 * 1.8) * dir;
                let a1 = (-0.9 + u1 * 1.8) * dir;
                let p0 = [a0.sin() * 0.30, a0.cos() * 0.14 - 0.06, 0.0];
                let p1 = [a1.sin() * 0.30, a1.cos() * 0.14 - 0.06, 0.0];
                cam_vs.push_line(&mut lines, max_l, p0, p1, trail_col, 3.2);
            }
        }
    }

    if !quads.is_empty() {
        let _ = event.draw.quads(&quads);
    }
    if !lines.is_empty() {
        let _ = event.draw.lines(&lines);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_all_15_knife_models_generate_valid_3d_geometry() {
        assert_eq!(KNIFE_MODELS.len(), 15);
        let vs = ViewSpace {
            origin: [0.0, 64.0, 0.0],
            right: [1.0, 0.0, 0.0],
            up: [0.0, 1.0, 0.0],
            fwd: [0.0, 0.0, 1.0],
            offset: [0.24, -0.18, 0.44],
            rx: 0.2,
            ry: -0.3,
            rz: -0.1,
            scale: 1.0,
        };
        let mut karambits = 0;
        let mut butterflies = 0;
        let mut bayonets = 0;
        for &id in &KNIFE_MODELS {
            let spec = spec_for(id);
            let mut quads = Vec::new();
            let mut lines = Vec::new();
            match spec.family {
                KnifeFamily::Karambit => {
                    karambits += 1;
                    build_karambit(&vs, spec, &mut quads, &mut lines, 300, 150);
                }
                KnifeFamily::Butterfly => {
                    butterflies += 1;
                    build_butterfly(&vs, spec, 1.2, -1.2, &mut quads, &mut lines, 300, 150);
                }
                KnifeFamily::Bayonet => {
                    bayonets += 1;
                    build_bayonet(&vs, spec, &mut quads, &mut lines, 300, 150);
                }
            }
            assert!(quads.len() >= 15, "{id} should emit solid 3D quads");
            assert!(!lines.is_empty(), "{id} should emit blade edge highlights");
        }
        assert_eq!((karambits, butterflies, bayonets), (5, 5, 5));
    }
}
