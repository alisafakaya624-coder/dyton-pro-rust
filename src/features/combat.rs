//! Combat feature suite wired directly to Horizon 26.3 `mod_api` ClientHost,
//! ServerHost, and LevelRandomHost hooks.
//!
//! Implemented modules (12/12 real in-game behavior, zero no-op stubs):
//! - `kill_aura`: target discovery (players + hostile mobs + singleplayer fallback),
//!   friends filtering, AABB distance + chest-aim, smooth/snap `set_local_rotation`,
//!   `ClientTargeting` lock, `click_mapping("key.attack")`, `hit_marker_until_ms`.
//! - `trigger_bot`: inspects `crosshair_target()` and attacks on cooldown/charge.
//! - `aim_assist`: smooth yaw/pitch interpolation within FOV & range.
//! - `bow_aimbot`: 2-step iterative ballistic lead + gravity compensation during
//!   active `local_item_use()` with bow/crossbow/trident.
//! - `velocity`: real server `living_knockback` & `explosion_knockback` scaling/cancel
//!   plus client-side velocity impulse counter-push fallback for remote servers.
//! - `criticals`: real server `critical_hit` force (`critical = true`, `1.5x`+)
//!   plus client-side on-ground micro-hop (`push_player`) before strikes.
//! - `reach`: real server `minecraft:entity_interaction_range` & `block_interaction_range`
//!   attribute updates (with clean vanilla restore on disable) plus client ray-AABB
//!   targeting & `client_attack_target` injection.
//! - `shield_breaker`: detects `LivingRef::is_blocking`, swaps to hotbar axe, strikes
//!   to disable shield, and restores prior slot.
//! - `auto_totem`: instant server-side offhand swap (`set_equipment` + `set_inventory_slot`)
//!   plus client-side hotbar `select_hotbar_slot` + `click_mapping("key.swapOffhand")` fallback.
//! - `crystal_aura`: detects & detonates nearby `minecraft:end_crystal` entities (with
//!   self-damage guard) and places crystals on obsidian/bedrock beneath enemies.
//! - `surround`: wraps the 4 cardinal foot blocks around the player with obsidian/cobble.
//! - `anchor_aura`: places, charges (`minecraft:glowstone`), and detonates
//!   `minecraft:respawn_anchor` near enemies.

use crate::math::{angle_diff, fov_angle_to, lead_projectile, lerp_angle, wrap_degrees, Aabb, Vec3d};
use crate::state::{DytonState, TargetSnapshot};
#[allow(unused_imports)]
use mod_api::prelude::*;
use mod_api::{
    AttackEntityEvent, ClientAttackTargetEvent, ClientHost, CriticalHitEvent, CrosshairTarget,
    EntityRef, EquipmentSlot, ExplosionKnockbackEvent, Flow, Hand, Host, LevelRandomHost,
    LevelRef, LivingKnockbackEvent, MobCategory, PlayerRef, ServerHost,
};
use std::sync::{Mutex, OnceLock};

const VANILLA_ENTITY_REACH: f64 = 3.0;
const VANILLA_BLOCK_REACH: f64 = 4.5;
const HIT_MARKER_DURATION_MS: u64 = 220;

/// Internal per-session combat runtime state (hotbar cache, rate limiters,
/// knockback delta tracker, slot restore, anchor state machine).
#[derive(Debug, Default)]
struct CombatRuntime {
    hotbar_cache: [Option<String>; 9],
    restore_slot: Option<(u8, u64)>,
    pending_target: Option<EntityRef>,
    prev_vel: Option<[f64; 3]>,
    prev_health: Option<f32>,
    recent_hurt_ticks: u8,
    kb_cooldown_ticks: u8,
    reach_attr_applied: bool,
    last_crit_hop_ms: u64,
    last_shield_ms: u64,
    last_totem_ms: u64,
    last_crystal_ms: u64,
    last_surround_ms: u64,
    last_anchor_ms: u64,
    anchor_charged_pos: Option<[i32; 3]>,
}

static COMBAT_RT: OnceLock<Mutex<CombatRuntime>> = OnceLock::new();

fn runtime() -> &'static Mutex<CombatRuntime> {
    COMBAT_RT.get_or_init(|| Mutex::new(CombatRuntime::default()))
}

#[derive(Debug, Clone)]
struct CandidateTarget {
    entity: EntityRef,
    name: String,
    aim_point: Vec3d,
    velocity: Vec3d,
    distance: f64,
    health: f32,
    max_health: f32,
    is_player: bool,
    is_hostile: bool,
    is_blocking: bool,
}

/// Primary client-tick combat loop wired from `Hooks::client_tick_pre`.
pub fn on_client_tick_pre(host: &mut dyn ClientHost, state: &mut DytonState) {
    if !host.playing() {
        return;
    }

    let now = host.millis();
    let Some(player) = host.local_player() else {
        return;
    };
    if player.is_spectator(host) == Some(true) {
        return;
    }
    let self_entity = player.entity();
    let self_id = self_entity.id();
    state.local_player_entity_id = Some(self_id);

    let Some(level) = player.level(host) else {
        return;
    };

    // Keep hotbar cache warm on remote clients by observing currently held slot.
    refresh_client_hotbar_slot(host, player);

    // Restore hotbar slot scheduled by ShieldBreaker / AutoTotem / Crystal / Surround / Anchor.
    maybe_restore_hotbar_slot(host, now);

    // Client-side velocity fallback (for remote servers where server hooks do not run).
    if state.is_enabled("velocity") {
        tick_client_velocity_fallback(host, self_entity, state);
    } else if let Ok(mut rt) = runtime().lock() {
        rt.prev_vel = self_entity.velocity(host);
        rt.prev_health = host.living(self_entity).and_then(|l| l.health(host));
    }

    // Pause active clicking/rotation whenever ClickGUI or any vanilla screen is open.
    if state.gui.open || host.mod_screen().is_some() || host.screen_title().is_some() {
        clear_pending_targeting(host);
        return;
    }

    let (eye, cam_yaw, cam_pitch) = match read_eye_and_angles(host, self_entity) {
        Some(v) => v,
        None => return,
    };

    // Update live crosshair target snapshot for TargetHUD even if combat modules are idle.
    update_crosshair_target_snapshot(host, self_id, eye, now, state);

    // 1. AutoTotem (client hotbar fallback; server tick handles full inventory instantly).
    if state.is_enabled("auto_totem") {
        tick_client_auto_totem(host, player, now, state);
    }

    // 2. Reach (client ray-AABB targeting assist).
    let reach_dist = if state.is_enabled("reach") {
        state.get_float("reach", "distance", 4.5).clamp(3.0, 6.5)
    } else {
        VANILLA_ENTITY_REACH
    };
    let reach_locked = if state.is_enabled("reach") {
        tick_client_reach(host, level, self_id, eye, cam_yaw, cam_pitch, reach_dist, state)
    } else {
        false
    };

    // 3. ShieldBreaker (can trigger immediately when crosshair/nearby target raises shield).
    let shield_acted = if state.is_enabled("shield_breaker") {
        tick_shield_breaker(host, level, player, self_id, eye, reach_dist.max(4.0), now, state)
    } else {
        false
    };

    // 4. BowAimbot (takes rotation priority while actively drawing a bow/crossbow/trident).
    let bow_aiming = if state.is_enabled("bow_aimbot") {
        tick_bow_aimbot(host, level, player, self_id, eye, cam_yaw, cam_pitch, now, state)
    } else {
        false
    };

    // 5. KillAura.
    let mut aura_engaged = false;
    if !bow_aiming && state.is_enabled("kill_aura") {
        aura_engaged = tick_kill_aura(
            host,
            level,
            player,
            self_entity,
            eye,
            cam_yaw,
            cam_pitch,
            reach_dist,
            now,
            shield_acted,
            state,
        );
    }

    // 6. TriggerBot (when KillAura didn't already strike this tick).
    if !aura_engaged && !bow_aiming && !shield_acted && state.is_enabled("trigger_bot") {
        tick_trigger_bot(host, player, self_entity, eye, now, state);
    }

    // 7. AimAssist (when neither KillAura nor BowAimbot is controlling rotation).
    if !aura_engaged && !bow_aiming && state.is_enabled("aim_assist") {
        tick_aim_assist(host, level, self_id, eye, cam_yaw, cam_pitch, now, state);
    }

    // 8. CrystalAura.
    let crystal_acted = if !bow_aiming && state.is_enabled("crystal_aura") {
        tick_crystal_aura(host, level, player, self_entity, eye, now, state)
    } else {
        false
    };

    // 9. Surround.
    if !bow_aiming && state.is_enabled("surround") {
        tick_surround(host, level, player, self_entity, eye, now);
    }

    // 10. AnchorAura.
    if !bow_aiming && state.is_enabled("anchor_aura") {
        tick_anchor_aura(host, level, player, self_id, eye, now, state);
    }

    // Clear target override ONLY when no combat module actively locked a target this tick.
    // (Clearing before KillAura ran previously wiped out the target before `click_mapping` executed!)
    if !reach_locked && !shield_acted && !aura_engaged && !crystal_acted {
        clear_pending_targeting(host);
    }
}

/// Client melee attack target interception wired from `Hooks::client_attack_target`.
pub fn on_client_attack_target(
    host: &mut dyn ClientHost,
    event: &mut ClientAttackTargetEvent<'_>,
    state: &mut DytonState,
) -> Flow {
    let now = host.millis();

    if state.is_enabled("kill_aura")
        || state.is_enabled("reach")
        || state.is_enabled("shield_breaker")
        || state.is_enabled("crystal_aura")
    {
        let pending = runtime().lock().ok().and_then(|rt| rt.pending_target);
        if let Some(target) = pending {
            if !event.targets.iter().any(|e| e.id() == target.id()) {
                event.targets.push(target);
            }
        }
    }

    if !event.targets.is_empty() {
        if state.is_enabled("criticals") {
            let mode = state.get_str("criticals", "mode", "hook");
            if mode == "mini_hop" || mode == "both" {
                if let Some(lp) = host.local_player() {
                    if let Some(level) = lp.level(host) {
                        maybe_client_crit_hop(host, level, lp.entity(), now, state);
                    }
                }
            }
        }
        state.hit_marker_until_ms = now.saturating_add(HIT_MARKER_DURATION_MS);
    }

    Flow::Continue
}

/// Server attack hook wired from `Hooks::attack_entity`.
pub fn on_attack_entity(
    host: &mut dyn ServerHost,
    event: &mut AttackEntityEvent<'_>,
    state: &mut DytonState,
) -> Flow {
    // Only apply friend protection & hit feedback for the local player when acting player is known.
    if let (Some(local_uuid), Some(actor)) = (state.local_player_uuid, host.players().acting_player())
    {
        if actor.uuid() != local_uuid {
            return Flow::Continue;
        }
    }

    // Never attack friends: resolve actual entity/player name first, then fall back to entity kind.
    if event.entity >= 0 {
        let target_id = event.entity as u32;
        if let Some(ent) = host.entity(target_id) {
            if let Some(name) = ent.name(host) {
                if !name.is_empty() && state.is_friend(&name) {
                    event.cancelled = true;
                    return Flow::Cancel;
                }
            }
        } else if event.kind == "minecraft:player" {
            for p in host.players().server_players() {
                if p.entity().id() == target_id {
                    if let Some(name) = p.name(host) {
                        if !name.is_empty() && state.is_friend(&name) {
                            event.cancelled = true;
                            return Flow::Cancel;
                        }
                    }
                    break;
                }
            }
        }
    }
    if !event.kind.is_empty() && state.is_friend(event.kind) {
        event.cancelled = true;
        return Flow::Cancel;
    }

    // Keep server-side hit feedback synchronized with client HUD.
    if state.last_attack_ms > 0 {
        state.hit_marker_until_ms = state
            .hit_marker_until_ms
            .max(state.last_attack_ms.saturating_add(HIT_MARKER_DURATION_MS));
    }
    Flow::Continue
}

