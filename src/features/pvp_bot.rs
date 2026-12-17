//! DYTON PRO+ v3.0 — Autonomous PvP Bot Engine (`pvp_bot`).
//!
//! Full tactical combat state machine built on real Horizon 26.3 `mod_api` hooks:
//! - `Idle` -> `Approach` -> `StrafeCombat` -> `ShieldBreak` -> `RetreatHeal`
//! - Dynamic Circle Strafe with wall/lava/cliff hazard avoidance & direction flip
//! - 1.9+ attack cooldown sync + W-Tap sprint reset + Auto Shield Break (Axe -> Sword)
//! - Low-HP retreat with Golden Apple / Splash Healing Potion hotbar switching
//! - 3D tactical strafe ring + live Smoked-Obsidian HUD snapshot + `/dy pvp` commands.

use crate::math::{lerp_angle, wrap_degrees, Vec3d};
use crate::state::{DytonState, TargetSnapshot};
use mod_api::{
    ClientHost, EntityRef, LevelRef, MovementInputEvent, PlayerRef, WorldDepth, WorldLine,
    WorldQuad,
};
use std::sync::{Mutex, OnceLock};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BotPhase {
    Idle,
    Approach,
    StrafeCombat,
    ShieldBreak,
    RetreatHeal,
}

impl BotPhase {
    pub fn label(self) -> &'static str {
        match self {
            BotPhase::Idle => "ARAMA",
            BotPhase::Approach => "TAKIP",
            BotPhase::StrafeCombat => "STRAFE",
            BotPhase::ShieldBreak => "KALKAN KIR",
            BotPhase::RetreatHeal => "IYILES",
        }
    }

    pub fn accent_color(self) -> u32 {
        match self {
            BotPhase::Idle => 0xFF64_748B,
            BotPhase::Approach => 0xFF38_BDF8,
            BotPhase::StrafeCombat => 0xFF00_F5D4,
            BotPhase::ShieldBreak => 0xFFF5_9E0B,
            BotPhase::RetreatHeal => 0xFFFB_7185,
        }
    }
}

#[derive(Debug, Clone)]
pub struct PvpBotHudSnapshot {
    pub active: bool,
    pub phase: BotPhase,
    pub profile: String,
    pub target_name: String,
    pub target_hp: f32,
    pub target_max_hp: f32,
    pub target_dist: f64,
    pub target_pos: Option<[f64; 3]>,
    pub combat_range: f64,
    pub strafe_dir: f32,
    pub hits_landed: u32,
    pub heals_used: u32,
    pub forced_target: Option<String>,
}

impl Default for PvpBotHudSnapshot {
    fn default() -> Self {
        Self {
            active: false,
            phase: BotPhase::Idle,
            profile: "aggressive".to_string(),
            target_name: String::new(),
            target_hp: 0.0,
            target_max_hp: 20.0,
            target_dist: 0.0,
            target_pos: None,
            combat_range: 2.9,
            strafe_dir: 1.0,
            hits_landed: 0,
            heals_used: 0,
            forced_target: None,
        }
    }
}

#[derive(Debug, Clone, Copy, Default)]
struct BotMoveCommand {
    active: bool,
    forward: f32,
    strafe: f32,
    jump: bool,
    sprint: bool,
}

#[derive(Debug)]
struct PvpBotEngine {
    phase: BotPhase,
    strafe_dir: f32,
    strafe_flip_tick: u64,
    last_hit_ms: u64,
    last_heal_ms: u64,
    w_tap_ticks: u8,
    hits_landed: u32,
    heals_used: u32,
    forced_target: Option<String>,
    move_cmd: BotMoveCommand,
    snapshot: PvpBotHudSnapshot,
}

