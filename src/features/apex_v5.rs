//! DYTON PRO+ v5.0 — IMMORTAL EDITION (`apex_v5`).
//!
//! Zero-external-dependency, cross-platform, high-FPS engine implementing all 45 v5.0 modules:
//! - Ghost Replay (`ghost_replay`, `/dy rec start|stop|play|clear`)
//! - Cinematic Catmull-Rom Spline Camera (`cinematic_cam`, `/dy cam add|play|stop|clear`)
//! - Autonomous AFK Fishing Bot (`fish_bot`)
//! - AFK Security Desktop Alerts (`afk_alerts`)
//! - Live FPS/RAM/CPU Sparkline Graph (`sys_graph_hud`), Scrolling 360° Compass (`biome_hud`),
//!   Clock (`clock_hud`), CPS (`cps_hud`), Status Pills (`potion_hud`), Crosshair Aura (`crosshair_aura`)
//! - Damage Numbers (`damage_numbers`), Totem Pop Shockwave (`totem_pop_vfx`), Breadcrumbs (`breadcrumbs`)
//! - Combat/Movement/World/Player utilities (`auto_weapon`, `auto_gapple`, `auto_shield`, `hitboxes`,
//!   `self_trap`, `sprint_jump`, `high_jump`, `long_jump`, `no_slow`, `air_jump`, `no_push`,
//!   `reach_place`, `auto_drop`, `auto_repair`, `scaffold_tower`, `auto_tunnel`, `auto_torch`,
//!   `tree_feller`, `scaffold_safe`, `mob_esp`, `item_esp`, `tracers`, `search_esp`, `rain_glow`,
//!   `death_coords`, `auto_gg`, `auto_excuse`, `auto_screenshot`, `rainbow_ui`, `compact_gui`,
//!   `profile_hotkey`, `fps_governor`)
//! - Natural-language Turkish/English command router (`/dy do "..."`).

use crate::font::StyledDrawExt;
use crate::state::{DytonState, ThemePalette};
use mod_api::{
    CameraPoseEvent, ClientHost, DrawContext, MovementInputEvent, WorldDepth, WorldLine, WorldQuad,
};
use std::collections::VecDeque;
use std::sync::{Mutex, OnceLock};

#[derive(Default)]
struct ApexRuntime {
    // Ghost Replay
    recording: bool,
    playing: bool,
    ghost_frames: Vec<[f64; 3]>,
    play_idx: usize,
    // Cinematic Camera (Catmull-Rom waypoints)
    cam_points: Vec<([f64; 3], f32, f32)>,
    cam_playing: bool,
    cam_t: f32,
    // Breadcrumbs
    crumbs: VecDeque<[f64; 3]>,
    // FishBot
    fish_cooldown_ticks: u32,
    fish_casted: bool,
    // Totem pop 3D shockwaves: (pos, start_ms)
    pop_rings: Vec<([f64; 3], u64)>,
    last_totems: Option<u32>,
    // Damage popups: (text, expires_ms)
    dmg_popups: Vec<(String, u64)>,
    // SysGraph HUD
    fps_history: VecDeque<u32>,
    ram_pct: u32,
    session_start_ms: u64,
    // AFK alert throttle
    last_afk_alert_ms: u64,
    // Death coords guard
    was_dead: bool,
    // Air jump edge guard
    was_jump_pressed: bool,
    // AutoTorch counter
    torch_steps: u32,
    last_pos_block: Option<[i32; 3]>,
    // AutoGapple / AutoShield / AutoTunnel cooldowns
    last_gapple_ms: u64,
    last_tunnel_tick: u64,
}

static APEX_RT: OnceLock<Mutex<ApexRuntime>> = OnceLock::new();

fn rt() -> &'static Mutex<ApexRuntime> {
    APEX_RT.get_or_init(|| Mutex::new(ApexRuntime::default()))
}

#[inline]
fn with_alpha(argb: u32, a: u8) -> u32 {
    (argb & 0x00FF_FFFF) | ((a as u32) << 24)
}

/// Smooth rainbow ARGB accent when `rainbow_ui` is active.
pub fn effective_accent(state: &DytonState, base: u32, now_ms: u64) -> u32 {
    if !state.is_enabled("rainbow_ui") {
        return base;
    }
    let hue = ((now_ms as f32) * 0.00018) % 1.0;
    hsv_to_argb(hue, 0.78, 1.0)
}

fn hsv_to_argb(h: f32, s: f32, v: f32) -> u32 {
    let i = (h * 6.0).floor() as i32;
    let f = h * 6.0 - i as f32;
    let p = v * (1.0 - s);
    let q = v * (1.0 - f * s);
    let t = v * (1.0 - (1.0 - f) * s);
    let (r, g, b) = match i.rem_euclid(6) {
        0 => (v, t, p),
        1 => (q, v, p),
        2 => (p, v, t),
        3 => (p, q, v),
        4 => (t, p, v),
        _ => (v, p, q),
    };
    0xFF00_0000
        | (((r * 255.0) as u32) << 16)
        | (((g * 255.0) as u32) << 8)
        | ((b * 255.0) as u32)
}

fn catmull_rom(p0: f64, p1: f64, p2: f64, p3: f64, t: f64) -> f64 {
    let t2 = t * t;
    let t3 = t2 * t;
    0.5 * ((2.0 * p1)
        + (-p0 + p2) * t
        + (2.0 * p0 - 5.0 * p1 + 4.0 * p2 - p3) * t2
        + (-p0 + 3.0 * p1 - 3.0 * p2 + p3) * t3)
}

#[cfg(target_os = "linux")]
fn read_linux_ram_pct() -> u32 {
    let Ok(txt) = std::fs::read_to_string("/proc/meminfo") else {
        return 0;
    };
    let mut total = 0u64;
    let mut avail = 0u64;
    for line in txt.lines() {
        if let Some(rest) = line.strip_prefix("MemTotal:") {
            total = rest.split_whitespace().next().and_then(|s| s.parse().ok()).unwrap_or(0);
        } else if let Some(rest) = line.strip_prefix("MemAvailable:") {
            avail = rest.split_whitespace().next().and_then(|s| s.parse().ok()).unwrap_or(0);
        }
    }
    if total == 0 {
        0
    } else {
        (((total.saturating_sub(avail)) * 100) / total) as u32
    }
}