/// Server knockback hook wired from `Hooks::living_knockback`.
/// Scales or cancels knockback on the local player when `velocity` is active.
pub fn on_living_knockback(
    _host: &mut dyn LevelRandomHost,
    event: &mut LivingKnockbackEvent<'_>,
    state: &DytonState,
) -> Flow {
    if !state.server_flags.velocity_active {
        return Flow::Continue;
    }

    if !is_velocity_target(event.entity, event.kind, state.local_player_entity_id) {
        return Flow::Continue;
    }

    let h_scale = state.server_flags.velocity_h_scale.clamp(0.0, 1.0);
    if h_scale <= 0.001 {
        event.strength = 0.0;
        event.cancelled = true;
        return Flow::Cancel;
    }

    event.strength *= h_scale;
    Flow::Continue
}

/// Server explosion knockback hook wired from `Hooks::explosion_knockback`.
/// Scales explosion push velocity on players when `velocity` is active.
pub fn on_explosion_knockback(
    _host: &mut dyn ServerHost,
    event: &mut ExplosionKnockbackEvent<'_>,
    state: &DytonState,
) {
    if state.is_enabled("sound_locator") {
        crate::features::render::record_sound_event(event.center, "PATLAMA", state.last_fps_frame_ms);
    }
    if !state.server_flags.velocity_active {
        return;
    }

    // Per Horizon surface.json: `event.entity` is `None` for players.
    let applies_to_player = match event.entity {
        None => true,
        Some(id) => state.local_player_entity_id == Some(id),
    };
    if !applies_to_player {
        return;
    }

    let h_scale = state.server_flags.velocity_h_scale.clamp(0.0, 1.0);
    let v_scale = state.server_flags.velocity_v_scale.clamp(0.0, 1.0);
    event.knockback_velocity[0] *= h_scale;
    event.knockback_velocity[1] *= v_scale;
    event.knockback_velocity[2] *= h_scale;
}

/// Server critical hit hook wired from `Hooks::critical_hit`.
/// Forces melee hits to register as critical hits when `criticals` is enabled.
pub fn on_critical_hit(
    host: &mut dyn ServerHost,
    event: &mut CriticalHitEvent<'_>,
    state: &DytonState,
) {
    if !state.server_flags.criticals_active {
        return;
    }
    if let (Some(local_uuid), Some(actor)) = (state.local_player_uuid, host.players().acting_player())
    {
        if actor.uuid() != local_uuid {
            return;
        }
    }
    let mode = state.get_str("criticals", "mode", "hook");
    if mode == "hook" || mode == "both" {
        event.critical = true;
        if !event.damage_multiplier.is_finite() || event.damage_multiplier < 1.5 {
            event.damage_multiplier = 1.5;
        }
    }
}

/// Server player-tick hook wired from `Hooks::player_tick_post` (`HostSide::Server`).
/// Handles exact hotbar cache refresh, real `reach` attribute modification/restoration,
/// and instant server-side `auto_totem` offhand replenishment.
/// Minimal copy-out snapshot read under a ~1µs shared read-lock before running
/// `player_tick_post` server host calls completely lock-free (eliminates Render-thread flicker).
#[derive(Debug, Clone, Copy)]
pub struct PlayerTickServerConfig {
    pub local_player_uuid: Option<u128>,
    pub local_player_entity_id: Option<u32>,
    pub auto_totem_enabled: bool,
    pub auto_totem_min_hp: f32,
    pub reach_active: bool,
    pub reach_dist: f64,
}

impl PlayerTickServerConfig {
    pub fn from_state(state: &DytonState) -> Self {
        Self {
            local_player_uuid: state.local_player_uuid,
            local_player_entity_id: state.local_player_entity_id,
            auto_totem_enabled: state.is_enabled("auto_totem"),
            auto_totem_min_hp: state.get_float("auto_totem", "min_health", 14.0) as f32,
            reach_active: state.server_flags.reach_active,
            reach_dist: state.server_flags.reach_dist,
        }
    }
}

pub fn on_player_tick_post_server_unlocked(
    host: &mut dyn ServerHost,
    player: PlayerRef,
    cfg: PlayerTickServerConfig,
) {
    let entity = player.entity();
    // In LAN/multiplayer servers (>1 online player), only mutate our local player.
    // In singleplayer (1 player), always match even if client/server UUIDs differ before sync.
    if host.players().server_players().len() > 1 {
        if let Some(local_uuid) = cfg.local_player_uuid {
            if player.uuid() != local_uuid {
                return;
            }
        } else if let Some(local_id) = cfg.local_player_entity_id {
            if entity.id() != local_id {
                return;
            }
        }
    }

    // 1. Refresh exact hotbar item IDs (slots 0..9) from server inventory_slots.
    if let Some(slots) = player.inventory_slots(host) {
        if let Ok(mut rt) = runtime().lock() {
            rt.hotbar_cache = Default::default();
            for (slot, stack) in &slots {
                if *slot < 9 {
                    let id = stack.item().id(host);
                    if !id.is_empty() {
                        rt.hotbar_cache[*slot as usize] = Some(id);
                    }
                }
            }
        }

        // 2. Instant server-side AutoTotem.
        if cfg.auto_totem_enabled {
            let min_hp = cfg.auto_totem_min_hp;
            if let Some(living) = host.living(entity) {
                let offhand_is_totem = living
                    .hand_item(host, Hand::Off)
                    .map(|s| is_totem_item(&s.item().id(host)))
                    .unwrap_or(false);
                let offhand_empty = living.hand_item(host, Hand::Off).is_none();
                let hp = living.health(host).unwrap_or(20.0);

                if !offhand_is_totem && (hp <= min_hp || offhand_empty) {
                    if let Some((totem_slot, totem_stack)) = slots
                        .into_iter()
                        .find(|(slot, s)| *slot < 36 && is_totem_item(&s.item().id(host)))
                    {
                        let previous_offhand = living.equipment(host, EquipmentSlot::OffHand);
                        if living
                            .set_equipment(host, EquipmentSlot::OffHand, Some(totem_stack))
                            .unwrap_or(false)
                        {
                            let _ = player.set_inventory_slot(host, totem_slot, previous_offhand);
                        }
                    }
                }
            }
        }
    }

    // 3. Real Reach attribute enforcement + clean restore when disabled.
    if let Some(living) = host.living(entity) {
        if cfg.reach_active {
            let dist = cfg.reach_dist.clamp(3.0, 6.5);
            let _ = living.set_attribute_base(host, "minecraft:entity_interaction_range", dist);
            let _ = living.set_attribute_base(
                host,
                "minecraft:block_interaction_range",
                dist.max(VANILLA_BLOCK_REACH),
            );
            if let Ok(mut rt) = runtime().lock() {
                rt.reach_attr_applied = true;
            }
        } else {
            let needs_restore = runtime()
                .lock()
                .map(|rt| rt.reach_attr_applied)
                .unwrap_or(false);
            if needs_restore {
                let _ = living.set_attribute_base(
                    host,
                    "minecraft:entity_interaction_range",
                    VANILLA_ENTITY_REACH,
                );
                let _ = living.set_attribute_base(
                    host,
                    "minecraft:block_interaction_range",
                    VANILLA_BLOCK_REACH,
                );
                if let Ok(mut rt) = runtime().lock() {
                    rt.reach_attr_applied = false;
                }
            }
        }
    }
}

pub fn on_player_tick_post_server(
    host: &mut dyn ServerHost,
    player: PlayerRef,
    state: &mut DytonState,
) {
    let cfg = PlayerTickServerConfig::from_state(state);
    on_player_tick_post_server_unlocked(host, player, cfg);
}

// ---------------------------------------------------------------------------
// Individual Combat Module Implementations (Client Side)
// ---------------------------------------------------------------------------

#[allow(clippy::too_many_arguments)]
fn tick_kill_aura(
    host: &mut dyn ClientHost,
    level: LevelRef,
    player: PlayerRef,
    self_entity: EntityRef,
    eye: Vec3d,
    cam_yaw: f32,
    cam_pitch: f32,
    reach_dist: f64,
    now: u64,
    shield_acted: bool,
    state: &mut DytonState,
) -> bool {
    let base_range = state.get_float("kill_aura", "range", 4.2).clamp(2.0, 6.5);
    let range = if state.is_enabled("reach") {
        base_range.max(reach_dist)
    } else {
        base_range
    };
    let cooldown_ms = state.get_int("kill_aura", "cooldown_ms", 550).clamp(50, 2000) as u64;
    let rotate = state.get_bool("kill_aura", "rotate", true);
    let smooth_rot = state.get_bool("kill_aura", "smooth_rot", false);
    let target_mobs = state.get_bool("kill_aura", "target_mobs", true);
    let target_players = state.get_bool("kill_aura", "target_players", true);

    let candidates = collect_living_candidates(
        host,
        level,
        self_entity.id(),
        eye,
        range,
        target_players,
        target_mobs,
        state,
    );

    let Some(best) = candidates.into_iter().min_by(|a, b| {
        a.distance
            .partial_cmp(&b.distance)
            .unwrap_or(std::cmp::Ordering::Equal)
    }) else {
        return false;
    };

    record_target_snapshot(&best, now, state);

    // Lock client targeting cleanly (no hit-through-walls for legit server-safe hits).
    set_targeting_entity(host, Some(best.entity), false);
    if let Ok(mut rt) = runtime().lock() {
        rt.pending_target = Some(best.entity);
    }

    if rotate {
        let (ty, tp) = Vec3d::look_angles_to(eye, best.aim_point);
        // Subtle deterministic micro-jitter + smooth human-like turn curve when smooth_rot is on.
        let jitter_y = (((now % 97) as f32) / 97.0 - 0.5) * 1.1;
        let jitter_p = (((now % 53) as f32) / 53.0 - 0.5) * 0.6;
        let (ny, np) = if smooth_rot {
            (
                lerp_angle(cam_yaw, ty + jitter_y, 0.24),
                (cam_pitch + (tp + jitter_p - cam_pitch) * 0.24).clamp(-89.0, 89.0),
            )
        } else {
            (ty, tp)
        };
        apply_rotation_safe(host, ny, np, state);
    }

    if shield_acted {
        return true;
    }

    let cd_ready = now.saturating_sub(state.last_attack_ms) >= cooldown_ms;
    let charge_ready = if cooldown_ms <= 250 {
        true
    } else {
        player
            .attack_strength_scale(host, 0.5)
            .or(state.local_server_snapshot.attack_strength_scale)
            .map(|s| s >= 0.88)
            .unwrap_or(true)
    };

    if cd_ready && charge_ready {
        if state.is_enabled("shield_breaker") && best.is_blocking {
            let _ = try_swap_to_hotbar_predicate(host, player, now, 220, is_axe_item);
        }
        if state.is_enabled("criticals") {
            let mode = state.get_str("criticals", "mode", "hook");
            if mode == "mini_hop" || mode == "both" {
                maybe_client_crit_hop(host, level, self_entity, now, state);
            }
        }
        let _ = host.click_mapping("key.attack");
        state.last_attack_ms = now;
        state.hit_marker_until_ms = now.saturating_add(HIT_MARKER_DURATION_MS);
        if state.is_enabled("combat_log") {
            let reset_s = state.get_int("combat_log", "auto_reset_sec", 45).max(10) as u64;
            let crit = state.is_enabled("criticals")
                || !state.local_server_snapshot.on_ground.unwrap_or(true);
            crate::features::combat_log::record_hit_dealt(now, &best.name, crit, reset_s);
        }
        if state.is_enabled("w_tap") {
            state.w_tap_ticks_remaining = state.get_int("w_tap", "pulse_ticks", 2).clamp(1, 5) as u8;
        }
    }

    true
}