impl Default for PvpBotEngine {
    fn default() -> Self {
        Self {
            phase: BotPhase::Idle,
            strafe_dir: 1.0,
            strafe_flip_tick: 0,
            last_hit_ms: 0,
            last_heal_ms: 0,
            w_tap_ticks: 0,
            hits_landed: 0,
            heals_used: 0,
            forced_target: None,
            move_cmd: BotMoveCommand::default(),
            snapshot: PvpBotHudSnapshot::default(),
        }
    }
}

static PVP_BOT: OnceLock<Mutex<PvpBotEngine>> = OnceLock::new();

fn bot_lock() -> &'static Mutex<PvpBotEngine> {
    PVP_BOT.get_or_init(|| Mutex::new(PvpBotEngine::default()))
}

pub fn snapshot() -> PvpBotHudSnapshot {
    bot_lock()
        .lock()
        .map(|g| g.snapshot.clone())
        .unwrap_or_default()
}

/// Handles `/dy pvp <start|stop|mode|target|status>` commands.
pub fn handle_command(args: &str, state: &mut DytonState, now_ms: u64) -> String {
    let parts: Vec<&str> = args.split_whitespace().collect();
    let sub = parts.first().copied().unwrap_or("status").to_ascii_lowercase();
    match sub.as_str() {
        "start" | "on" => {
            state.set_enabled("pvp_bot", true, now_ms);
            "PvP Botu başlatıldı (GHOST PROTOCOL aktif).".to_string()
        }
        "stop" | "off" => {
            state.set_enabled("pvp_bot", false, now_ms);
            if let Ok(mut eng) = bot_lock().lock() {
                eng.phase = BotPhase::Idle;
                eng.move_cmd = BotMoveCommand::default();
                eng.snapshot.active = false;
            }
            "PvP Botu durduruldu.".to_string()
        }
        "mode" | "profile" => {
            let mode = parts.get(1).copied().unwrap_or("aggressive").to_ascii_lowercase();
            let valid = ["legit", "aggressive", "crystal", "tank"];
            if !valid.contains(&mode.as_str()) {
                return "Geçerli profiller: legit, aggressive, crystal, tank".to_string();
            }
            if let Some(m) = state.get_module_mut("pvp_bot") {
                if let Some(s) = m.settings.iter_mut().find(|s| s.key == "profile") {
                    s.value = crate::state::SettingValue::Enum {
                        value: mode.clone(),
                        options: valid.to_vec(),
                    };
                }
            }
            state.dirty_config = true;
            format!("PvP Bot profili '{}' olarak ayarlandı.", mode)
        }
        "target" => {
            let arg = parts.get(1).copied().unwrap_or("auto");
            if let Ok(mut eng) = bot_lock().lock() {
                if arg.eq_ignore_ascii_case("auto") || arg.eq_ignore_ascii_case("clear") {
                    eng.forced_target = None;
                    eng.snapshot.forced_target = None;
                    return "PvP Bot hedef kilidi temizlendi (otomatik tarama).".to_string();
                } else {
                    eng.forced_target = Some(arg.to_string());
                    eng.snapshot.forced_target = Some(arg.to_string());
                    return format!("PvP Bot hedef kilidi: '{}'", arg);
                }
            }
            "Hedef güncellenemedi.".to_string()
        }
        _ => {
            let snap = snapshot();
            if !state.is_enabled("pvp_bot") {
                return "PvP Botu KAPALI. Açmak için: /dy pvp start".to_string();
            }
            format!(
                "PvP Bot [{}] | Profil: {} | Hedef: {} ({:.1}m) | Vuruş: {} | İyileşme: {}",
                snap.phase.label(),
                snap.profile,
                if snap.target_name.is_empty() { "Yok" } else { &snap.target_name },
                snap.target_dist,
                snap.hits_landed,
                snap.heals_used
            )
        }
    }
}

#[derive(Debug, Clone)]
struct Candidate {
    entity: EntityRef,
    name: String,
    pos: [f64; 3],
    aim: Vec3d,
    dist: f64,
    hp: f32,
    max_hp: f32,
    is_blocking: bool,
    is_player: bool,
}