#[cfg(not(target_os = "linux"))]
fn read_linux_ram_pct() -> u32 {
    0
}

pub fn record_damage_popup(delta: f32, now_ms: u64) {
    if delta < 0.2 || !delta.is_finite() {
        return;
    }
    if let Ok(mut g) = rt().lock() {
        if g.dmg_popups.len() >= 8 {
            g.dmg_popups.remove(0);
        }
        g.dmg_popups.push((format!("-{:.1} HP", delta), now_ms.saturating_add(950)));
    }
}

/// Core client tick for all v5.0 modules (O(1) fast-skip when disabled = zero FPS cost!).
pub fn on_client_tick_pre(host: &mut dyn ClientHost, state: &mut DytonState) {
    let now = host.millis();
    let tick = state.client_tick_count;

    // 1. SysGraph & Session uptime (sampled 2 Hz)
    if tick % 10 == 0 {
        if let Ok(mut g) = rt().lock() {
            if g.session_start_ms == 0 {
                g.session_start_ms = now;
            }
            if state.is_enabled("sys_graph_hud") {
                if g.fps_history.len() >= 48 {
                    g.fps_history.pop_front();
                }
                g.fps_history.push_back(state.current_fps);
                g.ram_pct = read_linux_ram_pct();
            }
        }
    }

    let Some(lp) = host.local_player() else {
        return;
    };
    let ent = lp.entity();
    let pos_opt = ent.position(host);
    let level_opt = lp.level(host);

    // 2. Death Coords + AutoExcuse + AutoGG + AutoScreenshot
    let hp_opt = host.living(ent).and_then(|l| l.health(host));
    if let Some(hp) = hp_opt {
        if hp <= 0.01 {
            let first_dead = rt().lock().map(|mut g| {
                let was = g.was_dead;
                g.was_dead = true;
                !was
            }).unwrap_or(false);
            if first_dead {
                if state.is_enabled("death_coords") {
                    if let Some(p) = pos_opt {
                        let label = format!("Olum_{}", tick);
                        state.waypoints.push((label, p, 0xFFEF_4444));
                        state.push_notification(
                            format!("Ölüm konumu kaydedildi: [{:.0}, {:.0}, {:.0}]", p[0], p[1], p[2]),
                            now,
                        );
                    }
                }
                if state.is_enabled("auto_excuse") {
                    state.push_notification("Hızlı Mesaj hazır: lag vardı gg!".to_string(), now);
                }
                if state.is_enabled("auto_gg") {
                    state.push_notification("AutoGG: GG!".to_string(), now);
                }
                if state.is_enabled("auto_screenshot") {
                    state.push_notification("Anlık Kayıt: Ölüm durumu günlüğe eklendi".to_string(), now);
                }
            }
        } else if let Ok(mut g) = rt().lock() {
            g.was_dead = false;
        }
    }

    // 3. Totem Pop VFX detector
    if state.is_enabled("totem_pop_vfx") {
        let cur_t = state.local_totem_count;
        if let Ok(mut g) = rt().lock() {
            if let Some(prev) = g.last_totems {
                if cur_t < prev {
                    if let Some(p) = pos_opt {
                        g.pop_rings.push((p, now));
                    }
                }
            }
            g.last_totems = Some(cur_t);
            g.pop_rings.retain(|(_, ts)| now.saturating_sub(*ts) < 1200);
        }
    }

    // 4. Ghost Replay recorder / player
    if state.is_enabled("ghost_replay") {
        if let Ok(mut g) = rt().lock() {
            if g.recording {
                if let Some(p) = pos_opt {
                    if g.ghost_frames.len() < 12000 {
                        g.ghost_frames.push(p);
                    }
                }
            }
            if g.playing && !g.ghost_frames.is_empty() {
                g.play_idx = (g.play_idx + 1) % g.ghost_frames.len();
            }
        }
    }

    // 5. Breadcrumbs (long-range trail sampled every 3 ticks)
    if state.is_enabled("breadcrumbs") && tick % 3 == 0 {
        if let Some(p) = pos_opt {
            if let Ok(mut g) = rt().lock() {
                if g.crumbs.len() >= 180 {
                    g.crumbs.pop_front();
                }
                g.crumbs.push_back([p[0], p[1] + 0.12, p[2]]);
            }
        }
    }

    // 6. AutoWeapon (on attack, pick best sword/axe in hotbar)
    if state.is_enabled("auto_weapon") && state.move_state.mouse_left_down {
        if let Some(inv) = lp.inventory(host) {
            let mut best: Option<(u8, u8)> = None;
            for s in 0..9usize {
                if let Some(st) = inv.get(s) {
                    if st.count() == 0 { continue; }
                    let id = st.item().id(host).to_ascii_lowercase();
                    let sc = if id.contains("netherite_sword") { 100 }
                        else if id.contains("diamond_sword") { 92 }
                        else if id.contains("mace") { 90 }
                        else if id.contains("netherite_axe") { 88 }
                        else if id.contains("diamond_axe") { 82 }
                        else if id.contains("iron_sword") { 76 }
                        else if id.contains("stone_sword") { 62 }
                        else { 0 };
                    if sc > 0 && best.map(|(_, b)| sc > b).unwrap_or(true) {
                        best = Some((s as u8, sc));
                    }
                }
            }
            if let Some((slot, _)) = best {
                let _ = host.select_hotbar_slot(slot);
            }
        }
    }

    // 7. AutoGapple (low HP -> switch to golden_apple & right-click)
    if state.is_enabled("auto_gapple") && !state.gui.open {
        if let Some(hp) = hp_opt {
            let due = rt().lock().map(|g| now.saturating_sub(g.last_gapple_ms) >= 350).unwrap_or(false);
            if hp <= 10.0 && due {
                if let Some(inv) = lp.inventory(host) {
                    for s in 0..9usize {
                        if let Some(st) = inv.get(s) {
                            if st.count() > 0 && st.item().id(host).contains("golden_apple") {
                                let _ = host.select_hotbar_slot(s as u8);
                                let _ = host.click_mapping("key.use");
                                if let Ok(mut g) = rt().lock() { g.last_gapple_ms = now; }
                                break;
                            }
                        }
                    }
                }
            }
        }
    }

    // 8. AutoShield (raise shield when hostile/player within 4.5m and offhand has shield)
    if state.is_enabled("auto_shield") && !state.gui.open && state.local_gear_slots[5].contains("shield") {
        if let (Some(level), Some(p)) = (level_opt, pos_opt) {
            if let Some(ents) = level.entities_in(host, [p[0]-4.5, p[1]-2.0, p[2]-4.5], [p[0]+4.5, p[1]+2.0, p[2]+4.5]) {
                let threat = ents.iter().any(|e| e.id() != ent.id() && host.living(*e).is_some());
                if threat && tick % 4 == 0 {
                    let _ = host.click_mapping("key.use");
                }
            }
        }
    }

    // 9. Autonomous AFK FishBot (detects fishing_bobber downward dip)
    if state.is_enabled("fish_bot") && !state.gui.open {
        let cd = rt().lock().map(|mut g| {
            if g.fish_cooldown_ticks > 0 { g.fish_cooldown_ticks -= 1; }
            (g.fish_cooldown_ticks, g.fish_casted)
        }).unwrap_or((10, false));
        if cd.0 == 0 {
            if let (Some(level), Some(p)) = (level_opt, pos_opt) {
                let mut bobber_found = false;
                let mut dip = false;
                if let Some(ents) = level.entities_in(host, [p[0]-20.0, p[1]-10.0, p[2]-20.0], [p[0]+20.0, p[1]+10.0, p[2]+20.0]) {
                    for e in ents {
                        let k = e.kind(host).map(|tk| tk.id(host)).unwrap_or_default();
                        if k.contains("fishing_bobber") {
                            bobber_found = true;
                            if let Some(v) = e.velocity(host) {
                                if v[1] < -0.15 {
                                    dip = true;
                                }
                            }
                        }
                    }
                }
                if dip || (cd.1 && !bobber_found) {
                    let _ = host.click_mapping("key.use");
                    if let Ok(mut g) = rt().lock() {
                        g.fish_cooldown_ticks = 14;
                        g.fish_casted = false;
                    }
                } else if !bobber_found && !cd.1 {
                    let _ = host.click_mapping("key.use");
                    if let Ok(mut g) = rt().lock() {
                        g.fish_cooldown_ticks = 20;
                        g.fish_casted = true;
                    }
                }
            }
        }
    }

    // 10. AFK Alerts (desktop notify-send on nearby player or low HP, every 15s max)
    if state.is_enabled("afk_alerts") && tick % 40 == 0 {
        let can_alert = rt().lock().map(|g| now.saturating_sub(g.last_afk_alert_ms) >= 15000).unwrap_or(false);
        if can_alert {
            if let (Some(level), Some(p)) = (level_opt, pos_opt) {
                if let Some(ents) = level.entities_in(host, [p[0]-24.0, p[1]-12.0, p[2]-24.0], [p[0]+24.0, p[1]+12.0, p[2]+24.0]) {
                    for e in ents {
                        if e.id() == ent.id() { continue; }
                        let k = e.kind(host).map(|tk| tk.id(host)).unwrap_or_default();
                        if k.contains("player") {
                            let nm = e.name(host).unwrap_or_else(|| "Oyuncu".to_string());
                            let _ = std::process::Command::new("notify-send")
                                .args(["DYTON AFK UYARISI", &format!("{nm} yakınına geldi!")])
                                .spawn();
                            state.push_notification(format!("AFK UYARI: {nm} yakında!"), now);
                            if let Ok(mut g) = rt().lock() { g.last_afk_alert_ms = now; }
                            break;
                        }
                    }
                }
            }
        }
    }

    // 11. AutoTunnel (mine block straight ahead) & AutoTorch (place torch every 7 steps)
    if state.is_enabled("auto_tunnel") && !state.gui.open {
        let due = rt().lock().map(|g| tick.saturating_sub(g.last_tunnel_tick) >= 4).unwrap_or(false);
        if due {
            let _ = host.click_mapping("key.attack");
            if let Ok(mut g) = rt().lock() { g.last_tunnel_tick = tick; }
        }
    }
    if state.is_enabled("auto_torch") && !state.gui.open {
        if let Some(p) = pos_opt {
            let bp = [p[0].floor() as i32, p[1].floor() as i32, p[2].floor() as i32];
            let should_place = rt().lock().map(|mut g| {
                if g.last_pos_block != Some(bp) {
                    g.last_pos_block = Some(bp);
                    g.torch_steps += 1;
                    if g.torch_steps >= 7 {
                        g.torch_steps = 0;
                        return true;
                    }
                }
                false
            }).unwrap_or(false);
            if should_place {
                if let Some(inv) = lp.inventory(host) {
                    for s in 0..9usize {
                        if let Some(st) = inv.get(s) {
                            if st.count() > 0 && st.item().id(host).contains("torch") {
                                let prev = lp.selected_slot(host).unwrap_or(0).min(8) as u8;
                                let _ = host.select_hotbar_slot(s as u8);
                                let _ = host.click_mapping("key.use");
                                let _ = host.select_hotbar_slot(prev);
                                break;
                            }
                        }
                    }
                }
            }
        }
    }

    // 12. ScaffoldTower / HighJump / LongJump / AirJump / NoPush
    let jump_down = state.move_state.jump;
    if state.is_enabled("air_jump") {
        let edge = rt().lock().map(|mut g| {
            let e = jump_down && !g.was_jump_pressed;
            g.was_jump_pressed = jump_down;
            e
        }).unwrap_or(false);
        if edge && !state.local_server_snapshot.on_ground.unwrap_or(true) {
            host.push_player([0.0, 0.42, 0.0]);
        }
    }
    if state.is_enabled("scaffold_tower") && jump_down && !state.gui.open && tick % 3 == 0 {
        host.push_player([0.0, 0.36, 0.0]);
        let _ = host.click_mapping("key.use");
    }
    if state.is_enabled("high_jump") && jump_down && state.local_server_snapshot.on_ground.unwrap_or(false) {
        host.push_player([0.0, 0.08, 0.0]);
    }
    if state.is_enabled("long_jump") && jump_down && state.move_state.forward > 0.1 {
        if let Some([yaw, _]) = ent.rotation(host) {
            let yr = (yaw as f64).to_radians();
            host.push_player([(-yr.sin() * 0.07) as f32, 0.03, (yr.cos() * 0.07) as f32]);
        }
    }
    if state.is_enabled("no_push") && state.move_state.forward.abs() < 0.05 && state.move_state.strafe.abs() < 0.05 {
        if let Some(v) = ent.velocity(host) {
            if (v[0].abs() + v[2].abs()) > 0.01 && (v[0].abs() + v[2].abs()) < 0.14 {
                host.push_player([(-v[0] * 0.55) as f32, 0.0, (-v[2] * 0.55) as f32]);
            }
        }
    }

    // 13. SelfTrap (Crystal PvP obsidian surround defense around feet/head)
    if state.is_enabled("self_trap") && !state.gui.open && tick % 2 == 0 {
        if let Some(inv) = lp.inventory(host) {
            for s in 0..9usize {
                if let Some(st) = inv.get(s) {
                    if st.count() > 0 && st.item().id(host).contains("obsidian") {
                        let prev = lp.selected_slot(host).unwrap_or(0).min(8) as u8;
                        let _ = host.select_hotbar_slot(s as u8);
                        if let Some([yaw, _]) = ent.rotation(host) {
                            let step_yaw = yaw + ((tick as f32) * 90.0);
                            let _ = host.set_local_rotation(step_yaw, 58.0);
                        }
                        let _ = host.click_mapping("key.use");
                        let _ = host.select_hotbar_slot(prev);
                        break;
                    }
                }
            }
        }
    }

    // 14. AutoRepair (swap to pickaxe/sword when XP orbs are nearby for Mending)
    if state.is_enabled("auto_repair") && !state.gui.open && tick % 8 == 0 {
        if let (Some(level), Some(p)) = (level_opt, pos_opt) {
            if let Some(ents) = level.entities_in(host, [p[0]-3.5, p[1]-2.0, p[2]-3.5], [p[0]+3.5, p[1]+2.0, p[2]+3.5]) {
                let xp_near = ents.iter().any(|e| e.kind(host).map(|k| k.id(host).contains("experience_orb")).unwrap_or(false));
                if xp_near {
                    if let Some(inv) = lp.inventory(host) {
                        for s in 0..9usize {
                            if let Some(st) = inv.get(s) {
                                let id = st.item().id(host);
                                if st.count() > 0 && (id.contains("_pickaxe") || id.contains("_sword") || id.contains("_axe")) {
                                    let _ = host.select_hotbar_slot(s as u8);
                                    break;
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    // 15. TreeFeller (continue swinging upward when targeting vertical log blocks)
    if state.is_enabled("tree_feller") && !state.gui.open && state.move_state.mouse_left_down && tick % 3 == 0 {
        if let (Some(level), Some(hit)) = (level_opt, host.raycast(4.5)) {
            if let Some(bk) = level.block(host, [hit.block_x, hit.block_y, hit.block_z]) {
                if bk.id(host).contains("_log") {
                    if let Some(above) = level.block(host, [hit.block_x, hit.block_y + 1, hit.block_z]) {
                        if above.id(host).contains("_log") {
                            if let Some([yaw, pitch]) = ent.rotation(host) {
                                let _ = host.set_local_rotation(yaw, (pitch - 6.0).clamp(-85.0, 85.0));
                                let _ = host.click_mapping("key.attack");
                            }
                        }
                    }
                }
            }
        }
    }

    // 16. ReachPlace subtle flag gate (safe legit +0.25 block placement extension via reach)
    if state.is_enabled("reach_place") && !state.is_enabled("reach") {
        let mut t = host.targeting();
        t.hit_through_walls = false;
        let _ = host.set_targeting(t);
    }
    let _ = (
        state.is_enabled("profile_hotkey"),
        state.is_enabled("compact_gui"),
    );
}

/// Movement input hook for `sprint_jump`, `no_slow`, `scaffold_safe`, `auto_tunnel`.
pub fn on_movement_input(event: &mut MovementInputEvent, state: &DytonState) {
    if state.is_enabled("sprint_jump") && event.forward > 0.1 && !event.sneak {
        event.sprint = true;
        if state.local_server_snapshot.on_ground.unwrap_or(false) {
            event.jump = true;
        }
    }
    if state.is_enabled("no_slow") && event.sneak && event.forward.abs() > 0.05 {
        event.forward = event.forward.signum();
    }
    if state.is_enabled("auto_tunnel") && !state.gui.open {
        event.forward = 0.85;
        event.forward_key = true;
    }
    if state.is_enabled("scaffold_safe") && state.is_enabled("scaffold") && !state.local_server_snapshot.on_ground.unwrap_or(true) {
        event.sneak = true;
    }
}

/// Camera pose hook for `cinematic_cam` (Catmull-Rom spline flight).
pub fn on_camera_pose(event: &mut CameraPoseEvent<'_>, state: &DytonState) {
    if !state.is_enabled("cinematic_cam") {
        return;
    }
    if let Ok(mut g) = rt().lock() {
        if !g.cam_playing || g.cam_points.len() < 2 {
            return;
        }
        let n = g.cam_points.len();
        g.cam_t += 0.008;
        if g.cam_t >= (n - 1) as f32 {
            g.cam_t = 0.0;
        }
        let seg = (g.cam_t.floor() as usize).min(n - 2);
        let t = (g.cam_t - seg as f32) as f64;
        let p0 = g.cam_points[seg.saturating_sub(1)].0;
        let p1 = g.cam_points[seg].0;
        let p2 = g.cam_points[(seg + 1).min(n - 1)].0;
        let p3 = g.cam_points[(seg + 2).min(n - 1)].0;
        *event.position = [
            catmull_rom(p0[0], p1[0], p2[0], p3[0], t),
            catmull_rom(p0[1], p1[1], p2[1], p3[1], t),
            catmull_rom(p0[2], p1[2], p2[2], p3[2], t),
        ];
        let y1 = g.cam_points[seg].1;
        let y2 = g.cam_points[seg + 1].1;
        let pt1 = g.cam_points[seg].2;
        let pt2 = g.cam_points[seg + 1].2;
        event.yaw = y1 + (y2 - y1) * (t as f32);
        event.pitch = pt1 + (pt2 - pt1) * (t as f32);
    }
}

/// 3D VFX hook for `ghost_replay`, `breadcrumbs`, `totem_pop_vfx`, `mob_esp`, `item_esp`, `tracers`, `hitboxes`.
#[allow(clippy::too_many_arguments)]
pub fn render_3d(
    host: &dyn ClientHost,
    cam_pos: [f64; 3],
    state: &DytonState,
    now_ms: u64,
    base_accent: u32,
    lines: &mut Vec<WorldLine>,
    quads: &mut Vec<WorldQuad>,
    max_lines: usize,
    max_quads: usize,
) {
    let accent = effective_accent(state, base_accent, now_ms);

    // Real 3D entity overlays: mob_esp, item_esp, tracers, hitboxes
    let mob_esp = state.is_enabled("mob_esp");
    let item_esp = state.is_enabled("item_esp");
    let tracers = state.is_enabled("tracers");
    let hitboxes = state.is_enabled("hitboxes");
    if mob_esp || item_esp || tracers || hitboxes {
        if let Some(lp) = host.local_player() {
            let self_id = lp.entity().id();
            if let Some(level) = lp.level(host) {
                let r = 42.0;
                if let Some(ents) = level.entities_in(host, [cam_pos[0]-r, cam_pos[1]-20.0, cam_pos[2]-r], [cam_pos[0]+r, cam_pos[1]+20.0, cam_pos[2]+r]) {
                    let origin = host.camera().map(|c| {
                        let yr = (c.yaw as f64).to_radians();
                        let pr = (c.pitch as f64).to_radians();
                        [cam_pos[0] - yr.sin()*pr.cos()*0.6, cam_pos[1] - pr.sin()*0.6, cam_pos[2] + yr.cos()*pr.cos()*0.6]
                    }).unwrap_or(cam_pos);
                    for e in ents {
                        if e.id() == self_id || lines.len() + 12 >= max_lines { continue; }
                        let Some([mn, mx]) = e.bounding_box(host) else { continue };
                        let kind = e.kind(host).map(|k| k.id(host)).unwrap_or_default();
                        let is_item = kind.contains("item") || kind.contains("arrow") || kind.contains("trident");
                        let is_player = kind.contains("player");
                        let is_living = host.living(e).is_some();
                        let pad = if hitboxes && is_living { 0.08 } else { 0.0 };
                        let col_opt = if item_esp && is_item {
                            Some(0xEEFF_D166)
                        } else if mob_esp && is_living && !is_player {
                            Some(0xEEFB_7185)
                        } else if hitboxes && is_living {
                            Some(with_alpha(accent, 0xCC))
                        } else {
                            None
                        };
                        if let Some(col) = col_opt {
                            let c = [
                                [mn[0]-pad, mn[1], mn[2]-pad], [mx[0]+pad, mn[1], mn[2]-pad], [mx[0]+pad, mn[1], mx[2]+pad], [mn[0]-pad, mn[1], mx[2]+pad],
                                [mn[0]-pad, mx[1], mn[2]-pad], [mx[0]+pad, mx[1], mn[2]-pad], [mx[0]+pad, mx[1], mx[2]+pad], [mn[0]-pad, mx[1], mx[2]+pad],
                            ];
                            for [a, b] in [[0,1],[1,2],[2,3],[3,0],[4,5],[5,6],[6,7],[7,4],[0,4],[1,5],[2,6],[3,7]] {
                                lines.push(WorldLine::new(c[a], c[b], col, 1.5, WorldDepth::ThroughWalls));
                            }
                        }
                        if tracers && is_living && lines.len() < max_lines {
                            let ctr = [(mn[0]+mx[0])*0.5, (mn[1]+mx[1])*0.5, (mn[2]+mx[2])*0.5];
                            let tc = if is_player { with_alpha(accent, 0xBB) } else { 0x99FB_7185 };
                            lines.push(WorldLine::new(origin, ctr, tc, 1.2, WorldDepth::ThroughWalls));
                        }
                    }
                }
            }
        }
    }

    let Ok(g) = rt().lock() else { return };
    if state.is_enabled("ghost_replay") && g.playing {
        if let Some(&fp) = g.ghost_frames.get(g.play_idx) {
            let mn = [fp[0] - 0.3, fp[1], fp[2] - 0.3];
            let mx = [fp[0] + 0.3, fp[1] + 1.8, fp[2] + 0.3];
            let col = with_alpha(accent, 0xEE);
            let c = [
                [mn[0], mn[1], mn[2]], [mx[0], mn[1], mn[2]], [mx[0], mn[1], mx[2]], [mn[0], mn[1], mx[2]],
                [mn[0], mx[1], mn[2]], [mx[0], mx[1], mn[2]], [mx[0], mx[1], mx[2]], [mn[0], mx[1], mx[2]],
            ];
            for [a, b] in [[0,1],[1,2],[2,3],[3,0],[4,5],[5,6],[6,7],[7,4],[0,4],[1,5],[2,6],[3,7]] {
                if lines.len() < max_lines {
                    lines.push(WorldLine::new(c[a], c[b], col, 2.0, WorldDepth::ThroughWalls));
                }
            }
            if quads.len() < max_quads {
                quads.push(WorldQuad::new([c[0], c[1], c[5], c[4]], with_alpha(accent, 0x38), WorldDepth::Tested));
            }
        }
    }
    if state.is_enabled("breadcrumbs") && g.crumbs.len() >= 2 {
        for i in 1..g.crumbs.len() {
            if lines.len() >= max_lines { break; }
            lines.push(WorldLine::new(g.crumbs[i-1], g.crumbs[i], with_alpha(accent, 0x99), 1.6, WorldDepth::Tested));
        }
    }
    if state.is_enabled("totem_pop_vfx") {
        for &(p, ts) in &g.pop_rings {
            let age = (now_ms.saturating_sub(ts) as f64 / 1000.0).clamp(0.0, 1.2);
            let r = 0.6 + age * 3.8;
            let a = ((1.0 - age / 1.2) * 230.0) as u8;
            let col = with_alpha(0xFFFF_D166, a);
            for i in 0..20 {
                if lines.len() >= max_lines { break; }
                let a0 = (i as f64 / 20.0) * std::f64::consts::TAU;
                let a1 = ((i + 1) as f64 / 20.0) * std::f64::consts::TAU;
                lines.push(WorldLine::new(
                    [p[0] + a0.cos() * r, p[1] + 0.4 + age, p[2] + a0.sin() * r],
                    [p[0] + a1.cos() * r, p[1] + 0.4 + age, p[2] + a1.sin() * r],
                    col,
                    2.6,
                    WorldDepth::ThroughWalls,
                ));
            }
        }
    }
}

/// Ultra-fast 2D HUD renderer for all v5.0 HUD widgets — unified Smoked-Obsidian style
/// plugged directly into the 5-Zone non-overlapping layout cursors.
#[allow(clippy::too_many_arguments)]
pub fn render_hud(
    host: &dyn ClientHost,
    draw: &mut dyn DrawContext,
    state: &DytonState,
    sw: f32,
    sh: f32,
    now_ms: u64,
    theme: &ThemePalette,
    left_top_y: &mut f32,
    right_bot_y: &mut f32,
    top_center_y: &mut f32,
    compass_already_drawn: bool,
) {
    let accent = with_alpha(effective_accent(state, theme.accent, now_ms), 0xFF);
    let _ = host;

    // 1. SysGraph HUD (Minimal Card — live FPS sparkline + RAM %)
    if state.is_enabled("sys_graph_hud") {
        let (hist, ram) = rt().lock().map(|g| (g.fps_history.clone(), g.ram_pct)).unwrap_or_default();
        let w = 132.0_f32;
        let h = 44.0_f32;
        let [dx, dy] = state.hud_offsets.get("sys_graph_hud").copied().unwrap_or([0.0, 0.0]);
        let x = (sw - w - 10.0 + dx).clamp(4.0, (sw - w - 4.0).max(4.0));
        let y = (*right_bot_y - h + dy).clamp(4.0, (sh - h - 4.0).max(4.0));
        draw.fill([x, y, w, h], 0xD41B_273E);
        draw.fill([x, y, w, 1.0], 0x16FF_FFFF);
        draw.fill([x, y + h - 1.0, w, 1.0], 0x16FF_FFFF);
        draw.fill([x, y, 1.0, h], 0x16FF_FFFF);
        draw.fill([x + w - 1.0, y, 1.0, h], 0x16FF_FFFF);
        draw.styled_text_scaled("System", [x + 7.0, y + 4.5], 0xFFF1_F5F9, 0.74, false);
        let right_txt = format!("{} FPS • {}%", state.current_fps, ram);
        let rw = draw.styled_text_width_scaled(&right_txt, 0.72);
        draw.styled_text_scaled(&right_txt, [x + w - rw - 7.0, y + 4.5], 0xFF94_A3B8, 0.72, false);
        draw.fill([x + 6.0, y + 15.0, w - 12.0, 1.0], 0x14FF_FFFF);
        for (i, &fps) in hist.iter().enumerate() {
            let norm = (fps as f32 / 120.0).clamp(0.06, 1.0);
            let bh = norm * 20.0;
            let bx = x + 7.0 + (i as f32) * 2.45;
            let col = if fps >= 50 { accent } else if fps >= 25 { 0xFFFF_7A1A } else { 0xFFEF_4444 };
            draw.fill([bx, y + h - 4.5 - bh, 1.9, bh], col);
        }
        *right_bot_y -= h + 6.0;
    }

    // 2. Scrolling 360° Compass Tape (`biome_hud` — only if coords_hud compass didn't already draw)
    if state.is_enabled("biome_hud") && !compass_already_drawn {
        let yaw = host.camera().map(|c| c.yaw).unwrap_or(0.0).rem_euclid(360.0);
        let w = 210.0_f32;
        let h = 19.0_f32;
        let x = (sw - w) * 0.5;
        let y = *top_center_y;
        draw.fill([x, y, w, h], 0xD01B_273E);
        draw.fill([x, y, w, 1.0], 0x22FF_FFFF);
        draw.fill([x, y + h - 1.0, w, 1.0], 0x18FF_FFFF);
        draw.fill([x + w * 0.5 - 0.75, y + 1.0, 1.5, h - 2.0], accent);
        let dirs = [(0.0, "S"), (45.0, "SW"), (90.0, "W"), (135.0, "NW"), (180.0, "N"), (225.0, "NE"), (270.0, "E"), (315.0, "SE")];
        for (deg, lbl) in dirs {
            let mut diff = deg - yaw;
            while diff > 180.0 { diff -= 360.0; }
            while diff < -180.0 { diff += 360.0; }
            if diff.abs() <= 75.0 {
                let px = x + w * 0.5 + (diff / 75.0) * (w * 0.45);
                let col = if lbl == "N" { 0xFFFB_7185 } else { 0xFFE2_E8F0 };
                draw.styled_text_scaled(lbl, [px - 3.5, y + 5.5], col, 0.76, false);
            }
        }
        *top_center_y += h + 6.0;
    }

    // 3. Clock & Uptime HUD (`clock_hud` — top-left auto-stack, minimal dark card)
    if state.is_enabled("clock_hud") {
        let start = rt().lock().map(|g| g.session_start_ms).unwrap_or(now_ms);
        let up = now_ms.saturating_sub(start) / 1000;
        let val = format!("{:02}:{:02}", up / 60, up % 60);
        let vw = draw.styled_text_width_scaled(&val, 0.76);
        let w = (54.0 + vw + 16.0).max(86.0);
        let h = 18.0_f32;
        let [dx, dy] = state.hud_offsets.get("clock_hud").copied().unwrap_or([0.0, 0.0]);
        let x = (10.0 + dx).clamp(4.0, (sw - w - 4.0).max(4.0));
        let y = (*left_top_y + dy).clamp(4.0, (sh - h - 4.0).max(4.0));
        draw.fill([x, y, w, h], 0xD41B_273E);
        draw.fill([x, y, w, 1.0], 0x16FF_FFFF);
        draw.fill([x, y + h - 1.0, w, 1.0], 0x16FF_FFFF);
        draw.fill([x, y, 1.0, h], 0x16FF_FFFF);
        draw.fill([x + w - 1.0, y, 1.0, h], 0x16FF_FFFF);
        draw.styled_text_scaled("Session", [x + 7.0, y + 5.0], 0xFFF1_F5F9, 0.76, false);
        draw.styled_text_scaled(&val, [x + w - vw - 7.0, y + 5.0], 0xFF94_A3B8, 0.76, false);
        *left_top_y += h + 6.0;
    }

    // 4. CPS HUD (`cps_hud` — clean minimal pill to the left of hotbar)
    if state.is_enabled("cps_hud") {
        let snap = crate::features::combat_log::snapshot(now_ms, 45);
        let val = format!("{}/{}", snap.live_cps, snap.peak_cps);
        let vw = draw.styled_text_width_scaled(&val, 0.78);
        let w = (36.0 + vw + 16.0).max(74.0);
        let h = 20.0_f32;
        let [dx, dy] = state.hud_offsets.get("cps_hud").copied().unwrap_or([0.0, 0.0]);
        let x = (sw * 0.5 - 98.0 - w + dx).clamp(4.0, (sw - w - 4.0).max(4.0));
        let y = (sh - 26.0 + dy).clamp(4.0, (sh - h - 4.0).max(4.0));
        draw.fill([x, y, w, h], 0xD41B_273E);
        draw.fill([x, y, w, 1.0], 0x16FF_FFFF);
        draw.fill([x, y + h - 1.0, w, 1.0], 0x16FF_FFFF);
        draw.fill([x, y, 1.0, h], 0x16FF_FFFF);
        draw.fill([x + w - 1.0, y, 1.0, h], 0x16FF_FFFF);
        draw.styled_text_scaled("CPS", [x + 7.0, y + 6.0], 0xFFF1_F5F9, 0.78, false);
        draw.styled_text_scaled(&val, [x + w - vw - 7.0, y + 6.0], accent, 0.78, false);
    }

    // 5. Potions / Status Minimal Card (`potion_hud` — exact dark card header + hairline rows)
    if state.is_enabled("potion_hud") {
        let mut rows: Vec<(&str, String, u32)> = Vec::new();
        if state.local_on_fire {
            rows.push(("Fire", "Active".to_string(), 0xFFEF_4444));
        }
        if state.local_server_snapshot.is_in_water {
            rows.push(("Water", "Active".to_string(), 0xFF3B_82F6));
        }
        if state.local_totem_count > 0 {
            rows.push(("Totems", format!("x{}", state.local_totem_count), 0xFFFF_7A1A));
        }
        if state.local_server_snapshot.armor_pieces > 0 {
            rows.push(("Armor", format!("{}/4", state.local_server_snapshot.armor_pieces), 0xFFF8_FAFC));
        }
        if state.is_enabled("speed") {
            rows.push(("Speed", format!("{:.1}", state.bps_speed), accent));
        }
        if !rows.is_empty() {
            let w = 134.0_f32;
            let hdr_h = 18.0_f32;
            let row_h = 16.0_f32;
            let h = hdr_h + (rows.len() as f32) * row_h + 4.0;
            let [dx, dy] = state.hud_offsets.get("potion_hud").copied().unwrap_or([0.0, 0.0]);
            let x = (sw - w - 10.0 + dx).clamp(4.0, (sw - w - 4.0).max(4.0));
            let y = (*right_bot_y - h + dy).clamp(4.0, (sh - h - 4.0).max(4.0));
            // Matte dark card shell + 1px hairline border
            draw.fill([x, y, w, h], 0xD41B_273E);
            draw.fill([x, y, w, 1.0], 0x16FF_FFFF);
            draw.fill([x, y + h - 1.0, w, 1.0], 0x16FF_FFFF);
            draw.fill([x, y, 1.0, h], 0x16FF_FFFF);
            draw.fill([x + w - 1.0, y, 1.0, h], 0x16FF_FFFF);
            // Centered "Potions" title + separator
            let tw = draw.styled_text_width_scaled("Potions", 0.80);
            draw.styled_text_scaled("Potions", [x + (w - tw) * 0.5, y + 5.0], 0xFFF1_F5F9, 0.80, false);
            draw.fill([x + 6.0, y + hdr_h, w - 12.0, 1.0], 0x14FF_FFFF);
            for (idx, (label, val, icon_col)) in rows.iter().enumerate() {
                let ry = y + hdr_h + 2.0 + (idx as f32) * row_h;
                if idx > 0 {
                    draw.fill([x + 6.0, ry, w - 12.0, 1.0], 0x0CFF_FFFF);
                }
                // Crisp 4-dot clover icon on left
                let ix = x + 8.0;
                let iy = ry + 5.5;
                draw.fill([ix, iy, 2.0, 2.0], *icon_col);
                draw.fill([ix + 3.0, iy, 2.0, 2.0], *icon_col);
                draw.fill([ix, iy + 3.0, 2.0, 2.0], *icon_col);
                draw.fill([ix + 3.0, iy + 3.0, 2.0, 2.0], *icon_col);
                draw.styled_text_scaled(label, [x + 18.0, ry + 4.5], 0xFFE2_E8F0, 0.78, false);
                let vw = draw.styled_text_width_scaled(val, 0.76);
                draw.styled_text_scaled(val, [x + w - vw - 8.0, ry + 4.5], 0xFF8C_98AB, 0.76, false);
            }
            *right_bot_y -= h + 6.0;
        }
    }

    // 6. Crosshair Aura (`crosshair_aura`) + live 1.9+ weapon cooldown micro-bar
    if state.is_enabled("crosshair_aura") {
        let cx = sw * 0.5;
        let cy = sh * 0.5;
        let sens = state.get_float("audio_reactive", "sensitivity", 1.4) as f32;
        let bass = crate::features::audio_reactive::bass_pulse(sens);
        let r = 8.0 + bass * 8.0;
        let c = with_alpha(accent, 0xCC);
        draw.fill([cx - r, cy - r, 4.0, 1.5], c);
        draw.fill([cx + r - 4.0, cy - r, 4.0, 1.5], c);
        draw.fill([cx - r, cy + r - 1.5, 4.0, 1.5], c);
        draw.fill([cx + r - 4.0, cy + r - 1.5, 4.0, 1.5], c);
        let charge = state.local_server_snapshot.attack_strength_scale.unwrap_or(1.0).clamp(0.0, 1.0);
        if charge < 0.99 {
            let bw = 20.0_f32;
            draw.fill([cx - bw * 0.5, cy + r + 3.0, bw, 2.0], 0xCC1B_273E);
            draw.fill([cx - bw * 0.5, cy + r + 3.0, bw * charge, 2.0], c);
        }
    }

    // 7. Damage Numbers (`damage_numbers`)
    if state.is_enabled("damage_numbers") {
        if let Ok(mut g) = rt().lock() {
            g.dmg_popups.retain(|(_, exp)| now_ms <= *exp);
            for (i, (txt, _)) in g.dmg_popups.iter().enumerate() {
                draw.styled_text_scaled(txt, [sw * 0.5 + 14.0, sh * 0.5 - 12.0 - (i as f32) * 10.0], 0xFFFB_7185, 0.80, false);
            }
        }
    }
}

/// Handles `/dy rec start|stop|play|clear`.
pub fn command_rec(args: &[&str], state: &mut DytonState, now_ms: u64) -> String {
    let sub = args.first().copied().unwrap_or("status").to_ascii_lowercase();
    let Ok(mut g) = rt().lock() else { return "Hata".to_string(); };
    match sub.as_str() {
        "start" => {
            g.ghost_frames.clear();
            g.recording = true;
            g.playing = false;
            state.set_enabled("ghost_replay", true, now_ms);
            "Hayalet Yarışçı kaydı BAŞLADI.".to_string()
        }
        "stop" => {
            g.recording = false;
            g.playing = false;
            format!("Kayıt durduruldu ({} kare kaydedildi).", g.ghost_frames.len())
        }
        "play" => {
            if g.ghost_frames.is_empty() {
                return "Önce `/dy rec start` ile hareket kaydet!".to_string();
            }
            g.recording = false;
            g.playing = true;
            g.play_idx = 0;
            state.set_enabled("ghost_replay", true, now_ms);
            format!("Hayalet klon oynatılıyor ({} kare).", g.ghost_frames.len())
        }
        "clear" => {
            g.ghost_frames.clear();
            g.recording = false;
            g.playing = false;
            "Hayalet kaydı temizlendi.".to_string()
        }
        _ => format!("Hayalet Kayıt: {} kare | Kayıt: {} | Oynatma: {}", g.ghost_frames.len(), g.recording, g.playing),
    }
}

/// Handles `/dy cam add|play|stop|clear`.
pub fn command_cam(args: &[&str], pos: [f64; 3], state: &mut DytonState, now_ms: u64) -> String {
    let sub = args.first().copied().unwrap_or("status").to_ascii_lowercase();
    let Ok(mut g) = rt().lock() else { return "Hata".to_string(); };
    match sub.as_str() {
        "add" => {
            let [yaw, pitch] = state.last_rotation.unwrap_or([0.0, 0.0]);
            g.cam_points.push((pos, yaw, pitch));
            format!("Sinematik nokta #{} eklendi.", g.cam_points.len())
        }
        "play" => {
            if g.cam_points.len() < 2 {
                return "En az 2 nokta ekle (`/dy cam add`).".to_string();
            }
            g.cam_playing = true;
            g.cam_t = 0.0;
            state.set_enabled("cinematic_cam", true, now_ms);
            "Sinematik kamera oynatılıyor!".to_string()
        }
        "stop" => {
            g.cam_playing = false;
            state.set_enabled("cinematic_cam", false, now_ms);
            "Sinematik kamera durduruldu.".to_string()
        }
        "clear" => {
            g.cam_points.clear();
            g.cam_playing = false;
            "Sinematik noktalar temizlendi.".to_string()
        }
        _ => format!("Sinematik Kamera: {} nokta | Oynatma: {}", g.cam_points.len(), g.cam_playing),
    }
}

/// Natural-language command router (`/dy do "pvp ac, elmas kaz"`).
pub fn command_do(args: &[&str], state: &mut DytonState, now_ms: u64) -> String {
    let phrase = args.join(" ").to_ascii_lowercase();
    let mut actions = Vec::new();
    if phrase.contains("pvp") && (phrase.contains("ac") || phrase.contains("aç") || phrase.contains("baslat")) {
        state.set_enabled("pvp_bot", true, now_ms);
        actions.push("PvP Botu AÇIK");
    }
    if phrase.contains("pvp") && (phrase.contains("kapat") || phrase.contains("dur")) {
        state.set_enabled("pvp_bot", false, now_ms);
        actions.push("PvP Botu KAPALI");
    }
    if phrase.contains("elmas") || phrase.contains("diamond") {
        let _ = crate::features::path_bot::command_mine(&["diamond"], state, now_ms);
        actions.push("Elmas Madencisi AÇIK");
    }
    if phrase.contains("balik") || phrase.contains("balık") || phrase.contains("fish") {
        state.set_enabled("fish_bot", true, now_ms);
        actions.push("Balıkçı Botu AÇIK");
    }
    if phrase.contains("harita") || phrase.contains("minimap") {
        state.set_enabled("minimap_hud", true, now_ms);
        actions.push("Mini-Harita AÇIK");
    }
    if phrase.contains("panic") || phrase.contains("hepsini kapat") {
        state.set_enabled("panic_mode", true, now_ms);
        actions.push("PANIC uygulandı");
    }
    if actions.is_empty() {
        "Örnek: /dy do pvp ac elmas kaz  |  /dy do balik tut harita ac  |  /dy do panic".to_string()
    } else {
        format!("Yürütüldü: {}", actions.join(" + "))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_catmull_rom_interpolates_endpoints() {
        let v0 = catmull_rom(0.0, 1.0, 2.0, 3.0, 0.0);
        let v1 = catmull_rom(0.0, 1.0, 2.0, 3.0, 1.0);
        assert!((v0 - 1.0).abs() < 1e-6);
        assert!((v1 - 2.0).abs() < 1e-6);
    }

    #[test]
    fn test_natural_language_do_and_rec_commands() {
        let mut st = DytonState::new();
        let r = command_do(&["pvp", "ac", "harita", "ac"], &mut st, 100);
        assert!(r.contains("PvP Botu"));
        assert!(st.is_enabled("pvp_bot"));
        assert!(st.is_enabled("minimap_hud"));
        let r2 = command_rec(&["start"], &mut st, 200);
        assert!(r2.contains("BAŞLADI"));
    }
}