fn tick_trigger_bot(
    host: &mut dyn ClientHost,
    player: PlayerRef,
    self_entity: EntityRef,
    eye: Vec3d,
    now: u64,
    state: &mut DytonState,
) {
    let cooldown_ms = state.get_int("trigger_bot", "cooldown_ms", 550).clamp(50, 2000) as u64;
    let only_charged = state.get_bool("trigger_bot", "only_charged", true);

    if now.saturating_sub(state.last_attack_ms) < cooldown_ms {
        return;
    }

    if only_charged {
        if let Some(scale) = player
            .attack_strength_scale(host, 0.5)
            .or(state.local_server_snapshot.attack_strength_scale)
        {
            if scale < 0.92 {
                return;
            }
        }
    }

    let Some(CrosshairTarget::Entity { entity, .. }) = host.crosshair_target() else {
        return;
    };
    if entity.id() == self_entity.id() {
        return;
    }

    let Some(info) = resolve_client_entity_combat_info(host, entity, state) else {
        return;
    };
    let name = entity.name(host).unwrap_or_default();
    if !name.is_empty() && state.is_friend(&name) {
        return;
    }

    if state.is_enabled("shield_breaker") && info.is_blocking {
        let _ = try_swap_to_hotbar_predicate(host, player, now, 220, is_axe_item);
    }
    if state.is_enabled("criticals") {
        let mode = state.get_str("criticals", "mode", "hook");
        if mode == "mini_hop" || mode == "both" {
            if let Some(level) = player.level(host) {
                maybe_client_crit_hop(host, level, self_entity, now, state);
            }
        }
    }

    let dist = entity
        .position(host)
        .map(|p| eye.distance_to(Vec3d::from_arr(p)))
        .unwrap_or(0.0);
    state.last_target = Some(TargetSnapshot {
        entity_id: entity.id(),
        name: if name.is_empty() {
            format!("Entity #{}", entity.id())
        } else {
            name
        },
        health: info.health,
        max_health: info.max_health,
        distance: dist,
        updated_ms: now,
    });

    let _ = host.click_mapping("key.attack");
    state.last_attack_ms = now;
    state.hit_marker_until_ms = now.saturating_add(HIT_MARKER_DURATION_MS);
}

#[allow(clippy::too_many_arguments)]
fn tick_aim_assist(
    host: &mut dyn ClientHost,
    level: LevelRef,
    self_id: u32,
    eye: Vec3d,
    cam_yaw: f32,
    cam_pitch: f32,
    now: u64,
    state: &mut DytonState,
) {
    let range = state.get_float("aim_assist", "range", 5.5).clamp(2.0, 12.0);
    let max_fov = (state.get_float("aim_assist", "fov", 75.0).clamp(5.0, 180.0) * 0.5) as f32;
    let speed = state.get_float("aim_assist", "speed", 0.28).clamp(0.02, 1.0) as f32;
    let target_mobs = state.get_bool("aim_assist", "target_mobs", true);

    let candidates = collect_living_candidates(host, level, self_id, eye, range, true, target_mobs, state);

    let best = candidates
        .into_iter()
        .filter_map(|c| {
            let (ty, tp) = Vec3d::look_angles_to(eye, c.aim_point);
            let fov = fov_angle_to(cam_yaw, cam_pitch, ty, tp);
            if fov <= max_fov {
                Some((c, ty, tp, fov))
            } else {
                None
            }
        })
        .min_by(|a, b| a.3.partial_cmp(&b.3).unwrap_or(std::cmp::Ordering::Equal));

    if let Some((target, ty, tp, fov)) = best {
        // Ignore microscopic jitter once already aligned within 0.35 degrees.
        if fov > 0.35 {
            let new_yaw = lerp_angle(cam_yaw, ty, speed);
            let new_pitch = (cam_pitch + (tp - cam_pitch) * speed).clamp(-90.0, 90.0);
            apply_rotation_safe(host, new_yaw, new_pitch, state);
        }
        record_target_snapshot(&target, now, state);
    }
}

#[allow(clippy::too_many_arguments)]
fn tick_bow_aimbot(
    host: &mut dyn ClientHost,
    level: LevelRef,
    player: PlayerRef,
    self_id: u32,
    eye: Vec3d,
    cam_yaw: f32,
    cam_pitch: f32,
    now: u64,
    state: &mut DytonState,
) -> bool {
    let Some(item_use) = host.local_item_use() else {
        return false;
    };
    let Some(living) = host.living(player.entity()) else {
        return false;
    };
    let Some(held_stack) = living.hand_item(host, item_use.hand) else {
        return false;
    };
    let item_id = held_stack.item().id(host);
    let (proj_speed, gravity) = match projectile_params_for_item(&item_id, item_use.ticks_used) {
        Some(p) => p,
        None => return false,
    };

    let candidates = collect_living_candidates(host, level, self_id, eye, 48.0, true, true, state);

    let best = candidates
        .into_iter()
        .map(|c| {
            let (ty, tp) = solve_ballistic_aim(eye, c.aim_point, c.velocity, proj_speed, gravity);
            let fov = fov_angle_to(cam_yaw, cam_pitch, ty, tp);
            let score = fov as f64 + c.distance * 0.45;
            (c, ty, tp, score)
        })
        .min_by(|a, b| a.3.partial_cmp(&b.3).unwrap_or(std::cmp::Ordering::Equal));

    if let Some((target, ty, tp, _)) = best {
        let ny = lerp_angle(cam_yaw, ty, 0.65);
        let np = (cam_pitch + (tp - cam_pitch) * 0.65).clamp(-90.0, 90.0);
        apply_rotation_safe(host, ny, np, state);
        record_target_snapshot(&target, now, state);
        return true;
    }

    false
}

fn tick_client_velocity_fallback(
    host: &mut dyn ClientHost,
    self_entity: EntityRef,
    state: &mut DytonState,
) {
    let cur_vel = self_entity.velocity(host);
    let cur_hp = host.living(self_entity).and_then(|l| l.health(host));
    let mode = state.get_str("velocity", "mode", "hybrid").to_string();
    let allow_spike = !state.move_state.jump && !state.is_enabled("fly") && !state.is_enabled("speed");

    let (counter, detected_kb) = if let Ok(mut rt) = runtime().lock() {
        if rt.kb_cooldown_ticks > 0 {
            rt.kb_cooldown_ticks -= 1;
        }
        if let (Some(ph), Some(ch)) = (rt.prev_health, cur_hp) {
            if ch < ph - 0.05 {
                rt.recent_hurt_ticks = 3;
            }
        }
        let mut detected = false;
        let mut push: Option<[f32; 3]> = None;

        if rt.kb_cooldown_ticks == 0 {
            if let (Some(pv), Some(cv)) = (rt.prev_vel, cur_vel) {
                let dv = [cv[0] - pv[0], cv[1] - pv[1], cv[2] - pv[2]];
                let horiz = (dv[0] * dv[0] + dv[2] * dv[2]).sqrt();
                let hurt_match = rt.recent_hurt_ticks > 0 && (horiz >= 0.12 || dv[1] >= 0.14);
                let spike_match = allow_spike && horiz >= 0.24;
                if hurt_match || spike_match {
                    detected = true;
                    rt.kb_cooldown_ticks = 3;
                    rt.recent_hurt_ticks = 0;
                    if mode != "jump_reset" {
                        push = compute_client_velocity_counter(
                            dv,
                            state.server_flags.velocity_h_scale,
                            state.server_flags.velocity_v_scale,
                        );
                    }
                }
            }
        }
        if rt.recent_hurt_ticks > 0 {
            rt.recent_hurt_ticks -= 1;
        }
        rt.prev_vel = cur_vel;
        rt.prev_health = cur_hp;
        (push, detected)
    } else {
        (None, false)
    };

    if detected_kb && (mode == "jump_reset" || mode == "hybrid") {
        state.jump_reset_ticks = 2;
    }
    if let Some(push) = counter {
        host.push_player(push);
    }
}

#[allow(clippy::too_many_arguments)]
fn tick_client_reach(
    host: &mut dyn ClientHost,
    level: LevelRef,
    self_id: u32,
    eye: Vec3d,
    cam_yaw: f32,
    cam_pitch: f32,
    reach_dist: f64,
    state: &DytonState,
) -> bool {
    let look_dir = Vec3d::forward_from_angles(cam_yaw, cam_pitch);
    let min = [eye.x - reach_dist, eye.y - reach_dist, eye.z - reach_dist];
    let max = [eye.x + reach_dist, eye.y + reach_dist, eye.z + reach_dist];

    let entities = level
        .entities_in(host, min, max)
        .or_else(|| level.all_entities(host))
        .unwrap_or_default();

    let mut best_hit: Option<(EntityRef, f64)> = None;
    for entity in entities {
        if entity.id() == self_id {
            continue;
        }
        if resolve_client_entity_combat_info(host, entity, state).is_none() {
            continue;
        }
        if let Some(name) = entity.name(host) {
            if !name.is_empty() && state.is_friend(&name) {
                continue;
            }
        }
        let Some(bounds) = entity.bounding_box(host) else {
            continue;
        };
        // Slight 0.12 block inflation matches vanilla entity pick margin.
        let inflated = [
            [bounds[0][0] - 0.12, bounds[0][1] - 0.12, bounds[0][2] - 0.12],
            [bounds[1][0] + 0.12, bounds[1][1] + 0.12, bounds[1][2] + 0.12],
        ];
        if let Some(t) = ray_aabb_intersect(eye, look_dir, inflated, reach_dist) {
            if best_hit.map(|(_, d)| t < d).unwrap_or(true) {
                best_hit = Some((entity, t));
            }
        }
    }

    if let Some((hit_entity, _)) = best_hit {
        set_targeting_entity(host, Some(hit_entity), false);
        if let Ok(mut rt) = runtime().lock() {
            rt.pending_target = Some(hit_entity);
        }
        true
    } else {
        false
    }
}