fn is_solid_at(host: &dyn ClientHost, level: LevelRef, pos: [i32; 3]) -> bool {
    let Some(bk) = level.block(host, pos) else {
        return false;
    };
    let id = bk.id(host);
    !id.is_empty()
        && id != "minecraft:air"
        && id != "minecraft:cave_air"
        && id != "minecraft:void_air"
        && !id.contains("grass")
        && !id.contains("flower")
        && !id.contains("water")
        && !id.contains("snow")
        && !id.contains("carpet")
}

fn is_hazard_at(host: &dyn ClientHost, level: LevelRef, pos: [i32; 3]) -> bool {
    if let Some(bk) = level.block(host, pos) {
        let id = bk.id(host);
        if id.contains("lava") || id.contains("fire") || id.contains("cactus") || id.contains("magma") {
            return true;
        }
    }
    // Check for a 4-block drop (cliff/void protection)
    let mut air_below = 0;
    for dy in 1..=4 {
        if !is_solid_at(host, level, [pos[0], pos[1] - dy, pos[2]]) {
            air_below += 1;
        } else {
            break;
        }
    }
    air_below >= 4
}

fn hotbar_weapon_priority(item_id: &str) -> u8 {
    let id = item_id.to_ascii_lowercase();
    if id.contains("netherite_sword") { 100 }
    else if id.contains("diamond_sword") { 92 }
    else if id.contains("iron_sword") { 80 }
    else if id.contains("stone_sword") || id.contains("golden_sword") { 68 }
    else if id.contains("wooden_sword") { 55 }
    else if id.contains("mace") { 88 }
    else if id.contains("trident") { 84 }
    else { 0 }
}

fn hotbar_axe_priority(item_id: &str) -> u8 {
    let id = item_id.to_ascii_lowercase();
    if id.contains("netherite_axe") { 100 }
    else if id.contains("diamond_axe") { 90 }
    else if id.contains("iron_axe") { 78 }
    else if id.contains("stone_axe") || id.contains("golden_axe") { 65 }
    else if id.contains("wooden_axe") { 50 }
    else { 0 }
}

fn find_best_hotbar_slot(host: &dyn ClientHost, player: PlayerRef, scorer: fn(&str) -> u8) -> Option<u8> {
    let inv = player.inventory(host)?;
    let mut best: Option<(u8, u8)> = None;
    for slot in 0..9usize {
        if let Some(stack) = inv.get(slot) {
            if stack.count() == 0 {
                continue;
            }
            let score = scorer(&stack.item().id(host));
            if score > 0 && best.map(|(_, b)| score > b).unwrap_or(true) {
                best = Some((slot as u8, score));
            }
        }
    }
    best.map(|(s, _)| s)
}

fn find_heal_hotbar_slot(host: &dyn ClientHost, player: PlayerRef) -> Option<(u8, bool)> {
    let inv = player.inventory(host)?;
    let mut pot_slot: Option<u8> = None;
    let mut gap_slot: Option<u8> = None;
    for slot in 0..9usize {
        if let Some(stack) = inv.get(slot) {
            if stack.count() == 0 {
                continue;
            }
            let id = stack.item().id(host).to_ascii_lowercase();
            if id.contains("splash_potion") && pot_slot.is_none() {
                pot_slot = Some(slot as u8);
            } else if id.contains("golden_apple") && gap_slot.is_none() {
                gap_slot = Some(slot as u8);
            }
        }
    }
    if let Some(p) = pot_slot {
        Some((p, true))
    } else {
        gap_slot.map(|g| (g, false))
    }
}