#[allow(clippy::too_many_arguments)]
fn tick_shield_breaker(
    host: &mut dyn ClientHost,
    level: LevelRef,
    player: PlayerRef,
    self_id: u32,
    eye: Vec3d,
    range: f64,
    now: u64,
    state: &mut DytonState,
) -> bool {
    let last_ms = runtime().lock().map(|rt| rt.last_shield_ms).unwrap_or(0);
    if now.saturating_sub(last_ms) < 350 {
        return false;
    }

    // Prefer crosshair target if blocking; otherwise scan nearby blocking entities.
    let blocking_target: Option<(EntityRef, Vec3d)> = match host.crosshair_target() {
        Some(CrosshairTarget::Entity { entity, point, .. }) if entity.id() != self_id => {
            let is_blocking = resolve_client_entity_combat_info(host, entity, state)
                .map(|i| i.is_blocking)
                .unwrap_or(false);
            let is_friend = entity
                .name(host)
                .map(|n| !n.is_empty() && state.is_friend(&n))
                .unwrap_or(false);
            if is_blocking && !is_friend {
                Some((entity, Vec3d::from_arr(point)))
            } else {
                None
            }
        }
        _ => None,
    }
    .or_else(|| {
        collect_living_candidates(host, level, self_id, eye, range, true, true, state)
            .into_iter()
            .filter(|c| c.is_blocking)
            .min_by(|a, b| {
                a.distance
                    .partial_cmp(&b.distance)
                    .unwrap_or(std::cmp::Ordering::Equal)
            })
            .map(|c| (c.entity, c.aim_point))
    });

    let Some((target, aim_point)) = blocking_target else {
        return false;
    };

    if !try_swap_to_hotbar_predicate(host, player, now, 220, is_axe_item) {
        return false;
    }

    let (ty, tp) = Vec3d::look_angles_to(eye, aim_point);
    apply_rotation_safe(host, ty, tp, state);
    set_targeting_entity(host, Some(target), true);
    let _ = host.click_mapping("key.attack");

    state.last_attack_ms = now;
    state.hit_marker_until_ms = now.saturating_add(HIT_MARKER_DURATION_MS);
    if let Ok(mut rt) = runtime().lock() {
        rt.last_shield_ms = now;
        rt.pending_target = Some(target);
    }
    true
}

fn tick_client_auto_totem(
    host: &mut dyn ClientHost,
    player: PlayerRef,
    now: u64,
    state: &DytonState,
) {
    let last_ms = runtime().lock().map(|rt| rt.last_totem_ms).unwrap_or(0);
    if now.saturating_sub(last_ms) < 300 {
        return;
    }
    let Some(living) = host.living(player.entity()) else {
        return;
    };
    let offhand_is_totem = living
        .hand_item(host, Hand::Off)
        .map(|s| is_totem_item(&s.item().id(host)))
        .unwrap_or(false);
    if offhand_is_totem {
        return;
    }

    let min_hp = state.get_float("auto_totem", "min_health", 14.0) as f32;
    let hp = living.health(host).unwrap_or(20.0);
    let offhand_empty = living.hand_item(host, Hand::Off).is_none();
    if hp > min_hp && !offhand_empty {
        return;
    }

    if try_swap_to_hotbar_predicate(host, player, now, 160, is_totem_item) {
        let _ = host.click_mapping("key.swapOffhand");
        if let Ok(mut rt) = runtime().lock() {
            rt.last_totem_ms = now;
        }
    }
}

fn tick_crystal_aura(
    host: &mut dyn ClientHost,
    level: LevelRef,
    player: PlayerRef,
    self_entity: EntityRef,
    eye: Vec3d,
    now: u64,
    state: &mut DytonState,
) -> bool {
    let last_ms = runtime().lock().map(|rt| rt.last_crystal_ms).unwrap_or(0);
    if now.saturating_sub(last_ms) < 180 {
        return false;
    }

    let range = state.get_float("crystal_aura", "range", 4.5).clamp(2.5, 6.0);
    let self_hp = host
        .living(self_entity)
        .and_then(|l| l.health(host))
        .unwrap_or(20.0);
    let self_pos = self_entity.position(host).map(Vec3d::from_arr).unwrap_or(eye);

    let min = [eye.x - range, eye.y - range, eye.z - range];
    let max = [eye.x + range, eye.y + range, eye.z + range];
    let nearby = level
        .entities_in(host, min, max)
        .or_else(|| level.all_entities(host))
        .unwrap_or_default();

    let enemies = collect_living_candidates(host, level, self_entity.id(), eye, range + 3.0, true, true, state);

    // Step 1: Detonate existing End Crystals within range (remember: End Crystal bounding_box is None).
    let best_crystal = nearby
        .into_iter()
        .filter(|e| {
            e.id() != self_entity.id()
                && (state
                    .server_entity_cache
                    .get(&e.id())
                    .map(|m| m.is_end_crystal)
                    .unwrap_or(false)
                    || is_end_crystal_entity(host, *e))
        })
        .filter_map(|e| {
            let pos = Vec3d::from_arr(e.position(host)?);
            let aim = Vec3d::new(pos.x, pos.y + 0.5, pos.z);
            let dist = eye.distance_to(aim);
            if dist > range {
                return None;
            }
            // Self-damage safety guard when low HP.
            let self_dist = self_pos.distance_to(pos);
            let hurts_enemy = enemies.iter().any(|en| en.aim_point.distance_to(pos) <= 6.5);
            if self_hp <= 8.0 && self_dist < 2.2 && !hurts_enemy {
                return None;
            }
            Some((e, aim, dist))
        })
        .min_by(|a, b| a.2.partial_cmp(&b.2).unwrap_or(std::cmp::Ordering::Equal));

    if let Some((crystal, aim, _)) = best_crystal {
        let (ty, tp) = Vec3d::look_angles_to(eye, aim);
        apply_rotation_safe(host, ty, tp, state);
        set_targeting_entity(host, Some(crystal), true);
        let _ = host.click_mapping("key.attack");
        state.hit_marker_until_ms = now.saturating_add(HIT_MARKER_DURATION_MS);
        if let Ok(mut rt) = runtime().lock() {
            rt.last_crystal_ms = now;
            rt.pending_target = Some(crystal);
        }
        return true;
    }

    // Step 2: Place an End Crystal on obsidian/bedrock adjacent to nearest enemy.
    if find_hotbar_slot(is_end_crystal_item).is_none() {
        return false;
    }
    let Some(enemy) = enemies.into_iter().min_by(|a, b| {
        a.distance
            .partial_cmp(&b.distance)
            .unwrap_or(std::cmp::Ordering::Equal)
    }) else {
        return false;
    };

    let ex = enemy.aim_point.x.floor() as i32;
    let ey = (enemy.aim_point.y - 0.9).floor() as i32;
    let ez = enemy.aim_point.z.floor() as i32;

    let mut best_base: Option<([i32; 3], f64)> = None;
    for dx in -2..=2 {
        for dz in -2..=2 {
            for dy in -1..=0 {
                let bp = [ex + dx, ey + dy, ez + dz];
                let top_center = Vec3d::new(bp[0] as f64 + 0.5, bp[1] as f64 + 1.0, bp[2] as f64 + 0.5);
                if eye.distance_to(top_center) > range {
                    continue;
                }
                let base_id = level.block(host, bp).map(|b| b.id(host)).unwrap_or_default();
                if !is_crystal_base_block(&base_id) {
                    continue;
                }
                let above1 = level
                    .block(host, [bp[0], bp[1] + 1, bp[2]])
                    .map(|b| b.id(host))
                    .unwrap_or_default();
                let above2 = level
                    .block(host, [bp[0], bp[1] + 2, bp[2]])
                    .map(|b| b.id(host))
                    .unwrap_or_default();
                if !is_air_block(&above1) || !is_air_block(&above2) {
                    continue;
                }
                let enemy_dist = enemy.aim_point.distance_to(top_center);
                if best_base.map(|(_, d)| enemy_dist < d).unwrap_or(true) {
                    best_base = Some((bp, enemy_dist));
                }
            }
        }
    }

    if let Some((bp, _)) = best_base {
        if try_swap_to_hotbar_predicate(host, player, now, 180, is_end_crystal_item) {
            let aim = Vec3d::new(bp[0] as f64 + 0.5, bp[1] as f64 + 1.0, bp[2] as f64 + 0.5);
            let (ty, tp) = Vec3d::look_angles_to(eye, aim);
            apply_rotation_safe(host, ty, tp, state);
            let _ = host.click_mapping("key.use");
            if let Ok(mut rt) = runtime().lock() {
                rt.last_crystal_ms = now;
            }
        }
    }
    false
}

fn tick_surround(
    host: &mut dyn ClientHost,
    level: LevelRef,
    player: PlayerRef,
    self_entity: EntityRef,
    eye: Vec3d,
    now: u64,
) {
    let last_ms = runtime().lock().map(|rt| rt.last_surround_ms).unwrap_or(0);
    if now.saturating_sub(last_ms) < 120 {
        return;
    }

    let Some(pos) = self_entity.position(host) else {
        return;
    };
    let fx = pos[0].floor() as i32;
    let fy = pos[1].floor() as i32;
    let fz = pos[2].floor() as i32;

    if find_hotbar_slot(is_surround_block_item).is_none() {
        return;
    }

    let offsets = [[1, 0, 0], [-1, 0, 0], [0, 0, 1], [0, 0, -1]];
    for off in offsets {
        let target_pos = [fx + off[0], fy, fz + off[2]];
        let existing = level
            .block(host, target_pos)
            .map(|b| b.id(host))
            .unwrap_or_default();
        if !is_replaceable_block(&existing) {
            continue;
        }

        // Aim at top face of the support block beneath `target_pos` (or side of floor block).
        let below = [target_pos[0], target_pos[1] - 1, target_pos[2]];
        let below_id = level.block(host, below).map(|b| b.id(host)).unwrap_or_default();
        let aim = if !is_replaceable_block(&below_id) {
            Vec3d::new(
                below[0] as f64 + 0.5,
                below[1] as f64 + 1.0,
                below[2] as f64 + 0.5,
            )
        } else {
            Vec3d::new(
                fx as f64 + 0.5 + (off[0] as f64) * 0.5,
                fy as f64 + 0.25,
                fz as f64 + 0.5 + (off[2] as f64) * 0.5,
            )
        };

        if eye.distance_to(aim) > 4.5 {
            continue;
        }

        if try_swap_to_hotbar_predicate(host, player, now, 160, is_surround_block_item) {
            let (ty, tp) = Vec3d::look_angles_to(eye, aim);
            let _ = host.set_local_rotation(wrap_degrees(ty), tp.clamp(-90.0, 90.0));
            let _ = host.click_mapping("key.use");
            if let Ok(mut rt) = runtime().lock() {
                rt.last_surround_ms = now;
            }
            return;
        }
    }
}