/// Core client tick for `pvp_bot`. Runs cleanly when `pvp_bot` is enabled.
pub fn on_client_tick_pre(host: &mut dyn ClientHost, state: &mut DytonState) {
    if !state.is_enabled("pvp_bot") || state.gui.open {
        if let Ok(mut eng) = bot_lock().lock() {
            eng.move_cmd = BotMoveCommand::default();
            eng.snapshot.active = false;
        }
        return;
    }

    let Some(player) = host.local_player() else {
        return;
    };
    let self_ent = player.entity();
    let Some(level) = player.level(host) else {
        return;
    };
    let Some(self_pos) = self_ent.position(host) else {
        return;
    };
    let now = host.millis();
    let tick = state.client_tick_count;

    let profile = state.get_str("pvp_bot", "profile", "legit").to_string();
    let acquire_range = state.get_float("pvp_bot", "acquire_range", 24.0).clamp(6.0, 48.0);
    let combat_range = state.get_float("pvp_bot", "combat_range", 2.9).clamp(2.0, 4.5);
    let heal_hp = state.get_float("pvp_bot", "heal_hp", 9.0) as f32;
    let strafe_on = state.get_bool("pvp_bot", "strafe", true);
    let shield_break_on = state.get_bool("pvp_bot", "shield_break", true);
    let target_players = state.get_bool("pvp_bot", "target_players", true);
    let target_mobs = state.get_bool("pvp_bot", "target_mobs", true);

    let local_hp = host
        .living(self_ent)
        .and_then(|lv| lv.health(host))
        .unwrap_or(20.0);

    let forced_target = bot_lock().lock().ok().and_then(|g| g.forced_target.clone());

    // 1. Scan & score best target in acquire_range
    let bmin = [self_pos[0] - acquire_range, self_pos[1] - 12.0, self_pos[2] - acquire_range];
    let bmax = [self_pos[0] + acquire_range, self_pos[1] + 12.0, self_pos[2] + acquire_range];
    let mut best: Option<Candidate> = None;

    if let Some(ents) = level.entities_in(host, bmin, bmax) {
        for ent in ents {
            if ent.id() == self_ent.id() {
                continue;
            }
            let snap_opt = state.server_entity_cache.get(&ent.id());
            let liv_opt = host.living(ent);
            let is_living = liv_opt.is_some() || snap_opt.map(|s| s.is_living).unwrap_or(false);
            if !is_living {
                continue;
            }
            let alive = liv_opt
                .and_then(|l| l.alive(host))
                .or_else(|| snap_opt.map(|s| s.alive))
                .unwrap_or(true);
            if !alive {
                continue;
            }
            let kind = ent
                .kind(host)
                .map(|k| k.id(host).to_ascii_lowercase())
                .or_else(|| snap_opt.map(|s| s.kind_id.to_ascii_lowercase()))
                .unwrap_or_default();
            let is_player = kind.contains("player") || snap_opt.map(|s| s.is_player).unwrap_or(false);
            if is_player && !target_players {
                continue;
            }
            if !is_player && !target_mobs {
                continue;
            }
            if !is_player && !snap_opt.map(|s| s.is_hostile).unwrap_or(false)
                && !matches!(
                    kind.as_str(),
                    "minecraft:zombie"
                        | "minecraft:skeleton"
                        | "minecraft:creeper"
                        | "minecraft:spider"
                        | "minecraft:enderman"
                        | "minecraft:witch"
                        | "minecraft:pillager"
                        | "minecraft:vindicator"
                        | "minecraft:blaze"
                        | "minecraft:wither_skeleton"
                )
            {
                continue;
            }
            let name = ent
                .name(host)
                .filter(|n| !n.is_empty())
                .unwrap_or_else(|| kind.trim_start_matches("minecraft:").to_string());

            if state.friends.iter().any(|f| f.eq_ignore_ascii_case(&name)) {
                continue;
            }
            if let Some(ref ft) = forced_target {
                if !name.to_ascii_lowercase().contains(&ft.to_ascii_lowercase()) {
                    continue;
                }
            }
            let Some(epos) = ent.position(host) else {
                continue;
            };
            let dx = epos[0] - self_pos[0];
            let dy = epos[1] - self_pos[1];
            let dz = epos[2] - self_pos[2];
            let dist = (dx * dx + dy * dy + dz * dz).sqrt();
            if dist > acquire_range {
                continue;
            }
            let hp = liv_opt
                .and_then(|l| l.health(host))
                .or_else(|| snap_opt.map(|s| s.health))
                .unwrap_or(20.0);
            let max_hp = liv_opt
                .and_then(|l| l.max_health(host))
                .or_else(|| snap_opt.map(|s| s.max_health))
                .unwrap_or(20.0)
                .max(1.0);
            let is_blocking = snap_opt.map(|s| s.is_blocking).unwrap_or(false);
            let aim = ent
                .bounding_box(host)
                .map(|[mn, mx]| Vec3d::new((mn[0] + mx[0]) * 0.5, mn[1] + (mx[1] - mn[1]) * 0.68, (mn[2] + mx[2]) * 0.5))
                .unwrap_or_else(|| Vec3d::new(epos[0], epos[1] + 1.15, epos[2]));

            let better = match &best {
                None => true,
                Some(prev) => {
                    // Prioritize players over mobs, then closer distance
                    (is_player && !prev.is_player) || (is_player == prev.is_player && dist < prev.dist)
                }
            };
            if better {
                best = Some(Candidate {
                    entity: ent,
                    name,
                    pos: epos,
                    aim,
                    dist,
                    hp,
                    max_hp,
                    is_blocking,
                    is_player,
                });
            }
        }
    }

    let Some(target) = best else {
        if let Ok(mut eng) = bot_lock().lock() {
            eng.phase = BotPhase::Idle;
            eng.move_cmd = BotMoveCommand::default();
            eng.snapshot = PvpBotHudSnapshot {
                active: true,
                phase: BotPhase::Idle,
                profile,
                combat_range,
                strafe_dir: eng.strafe_dir,
                hits_landed: eng.hits_landed,
                heals_used: eng.heals_used,
                forced_target,
                ..Default::default()
            };
        }
        return;
    };

    // Record into shared TargetHUD so TargetHUD shows bot's live opponent too!
    state.last_target = Some(TargetSnapshot {
        entity_id: target.entity.id(),
        name: target.name.clone(),
        health: target.hp,
        max_health: target.max_hp,
        distance: target.dist,
        updated_ms: now,
    });

    // 2. Determine state machine phase
    let (prev_phase, mut strafe_dir, strafe_flip_tick, last_hit_ms, last_heal_ms, mut w_tap_ticks) =
        bot_lock()
            .lock()
            .map(|e| (e.phase, e.strafe_dir, e.strafe_flip_tick, e.last_hit_ms, e.last_heal_ms, e.w_tap_ticks))
            .unwrap_or((BotPhase::Idle, 1.0, 0, 0, 0, 0));

    let need_heal = if prev_phase == BotPhase::RetreatHeal {
        local_hp < (heal_hp + 3.0).min(19.0)
    } else {
        local_hp <= heal_hp
    };

    let phase = if need_heal {
        BotPhase::RetreatHeal
    } else if shield_break_on && target.is_blocking && target.dist <= combat_range + 1.2 {
        BotPhase::ShieldBreak
    } else if target.dist > combat_range + 0.65 {
        BotPhase::Approach
    } else {
        BotPhase::StrafeCombat
    };

    // 3. Smooth rotation toward target (profile-tuned turn speed)
    let eye = Vec3d::new(self_pos[0], self_pos[1] + 1.62, self_pos[2]);
    let (want_yaw, want_pitch) = Vec3d::look_angles_to(eye, target.aim);
    let [cur_yaw, cur_pitch] = host
        .camera()
        .map(|c| [c.yaw, c.pitch])
        .or_else(|| self_ent.rotation(host))
        .unwrap_or([want_yaw, want_pitch]);
    let rot_smooth = match profile.as_str() {
        "legit" => 0.24,
        "tank" => 0.34,
        _ => 0.48,
    };
    let new_yaw = wrap_degrees(lerp_angle(cur_yaw, want_yaw, rot_smooth));
    let new_pitch = (cur_pitch + (want_pitch - cur_pitch) * rot_smooth).clamp(-89.0, 89.0);
    if phase == BotPhase::RetreatHeal {
        // Look slightly down when splashing a healing potion
        if let Some((heal_slot, is_pot)) = find_heal_hotbar_slot(host, player) {
            let _ = host.select_hotbar_slot(heal_slot);
            if is_pot && now.saturating_sub(last_heal_ms) >= 900 {
                let _ = host.set_local_rotation(new_yaw, 82.0);
                let _ = host.click_mapping("key.use");
                if let Ok(mut eng) = bot_lock().lock() {
                    eng.last_heal_ms = now;
                    eng.heals_used = eng.heals_used.saturating_add(1);
                }
            } else if !is_pot {
                let _ = host.set_local_rotation(new_yaw, new_pitch);
                if now.saturating_sub(last_heal_ms) >= 180 {
                    let _ = host.click_mapping("key.use");
                    if let Ok(mut eng) = bot_lock().lock() {
                        eng.last_heal_ms = now;
                    }
                }
            }
        } else {
            let _ = host.set_local_rotation(new_yaw, new_pitch);
        }
    } else {
        let _ = host.set_local_rotation(new_yaw, new_pitch);
    }

    // 4. Smart movement vector + obstacle jump + lava/cliff avoidance
    let yaw_rad = (new_yaw as f64).to_radians();
    let fwd_x = -yaw_rad.sin();
    let fwd_z = yaw_rad.cos();
    let right_x = fwd_z;
    let right_z = -fwd_x;

    // Flip strafe direction with natural varied cadence (26..44 ticks) or if side tile is solid/hazard
    let flip_interval = 26 + ((now / 137) % 19);
    let mut flip_now = tick.saturating_sub(strafe_flip_tick) >= flip_interval;
    let side_probe = [
        (self_pos[0] + right_x * (strafe_dir as f64) * 1.15).floor() as i32,
        self_pos[1].floor() as i32,
        (self_pos[2] + right_z * (strafe_dir as f64) * 1.15).floor() as i32,
    ];
    if is_solid_at(host, level, side_probe) || is_hazard_at(host, level, side_probe) {
        flip_now = true;
    }
    if flip_now {
        strafe_dir = -strafe_dir;
    }

    let front_feet = [
        (self_pos[0] + fwd_x * 1.05).floor() as i32,
        self_pos[1].floor() as i32,
        (self_pos[2] + fwd_z * 1.05).floor() as i32,
    ];
    let front_head = [front_feet[0], front_feet[1] + 1, front_feet[2]];
    let front_blocked = is_solid_at(host, level, front_feet) && !is_solid_at(host, level, front_head);
    let front_hazard = is_hazard_at(host, level, front_feet);

    let mut forward = match phase {
        BotPhase::Approach => {
            if front_hazard { 0.0 } else { 1.0 }
        }
        BotPhase::StrafeCombat | BotPhase::ShieldBreak => {
            if w_tap_ticks > 0 {
                w_tap_ticks -= 1;
                0.0
            } else if target.dist < combat_range - 0.55 {
                -0.65
            } else if target.dist > combat_range + 0.15 && !front_hazard {
                1.0
            } else {
                0.25
            }
        }
        BotPhase::RetreatHeal => -1.0,
        BotPhase::Idle => 0.0,
    };
    let strafe = if strafe_on && phase != BotPhase::Idle {
        match phase {
            BotPhase::Approach => strafe_dir * 0.25,
            _ => strafe_dir * 0.92,
        }
    } else {
        0.0
    };
    if front_hazard && forward > 0.0 {
        forward = 0.0;
    }
    let jump_crit = matches!(profile.as_str(), "aggressive" | "crystal")
        && phase == BotPhase::StrafeCombat
        && target.dist <= combat_range + 0.35
        && state.local_server_snapshot.on_ground.unwrap_or(false)
        && state.local_server_snapshot.attack_strength_scale.unwrap_or(0.0) >= 0.78
        && !front_hazard;
    let jump = (front_blocked && !front_hazard) || jump_crit;
    let sprint = forward > 0.3 && phase != BotPhase::RetreatHeal;

    // 5. Weapon selection & cooldown-synced melee attack
    let mut hit_now = false;
    if matches!(phase, BotPhase::StrafeCombat | BotPhase::ShieldBreak)
        && target.dist <= combat_range + 0.45
    {
        if phase == BotPhase::ShieldBreak {
            if let Some(axe_slot) = find_best_hotbar_slot(host, player, hotbar_axe_priority) {
                let _ = host.select_hotbar_slot(axe_slot);
            }
        } else if let Some(sword_slot) = find_best_hotbar_slot(host, player, hotbar_weapon_priority) {
            let _ = host.select_hotbar_slot(sword_slot);
        }

        let min_cd_ms: u64 = match profile.as_str() {
            "legit" => 580,
            "tank" => 620,
            _ => 520,
        };
        let charge_ok = player
            .attack_strength_scale(host, 0.5)
            .or(state.local_server_snapshot.attack_strength_scale)
            .map(|s| s >= 0.90)
            .unwrap_or(true);
        if now.saturating_sub(last_hit_ms) >= min_cd_ms && charge_ok {
            {
                let mut targeting = host.targeting();
                targeting.entity = Some(target.entity);
                targeting.hit_through_walls = false;
                let _ = host.set_targeting(targeting);
            }
            let _ = host.click_mapping("key.attack");
            state.last_attack_ms = now;
            state.hit_marker_until_ms = now.saturating_add(220);
            if state.is_enabled("combat_log") {
                let reset_s = state.get_int("combat_log", "auto_reset_sec", 45).max(10) as u64;
                let crit = !state.local_server_snapshot.on_ground.unwrap_or(true);
                crate::features::combat_log::record_hit_dealt(now, &target.name, crit, reset_s);
            }
            w_tap_ticks = 2; // Built-in W-Tap sprint reset for extra knockback!
            hit_now = true;
        }
    }

    // 6. Commit engine state & HUD snapshot
    if let Ok(mut eng) = bot_lock().lock() {
        eng.phase = phase;
        eng.strafe_dir = strafe_dir;
        if flip_now {
            eng.strafe_flip_tick = tick;
        }
        eng.w_tap_ticks = w_tap_ticks;
        if hit_now {
            eng.last_hit_ms = now;
            eng.hits_landed = eng.hits_landed.saturating_add(1);
        }
        eng.move_cmd = BotMoveCommand {
            active: true,
            forward,
            strafe,
            jump,
            sprint,
        };
        eng.snapshot = PvpBotHudSnapshot {
            active: true,
            phase,
            profile,
            target_name: target.name,
            target_hp: target.hp,
            target_max_hp: target.max_hp,
            target_dist: target.dist,
            target_pos: Some(target.pos),
            combat_range,
            strafe_dir,
            hits_landed: eng.hits_landed,
            heals_used: eng.heals_used,
            forced_target,
        };
    }
}