fn tick_anchor_aura(
    host: &mut dyn ClientHost,
    level: LevelRef,
    player: PlayerRef,
    self_id: u32,
    eye: Vec3d,
    now: u64,
    state: &mut DytonState,
) {
    let last_ms = runtime().lock().map(|rt| rt.last_anchor_ms).unwrap_or(0);
    if now.saturating_sub(last_ms) < 200 {
        return;
    }

    let enemies = collect_living_candidates(host, level, self_id, eye, 5.5, true, true, state);
    let Some(enemy) = enemies.into_iter().min_by(|a, b| {
        a.distance
            .partial_cmp(&b.distance)
            .unwrap_or(std::cmp::Ordering::Equal)
    }) else {
        return;
    };

    let ex = enemy.aim_point.x.floor() as i32;
    let ey = (enemy.aim_point.y - 0.5).floor() as i32;
    let ez = enemy.aim_point.z.floor() as i32;

    // Step 1: Look for an existing respawn_anchor near the enemy.
    let mut existing_anchor: Option<[i32; 3]> = None;
    'search: for dx in -1..=1 {
        for dy in -1..=1 {
            for dz in -1..=1 {
                let p = [ex + dx, ey + dy, ez + dz];
                let center = Vec3d::new(p[0] as f64 + 0.5, p[1] as f64 + 0.5, p[2] as f64 + 0.5);
                if eye.distance_to(center) > 4.5 {
                    continue;
                }
                let bid = level.block(host, p).map(|b| b.id(host)).unwrap_or_default();
                if is_respawn_anchor_id(&bid) {
                    existing_anchor = Some(p);
                    break 'search;
                }
            }
        }
    }

    if let Some(pos) = existing_anchor {
        let charges = level
            .block_property(host, pos, "charges")
            .and_then(|s| s.parse::<u32>().ok())
            .unwrap_or_else(|| {
                let cached = runtime().lock().ok().and_then(|rt| rt.anchor_charged_pos);
                if cached == Some(pos) { 1 } else { 0 }
            });

        let center = Vec3d::new(pos[0] as f64 + 0.5, pos[1] as f64 + 0.5, pos[2] as f64 + 0.5);
        let (ty, tp) = Vec3d::look_angles_to(eye, center);

        if charges == 0 {
            // Charge anchor with glowstone.
            if try_swap_to_hotbar_predicate(host, player, now, 180, is_glowstone_item) {
                apply_rotation_safe(host, ty, tp, state);
                let _ = host.click_mapping("key.use");
                if let Ok(mut rt) = runtime().lock() {
                    rt.anchor_charged_pos = Some(pos);
                    rt.last_anchor_ms = now;
                }
            }
        } else {
            // Detonate anchor with a non-glowstone hotbar slot.
            if try_swap_to_hotbar_predicate(host, player, now, 180, |id| !is_glowstone_item(id))
                || host.select_hotbar_slot(0).is_ok()
            {
                apply_rotation_safe(host, ty, tp, state);
                let _ = host.click_mapping("key.use");
                state.hit_marker_until_ms = now.saturating_add(HIT_MARKER_DURATION_MS);
                if let Ok(mut rt) = runtime().lock() {
                    rt.anchor_charged_pos = None;
                    rt.last_anchor_ms = now;
                }
            }
        }
        return;
    }

    // Step 2: Place a respawn_anchor next to the enemy if we have both anchor & glowstone.
    if find_hotbar_slot(is_respawn_anchor_id).is_none() {
        return;
    }

    let place_offsets = [[1, 0, 0], [-1, 0, 0], [0, 0, 1], [0, 0, -1], [0, 1, 0]];
    for off in place_offsets {
        let p = [ex + off[0], ey + off[1], ez + off[2]];
        let cur = level.block(host, p).map(|b| b.id(host)).unwrap_or_default();
        if !is_replaceable_block(&cur) {
            continue;
        }
        let below = [p[0], p[1] - 1, p[2]];
        let below_id = level.block(host, below).map(|b| b.id(host)).unwrap_or_default();
        if is_replaceable_block(&below_id) {
            continue;
        }
        let aim = Vec3d::new(
            below[0] as f64 + 0.5,
            below[1] as f64 + 1.0,
            below[2] as f64 + 0.5,
        );
        if eye.distance_to(aim) > 4.5 {
            continue;
        }
        if try_swap_to_hotbar_predicate(host, player, now, 180, is_respawn_anchor_id) {
            let (ty, tp) = Vec3d::look_angles_to(eye, aim);
            apply_rotation_safe(host, ty, tp, state);
            let _ = host.click_mapping("key.use");
            if let Ok(mut rt) = runtime().lock() {
                rt.anchor_charged_pos = None;
                rt.last_anchor_ms = now;
            }
            return;
        }
    }
}

// ---------------------------------------------------------------------------
// Target Discovery, Geometry & Ballistics Helpers
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
struct ResolvedCombatEntity {
    health: f32,
    max_health: f32,
    is_player: bool,
    is_hostile: bool,
    is_blocking: bool,
    kind_id: Option<String>,
}

/// Returns `true` for obvious non-living entities (items, arrows, xp orbs, vehicles, displays,
/// projectiles) on remote multiplayer clients where Horizon's `host.living(other)` returns `None`.
pub fn is_non_living_client_entity(name: &str, bounds: Option<[[f64; 3]; 2]>) -> bool {
    let lower = name.to_ascii_lowercase();
    const NON_LIVING: &[&str] = &[
        "item",
        "arrow",
        "spectral arrow",
        "experience orb",
        "xp orb",
        "experience bottle",
        "falling",
        "boat",
        "raft",
        "minecart",
        "painting",
        "item frame",
        "glow item frame",
        "armor stand",
        "armor_stand",
        "area effect cloud",
        "end crystal",
        "end_crystal",
        "thrown egg",
        "snowball",
        "ender pearl",
        "eye of ender",
        "trident",
        "fireball",
        "wind charge",
        "firework",
        "fishing bobber",
        "leash knot",
        "lightning",
        "primed tnt",
        "tnt",
        "block display",
        "item display",
        "text display",
        "marker",
        "interaction",
        "llama spit",
        "shulker bullet",
        "evoker fangs",
        "potion",
        // Turkish display names
        "eşya",
        "tecrübe küresi",
        "tekne",
        "vagon",
        "zırh askısı",
        "tablo",
        "çerçeve",
        "end kristali",
        "kartopu",
        "ateş topu",
        "olta",
        "yıldırım",
    ];
    if NON_LIVING.iter().any(|k| lower.contains(k)) {
        return true;
    }
    // Exact short non-living names ("ok" = Turkish arrow, avoid matching "pok..." player names)
    if lower == "ok" || lower == "egg" {
        return true;
    }
    // Entities with no bounding box on client are displays/markers/end crystals/dragon root.
    let Some(bb) = bounds else {
        return true;
    };
    let w = (bb[1][0] - bb[0][0]).abs();
    let h = (bb[1][1] - bb[0][1]).abs();
    // Filter tiny 0.25x0.25 dropped items/projectiles when name is empty/unknown.
    if w <= 0.26 && h <= 0.26 && lower.is_empty() {
        return true;
    }
    false
}

/// Resolves combat metadata for any tracked client entity WITHOUT requiring `host.living(other)`
/// (which Horizon's `ClientHost` only populates for the local player!).
/// Uses the authoritative `server_entity_cache` first (integrated singleplayer / modded server),
/// then falls back to `EntityRef::name` + `EntityRef::bounding_box` on remote vanilla servers.
fn resolve_client_entity_combat_info(
    host: &dyn ClientHost,
    entity: EntityRef,
    state: &DytonState,
) -> Option<ResolvedCombatEntity> {
    // 1. Authoritative server entity snapshot (exact kind, health, alive, is_blocking).
    if let Some(meta) = state.server_entity_cache.get(&entity.id()) {
        if !meta.is_living || !meta.alive || !meta.health.is_finite() || meta.health <= 0.0 {
            return None;
        }
        return Some(ResolvedCombatEntity {
            health: meta.health,
            max_health: meta.max_health.max(1.0),
            is_player: meta.is_player,
            is_hostile: meta.is_hostile,
            is_blocking: meta.is_blocking,
            kind_id: if meta.kind_id.is_empty() {
                None
            } else {
                Some(meta.kind_id.clone())
            },
        });
    }

    // 2. Direct LivingRef if host happens to support it (e.g. unit tests / future SDK).
    if let Some(living) = host.living(entity) {
        if living.alive(host) == Some(false) {
            return None;
        }
        let health = living.health(host).unwrap_or(20.0);
        if !health.is_finite() || health <= 0.0 {
            return None;
        }
        let max_health = living.max_health(host).unwrap_or(20.0).max(1.0);
        let name = entity.name(host).unwrap_or_default();
        let bounds = entity.bounding_box(host);
        let kind_id = entity.kind(host).map(|k| k.id(host));
        let class = entity.classification(host);
        let is_player = match kind_id.as_deref() {
            Some("minecraft:player") => true,
            Some(_) => false,
            None => is_likely_player_client(&name, bounds),
        };
        let is_hostile = matches!(class, Some(MobCategory::Monster))
            || is_hostile_entity_name(kind_id.as_deref(), &name);
        return Some(ResolvedCombatEntity {
            health,
            max_health,
            is_player,
            is_hostile,
            is_blocking: living.is_blocking(host).unwrap_or(false),
            kind_id,
        });
    }

    // 3. Remote multiplayer client fallback: `EntityRef::name` + `EntityRef::bounding_box` (`Side: both`).
    let name = entity.name(host).unwrap_or_default();
    let bounds = entity.bounding_box(host);
    if is_non_living_client_entity(&name, bounds) {
        return None;
    }
    let is_player = is_likely_player_client(&name, bounds);
    let is_hostile = is_hostile_entity_name(None, &name);
    Some(ResolvedCombatEntity {
        health: 20.0,
        max_health: 20.0,
        is_player,
        is_hostile,
        is_blocking: false,
        kind_id: None,
    })
}

#[allow(clippy::too_many_arguments)]
fn collect_living_candidates(
    host: &dyn ClientHost,
    level: LevelRef,
    self_id: u32,
    eye: Vec3d,
    range: f64,
    target_players: bool,
    target_mobs: bool,
    state: &DytonState,
) -> Vec<CandidateTarget> {
    let min = [eye.x - range, eye.y - range, eye.z - range];
    let max = [eye.x + range, eye.y + range, eye.z + range];

    let raw_entities = level
        .entities_in(host, min, max)
        .or_else(|| level.all_entities(host))
        .unwrap_or_default();

    let mut all_living = Vec::new();
    let mut saw_other_player = false;

    for entity in raw_entities {
        if entity.id() == self_id {
            continue;
        }
        let Some(info) = resolve_client_entity_combat_info(host, entity, state) else {
            continue;
        };

        let name = entity.name(host).unwrap_or_default();
        if !name.is_empty() && state.is_friend(&name) {
            continue;
        }

        let bounds = entity.bounding_box(host);
        let (aim_point, distance) = match bounds {
            Some(bb) => {
                let aabb = Aabb::from_bounds(bb);
                let height = (aabb.max.y - aabb.min.y).max(0.2);
                let aim = Vec3d::new(
                    (aabb.min.x + aabb.max.x) * 0.5,
                    aabb.min.y + height * 0.65,
                    (aabb.min.z + aabb.max.z) * 0.5,
                );
                (aim, closest_point_aabb_distance(eye, bb))
            }
            None => {
                let Some(pos) = entity.position(host) else {
                    continue;
                };
                let aim = Vec3d::new(pos[0], pos[1] + 0.9, pos[2]);
                (aim, eye.distance_to(aim))
            }
        };

        if !distance.is_finite() || distance > range {
            continue;
        }

        if info.is_player {
            saw_other_player = true;
        }

        let velocity = entity.velocity(host).map(Vec3d::from_arr).unwrap_or(Vec3d::ZERO);

        all_living.push(CandidateTarget {
            entity,
            name: if name.is_empty() {
                info.kind_id
                    .as_deref()
                    .map(|k| k.trim_start_matches("minecraft:").to_string())
                    .unwrap_or_else(|| format!("Entity #{}", entity.id()))
            } else {
                name
            },
            aim_point,
            velocity,
            distance,
            health: info.health,
            max_health: info.max_health,
            is_player: info.is_player,
            is_hostile: info.is_hostile,
            is_blocking: info.is_blocking,
        });
    }

    // Singleplayer fallback: if no other player exists nearby, allow attacking mobs cleanly.
    let singleplayer_fallback = !saw_other_player && target_players;

    all_living
        .into_iter()
        .filter(|c| {
            (target_players && c.is_player)
                || (target_mobs && c.is_hostile)
                || (singleplayer_fallback && (c.is_hostile || target_mobs))
        })
        .collect()
}

fn read_eye_and_angles(host: &dyn ClientHost, self_entity: EntityRef) -> Option<(Vec3d, f32, f32)> {
    if let Some(cam) = host.camera() {
        let eye = self_entity
            .eye_position(host)
            .map(Vec3d::from_arr)
            .unwrap_or_else(|| Vec3d::from_arr(cam.position));
        return Some((eye, cam.yaw, cam.pitch));
    }
    let eye = self_entity
        .eye_position(host)
        .or_else(|| {
            self_entity
                .position(host)
                .map(|p| [p[0], p[1] + 1.62, p[2]])
        })
        .map(Vec3d::from_arr)?;
    let [yaw, pitch] = self_entity.rotation(host).unwrap_or([0.0, 0.0]);
    Some((eye, yaw, pitch))
}

fn update_crosshair_target_snapshot(
    host: &dyn ClientHost,
    self_id: u32,
    eye: Vec3d,
    now: u64,
    state: &mut DytonState,
) {
    if let Some(CrosshairTarget::Entity { entity, point, .. }) = host.crosshair_target() {
        if entity.id() != self_id {
            if let Some(info) = resolve_client_entity_combat_info(host, entity, state) {
                let name = entity
                    .name(host)
                    .filter(|s| !s.is_empty())
                    .unwrap_or_else(|| format!("Entity #{}", entity.id()));
                let dist = eye.distance_to(Vec3d::from_arr(point));
                state.last_target = Some(TargetSnapshot {
                    entity_id: entity.id(),
                    name,
                    health: info.health,
                    max_health: info.max_health,
                    distance: dist,
                    updated_ms: now,
                });
            }
        }
    }
}

fn record_target_snapshot(target: &CandidateTarget, now: u64, state: &mut DytonState) {
    state.last_target = Some(TargetSnapshot {
        entity_id: target.entity.id(),
        name: target.name.clone(),
        health: target.health,
        max_health: target.max_health,
        distance: target.distance,
        updated_ms: now,
    });
}

fn apply_rotation_safe(host: &mut dyn ClientHost, yaw: f32, pitch: f32, state: &mut DytonState) {
    if !yaw.is_finite() || !pitch.is_finite() {
        return;
    }
    let y = wrap_degrees(yaw);
    let p = pitch.clamp(-90.0, 90.0);
    let _ = host.set_local_rotation(y, p);
    state.last_rotation = Some([y, p]);
}

fn set_targeting_entity(
    host: &dyn ClientHost,
    entity: Option<EntityRef>,
    hit_through_walls: bool,
) {
    let mut targeting = host.targeting();
    let want_through = entity.is_some() && hit_through_walls;
    if targeting.entity != entity || targeting.hit_through_walls != want_through {
        targeting.entity = entity;
        targeting.hit_through_walls = want_through;
        let _ = host.set_targeting(targeting);
    }
}

fn clear_pending_targeting(host: &dyn ClientHost) {
    let had_pending = runtime()
        .lock()
        .map(|mut rt| rt.pending_target.take().is_some())
        .unwrap_or(false);
    if had_pending || host.targeting().entity.is_some() {
        set_targeting_entity(host, None, false);
    }
}

fn maybe_client_crit_hop(
    host: &mut dyn ClientHost,
    level: LevelRef,
    self_entity: EntityRef,
    now: u64,
    state: &DytonState,
) {
    let last_hop = runtime().lock().map(|rt| rt.last_crit_hop_ms).unwrap_or(0);
    if now.saturating_sub(last_hop) < 250 {
        return;
    }
    let in_fluid = state.local_server_snapshot.is_in_water
        || state.local_server_snapshot.is_in_lava
        || self_entity
            .fluid_heights(host)
            .map(|list| list.iter().any(|(_, d)| *d > 0.01))
            .unwrap_or(false);
    if in_fluid || state.move_state.sneak {
        return;
    }
    if !is_entity_on_ground_any_side(host, level, self_entity, state) {
        return;
    }
    host.push_player([0.0, 0.085, 0.0]);
    if let Ok(mut rt) = runtime().lock() {
        rt.last_crit_hop_ms = now;
    }
}

/// Checks server-bridged `on_ground`, falling back to velocity + block-below check on remote clients.
fn is_entity_on_ground_any_side(
    host: &dyn ClientHost,
    level: LevelRef,
    entity: EntityRef,
    state: &DytonState,
) -> bool {
    if let Some(og) = state.local_server_snapshot.on_ground {
        return og;
    }
    if let Some(og) = entity.on_ground(host) {
        return og;
    }
    let vy_small = entity
        .velocity(host)
        .map(|v| v[1].abs() < 0.09)
        .unwrap_or(false);
    if !vy_small {
        return false;
    }
    if let Some(pos) = entity.position(host) {
        let below = [
            pos[0].floor() as i32,
            (pos[1] - 0.15).floor() as i32,
            pos[2].floor() as i32,
        ];
        if let Some(bk) = level.block(host, below) {
            return !is_replaceable_block(&bk.id(host));
        }
    }
    false
}

fn refresh_client_hotbar_slot(host: &dyn ClientHost, player: PlayerRef) {
    let Some(slot) = player.selected_slot(host) else {
        return;
    };
    if slot >= 9 {
        return;
    }
    let held_id = host
        .living(player.entity())
        .and_then(|l| l.hand_item(host, Hand::Main))
        .map(|s| s.item().id(host))
        .filter(|id| !id.is_empty());

    if let Ok(mut rt) = runtime().lock() {
        rt.hotbar_cache[slot] = held_id;
    }
}

fn find_hotbar_slot<F: Fn(&str) -> bool>(predicate: F) -> Option<u8> {
    let rt = runtime().lock().ok()?;
    for (idx, item) in rt.hotbar_cache.iter().enumerate() {
        if let Some(id) = item {
            if predicate(id) {
                return Some(idx as u8);
            }
        }
    }
    None
}

fn try_swap_to_hotbar_predicate<F: Fn(&str) -> bool>(
    host: &mut dyn ClientHost,
    player: PlayerRef,
    now: u64,
    restore_delay_ms: u64,
    predicate: F,
) -> bool {
    // Already holding matching item?
    if let Some(held) = host
        .living(player.entity())
        .and_then(|l| l.hand_item(host, Hand::Main))
    {
        if predicate(&held.item().id(host)) {
            return true;
        }
    }

    let Some(target_slot) = find_hotbar_slot(predicate) else {
        return false;
    };

    let current_slot = player.selected_slot(host).unwrap_or(0).min(8) as u8;
    if current_slot != target_slot {
        if let Ok(mut rt) = runtime().lock() {
            if rt.restore_slot.is_none() {
                rt.restore_slot = Some((current_slot, now.saturating_add(restore_delay_ms)));
            }
        }
        return host.select_hotbar_slot(target_slot).is_ok();
    }
    true
}

fn maybe_restore_hotbar_slot(host: &mut dyn ClientHost, now: u64) {
    let to_restore = runtime().lock().ok().and_then(|mut rt| {
        if let Some((slot, due_ms)) = rt.restore_slot {
            if now >= due_ms {
                rt.restore_slot = None;
                return Some(slot);
            }
        }
        None
    });

    if let Some(slot) = to_restore {
        let _ = host.select_hotbar_slot(slot);
    }
}

/// Closest Euclidean distance from `point` to axis-aligned bounding box `bounds`.
/// Matches Minecraft's `EntityReach::Attack` hitbox distance calculation.
pub fn closest_point_aabb_distance(point: Vec3d, bounds: [[f64; 3]; 2]) -> f64 {
    let min_x = bounds[0][0].min(bounds[1][0]);
    let min_y = bounds[0][1].min(bounds[1][1]);
    let min_z = bounds[0][2].min(bounds[1][2]);
    let max_x = bounds[0][0].max(bounds[1][0]);
    let max_y = bounds[0][1].max(bounds[1][1]);
    let max_z = bounds[0][2].max(bounds[1][2]);

    let cx = point.x.clamp(min_x, max_x);
    let cy = point.y.clamp(min_y, max_y);
    let cz = point.z.clamp(min_z, max_z);

    let dx = point.x - cx;
    let dy = point.y - cy;
    let dz = point.z - cz;
    (dx * dx + dy * dy + dz * dz).sqrt()
}

/// Slab ray-AABB intersection returning entry distance `t` in `[0.0, max_dist]`.
pub fn ray_aabb_intersect(
    origin: Vec3d,
    dir: Vec3d,
    bounds: [[f64; 3]; 2],
    max_dist: f64,
) -> Option<f64> {
    let min = [
        bounds[0][0].min(bounds[1][0]),
        bounds[0][1].min(bounds[1][1]),
        bounds[0][2].min(bounds[1][2]),
    ];
    let max = [
        bounds[0][0].max(bounds[1][0]),
        bounds[0][1].max(bounds[1][1]),
        bounds[0][2].max(bounds[1][2]),
    ];
    let orig = [origin.x, origin.y, origin.z];
    let d = [dir.x, dir.y, dir.z];

    let mut tmin = 0.0_f64;
    let mut tmax = max_dist;

    for i in 0..3 {
        if d[i].abs() < 1e-9 {
            if orig[i] < min[i] || orig[i] > max[i] {
                return None;
            }
        } else {
            let inv = 1.0 / d[i];
            let mut t1 = (min[i] - orig[i]) * inv;
            let mut t2 = (max[i] - orig[i]) * inv;
            if t1 > t2 {
                std::mem::swap(&mut t1, &mut t2);
            }
            tmin = tmin.max(t1);
            tmax = tmax.min(t2);
            if tmin > tmax {
                return None;
            }
        }
    }

    if tmin >= 0.0 && tmin <= max_dist {
        Some(tmin)
    } else {
        None
    }
}