/// Injects autonomous PvP bot movement into Horizon's `MovementInputEvent`.
pub fn on_movement_input(event: &mut MovementInputEvent, state: &DytonState) {
    if !state.is_enabled("pvp_bot") || state.gui.open {
        return;
    }
    let cmd = bot_lock().lock().map(|g| g.move_cmd).unwrap_or_default();
    if !cmd.active {
        return;
    }
    event.forward = cmd.forward;
    event.strafe = cmd.strafe;
    event.forward_key = cmd.forward > 0.1;
    event.backward_key = cmd.forward < -0.1;
    event.left_key = cmd.strafe > 0.1;
    event.right_key = cmd.strafe < -0.1;
    if cmd.jump {
        event.jump = true;
    }
    if cmd.sprint {
        event.sprint = true;
    }
}

/// Draws the 3D tactical strafe ring & target approach line when `pvp_bot` + `debug_3d` are active.
pub fn render_pvp_bot_3d(
    state: &DytonState,
    player_pos: Option<[f64; 3]>,
    lines: &mut Vec<WorldLine>,
    quads: &mut Vec<WorldQuad>,
    max_lines: usize,
    max_quads: usize,
) {
    if !state.is_enabled("pvp_bot") || !state.get_bool("pvp_bot", "debug_3d", true) {
        return;
    }
    let snap = snapshot();
    let Some(tpos) = snap.target_pos else {
        return;
    };
    let col = snap.phase.accent_color();
    let segs = 28usize;
    let r = snap.combat_range;
    let y = tpos[1] + 0.06;
    for i in 0..segs {
        if lines.len() >= max_lines {
            break;
        }
        let a0 = (i as f64 / segs as f64) * std::f64::consts::TAU;
        let a1 = ((i + 1) as f64 / segs as f64) * std::f64::consts::TAU;
        let p0 = [tpos[0] + a0.cos() * r, y, tpos[2] + a0.sin() * r];
        let p1 = [tpos[0] + a1.cos() * r, y, tpos[2] + a1.sin() * r];
        lines.push(WorldLine::new(p0, p1, col, 2.0, WorldDepth::Tested));
    }
    if let Some(ppos) = player_pos {
        if lines.len() < max_lines {
            lines.push(WorldLine::new(
                [ppos[0], ppos[1] + 0.25, ppos[2]],
                [tpos[0], tpos[1] + 0.25, tpos[2]],
                (col & 0x00FF_FFFF) | 0x8800_0000,
                1.6,
                WorldDepth::Tested,
            ));
        }
        if quads.len() < max_quads {
            let s = 0.28;
            quads.push(WorldQuad::new(
                [
                    [tpos[0] - s, y + 0.01, tpos[2] - s],
                    [tpos[0] + s, y + 0.01, tpos[2] - s],
                    [tpos[0] + s, y + 0.01, tpos[2] + s],
                    [tpos[0] - s, y + 0.01, tpos[2] + s],
                ],
                (col & 0x00FF_FFFF) | 0x3800_0000,
                WorldDepth::Tested,
            ));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_weapon_and_axe_priorities() {
        assert!(hotbar_weapon_priority("minecraft:netherite_sword") > hotbar_weapon_priority("minecraft:diamond_sword"));
        assert!(hotbar_weapon_priority("minecraft:diamond_sword") > hotbar_weapon_priority("minecraft:iron_sword"));
        assert!(hotbar_axe_priority("minecraft:netherite_axe") > hotbar_axe_priority("minecraft:iron_axe"));
        assert_eq!(hotbar_weapon_priority("minecraft:dirt"), 0);
    }

    #[test]
    fn test_pvp_bot_commands_and_profiles() {
        let mut st = DytonState::new();
        let r1 = handle_command("start", &mut st, 100);
        assert!(r1.contains("başlatıldı"));
        assert!(st.is_enabled("pvp_bot"));

        let r2 = handle_command("mode crystal", &mut st, 200);
        assert!(r2.contains("crystal"));
        assert_eq!(st.get_str("pvp_bot", "profile", ""), "crystal");

        let r3 = handle_command("target Steve", &mut st, 300);
        assert!(r3.contains("Steve"));
        assert_eq!(snapshot().forced_target.as_deref(), Some("Steve"));

        let r4 = handle_command("target auto", &mut st, 400);
        assert!(r4.contains("temizlendi"));
        assert!(snapshot().forced_target.is_none());

        let r5 = handle_command("stop", &mut st, 500);
        assert!(r5.contains("durduruldu"));
        assert!(!st.is_enabled("pvp_bot"));
    }
}