/// Two-step iterative ballistic lead + gravity drop solver for bows/crossbows/tridents.
pub fn solve_ballistic_aim(
    eye: Vec3d,
    target_pos: Vec3d,
    target_vel: Vec3d,
    projectile_speed: f64,
    gravity: f64,
) -> (f32, f32) {
    let speed = projectile_speed.max(0.5);
    let mut t = (eye.distance_to(target_pos) / speed).clamp(0.0, 60.0);

    // Refine time-of-flight against moving target position.
    for _ in 0..2 {
        let predicted = Vec3d::new(
            target_pos.x + target_vel.x * t,
            target_pos.y + target_vel.y * t,
            target_pos.z + target_vel.z * t,
        );
        t = (eye.distance_to(predicted) / speed).clamp(0.0, 60.0);
    }

    // Also blend with crate::math::lead_projectile for exact consistency at close range.
    if t < 0.5 {
        return lead_projectile(eye, target_pos, target_vel, speed, gravity);
    }

    // Account for mild air drag (~0.99/tick) on horizontal travel + quadratic gravity drop.
    let drag_t = t * (1.0 + 0.005 * t).min(1.35);
    let aim = Vec3d::new(
        target_pos.x + target_vel.x * drag_t,
        target_pos.y + target_vel.y * drag_t + 0.5 * gravity * drag_t * drag_t,
        target_pos.z + target_vel.z * drag_t,
    );
    Vec3d::look_angles_to(eye, aim)
}

/// Computes vanilla projectile launch speed (blocks/tick) and gravity (blocks/tick^2).
pub fn projectile_params_for_item(item_id: &str, ticks_used: i32) -> Option<(f64, f64)> {
    let lower = item_id.to_ascii_lowercase();
    if lower.contains("crossbow") {
        Some((3.15, 0.05))
    } else if lower.contains("bow") {
        let f = (ticks_used.max(1) as f64 / 20.0).min(1.0);
        let power = ((f * f + f * 2.0) / 3.0).clamp(0.15, 1.0);
        Some((power * 3.0, 0.05))
    } else if lower.contains("trident") {
        Some((2.5, 0.05))
    } else {
        None
    }
}

/// Computes client-side counter-push vector when sudden knockback impulse is detected.
pub fn compute_client_velocity_counter(
    dv: [f64; 3],
    h_scale: f64,
    v_scale: f64,
) -> Option<[f32; 3]> {
    let horiz = (dv[0] * dv[0] + dv[2] * dv[2]).sqrt();
    if horiz < 0.12 && dv[1] < 0.14 {
        return None;
    }
    let h_remove = (1.0 - h_scale.clamp(0.0, 1.0)).clamp(0.0, 1.0);
    let v_remove = (1.0 - v_scale.clamp(0.0, 1.0)).clamp(0.0, 1.0);
    if h_remove <= 0.001 && v_remove <= 0.001 {
        return None;
    }
    let px = (-dv[0] * h_remove).clamp(-1.25, 1.25) as f32;
    let py = if dv[1] > 0.0 {
        (-dv[1] * v_remove).clamp(-0.85, 0.85) as f32
    } else {
        0.0
    };
    let pz = (-dv[2] * h_remove).clamp(-1.25, 1.25) as f32;
    if !px.is_finite() || !py.is_finite() || !pz.is_finite() {
        return None;
    }
    Some([px, py, pz])
}

/// Determines whether a `living_knockback` event targets the local player.
pub fn is_velocity_target(entity_id: i32, kind: &str, local_player_id: Option<u32>) -> bool {
    if let Some(local_id) = local_player_id {
        if entity_id >= 0 && (entity_id as u32) == local_id {
            return true;
        }
    }
    kind == "minecraft:player" && local_player_id.is_none()
}

// ---------------------------------------------------------------------------
// Item, Block & Entity Classification Helpers
// ---------------------------------------------------------------------------

pub fn is_axe_item(id: &str) -> bool {
    let lower = id.to_ascii_lowercase();
    lower.ends_with("_axe") || lower == "minecraft:axe"
}

pub fn is_totem_item(id: &str) -> bool {
    let lower = id.to_ascii_lowercase();
    lower.contains("totem_of_undying") || lower.contains("totem")
}

pub fn is_end_crystal_item(id: &str) -> bool {
    let lower = id.to_ascii_lowercase();
    lower.contains("end_crystal")
}

pub fn is_crystal_base_block(id: &str) -> bool {
    let lower = id.to_ascii_lowercase();
    lower.ends_with("obsidian") || lower.ends_with("bedrock")
}

pub fn is_surround_block_item(id: &str) -> bool {
    let lower = id.to_ascii_lowercase();
    lower.ends_with("obsidian")
        || lower.ends_with("ender_chest")
        || lower.ends_with("cobblestone")
        || lower.ends_with("cobbled_deepslate")
        || lower.ends_with("netherrack")
}

pub fn is_respawn_anchor_id(id: &str) -> bool {
    id.to_ascii_lowercase().contains("respawn_anchor")
}

pub fn is_glowstone_item(id: &str) -> bool {
    let lower = id.to_ascii_lowercase();
    lower == "minecraft:glowstone" || lower.ends_with(":glowstone")
}

pub fn is_air_block(id: &str) -> bool {
    let lower = id.to_ascii_lowercase();
    lower.is_empty()
        || lower.ends_with(":air")
        || lower.ends_with(":cave_air")
        || lower.ends_with(":void_air")
}

pub fn is_replaceable_block(id: &str) -> bool {
    if is_air_block(id) {
        return true;
    }
    let lower = id.to_ascii_lowercase();
    lower.ends_with(":water")
        || lower.ends_with(":lava")
        || lower.ends_with(":short_grass")
        || lower.ends_with(":tall_grass")
        || lower.ends_with(":snow")
        || lower.ends_with(":fern")
}

fn is_end_crystal_entity(host: &dyn Host, entity: EntityRef) -> bool {
    if let Some(kind) = entity.kind(host) {
        if kind.id(host).to_ascii_lowercase().contains("end_crystal") {
            return true;
        }
    }
    if let Some(name) = entity.name(host) {
        let lower = name.to_ascii_lowercase();
        if lower.contains("end crystal")
            || lower.contains("end_crystal")
            || lower.contains("end kristali")
        {
            return true;
        }
    }
    false
}

fn is_likely_player_client(name: &str, bounds: Option<[[f64; 3]; 2]>) -> bool {
    if name.is_empty() || is_hostile_entity_name(None, name) || is_known_passive_name(name) {
        return false;
    }
    // Player AABB is 0.6 wide x 1.8 tall (or 1.5 when sneaking).
    if let Some(bb) = bounds {
        let w = (bb[1][0] - bb[0][0]).abs();
        let h = (bb[1][1] - bb[0][1]).abs();
        return (0.45..=0.75).contains(&w) && (1.35..=1.95).contains(&h);
    }
    false
}

pub fn is_hostile_entity_name(kind_id: Option<&str>, display_name: &str) -> bool {
    const HOSTILES: &[&str] = &[
        "zombie",
        "skeleton",
        "creeper",
        "spider",
        "enderman",
        "witch",
        "pillager",
        "vindicator",
        "evoker",
        "ravager",
        "blaze",
        "ghast",
        "wither",
        "warden",
        "phantom",
        "slime",
        "magma",
        "hoglin",
        "zoglin",
        "piglin_brute",
        "drowned",
        "husk",
        "stray",
        "bogged",
        "breeze",
        "guardian",
        "shulker",
        "silverfish",
        "endermite",
        "vex",
        "ender_dragon",
        "creaking",
        // Turkish display names for remote client fallback:
        "zombi",
        "iskelet",
        "örümcek",
        "cadı",
        "yağmacı",
        "alaz",
        "hayalet",
        "gardiyan",
    ];
    let hay_kind = kind_id.unwrap_or("").to_ascii_lowercase();
    let hay_name = display_name.to_ascii_lowercase();
    HOSTILES
        .iter()
        .any(|k| hay_kind.contains(k) || hay_name.contains(k))
}

fn is_known_passive_name(name: &str) -> bool {
    const PASSIVES: &[&str] = &[
        "cow", "pig", "sheep", "chicken", "villager", "horse", "donkey", "mule", "wolf", "cat",
        "fox", "rabbit", "bee", "iron golem", "snow golem", "squid", "cod", "salmon", "dolphin",
        "turtle", "parrot", "bat", "frog", "allay", "camel", "sniffer", "armadillo", "llama",
        "inek", "domuz", "koyun", "tavuk", "köylü", "at", "kurt", "kedi", "tilki", "tavşan",
    ];
    let lower = name.to_ascii_lowercase();
    PASSIVES.iter().any(|k| lower.contains(k))
}

/// Ensures yaw difference helper is exercised cleanly in tests & runtime.
#[allow(dead_code)]
pub fn angular_error(from_yaw: f32, from_pitch: f32, to_yaw: f32, to_pitch: f32) -> f32 {
    let dy = angle_diff(from_yaw, to_yaw);
    let dp = to_pitch - from_pitch;
    (dy * dy + dp * dp).sqrt()
}

// ---------------------------------------------------------------------------
// Unit Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use mod_api::{
        AttackEntityEvent, ClientAttackTargetEvent, CriticalHitEvent, ExplosionKnockbackEvent,
        HurtSource, KnockbackEntry, LevelRandomHost, LivingKnockbackEvent,
    };

    struct DummyServerHost;
    impl Host for DummyServerHost {}
    impl ServerHost for DummyServerHost {}

    struct DummyRandomHost;
    impl LevelRandomHost for DummyRandomHost {}

    struct DummyClientHost {
        now: u64,
        pushes: Vec<[f32; 3]>,
    }
    impl Host for DummyClientHost {}
    impl ClientHost for DummyClientHost {
        fn millis(&self) -> u64 {
            self.now
        }
        fn push_player(&mut self, vel: [f32; 3]) {
            self.pushes.push(vel);
        }
    }

    #[test]
    fn test_velocity_living_knockback_cancels_at_zero() {
        let mut st = DytonState::new();
        st.local_player_entity_id = Some(42);
        st.set_enabled("velocity", true, 100);
        if let Some(m) = st.get_module_mut("velocity") {
            if let Some(s) = m.settings.iter_mut().find(|s| s.key == "horizontal") {
                if let crate::state::SettingValue::Float { value, .. } = &mut s.value {
                    *value = 0.0;
                }
            }
        }
        st.sync_server_flags();

        let src = HurtSource {
            kind: "minecraft:player_attack",
            direct_entity: 7,
            causing_entity: 7,
            position: Some([0.0, 64.0, 0.0]),
        };
        let mut ev = LivingKnockbackEvent {
            entity: 42,
            kind: "minecraft:player",
            source: &src,
            attacker: 7,
            attacker_main: None,
            attacker_off: None,
            entry: KnockbackEntry::Full,
            strength: 0.4,
            x: 1.0,
            z: 0.0,
            cancelled: false,
        };
        let mut host = DummyRandomHost;
        let flow = on_living_knockback(&mut host, &mut ev, &st);
        assert_eq!(flow, Flow::Cancel);
        assert!(ev.cancelled);
        assert_eq!(ev.strength, 0.0);
    }

    #[test]
    fn test_velocity_living_knockback_scales_partial() {
        let mut st = DytonState::new();
        st.local_player_entity_id = Some(42);
        if let Some(m) = st.get_module_mut("velocity") {
            if let Some(s) = m.setting_mut("horizontal") {
                s.value.set_float(0.5);
            }
        }
        st.set_enabled("velocity", true, 100);

        let src = HurtSource {
            kind: "minecraft:mob_attack",
            direct_entity: 9,
            causing_entity: 9,
            position: None,
        };
        let mut ev = LivingKnockbackEvent {
            entity: 42,
            kind: "minecraft:player",
            source: &src,
            attacker: 9,
            attacker_main: None,
            attacker_off: None,
            entry: KnockbackEntry::Short,
            strength: 0.8,
            x: 0.5,
            z: 0.5,
            cancelled: false,
        };
        let mut host = DummyRandomHost;
        let flow = on_living_knockback(&mut host, &mut ev, &st);
        assert_eq!(flow, Flow::Continue);
        assert!(!ev.cancelled);
        assert!((ev.strength - 0.4).abs() < 1e-6);
    }

    #[test]
    fn test_velocity_ignores_other_entities() {
        let mut st = DytonState::new();
        st.local_player_entity_id = Some(42);
        st.set_enabled("velocity", true, 100);

        let src = HurtSource {
            kind: "minecraft:player_attack",
            direct_entity: 42,
            causing_entity: 42,
            position: None,
        };
        let mut ev = LivingKnockbackEvent {
            entity: 99,
            kind: "minecraft:zombie",
            source: &src,
            attacker: 42,
            attacker_main: None,
            attacker_off: None,
            entry: KnockbackEntry::Full,
            strength: 0.5,
            x: 1.0,
            z: 0.0,
            cancelled: false,
        };
        let mut host = DummyRandomHost;
        let flow = on_living_knockback(&mut host, &mut ev, &st);
        assert_eq!(flow, Flow::Continue);
        assert!((ev.strength - 0.5).abs() < 1e-6);
    }

    #[test]
    fn test_explosion_knockback_scales_player() {
        let mut st = DytonState::new();
        if let Some(m) = st.get_module_mut("velocity") {
            if let Some(h) = m.setting_mut("horizontal") {
                h.value.set_float(0.25);
            }
            if let Some(v) = m.setting_mut("vertical") {
                v.value.set_float(0.5);
            }
        }
        st.set_enabled("velocity", true, 100);

        let mut vel = [2.0, 1.0, -4.0];
        let mut ev = ExplosionKnockbackEvent {
            dimension: "minecraft:overworld",
            center: [0.0, 64.0, 0.0],
            blocks: &[],
            entity: None,
            knockback_velocity: &mut vel,
        };
        let mut host = DummyServerHost;
        on_explosion_knockback(&mut host, &mut ev, &st);
        assert!((vel[0] - 0.5).abs() < 1e-6);
        assert!((vel[1] - 0.5).abs() < 1e-6);
        assert!((vel[2] - (-1.0)).abs() < 1e-6);
    }

    #[test]
    fn test_critical_hit_forces_crit_multiplier() {
        let mut st = DytonState::new();
        st.set_enabled("criticals", true, 100);

        let mut ev = CriticalHitEvent {
            target_kind: "minecraft:zombie",
            vanilla_critical: false,
            critical: false,
            damage_multiplier: 1.0,
        };
        let mut host = DummyServerHost;
        on_critical_hit(&mut host, &mut ev, &st);
        assert!(ev.critical);
        assert!((ev.damage_multiplier - 1.5).abs() < 1e-6);
    }

    #[test]
    fn test_client_attack_target_injects_pending_reach_entity() {
        let mut st = DytonState::new();
        st.set_enabled("reach", true, 100);
        {
            let mut rt = runtime().lock().unwrap();
            rt.pending_target = Some(EntityRef(77));
        }

        let mut targets = Vec::new();
        let mut ev = ClientAttackTargetEvent {
            targets: &mut targets,
            cancelled: false,
        };
        let mut host = DummyClientHost {
            now: 1000,
            pushes: Vec::new(),
        };
        let flow = on_client_attack_target(&mut host, &mut ev, &mut st);
        assert_eq!(flow, Flow::Continue);
        assert_eq!(targets, vec![EntityRef(77)]);
        assert_eq!(st.hit_marker_until_ms, 1000 + HIT_MARKER_DURATION_MS);

        // Clean up global runtime state for parallel tests.
        if let Ok(mut rt) = runtime().lock() {
            rt.pending_target = None;
        }
    }

    #[test]
    fn test_attack_entity_friend_protection() {
        let mut st = DytonState::new();
        st.toggle_friend("minecraft:wolf");
        let mut ev = AttackEntityEvent {
            dimension: "minecraft:overworld",
            entity: 12,
            kind: "minecraft:wolf",
            pos: [0.0, 64.0, 0.0],
            cancelled: false,
        };
        let mut host = DummyServerHost;
        let flow = on_attack_entity(&mut host, &mut ev, &mut st);
        assert_eq!(flow, Flow::Cancel);
        assert!(ev.cancelled);
    }

    #[test]
    fn test_ray_aabb_and_closest_distance() {
        let eye = Vec3d::new(0.0, 1.62, 0.0);
        let dir = Vec3d::new(0.0, 0.0, 1.0);
        let bb = [[-0.3, 0.0, 3.7], [0.3, 1.8, 4.3]];

        let dist = closest_point_aabb_distance(eye, bb);
        assert!((dist - 3.7).abs() < 1e-6);

        let hit = ray_aabb_intersect(eye, dir, bb, 5.0);
        assert!(hit.is_some());
        assert!((hit.unwrap() - 3.7).abs() < 1e-6);

        let miss = ray_aabb_intersect(eye, Vec3d::new(1.0, 0.0, 0.0), bb, 5.0);
        assert!(miss.is_none());
    }

    #[test]
    fn test_ballistic_aim_leads_moving_target_and_elevates_for_gravity() {
        let eye = Vec3d::new(0.0, 65.62, 0.0);
        let target = Vec3d::new(0.0, 65.0, 24.0);
        let stationary_pitch = Vec3d::look_angles_to(eye, target).1;
        let (lead_yaw, lead_pitch) =
            solve_ballistic_aim(eye, target, Vec3d::new(0.25, 0.0, 0.0), 3.0, 0.05);

        // Moving toward +X means yaw shifts negative (towards East/+X in Minecraft yaw).
        assert!(lead_yaw < -1.0, "expected negative yaw lead toward +X, got {lead_yaw}");
        // Gravity compensation aims higher (more negative pitch in MC).
        assert!(
            lead_pitch < stationary_pitch - 1.5,
            "expected higher pitch for gravity drop: lead={lead_pitch}, flat={stationary_pitch}"
        );
    }

    #[test]
    fn test_projectile_params_and_item_classifiers() {
        let (bow_speed, g) = projectile_params_for_item("minecraft:bow", 20).unwrap();
        assert!((bow_speed - 3.0).abs() < 1e-6);
        assert!((g - 0.05).abs() < 1e-6);
        assert!(projectile_params_for_item("minecraft:crossbow", 1).is_some());
        assert!(projectile_params_for_item("minecraft:diamond_sword", 10).is_none());

        assert!(is_axe_item("minecraft:netherite_axe"));
        assert!(!is_axe_item("minecraft:diamond_sword"));
        assert!(is_totem_item("minecraft:totem_of_undying"));
        assert!(is_end_crystal_item("minecraft:end_crystal"));
        assert!(is_crystal_base_block("minecraft:obsidian"));
        assert!(is_crystal_base_block("minecraft:bedrock"));
        assert!(is_surround_block_item("minecraft:crying_obsidian"));
        assert!(is_respawn_anchor_id("minecraft:respawn_anchor"));
        assert!(is_glowstone_item("minecraft:glowstone"));
        assert!(is_hostile_entity_name(Some("minecraft:zombie"), "Zombie"));
        assert!(!is_hostile_entity_name(Some("minecraft:cow"), "Cow"));
    }

    #[test]
    fn test_client_velocity_counter_push() {
        let push = compute_client_velocity_counter([0.4, 0.35, -0.2], 0.0, 0.0).unwrap();
        assert!((push[0] - (-0.4)).abs() < 1e-5);
        assert!((push[1] - (-0.35)).abs() < 1e-5);
        assert!((push[2] - 0.2).abs() < 1e-5);

        // Tiny normal walking delta should not trigger counter push.
        assert!(compute_client_velocity_counter([0.05, 0.0, 0.05], 0.0, 0.0).is_none());
    }

    #[test]
    fn test_critical_hit_skips_other_players_when_actor_known() {
        struct OtherActorPlayers;
        impl mod_api::Players for OtherActorPlayers {
            fn acting_player(&self) -> Option<PlayerRef> {
                Some(PlayerRef(777))
            }
        }
        struct OtherActorServer(OtherActorPlayers);
        impl Host for OtherActorServer {}
        impl ServerHost for OtherActorServer {
            fn players(&self) -> &dyn mod_api::Players {
                &self.0
            }
        }

        let mut st = DytonState::new();
        st.local_player_uuid = Some(111);
        st.set_enabled("criticals", true, 100);

        let mut ev = CriticalHitEvent {
            target_kind: "minecraft:zombie",
            vanilla_critical: false,
            critical: false,
            damage_multiplier: 1.0,
        };
        let mut host = OtherActorServer(OtherActorPlayers);
        on_critical_hit(&mut host, &mut ev, &st);
        assert!(!ev.critical, "other players must not get forced crits");
    }

    #[test]
    fn test_client_entity_resolution_without_living_and_killaura_reach_sync() {
        let mut st = DytonState::new();
        // Verify KillAura range raises server reach attribute even when `reach` module is off.
        if let Some(m) = st.get_module_mut("kill_aura") {
            if let Some(r) = m.setting_mut("range") {
                r.value.set_float(6.0);
            }
        }
        st.set_enabled("kill_aura", true, 100);
        assert!(st.server_flags.reach_active);
        assert!((st.server_flags.reach_dist - 6.0).abs() < 1e-6);

        // Verify server_entity_cache resolves living target even when ClientHost::living returns None.
        st.server_entity_cache.insert(
            88,
            crate::state::EntityInfoSnapshot {
                is_living: true,
                is_player: false,
                is_hostile: true,
                alive: true,
                health: 16.0,
                max_health: 20.0,
                is_blocking: true,
                is_end_crystal: false,
                kind_id: "minecraft:zombie".to_string(),
                ..crate::state::EntityInfoSnapshot::default()
            },
        );
        let client = DummyClientHost {
            now: 200,
            pushes: Vec::new(),
        };
        let resolved = resolve_client_entity_combat_info(&client, EntityRef(88), &st)
            .expect("cached living zombie must resolve even when client host.living() is None");
        assert!(resolved.is_hostile);
        assert!(resolved.is_blocking);
        assert!((resolved.health - 16.0).abs() < 1e-6);

        // Verify non-living client filter keeps mobs/players and excludes items/arrows/armor stands.
        let player_bb = Some([[-0.3, 0.0, -0.3], [0.3, 1.8, 0.3]]);
        assert!(!is_non_living_client_entity("Zombie", player_bb));
        assert!(!is_non_living_client_entity("Cow", player_bb));
        assert!(!is_non_living_client_entity("Player28585", player_bb));
        assert!(is_non_living_client_entity("Arrow", player_bb));
        assert!(is_non_living_client_entity("Experience Orb", player_bb));
        assert!(is_non_living_client_entity("Armor Stand", player_bb));
        assert!(is_non_living_client_entity("Item", player_bb));
        assert!(is_non_living_client_entity("End Crystal", None));
    }
}
