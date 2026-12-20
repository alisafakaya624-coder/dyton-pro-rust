//! Movement, Player, World, and Misc gameplay modules wired directly to real
//! Horizon 26.3 `mod_api` ClientHost, ServerHost, and LoopContext hooks.
//!
//! Implemented modules:
//! - Movement: `fly`, `speed`, `sprint`, `auto_walk`, `safe_walk`, `no_fall`,
//!   `step`, `jesus`, `spider`, `scaffold`, `boat_steer`, `freecam`
//! - Player / World / Misc: `fullbright`, `fast_place`, `fast_break`, `nuker`,
//!   `AutoMine`, `auto_farm`, `lawn_mower`, `auto_tool`, `auto_eat`, `anti_afk`,
//!   `time_changer`, `weather_control`, `no_weather`, `auto_respawn`,
//!   `portal_chat`, `anti_hunger`, `no_rotate`, `timer`, `liquid_interact`

use crate::math::{angle_diff, Vec3d};
use crate::state::{DytonState, EntityInfoSnapshot, LocalServerSnapshot, MoveState, WeatherMode};
#[allow(unused_imports)]
use mod_api::prelude::*;
use mod_api::{
    ActiveEffect, CameraPoseEvent, ClientHost, CrosshairTarget, EquipmentSlot, Flow,
    FoodLevelChangedEvent, Host, HostSide, LevelRef, LivingFallEvent, LoopContext, MobCategory,
    MovementInputEvent, PlayerBreakSpeedEvent, PlayerRef, ScreenOpening, ScreenOpeningEvent,
    ServerHost, ServerTickEvent, ServerTickPhase, TickTargetMillisEvent, WeatherChangeEvent,
};
use std::sync::{Mutex, OnceLock};

/// Vanilla default player step height (blocks).
const VANILLA_STEP_HEIGHT: f64 = 0.6;
/// Vanilla default player fly speed (`Abilities.flyingSpeed`).
const VANILLA_FLY_SPEED: f32 = 0.05;
/// Maximum blocks broken per server tick by `nuker` / `auto_farm` / `lawn_mower`.
const MAX_BREAKS_PER_TICK: usize = 3;
/// Minimum ticks between `scaffold` block placements.
const SCAFFOLD_COOLDOWN_TICKS: u64 = 2;
/// Minimum ticks between `anti_afk` nudges while idle.
const ANTI_AFK_INTERVAL_TICKS: u64 = 100;
/// Single-tick rotation jump threshold (degrees) considered a forced server snap for `no_rotate`.
const NO_ROTATE_SNAP_THRESHOLD_DEG: f32 = 55.0;

#[derive(Debug, Default)]
struct MovementRuntime {
    fly_abilities_applied: bool,
    fullbright_effect_applied: bool,
    step_attr_applied: bool,
    auto_mine_holding: bool,
    auto_eat_holding: bool,
    auto_eat_prev_slot: Option<u8>,
    liquid_interact_applied: bool,
    scaffold_last_place_tick: u64,
    fast_place_last_tick: u64,
    anti_afk_idle_ticks: u64,
    anti_afk_pulse_jump: bool,
    anti_afk_yaw_sign: f32,
    freecam_was_enabled: bool,
    mining_block_pos: Option<[i32; 3]>,
    food_hotbar_slot: Option<u8>,
    block_hotbar_slot: Option<u8>,
    mod_rotated_this_tick: bool,
    nuker_cursor: usize,
    weather_last_applied: Option<WeatherMode>,
}

static RUNTIME: OnceLock<Mutex<MovementRuntime>> = OnceLock::new();

fn runtime() -> &'static Mutex<MovementRuntime> {
    RUNTIME.get_or_init(|| {
        Mutex::new(MovementRuntime {
            anti_afk_yaw_sign: 1.0,
            ..MovementRuntime::default()
        })
    })
}

// ============================================================================
// Pure Physics / Classification Helpers (Unit-Testable & Zero-Panic)
// ============================================================================

/// Returns `true` if `block_id` is air or empty space.
#[inline]
pub fn is_air_block_id(block_id: &str) -> bool {
    matches!(
        block_id,
        "" | "minecraft:air" | "minecraft:cave_air" | "minecraft:void_air"
    )
}

/// Returns `true` if `block_id` is a liquid (water / lava / bubble column).
#[inline]
pub fn is_fluid_block_id(block_id: &str) -> bool {
    matches!(
        block_id,
        "minecraft:water"
            | "minecraft:flowing_water"
            | "minecraft:lava"
            | "minecraft:flowing_lava"
            | "minecraft:bubble_column"
    )
}

/// Returns `true` if a block provides no solid footing / can be replaced by Scaffold.
#[inline]
pub fn is_replaceable_or_non_solid(block_id: &str) -> bool {
    is_air_block_id(block_id)
        || is_fluid_block_id(block_id)
        || matches!(
            block_id,
            "minecraft:short_grass"
                | "minecraft:tall_grass"
                | "minecraft:fern"
                | "minecraft:large_fern"
                | "minecraft:snow"
                | "minecraft:vine"
                | "minecraft:dead_bush"
                | "minecraft:fire"
                | "minecraft:soul_fire"
                | "minecraft:light"
                | "minecraft:structure_void"
                | "minecraft:leaf_litter"
        )
}

/// Returns `true` if a block should never be broken by `nuker`.
#[inline]
pub fn is_unbreakable_block_id(block_id: &str) -> bool {
    is_air_block_id(block_id)
        || is_fluid_block_id(block_id)
        || matches!(
            block_id,
            "minecraft:bedrock"
                | "minecraft:barrier"
                | "minecraft:command_block"
                | "minecraft:chain_command_block"
                | "minecraft:repeating_command_block"
                | "minecraft:end_portal_frame"
                | "minecraft:end_portal"
                | "minecraft:end_gateway"
                | "minecraft:nether_portal"
                | "minecraft:jigsaw"
                | "minecraft:structure_block"
                | "minecraft:reinforced_deepslate"
        )
}

/// Returns `true` if `block_id` is grass/flower foliage targeted by `lawn_mower`.
#[inline]
pub fn is_lawn_block_id(block_id: &str) -> bool {
    matches!(
        block_id,
        "minecraft:short_grass"
            | "minecraft:tall_grass"
            | "minecraft:fern"
            | "minecraft:large_fern"
            | "minecraft:dead_bush"
            | "minecraft:dandelion"
            | "minecraft:poppy"
            | "minecraft:blue_orchid"
            | "minecraft:allium"
            | "minecraft:azure_bluet"
            | "minecraft:red_tulip"
            | "minecraft:orange_tulip"
            | "minecraft:white_tulip"
            | "minecraft:pink_tulip"
            | "minecraft:oxeye_daisy"
            | "minecraft:cornflower"
            | "minecraft:lily_of_the_valley"
            | "minecraft:sunflower"
            | "minecraft:lilac"
            | "minecraft:rose_bush"
            | "minecraft:peony"
            | "minecraft:pink_petals"
            | "minecraft:wildflowers"
            | "minecraft:bush"
            | "minecraft:firefly_bush"
            | "minecraft:leaf_litter"
            | "minecraft:short_dry_grass"
            | "minecraft:tall_dry_grass"
    )
}

/// Returns `true` if `block_id` + optional `"age"` property represents a mature harvestable crop.
pub fn is_mature_crop(block_id: &str, age_prop: Option<&str>) -> bool {
    match block_id {
        "minecraft:wheat" | "minecraft:carrots" | "minecraft:potatoes" => age_prop == Some("7"),
        "minecraft:beetroots"
        | "minecraft:nether_wart"
        | "minecraft:sweet_berry_bush"
        | "minecraft:torchflower_crop" => age_prop == Some("3"),
        "minecraft:cocoa" => age_prop == Some("2"),
        "minecraft:pitcher_crop" => age_prop == Some("4"),
        "minecraft:melon" | "minecraft:pumpkin" => true,
        _ => false,
    }
}

/// Returns a food priority score (`0` = not a safe edible food; higher = better food) for `auto_eat`.
pub fn edible_food_priority(item_id: &str) -> u8 {
    match item_id {
        "minecraft:golden_carrot" => 100,
        "minecraft:cooked_beef" | "minecraft:cooked_porkchop" => 95,
        "minecraft:golden_apple" => 90,
        "minecraft:cooked_mutton" | "minecraft:cooked_salmon" => 85,
        "minecraft:cooked_chicken" | "minecraft:cooked_cod" | "minecraft:cooked_rabbit" => 80,
        "minecraft:baked_potato" | "minecraft:bread" | "minecraft:pumpkin_pie" => 75,
        "minecraft:rabbit_stew" | "minecraft:mushroom_stew" | "minecraft:beetroot_soup" => 70,
        "minecraft:apple" | "minecraft:carrot" | "minecraft:melon_slice" => 55,
        "minecraft:sweet_berries"
        | "minecraft:glow_berries"
        | "minecraft:cookie"
        | "minecraft:dried_kelp"
        | "minecraft:honey_bottle"
        | "minecraft:beetroot" => 40,
        "minecraft:enchanted_golden_apple" => 35,
        _ => 0,
    }
}

/// Returns `true` if `item_id` is a common solid building block suitable for `scaffold`.
pub fn is_scaffold_block_id(item_id: &str) -> bool {
    if !item_id.starts_with("minecraft:") {
        return false;
    }
    let name = &item_id["minecraft:".len()..];
    if name.contains("sword")
        || name.contains("pickaxe")
        || name.contains("axe")
        || name.contains("shovel")
        || name.contains("hoe")
        || name.contains("helmet")
        || name.contains("chestplate")
        || name.contains("leggings")
        || name.contains("boots")
        || name.contains("potion")
        || name.contains("arrow")
        || name.contains("bucket")
        || name.contains("egg")
        || name.contains("seed")
        || name.contains("ingot")
        || name.contains("nugget")
        || name.contains("dust")
        || name.contains("torch")
        || name.contains("slab")
        || name.contains("stairs")
        || name.contains("fence")
        || name.contains("wall")
        || name.contains("door")
        || name.contains("trapdoor")
        || name.contains("button")
        || name.contains("pressure_plate")
        || name.contains("sign")
        || name.contains("banner")
        || name.contains("bed")
        || name.contains("chest")
        || name.contains("shulker")
        || name.contains("tnt")
        || name.contains("sand")
        || name.contains("gravel")
        || name.contains("anvil")
        || name.contains("concrete_powder")
    {
        return false;
    }
    matches!(
        name,
        "cobblestone"
            | "cobbled_deepslate"
            | "stone"
            | "deepslate"
            | "dirt"
            | "coarse_dirt"
            | "netherrack"
            | "blackstone"
            | "basalt"
            | "end_stone"
            | "obsidian"
            | "crying_obsidian"
            | "sandstone"
            | "red_sandstone"
            | "bricks"
            | "stone_bricks"
            | "deepslate_bricks"
            | "nether_bricks"
            | "quartz_block"
            | "smooth_stone"
            | "andesite"
            | "diorite"
            | "granite"
            | "tuff"
            | "calcite"
            | "prismarine"
            | "terracotta"
            | "glass"
    ) || name.ends_with("_planks")
        || name.ends_with("_wool")
        || name.ends_with("_concrete")
        || name.ends_with("_terracotta")
        || name.ends_with("_log")
        || name.ends_with("_wood")
        || name.ends_with("_bricks")
}

/// Computes the velocity push delta `[dx, dy, dz]` needed to achieve exact 3D flight
/// velocity from current `vel` and `MoveState`, cancelling gravity cleanly when hovering.
pub fn compute_fly_delta(
    yaw_deg: f32,
    mv: MoveState,
    vel: [f64; 3],
    h_speed: f64,
    v_speed: f64,
) -> [f32; 3] {
    let (target_vx, target_vz) =
        Vec3d::movement_vector(yaw_deg, mv.forward as f64, mv.strafe as f64, h_speed);
    let target_vy = if mv.jump && !mv.sneak {
        v_speed
    } else if mv.sneak && !mv.jump {
        -v_speed
    } else {
        // Counteracts vanilla's ~0.08/tick downward gravity acceleration cleanly.
        0.04
    };
    let dx = (target_vx - vel[0]).clamp(-2.0, 2.0) as f32;
    let dy = (target_vy - vel[1]).clamp(-2.0, 2.0) as f32;
    let dz = (target_vz - vel[2]).clamp(-2.0, 2.0) as f32;
    [
        if dx.is_finite() { dx } else { 0.0 },
        if dy.is_finite() { dy } else { 0.0 },
        if dz.is_finite() { dz } else { 0.0 },
    ]
}

/// Computes horizontal push delta `[dx, 0.0, dz]` for `speed` with immediate zero-drift
/// deceleration when W/A/S/D keys are released.
pub fn compute_speed_delta(
    yaw_deg: f32,
    mv: MoveState,
    vel: [f64; 3],
    target_speed: f64,
) -> Option<[f32; 3]> {
    let moving = mv.forward.abs() > 0.05 || mv.strafe.abs() > 0.05;
    if moving {
        let (tvx, tvz) =
            Vec3d::movement_vector(yaw_deg, mv.forward as f64, mv.strafe as f64, target_speed);
        let dx = (tvx - vel[0]).clamp(-1.5, 1.5) as f32;
        let dz = (tvz - vel[2]).clamp(-1.5, 1.5) as f32;
        if dx.is_finite() && dz.is_finite() {
            return Some([dx, 0.0, dz]);
        }
        return None;
    }
    // Keys released: kill residual horizontal drift cleanly.
    let horiz_sq = vel[0] * vel[0] + vel[2] * vel[2];
    if horiz_sq > 0.0004 {
        let dx = (-vel[0] * 0.85).clamp(-1.0, 1.0) as f32;
        let dz = (-vel[2] * 0.85).clamp(-1.0, 1.0) as f32;
        if dx.is_finite() && dz.is_finite() {
            return Some([dx, 0.0, dz]);
        }
    }
    None
}

/// Computes next 3D Freecam world position given current position, camera yaw, `MoveState`, and speed.
pub fn freecam_step_position(
    pos: [f64; 3],
    yaw_deg: f32,
    mv: MoveState,
    speed: f64,
) -> [f64; 3] {
    let (dx, dz) = Vec3d::movement_vector(yaw_deg, mv.forward as f64, mv.strafe as f64, speed);
    let dy = if mv.jump && !mv.sneak {
        speed
    } else if mv.sneak && !mv.jump {
        -speed
    } else {
        0.0
    };
    let nx = pos[0] + dx;
    let ny = pos[1] + dy;
    let nz = pos[2] + dz;
    if nx.is_finite() && ny.is_finite() && nz.is_finite() {
        [nx, ny, nz]
    } else {
        pos
    }
}

/// Computes the exact aim point on the face of `support` adjacent to empty `target` block.
pub fn scaffold_support_aim_point(target: [i32; 3], support: [i32; 3]) -> Vec3d {
    let dx = (target[0] - support[0]) as f64;
    let dy = (target[1] - support[1]) as f64;
    let dz = (target[2] - support[2]) as f64;
    Vec3d::new(
        support[0] as f64 + 0.5 + dx * 0.48,
        support[1] as f64 + 0.5 + dy * 0.48,
        support[2] as f64 + 0.5 + dz * 0.48,
    )
}

fn block_id_at(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> Option<String> {
    level.block(host, pos).map(|bk| bk.id(host))
}

fn is_solid_at(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> bool {
    block_id_at(host, level, pos)
        .map(|id| !is_replaceable_or_non_solid(&id))
        .unwrap_or(false)
}

fn is_grounded_client(
    host: &dyn ClientHost,
    level: LevelRef,
    pos: [f64; 3],
    vel: [f64; 3],
    state: &DytonState,
) -> bool {
    if let Some(og) = state.local_server_snapshot.on_ground {
        return og;
    }
    if let Some(lp) = host.local_player() {
        if let Some(og) = lp.entity().on_ground(host) {
            return og;
        }
    }
    let bx = pos[0].floor() as i32;
    let by = (pos[1] - 0.12).floor() as i32;
    let bz = pos[2].floor() as i32;
    vel[1].abs() < 0.08 && is_solid_at(host, level, [bx, by, bz])
}

// ============================================================================
// 1. Movement Input Hook (Client, &dyn ClientHost)
// ============================================================================

/// Handles `sprint`, `auto_walk`, `safe_walk`, `speed` auto-jump, `anti_afk` jump pulse,
/// and freezes physical player inputs while `freecam` is active.
pub fn on_movement_input(
    host: &dyn ClientHost,
    event: &mut MovementInputEvent,
    state: &mut DytonState,
) {
    // Freecam: `src/lib.rs` already recorded raw user keys into `state.move_state`.
    // Zero out the actual player inputs so the physical body stays frozen in place.
    if state.is_enabled("freecam") {
        event.forward = 0.0;
        event.strafe = 0.0;
        event.forward_key = false;
        event.backward_key = false;
        event.left_key = false;
        event.right_key = false;
        event.jump = false;
        event.sneak = false;
        event.sprint = false;
        return;
    }

    // AutoWalk: hold forward unless the user explicitly presses backward.
    if state.is_enabled("auto_walk") && !event.backward_key {
        event.forward_key = true;
        event.forward = 1.0;
        state.move_state.forward_key = true;
        state.move_state.forward = 1.0;
    }

    // AntiAFK micro-jump pulse (1 tick) when idle.
    if state.is_enabled("anti_afk") {
        if let Ok(mut rt) = runtime().lock() {
            if rt.anti_afk_pulse_jump {
                event.jump = true;
                rt.anti_afk_pulse_jump = false;
            }
        }
    }

    // Sprint & KeepSprint: force sprint whenever moving forward and not sneaking/backing up.
    if (state.is_enabled("sprint") || state.is_enabled("keep_sprint"))
        && (event.forward > 0.05 || event.forward_key)
        && !event.sneak
        && !event.backward_key
    {
        event.sprint = true;
        state.move_state.sprint = true;
    }

    // W-Tap Sprint Reset: briefly release forward for N ticks right after landing a hit.
    if state.is_enabled("w_tap") && state.w_tap_ticks_remaining > 0 {
        state.w_tap_ticks_remaining -= 1;
        event.forward = 0.0;
        event.forward_key = false;
        event.sprint = false;
    }

    // SafeWalk & Speed Auto-Jump require local player position/level inspection.
    let Some(player) = host.local_player() else {
        return;
    };
    let entity = player.entity();
    let (Some(pos), Some(vel), Some(rot), Some(level)) = (
        entity.position(host),
        entity.velocity(host),
        entity.rotation(host),
        player.level(host),
    ) else {
        return;
    };

    let grounded = is_grounded_client(host, level, pos, vel, state);

    // Auto Jump Reset & Velocity (hybrid / jump_reset): jump on the exact tick knockback lands.
    let vel_jr = state.is_enabled("velocity")
        && matches!(state.get_str("velocity", "mode", "hybrid"), "hybrid" | "jump_reset");
    if (state.is_enabled("auto_jump_reset") || vel_jr) && state.jump_reset_ticks > 0 {
        state.jump_reset_ticks -= 1;
        if grounded {
            event.jump = true;
            state.jump_reset_ticks = 0;
        }
    }

    // SafeWalk + Legit Edge Scaffold: check predicted block directly below edge before stepping off.
    let legit_scaffold_edge = state.is_enabled("scaffold")
        && state.get_str("scaffold", "mode", "legit_edge") == "legit_edge";
    if (state.is_enabled("safe_walk") || legit_scaffold_edge) && !state.is_enabled("fly") && grounded {
        let moving = event.forward.abs() > 0.05 || event.strafe.abs() > 0.05;
        if moving {
            let (dx, dz) =
                Vec3d::movement_vector(rot[0], event.forward as f64, event.strafe as f64, 0.36);
            let below_y = (pos[1] - 0.15).floor() as i32;
            let pred_block = [
                (pos[0] + dx).floor() as i32,
                below_y,
                (pos[2] + dz).floor() as i32,
            ];
            let pred_empty = !is_solid_at(host, level, pred_block);
            if pred_empty {
                event.sneak = true;
                state.move_state.sneak = true;
            }
        }
    }

    // Speed Legit BHop / Auto-Jump: 100% Grim-safe vanilla sprint-jump on exact ground ticks.
    let speed_legit_bhop = state.is_enabled("speed")
        && state.get_str("speed", "mode", "legit_bhop") == "legit_bhop";
    if state.is_enabled("speed")
        && !state.is_enabled("fly")
        && (speed_legit_bhop || state.get_bool("speed", "auto_jump", true))
        && grounded
        && (event.forward.abs() > 0.05 || event.strafe.abs() > 0.05)
        && !event.sneak
    {
        if event.forward > 0.05 {
            event.sprint = true;
            state.move_state.sprint = true;
        }
        event.jump = true;
        state.move_state.jump = true;
    }
}

// ============================================================================
// 2. Client Tick Pre Hook (Client, &mut dyn ClientHost)
// ============================================================================

/// Runs every client tick for movement physics, Scaffold, AutoMine, AutoEat,
/// AutoTool, FastPlace, Freecam steering, AntiAFK, NoRotate, and LiquidInteract.
pub fn on_client_tick_pre(host: &mut dyn ClientHost, state: &mut DytonState) {
    let playing = host.playing();
    let gui_open = host.mod_screen().is_some();

    // Always update Freecam lifecycle cleanly even if toggled while in GUI.
    tick_freecam(host, state);

    // Always clean up held key mappings if modules are disabled or not playing.
    if !playing || gui_open {
        release_held_mappings(host);
        return;
    }

    // LiquidInteract: toggle client raycast liquid picking.
    tick_liquid_interact(host, state);

    let Some(player) = host.local_player() else {
        release_held_mappings(host);
        return;
    };
    let entity = player.entity();
    let (Some(pos), Some(vel), Some(rot), Some(level)) = (
        entity.position(host),
        entity.velocity(host),
        entity.rotation(host),
        player.level(host),
    ) else {
        return;
    };

    if let Ok(mut rt) = runtime().lock() {
        rt.mod_rotated_this_tick = false;
    }

    let mv = state.move_state;
    let freecam_on = state.is_enabled("freecam");
    let fly_on = state.is_enabled("fly");

    // --- Fly (client velocity motor — skipped if server abilities already keep player flying) ---
    if fly_on && !freecam_on {
        let mode = state.get_str("fly", "mode", "both");
        let server_flying = runtime()
            .lock()
            .map(|rt| rt.fly_abilities_applied)
            .unwrap_or(false);
        if mode == "velocity" || (mode == "both" && !server_flying) {
            let h_speed = state.get_float("fly", "speed", 0.18).clamp(0.05, 0.60);
            let v_speed = state
                .get_float("fly", "vertical_speed", 0.22)
                .clamp(0.05, 0.60);
            let delta = compute_fly_delta(rot[0], mv, vel, h_speed, v_speed);
            host.push_player(delta);
        }
    }

    // --- Speed (boost mode only; legit_bhop uses 100% vanilla sprint-jump in on_movement_input!) ---
    if state.is_enabled("speed")
        && !fly_on
        && !freecam_on
        && state.get_str("speed", "mode", "legit_bhop") == "boost"
    {
        let spd = state.get_float("speed", "speed", 0.36).clamp(0.15, 1.20);
        let moving = mv.forward.abs() > 0.05 || mv.strafe.abs() > 0.05;
        let grounded = is_grounded_client(host, level, pos, vel, state);
        if moving || grounded {
            if let Some(delta) = compute_speed_delta(rot[0], mv, vel, spd) {
                host.push_player(delta);
            }
        }
    }

    // --- NoFall (client velocity damping fallback / dampen mode) ---
    if state.is_enabled("no_fall") && !fly_on && !freecam_on {
        let mode = state.get_str("no_fall", "mode", "cancel");
        let min_fall_vel = state
            .get_float("no_fall", "min_fall_velocity", -0.35)
            .clamp(-2.0, -0.15);
        if mode != "cancel" && vel[1] < min_fall_vel {
            let bx = pos[0].floor() as i32;
            let bz = pos[2].floor() as i32;
            let ground_soon = (1..=3).any(|dy| {
                let by = (pos[1] - dy as f64).floor() as i32;
                is_solid_at(host, level, [bx, by, bz])
            });
            if ground_soon {
                // Auto-MLG Water Bucket clutch if water_bucket is in hotbar and falling fast
                let mut mlg_done = false;
                if vel[1] < -0.58 {
                    if let Some(inv) = player.inventory(host) {
                        for s in 0..9usize {
                            if let Some(st) = inv.get(s) {
                                if st.count() > 0 && st.item().id(host) == "minecraft:water_bucket" {
                                    let _ = host.select_hotbar_slot(s as u8);
                                    let _ = host.set_local_rotation(rot[0], 89.0);
                                    let _ = host.click_mapping("key.use");
                                    mlg_done = true;
                                    break;
                                }
                            }
                        }
                    }
                }
                if !mlg_done && mode != "mlg" {
                    let boost = ((-0.15 - vel[1]) * 0.65).clamp(0.0, 0.85) as f32;
                    if boost.is_finite() && boost > 0.01 {
                        host.push_player([0.0, boost, 0.0]);
                    }
                }
            }
        }
    }

    // --- Step (client step-up assist when colliding horizontally on ground) ---
    if state.is_enabled("step") && !fly_on && !freecam_on {
        tick_step_client(host, state, level, pos, vel, rot[0], mv);
    }

    // --- Jesus (walk on water/lava surface) ---
    if state.is_enabled("jesus") && !fly_on && !freecam_on && !mv.sneak {
        tick_jesus_client(host, entity, level, pos, vel);
    }

    // --- Spider (climb solid walls when pushing into them) ---
    if state.is_enabled("spider") && !fly_on && !freecam_on {
        tick_spider_client(host, level, pos, vel, rot[0], mv);
    }

    // --- BoatSteer (client passenger fallback push) ---
    if state.is_enabled("boat_steer") && !freecam_on {
        if state.local_server_snapshot.is_passenger || entity.is_passenger(host) == Some(true) {
            let spd = state.get_float("boat_steer", "speed", 0.45).clamp(0.15, 1.50);
            if let Some(delta) = compute_speed_delta(rot[0], mv, vel, spd) {
                host.push_player(delta);
            }
        }
    }

    // --- Scaffold (detect air under feet, select block, aim at neighbor face, click use) ---
    if state.is_enabled("scaffold") && !freecam_on {
        tick_scaffold_client(host, state, player, level, pos);
    }

    // --- FastPlace (eliminate right-click placement cooldown while holding right mouse) ---
    if state.is_enabled("fast_place") && !freecam_on {
        let right_held = state.move_state.mouse_right_down || host.is_key_down("key.mouse.right");
        if right_held && host.local_item_use().is_none() {
            let can_click = runtime()
                .lock()
                .map(|mut rt| {
                    if state.client_tick_count > rt.fast_place_last_tick {
                        rt.fast_place_last_tick = state.client_tick_count;
                        true
                    } else {
                        false
                    }
                })
                .unwrap_or(false);
            if can_click {
                let _ = host.click_mapping("key.use");
            }
        }
    }

    // --- AutoMine (hold attack while crosshair targets a block) ---
    tick_auto_mine_client(host, state);

    // --- AutoTool (track targeted block + client fallback hotbar switch) ---
    tick_auto_tool_client(host, state, player, level);

    // --- AutoEat (eat from hotbar automatically when food drops below threshold) ---
    tick_auto_eat_client(host, state, player);

    // --- AntiAFK (periodic subtle yaw nudge + jump pulse when idle) ---
    if state.is_enabled("anti_afk") && !freecam_on {
        tick_anti_afk_client(host, rot, mv);
    }

    // --- NoRotate (suppress sudden forced server look snaps) ---
    tick_no_rotate_client(host, state, rot);
}

fn tick_freecam(host: &mut dyn ClientHost, state: &mut DytonState) {
    let enabled = state.is_enabled("freecam");
    let was_enabled = runtime()
        .lock()
        .map(|rt| rt.freecam_was_enabled)
        .unwrap_or(false);

    if enabled && !was_enabled {
        let start_pos = host
            .camera()
            .map(|c| c.position)
            .or_else(|| host.local_player().and_then(|p| p.entity().eye_position(host)))
            .unwrap_or([0.0, 64.0, 0.0]);
        let (yaw, pitch) = host
            .camera()
            .map(|c| (c.yaw, c.pitch))
            .unwrap_or((0.0, 0.0));
        state.freecam_pos = Some(start_pos);
        state.freecam_yaw = yaw;
        state.freecam_pitch = pitch;
        if let Ok(mut rt) = runtime().lock() {
            rt.freecam_was_enabled = true;
        }
    } else if !enabled && was_enabled {
        state.freecam_pos = None;
        if let Ok(mut rt) = runtime().lock() {
            rt.freecam_was_enabled = false;
        }
    }

    if enabled {
        let (yaw, pitch) = host
            .camera()
            .map(|c| (c.yaw, c.pitch))
            .unwrap_or((state.freecam_yaw, state.freecam_pitch));
        state.freecam_yaw = yaw;
        state.freecam_pitch = pitch;
        let speed = (0.45 * state.get_float("freecam", "intensity", 1.0)).clamp(0.1, 2.0);
        if let Some(cur) = state.freecam_pos {
            state.freecam_pos = Some(freecam_step_position(cur, yaw, state.move_state, speed));
        }
    }
}

fn tick_liquid_interact(host: &mut dyn ClientHost, state: &DytonState) {
    let want = state.is_enabled("liquid_interact");
    let applied = runtime()
        .lock()
        .map(|rt| rt.liquid_interact_applied)
        .unwrap_or(false);
    if want && !applied {
        let mut t = host.targeting();
        t.pick_liquids = true;
        if host.set_targeting(t) {
            if let Ok(mut rt) = runtime().lock() {
                rt.liquid_interact_applied = true;
            }
        }
    } else if !want && applied {
        let mut t = host.targeting();
        t.pick_liquids = false;
        let _ = host.set_targeting(t);
        if let Ok(mut rt) = runtime().lock() {
            rt.liquid_interact_applied = false;
        }
    }
}

fn tick_step_client(
    host: &mut dyn ClientHost,
    state: &DytonState,
    level: LevelRef,
    pos: [f64; 3],
    vel: [f64; 3],
    yaw: f32,
    mv: MoveState,
) {
    if mv.forward.abs() <= 0.05 && mv.strafe.abs() <= 0.05 {
        return;
    }
    if !is_grounded_client(host, level, pos, vel, state) {
        return;
    }
    let step_h = state.get_float("step", "height", 1.25).clamp(0.6, 2.5);
    let max_blocks = (step_h.ceil() as i32).clamp(1, 3);
    let (dx, dz) = Vec3d::movement_vector(yaw, mv.forward as f64, mv.strafe as f64, 0.55);
    let ax = (pos[0] + dx).floor() as i32;
    let ay = pos[1].floor() as i32;
    let az = (pos[2] + dz).floor() as i32;

    if !is_solid_at(host, level, [ax, ay, az]) {
        return;
    }
    for h in 1..=max_blocks {
        let head_clear = !is_solid_at(host, level, [ax, ay + h, az])
            && !is_solid_at(host, level, [ax, ay + h + 1, az]);
        if head_clear {
            let vy = (0.38 * (h as f32).sqrt()).clamp(0.32, 0.68);
            host.push_player([0.0, vy, 0.0]);
            break;
        }
    }
}

fn tick_jesus_client(
    host: &mut dyn ClientHost,
    entity: mod_api::EntityRef,
    level: LevelRef,
    pos: [f64; 3],
    vel: [f64; 3],
) {
    let bx = pos[0].floor() as i32;
    let feet_y = pos[1].floor() as i32;
    let below_y = (pos[1] - 0.15).floor() as i32;
    let bz = pos[2].floor() as i32;

    let max_fluid_depth = entity
        .fluid_heights(host)
        .map(|list| {
            list.into_iter()
                .map(|(_, d)| d)
                .fold(0.0_f64, f64::max)
        })
        .unwrap_or(0.0);

    let feet_fluid = level.fluid_height(host, [bx, feet_y, bz]).unwrap_or(0.0);
    let below_fluid = level.fluid_height(host, [bx, below_y, bz]).unwrap_or(0.0);
    let feet_is_fluid = feet_fluid > 0.0
        || block_id_at(host, level, [bx, feet_y, bz])
            .map(|id| is_fluid_block_id(&id))
            .unwrap_or(false);
    let below_is_fluid = below_fluid > 0.0
        || block_id_at(host, level, [bx, below_y, bz])
            .map(|id| is_fluid_block_id(&id))
            .unwrap_or(false);

    if max_fluid_depth > 0.35 || feet_fluid > 0.45 {
        let dy = (0.20 - vel[1]).clamp(0.04, 0.34) as f32;
        if dy.is_finite() {
            host.push_player([0.0, dy, 0.0]);
        }
    } else if feet_is_fluid || below_is_fluid {
        let dy = (-vel[1] + 0.04).clamp(-0.08, 0.25) as f32;
        if dy.is_finite() {
            host.push_player([0.0, dy, 0.0]);
        }
    }
}

fn tick_spider_client(
    host: &mut dyn ClientHost,
    level: LevelRef,
    pos: [f64; 3],
    vel: [f64; 3],
    yaw: f32,
    mv: MoveState,
) {
    if mv.forward <= 0.05 && mv.strafe.abs() <= 0.05 {
        return;
    }
    let (dx, dz) = Vec3d::movement_vector(yaw, mv.forward as f64, mv.strafe as f64, 0.55);
    let ax = (pos[0] + dx).floor() as i32;
    let az = (pos[2] + dz).floor() as i32;
    let fy = (pos[1] + 0.2).floor() as i32;
    let wy = (pos[1] + 1.0).floor() as i32;
    let above_y = (pos[1] + 2.05).floor() as i32;

    let wall_ahead = is_solid_at(host, level, [ax, fy, az]) || is_solid_at(host, level, [ax, wy, az]);
    let ceiling_clear = !is_solid_at(host, level, [pos[0].floor() as i32, above_y, pos[2].floor() as i32]);
    if wall_ahead && ceiling_clear {
        let dy = (0.24 - vel[1]).clamp(0.0, 0.36) as f32;
        if dy.is_finite() {
            host.push_player([0.0, dy, 0.0]);
        }
    }
}

fn tick_scaffold_client(
    host: &mut dyn ClientHost,
    state: &DytonState,
    player: PlayerRef,
    level: LevelRef,
    pos: [f64; 3],
) {
    let last_tick = runtime()
        .lock()
        .map(|rt| rt.scaffold_last_place_tick)
        .unwrap_or(0);
    if state.client_tick_count.saturating_sub(last_tick) < SCAFFOLD_COOLDOWN_TICKS {
        return;
    }

    let target = [
        pos[0].floor() as i32,
        (pos[1] - 0.08).floor() as i32,
        pos[2].floor() as i32,
    ];
    if is_solid_at(host, level, target) {
        return;
    }

    // Find an adjacent solid support block to place against.
    const OFFSETS: [[i32; 3]; 5] = [
        [0, -1, 0],
        [-1, 0, 0],
        [1, 0, 0],
        [0, 0, -1],
        [0, 0, 1],
    ];
    let support = OFFSETS
        .iter()
        .map(|o| [target[0] + o[0], target[1] + o[1], target[2] + o[2]])
        .find(|&nb| is_solid_at(host, level, nb));
    let Some(support) = support else {
        return;
    };

    // Select a building block slot from hotbar if cached by server or fallback from client inventory.
    let cached_slot = runtime().lock().ok().and_then(|rt| rt.block_hotbar_slot);
    if let Some(slot) = cached_slot {
        if player.selected_slot(host) != Some(slot as usize) {
            let _ = host.select_hotbar_slot(slot);
        }
    } else if let Some(inv) = player.inventory(host) {
        if let Some((idx, _)) = inv
            .iter()
            .take(9)
            .enumerate()
            .find(|(_, s)| is_scaffold_block_id(&s.item().id(host)))
        {
            if player.selected_slot(host) != Some(idx) {
                let _ = host.select_hotbar_slot(idx as u8);
            }
        } else {
            return;
        }
    }

    // Legit Edge mode: zero illegal camera flicks! Only selects block & clicks use when player is bridging.
    if state.get_str("scaffold", "mode", "legit_edge") == "legit_edge" {
        let _ = host.click_mapping("key.use");
        if let Ok(mut rt) = runtime().lock() {
            rt.scaffold_last_place_tick = state.client_tick_count;
            rt.mod_rotated_this_tick = false;
        }
        return;
    }

    let orig_rot = player.entity().rotation(host);
    let eye = player
        .entity()
        .eye_position(host)
        .map(Vec3d::from_arr)
        .unwrap_or_else(|| Vec3d::new(pos[0], pos[1] + 1.62, pos[2]));
    let aim = scaffold_support_aim_point(target, support);
    let (yaw, pitch) = Vec3d::look_angles_to(eye, aim);
    if yaw.is_finite() && pitch.is_finite() {
        let _ = host.set_local_rotation(yaw, pitch);
        let _ = host.click_mapping("key.use");
        if let Some([orig_yaw, orig_pitch]) = orig_rot {
            let _ = host.set_local_rotation(orig_yaw, orig_pitch);
        }
        if let Ok(mut rt) = runtime().lock() {
            rt.scaffold_last_place_tick = state.client_tick_count;
            rt.mod_rotated_this_tick = false;
        }
    }
}

fn tick_auto_mine_client(host: &mut dyn ClientHost, state: &DytonState) {
    let enabled = state.is_enabled("auto_mine");
    let looking_at_block = matches!(host.crosshair_target(), Some(CrosshairTarget::Block { .. }));
    let holding = runtime()
        .lock()
        .map(|rt| rt.auto_mine_holding)
        .unwrap_or(false);

    if enabled && looking_at_block {
        if !holding {
            let _ = host.set_mapping_down("key.attack", true);
            if let Ok(mut rt) = runtime().lock() {
                rt.auto_mine_holding = true;
            }
        }
    } else if holding {
        let _ = host.set_mapping_down("key.attack", false);
        if let Ok(mut rt) = runtime().lock() {
            rt.auto_mine_holding = false;
        }
    }
}

fn tick_auto_tool_client(
    host: &mut dyn ClientHost,
    state: &DytonState,
    player: PlayerRef,
    level: LevelRef,
) {
    let enabled = state.is_enabled("auto_tool");
    let mining_active = state.move_state.mouse_left_down
        || host.is_key_down("key.mouse.left")
        || state.is_enabled("auto_mine");
    let block_pos = if enabled && mining_active {
        match host.crosshair_target() {
            Some(CrosshairTarget::Block { pos, .. }) => Some([pos.x, pos.y, pos.z]),
            _ => None,
        }
    } else {
        None
    };

    if let Ok(mut rt) = runtime().lock() {
        rt.mining_block_pos = block_pos;
    }

    // Client-side fallback when playing on a remote server where `on_server_tick` does not run.
    let Some(bpos) = block_pos else {
        return;
    };
    let Some(inv) = player.inventory(host) else {
        return;
    };
    let base_speed = level.block_break_speed(host, bpos, None).unwrap_or(1.0);
    let mut best_slot: Option<u8> = None;
    let mut best_speed = base_speed;
    for (idx, stack) in inv.iter().take(9).enumerate() {
        let spd = level
            .block_break_speed(host, bpos, Some(stack))
            .unwrap_or(1.0);
        if spd > best_speed + 0.05 {
            best_speed = spd;
            best_slot = Some(idx as u8);
        }
    }
    if let Some(slot) = best_slot {
        if player.selected_slot(host) != Some(slot as usize) {
            let _ = host.select_hotbar_slot(slot);
        }
    }
}

fn tick_auto_eat_client(host: &mut dyn ClientHost, state: &DytonState, player: PlayerRef) {
    let enabled = state.is_enabled("auto_eat");
    let holding = runtime()
        .lock()
        .map(|rt| rt.auto_eat_holding)
        .unwrap_or(false);

    if !enabled || player.is_creative(host) == Some(true) {
        stop_auto_eat(host);
        return;
    }

    let min_food = state.get_int("auto_eat", "min_food", 16).clamp(4, 19) as i32;
    let food_level = player.food(host).map(|f| f.level).unwrap_or(20);

    if holding {
        if food_level >= 20 {
            stop_auto_eat(host);
        } else {
            let _ = host.set_mapping_down("key.use", true);
        }
        return;
    }

    if food_level >= min_food {
        return;
    }

    // Prefer exact hotbar slot discovered by server `inventory_slots`; fall back to client inventory.
    let food_slot = runtime()
        .lock()
        .ok()
        .and_then(|rt| rt.food_hotbar_slot)
        .or_else(|| {
            let inv = player.inventory(host)?;
            inv.iter()
                .take(9)
                .enumerate()
                .filter_map(|(idx, s)| {
                    let prio = edible_food_priority(&s.item().id(host));
                    if prio > 0 { Some((idx as u8, prio)) } else { None }
                })
                .max_by_key(|&(_, p)| p)
                .map(|(idx, _)| idx)
        });

    let Some(slot) = food_slot else {
        return;
    };
    let prev = player.selected_slot(host).map(|s| s as u8);
    if host.select_hotbar_slot(slot).is_ok() {
        let _ = host.set_mapping_down("key.use", true);
        if let Ok(mut rt) = runtime().lock() {
            rt.auto_eat_holding = true;
            rt.auto_eat_prev_slot = prev;
        }
    }
}

fn stop_auto_eat(host: &mut dyn ClientHost) {
    let prev = if let Ok(mut rt) = runtime().lock() {
        if !rt.auto_eat_holding {
            return;
        }
        rt.auto_eat_holding = false;
        rt.auto_eat_prev_slot.take()
    } else {
        return;
    };
    let _ = host.set_mapping_down("key.use", false);
    if let Some(slot) = prev {
        let _ = host.select_hotbar_slot(slot);
    }
}

fn release_held_mappings(host: &mut dyn ClientHost) {
    stop_auto_eat(host);
    if let Ok(mut rt) = runtime().lock() {
        if rt.auto_mine_holding {
            rt.auto_mine_holding = false;
            let _ = host.set_mapping_down("key.attack", false);
        }
    }
}

fn tick_anti_afk_client(host: &mut dyn ClientHost, rot: [f32; 2], mv: MoveState) {
    let moving = mv.forward.abs() > 0.05 || mv.strafe.abs() > 0.05 || mv.jump || mv.sneak;
    let should_nudge = if let Ok(mut rt) = runtime().lock() {
        if moving {
            rt.anti_afk_idle_ticks = 0;
            false
        } else {
            rt.anti_afk_idle_ticks = rt.anti_afk_idle_ticks.saturating_add(1);
            if rt.anti_afk_idle_ticks >= ANTI_AFK_INTERVAL_TICKS {
                rt.anti_afk_idle_ticks = 0;
                rt.anti_afk_pulse_jump = true;
                rt.anti_afk_yaw_sign = -rt.anti_afk_yaw_sign;
                rt.mod_rotated_this_tick = true;
                true
            } else {
                false
            }
        }
    } else {
        false
    };

    if should_nudge {
        let sign = runtime().lock().map(|rt| rt.anti_afk_yaw_sign).unwrap_or(1.0);
        let new_yaw = rot[0] + 2.5 * sign;
        if new_yaw.is_finite() && rot[1].is_finite() {
            let _ = host.set_local_rotation(new_yaw, rot[1]);
        }
    }
}

fn tick_no_rotate_client(host: &mut dyn ClientHost, state: &mut DytonState, rot: [f32; 2]) {
    let mod_rotated = runtime()
        .lock()
        .map(|rt| rt.mod_rotated_this_tick)
        .unwrap_or(false);
    let combat_rotating = state.is_enabled("kill_aura") || state.is_enabled("aim_assist");

    if state.is_enabled("no_rotate") && !mod_rotated && !combat_rotating {
        if let Some(prev) = state.last_rotation {
            let dyaw = angle_diff(prev[0], rot[0]).abs();
            let dpitch = (rot[1] - prev[1]).abs();
            if dyaw > NO_ROTATE_SNAP_THRESHOLD_DEG || dpitch > NO_ROTATE_SNAP_THRESHOLD_DEG {
                if prev[0].is_finite() && prev[1].is_finite() {
                    let _ = host.set_local_rotation(prev[0], prev[1]);
                    return;
                }
            }
        }
    }
    state.last_rotation = Some(rot);
}

// ============================================================================
// 3. Server Tick Hook (Server, &mut dyn ServerHost)
// ============================================================================

/// Compact read-only snapshot captured under a ~1µs shared read-lock so all
/// heavy `ServerHost` queries and world mutations run completely lock-free!
#[derive(Debug, Clone, Copy)]
pub struct ServerTickInput {
    pub flags: crate::state::ServerFlags,
    pub tick: u64,
    pub local_player_uuid: Option<u128>,
    pub local_player_entity_id: Option<u32>,
    pub need_local_name: bool,
    pub fly_velocity_only: bool,
    pub auto_respawn_pending: bool,
    pub boat_steer_enabled: bool,
    pub boat_steer_speed: f64,
    pub move_state: crate::state::MoveState,
    pub auto_tool_enabled: bool,
    pub auto_armor_enabled: bool,
    pub inv_cleaner_enabled: bool,
    pub nuker_enabled: bool,
    pub nuker_radius: i32,
    pub auto_farm_enabled: bool,
    pub lawn_mower_enabled: bool,
}

impl ServerTickInput {
    pub fn from_state(state: &DytonState) -> Self {
        Self {
            flags: state.server_flags,
            tick: state.server_tick_count.wrapping_add(1),
            local_player_uuid: state.local_player_uuid,
            local_player_entity_id: state.local_player_entity_id,
            need_local_name: state.local_player_name.is_none(),
            fly_velocity_only: state.get_str("fly", "mode", "both") == "velocity",
            auto_respawn_pending: state.auto_respawn_pending,
            boat_steer_enabled: state.is_enabled("boat_steer"),
            boat_steer_speed: state.get_float("boat_steer", "speed", 0.45).clamp(0.15, 1.50),
            move_state: state.move_state,
            auto_tool_enabled: state.is_enabled("auto_tool"),
            auto_armor_enabled: state.is_enabled("auto_armor")
                || (state.is_enabled("gear_manager") && state.get_bool("gear_manager", "auto_swap_backup", true)),
            inv_cleaner_enabled: state.is_enabled("inv_cleaner"),
            nuker_enabled: state.is_enabled("nuker"),
            nuker_radius: state.get_int("nuker", "radius", 3).clamp(1, 5) as i32,
            auto_farm_enabled: state.is_enabled("auto_farm"),
            lawn_mower_enabled: state.is_enabled("lawn_mower"),
        }
    }
}

/// Pure memory results collected lock-free on `Server thread` and committed into
/// `DytonState` under a <5µs write-lock swap.
#[derive(Debug, Default)]
pub struct ServerTickOutput {
    pub local_held_item: Option<String>,
    pub local_gear_slots: Option<[String; 6]>,
    pub local_totem_count: Option<u32>,
    pub local_on_fire: Option<bool>,
    pub local_snapshot: Option<LocalServerSnapshot>,
    pub local_player_name: Option<String>,
    pub entity_cache: Option<std::collections::HashMap<u32, EntityInfoSnapshot>>,
    pub clear_auto_respawn_pending: bool,
}

impl ServerTickOutput {
    pub fn apply_to_state(self, state: &mut DytonState, tps: f32, mspt: f64) {
        state.server_tick_count = state.server_tick_count.wrapping_add(1);
        if tps.is_finite() && tps > 0.0 {
            state.server_tps = tps;
        }
        if mspt.is_finite() && mspt >= 0.0 {
            state.server_mspt = mspt;
        }
        if let Some(held) = self.local_held_item {
            state.local_held_item = held;
        }
        if let Some(gear) = self.local_gear_slots {
            state.local_gear_slots = gear;
        }
        if let Some(totems) = self.local_totem_count {
            state.local_totem_count = totems;
        }
        if let Some(on_fire) = self.local_on_fire {
            state.local_on_fire = on_fire;
        }
        if let Some(snap) = self.local_snapshot {
            state.local_server_snapshot = snap;
        }
        if let Some(name) = self.local_player_name {
            if state.local_player_name.is_none() {
                state.local_player_name = Some(name);
            }
        }
        if let Some(cache) = self.entity_cache {
            state.server_entity_cache = cache;
        }
        if self.clear_auto_respawn_pending {
            state.auto_respawn_pending = false;
        }
    }
}

/// Lock-free authoritative server-tick handler (zero `DytonState` locks held during host FFI!).
pub fn on_server_tick_unlocked(
    host: &mut dyn ServerHost,
    event: &mut ServerTickEvent<'_>,
    input: &ServerTickInput,
) -> ServerTickOutput {
    let mut out = ServerTickOutput::default();
    match event.phase {
        ServerTickPhase::ServerTickEnd { world_running, .. } => {
            if !world_running {
                return out;
            }
        }
        _ => return out,
    }

    let flags = input.flags;
    let tick = input.tick;
    let players = host.players().server_players();
    let multi_player = players.len() > 1;

    for player in players {
        let entity = player.entity();
        if multi_player {
            if let Some(local_uuid) = input.local_player_uuid {
                if player.uuid() != local_uuid {
                    continue;
                }
            } else if let Some(local_id) = input.local_player_entity_id {
                if entity.id() != local_id {
                    continue;
                }
            }
        }

        // Bridge authoritative server-only local player state to client hooks every server tick.
        let (local_armor_pts, local_armor_pcs, local_held_raw, local_gear) =
            read_living_gear_stats(host, entity);
        out.local_held_item = Some(crate::state::pretty_item_name(&local_held_raw));
        let mut totem_total: u32 = 0;
        if tick % 10 == 0 {
            let mut saw_offhand_slot = false;
            if let Some(slots) = player.inventory_slots(host) {
                for (slot_idx, stack) in &slots {
                    if *slot_idx == 40 {
                        saw_offhand_slot = true;
                    }
                    if stack.count() > 0 && stack.item().id(host).contains("totem_of_undying") {
                        totem_total = totem_total.saturating_add(stack.count() as u32);
                    }
                }
            }
            if !saw_offhand_slot && local_gear[5].contains("totem_of_undying") {
                totem_total = totem_total.saturating_add(1);
            }
            out.local_totem_count = Some(totem_total);
        }
        let in_lava = entity.is_in_lava(host).unwrap_or(false);
        let in_fire_block = if tick % 10 == 0 {
            if let (Some(level), Some(pos)) = (player.level(host), entity.position(host)) {
                let bpos = [pos[0].floor() as i32, pos[1].floor() as i32, pos[2].floor() as i32];
                matches!(
                    block_id_at(host, level, bpos).as_deref(),
                    Some("minecraft:fire" | "minecraft:soul_fire" | "minecraft:lava" | "minecraft:campfire" | "minecraft:soul_campfire")
                )
            } else {
                false
            }
        } else {
            false
        };
        if tick % 10 == 0 || in_lava {
            out.local_on_fire = Some(in_lava || in_fire_block);
        }
        out.local_gear_slots = Some(local_gear);
        out.local_snapshot = Some(LocalServerSnapshot {
            on_ground: entity.on_ground(host),
            is_in_water: entity.is_in_water(host).unwrap_or(false),
            is_in_lava: entity.is_in_lava(host).unwrap_or(false),
            is_passenger: entity.is_passenger(host).unwrap_or(false),
            attack_strength_scale: player.attack_strength_scale(host, 0.5),
            food_level: player.food(host).map(|f| f.level),
            armor_points: local_armor_pts,
            armor_pieces: local_armor_pcs,
            weapon_cooldown_sec: crate::state::weapon_cooldown_seconds(&local_held_raw),
        });
        if input.need_local_name {
            if let Some(name) = player.name(host) {
                if !name.is_empty() {
                    out.local_player_name = Some(name);
                }
            }
        }

        // Refresh authoritative Server->Client entity metadata cache every 10 server ticks (2Hz, 64-block radius)
        if tick % 10 == 0 {
            if let (Some(level), Some(pos)) = (player.level(host), entity.position(host)) {
                out.entity_cache = Some(collect_server_entity_cache(host, level, entity.id(), pos));
            }
        }

        let is_creative = player.is_creative(host).unwrap_or(false);
        let is_spectator = player.is_spectator(host).unwrap_or(false);

        // --- Fly abilities (server-authoritative flight + immediate airborne lift + clean restore) ---
        let want_abilities = flags.fly_enabled && !input.fly_velocity_only;
        let applied_fly = runtime()
            .lock()
            .map(|rt| rt.fly_abilities_applied)
            .unwrap_or(false);
        if want_abilities {
            if let Some(mut ab) = player.abilities(host) {
                let speed = flags.fly_speed.clamp(0.04, 0.50);
                let first_enable = !applied_fly;
                if !ab.may_fly || (first_enable && !ab.flying) || (ab.fly_speed - speed).abs() > 0.005 {
                    ab.may_fly = true;
                    if first_enable {
                        ab.flying = true;
                    }
                    ab.fly_speed = speed;
                    let _ = player.set_abilities(host, ab);
                }
                if let Ok(mut rt) = runtime().lock() {
                    rt.fly_abilities_applied = true;
                }
            }
            let _ = entity.reset_fall_distance(host);
        } else if applied_fly {
            if let Some(mut ab) = player.abilities(host) {
                ab.may_fly = is_creative || is_spectator;
                if !ab.may_fly {
                    ab.flying = false;
                }
                ab.fly_speed = VANILLA_FLY_SPEED;
                let _ = player.set_abilities(host, ab);
            }
            if let Ok(mut rt) = runtime().lock() {
                rt.fly_abilities_applied = false;
            }
        }

        // --- NoFall (reset server fall distance continuously) ---
        if flags.nofall_active {
            let _ = entity.reset_fall_distance(host);
        }

        // --- Fullbright (real infinite ambient Night Vision effect, zero particles/icon) ---
        if let Some(living) = host.living(entity) {
            if let Some(nv_key) = host.effect_key("minecraft:night_vision") {
                let applied_fb = runtime()
                    .lock()
                    .map(|rt| rt.fullbright_effect_applied)
                    .unwrap_or(false);
                if flags.fullbright_active {
                    let needs_apply = match living.effect(host, nv_key) {
                        Some(eff) => eff.duration >= 0 && eff.duration < 400,
                        None => true,
                    };
                    if needs_apply {
                        let effect = ActiveEffect::new(nv_key, -1, 0, true, false, false);
                        if living.add_effect(host, &effect) {
                            if let Ok(mut rt) = runtime().lock() {
                                rt.fullbright_effect_applied = true;
                            }
                        }
                    }
                } else if applied_fb {
                    let _ = living.remove_effect(host, nv_key);
                    if let Ok(mut rt) = runtime().lock() {
                        rt.fullbright_effect_applied = false;
                    }
                }
            }

            // --- Step (real `minecraft:step_height` attribute + clean restore to 0.6) ---
            let applied_step = runtime()
                .lock()
                .map(|rt| rt.step_attr_applied)
                .unwrap_or(false);
            if flags.step_active {
                let target_h = flags.step_height.clamp(0.6, 2.5);
                if target_h.is_finite() {
                    let ok = living.set_attribute_base(host, "minecraft:step_height", target_h)
                        || living.set_attribute_base(
                            host,
                            "minecraft:generic.step_height",
                            target_h,
                        );
                    if ok {
                        if let Ok(mut rt) = runtime().lock() {
                            rt.step_attr_applied = true;
                        }
                    }
                }
            } else if applied_step {
                let _ = living.set_attribute_base(host, "minecraft:step_height", VANILLA_STEP_HEIGHT)
                    || living.set_attribute_base(
                        host,
                        "minecraft:generic.step_height",
                        VANILLA_STEP_HEIGHT,
                    );
                if let Ok(mut rt) = runtime().lock() {
                    rt.step_attr_applied = false;
                }
            }

            // --- AutoRespawn ---
            if flags.auto_respawn_active || input.auto_respawn_pending {
                let is_dead = living.alive(host) == Some(false)
                    || living.health(host).map(|h| h <= 0.0).unwrap_or(false);
                if is_dead {
                    if player.respawn(host).is_ok() {
                        out.clear_auto_respawn_pending = true;
                    }
                } else {
                    out.clear_auto_respawn_pending = true;
                }
            }
        }

        // --- AntiHunger (zero out exhaustion every 4 ticks) ---
        if flags.anti_hunger_active && tick % 4 == 0 {
            let _ = player.set_exhaustion(host, 0.0);
        }

        // --- BoatSteer (server-authoritative vehicle velocity control) ---
        if input.boat_steer_enabled {
            if let Some(vehicle) = entity.vehicle(host) {
                let mv = input.move_state;
                let yaw = entity.rotation(host).map(|r| r[0]).unwrap_or(0.0);
                let spd = input.boat_steer_speed;
                let cur_vy = vehicle.velocity(host).map(|v| v[1]).unwrap_or(0.0);
                let (vx, vz) =
                    Vec3d::movement_vector(yaw, mv.forward as f64, mv.strafe as f64, spd);
                let vy = if mv.jump { cur_vy.max(0.18) } else { cur_vy };
                if vx.is_finite() && vy.is_finite() && vz.is_finite() {
                    let _ = vehicle.set_velocity(host, [vx, vy, vz]);
                    let _ = vehicle.set_rotation(host, yaw, 0.0);
                }
            }
        }

        // --- Exact Hotbar Slot Cache (AutoEat, Scaffold) & Authoritative AutoTool ---
        if tick % 2 == 0 {
            update_hotbar_caches_and_auto_tool(host, input.auto_tool_enabled, player);
        }

        // --- AutoArmor (equips highest-tier armor from inventory every 10 ticks) ---
        if input.auto_armor_enabled && tick % 10 == 0 {
            tick_auto_armor_server(host, player);
        }
        if input.inv_cleaner_enabled && tick % 20 == 0 {
            tick_inv_cleaner_server(host, player);
        }

        // --- Nuker / AutoFarm / LawnMower ---
        if let (Some(level), Some(pos)) = (player.level(host), entity.position(host)) {
            if input.nuker_enabled && tick % 2 == 0 {
                tick_nuker_server(host, input.nuker_radius, input.move_state.sneak, player, level, pos);
            }
            if input.auto_farm_enabled && tick % 5 == 0 {
                tick_auto_farm_server(host, player, level, pos);
            }
            if input.lawn_mower_enabled && tick % 4 == 0 {
                tick_lawn_mower_server(host, player, level, pos);
            }
        }
    }

    // --- TimeChanger & WeatherControl / NoWeather ---
    tick_world_time_and_weather(host, flags, tick);
    out
}

/// Authoritative server-tick handler (convenience wrapper used in tests).
#[allow(dead_code)]
pub fn on_server_tick(
    host: &mut dyn ServerHost,
    event: &mut ServerTickEvent<'_>,
    state: &mut DytonState,
) {
    let input = ServerTickInput::from_state(state);
    let out = on_server_tick_unlocked(host, event, &input);
    out.apply_to_state(state, 0.0, -1.0);
}

fn read_living_gear_stats(host: &dyn ServerHost, ent: mod_api::EntityRef) -> (u8, u8, String, [String; 6]) {
    let mut gear: [String; 6] = Default::default();
    let Some(liv) = host.living(ent) else {
        return (0, 0, String::new(), gear);
    };
    let mut armor_pts: u8 = 0;
    let mut armor_pcs: u8 = 0;
    let slots = [
        EquipmentSlot::Head,
        EquipmentSlot::Chest,
        EquipmentSlot::Legs,
        EquipmentSlot::Feet,
        EquipmentSlot::MainHand,
        EquipmentSlot::OffHand,
    ];
    for (idx, slot) in slots.into_iter().enumerate() {
        if let Some(st) = liv.equipment(host, slot) {
            if st.count() > 0 {
                let id = st.item().id(host);
                if !id.is_empty() && id != "minecraft:air" {
                    gear[idx] = id.clone();
                    if idx < 4 {
                        armor_pcs = armor_pcs.saturating_add(1);
                        armor_pts = armor_pts.saturating_add(crate::state::armor_points_for_item_id(&id));
                    }
                }
            }
        }
    }
    let held_raw = gear[4].clone();
    (armor_pts.min(20), armor_pcs, held_raw, gear)
}

/// Scans entities within 64 blocks on the authoritative server thread lock-free and returns
/// their exact `LivingRef`, `kind`, `classification`, `health`, `alive`, `is_blocking`, armor,
/// hunger, held item, and attack cooldown metadata.
fn collect_server_entity_cache(
    host: &dyn ServerHost,
    level: LevelRef,
    self_id: u32,
    center: [f64; 3],
) -> std::collections::HashMap<u32, EntityInfoSnapshot> {
    let mut cache = std::collections::HashMap::new();
    let radius = 64.0;
    let min = [center[0] - radius, center[1] - radius, center[2] - radius];
    let max = [center[0] + radius, center[1] + radius, center[2] + radius];
    let Some(entities) = level.entities_in(host, min, max) else {
        return cache;
    };
    // Index online players by entity ID for real hunger + attack cooldown readout on 3D Player Cards!
    let mut player_map = std::collections::HashMap::new();
    if let Some(online) = level.online_players(host) {
        for p in online {
            player_map.insert(p.entity().id(), p);
        }
    }

    for ent in entities {
        if ent.id() == self_id {
            continue;
        }
        let kind_id = ent.kind(host).map(|k| k.id(host)).unwrap_or_default();
        let is_end_crystal = kind_id.eq_ignore_ascii_case("minecraft:end_crystal");
        let is_player = kind_id.eq_ignore_ascii_case("minecraft:player");
        let class = ent.classification(host);
        let is_hostile = matches!(class, Some(MobCategory::Monster))
            || crate::features::combat::is_hostile_entity_name(Some(&kind_id), "");

        let (is_living, alive, health, max_health, is_blocking) = match host.living(ent) {
            Some(liv) => {
                let alive = liv.alive(host).unwrap_or(true);
                let hp = liv.health(host).unwrap_or(20.0);
                let max_hp = liv.max_health(host).unwrap_or(20.0).max(1.0);
                let blocking = liv.is_blocking(host).unwrap_or(false);
                // Armor stands are technically LivingEntity in vanilla; never treat them as combat mobs.
                let armor_stand = kind_id.eq_ignore_ascii_case("minecraft:armor_stand");
                (!armor_stand, alive, hp, max_hp, blocking)
            }
            None => (false, false, 0.0, 20.0, false),
        };

        // Only query 6-slot equipment for players (skips hundreds of useless animal FFI calls per second!)
        let (armor_points, armor_pieces, held_raw, gear_slots) = if is_player {
            read_living_gear_stats(host, ent)
        } else {
            (0, 0, String::new(), Default::default())
        };
        let (food_level, cooldown_scale) = if let Some(&p) = player_map.get(&ent.id()) {
            (
                p.food(host).map(|f| f.level),
                p.attack_strength_scale(host, 0.5).unwrap_or(1.0),
            )
        } else {
            (None, 1.0)
        };
        let weapon_cooldown_sec = crate::state::weapon_cooldown_seconds(&held_raw);
        let held_item = crate::state::pretty_item_name(&held_raw);

        cache.insert(
            ent.id(),
            EntityInfoSnapshot {
                is_living,
                is_player,
                is_hostile,
                alive,
                health,
                max_health,
                is_blocking,
                is_end_crystal,
                kind_id,
                armor_points,
                armor_pieces,
                food_level,
                held_item,
                gear_slots,
                cooldown_scale,
                weapon_cooldown_sec,
            },
        );
    }
    cache
}

fn update_hotbar_caches_and_auto_tool(
    host: &mut dyn ServerHost,
    auto_tool_enabled: bool,
    player: PlayerRef,
) {
    let Some(slots) = player.inventory_slots(host) else {
        return;
    };

    let mut best_food_slot: Option<u8> = None;
    let mut best_food_prio: u8 = 0;
    let mut first_block_slot: Option<u8> = None;

    for (slot_idx, stack) in &slots {
        if *slot_idx > 8 || stack.count() == 0 {
            continue;
        }
        let item_id = stack.item().id(host);
        let prio = edible_food_priority(&item_id);
        if prio > best_food_prio {
            best_food_prio = prio;
            best_food_slot = Some(*slot_idx as u8);
        }
        if first_block_slot.is_none() && is_scaffold_block_id(&item_id) {
            first_block_slot = Some(*slot_idx as u8);
        }
    }

    let mining_pos = if let Ok(mut rt) = runtime().lock() {
        rt.food_hotbar_slot = best_food_slot;
        rt.block_hotbar_slot = first_block_slot;
        rt.mining_block_pos
    } else {
        None
    };

    if auto_tool_enabled {
        if let (Some(bpos), Some(level)) = (mining_pos, player.level(host)) {
            let base = level.block_break_speed(host, bpos, None).unwrap_or(1.0);
            let mut best_slot: Option<usize> = None;
            let mut best_speed = base;
            for (slot_idx, stack) in &slots {
                if *slot_idx > 8 || stack.count() == 0 {
                    continue;
                }
                let spd = level
                    .block_break_speed(host, bpos, Some(stack))
                    .unwrap_or(1.0);
                if spd > best_speed + 0.05 {
                    best_speed = spd;
                    best_slot = Some(*slot_idx as usize);
                }
            }
            if let Some(slot) = best_slot {
                if player.selected_slot(host) != Some(slot) {
                    let _ = player.set_selected_slot(host, slot);
                }
            }
        }
    }
}

fn tick_nuker_server(
    host: &mut dyn ServerHost,
    radius: i32,
    sneaking: bool,
    player: PlayerRef,
    level: LevelRef,
    pos: [f64; 3],
) {
    let cx = pos[0].floor() as i32;
    let cy = pos[1].floor() as i32;
    let cz = pos[2].floor() as i32;
    let min_dy = if sneaking { -1 } else { 0 };
    let max_dy = radius.min(3);

    let span_x = (2 * radius + 1) as usize;
    let span_y = (max_dy - min_dy + 1) as usize;
    let span_z = span_x;
    let total = span_x.saturating_mul(span_y).saturating_mul(span_z);
    if total == 0 {
        return;
    }

    let start_cursor = runtime().lock().map(|rt| rt.nuker_cursor % total).unwrap_or(0);
    let mut broken = 0usize;
    let mut scanned = 0usize;
    let mut idx = start_cursor;

    while scanned < total && broken < MAX_BREAKS_PER_TICK {
        let dy = min_dy + (idx / (span_x * span_z)) as i32;
        let rem = idx % (span_x * span_z);
        let dx = -radius + (rem / span_z) as i32;
        let dz = -radius + (rem % span_z) as i32;
        let bpos = [cx + dx, cy + dy, cz + dz];

        if let Some(bid) = block_id_at(host, level, bpos) {
            if !is_unbreakable_block_id(&bid) && player.destroy_block(host, bpos, false) {
                broken += 1;
            }
        }

        idx = (idx + 1) % total;
        scanned += 1;
    }

    if let Ok(mut rt) = runtime().lock() {
        rt.nuker_cursor = idx;
    }
}

fn tick_auto_farm_server(
    host: &mut dyn ServerHost,
    player: PlayerRef,
    level: LevelRef,
    pos: [f64; 3],
) {
    let cx = pos[0].floor() as i32;
    let cy = pos[1].floor() as i32;
    let cz = pos[2].floor() as i32;
    let mut harvested = 0usize;

    'outer: for dy in -1..=2 {
        for dx in -4..=4 {
            for dz in -4..=4 {
                let bpos = [cx + dx, cy + dy, cz + dz];
                let Some(bid) = block_id_at(host, level, bpos) else {
                    continue;
                };
                let should_harvest = if bid == "minecraft:sugar_cane" || bid == "minecraft:cactus" {
                    // Only harvest upper stalks so the root block keeps regrowing.
                    block_id_at(host, level, [bpos[0], bpos[1] - 1, bpos[2]])
                        .map(|below| below == bid)
                        .unwrap_or(false)
                } else {
                    let age = level.block_property(host, bpos, "age");
                    is_mature_crop(&bid, age.as_deref())
                };

                if should_harvest && player.destroy_block(host, bpos, false) {
                    harvested += 1;
                    if harvested >= MAX_BREAKS_PER_TICK {
                        break 'outer;
                    }
                }
            }
        }
    }
}

fn tick_lawn_mower_server(
    host: &mut dyn ServerHost,
    player: PlayerRef,
    level: LevelRef,
    pos: [f64; 3],
) {
    let cx = pos[0].floor() as i32;
    let cy = pos[1].floor() as i32;
    let cz = pos[2].floor() as i32;
    let mut cleared = 0usize;

    'outer: for dy in -1..=1 {
        for dx in -4..=4 {
            for dz in -4..=4 {
                let bpos = [cx + dx, cy + dy, cz + dz];
                let Some(bid) = block_id_at(host, level, bpos) else {
                    continue;
                };
                if is_lawn_block_id(&bid) && player.destroy_block(host, bpos, false) {
                    cleared += 1;
                    if cleared >= MAX_BREAKS_PER_TICK {
                        break 'outer;
                    }
                }
            }
        }
    }
}

fn tick_world_time_and_weather(
    host: &mut dyn ServerHost,
    flags: crate::state::ServerFlags,
    tick: u64,
) {
    let do_time = flags.time_override.is_some() && tick % 10 == 0;
    let do_weather = flags.weather_override.is_some() && tick % 20 == 0;
    if !do_time && !do_weather {
        return;
    }

    let levels = host.levels().list_levels();
    for level in levels {
        if let Some(target_time) = flags.time_override {
            if do_time && target_time >= 0 {
                let _ = level.set_clock_time(host, target_time);
            }
        }
        if let Some(mode) = flags.weather_override {
            if do_weather {
                let changed = runtime()
                    .lock()
                    .map(|mut rt| {
                        let c = rt.weather_last_applied != Some(mode);
                        rt.weather_last_applied = Some(mode);
                        c
                    })
                    .unwrap_or(true);
                match mode {
                    WeatherMode::Clear => {
                        if changed || level.is_raining(host) == Some(true) {
                            let _ = level.set_weather(host, 6000, 0, false, false);
                        }
                        let _ = level.set_weather_levels(host, 0.0, 0.0);
                    }
                    WeatherMode::Rain => {
                        if changed || level.is_raining(host) != Some(true) {
                            let _ = level.set_weather(host, 0, 6000, true, false);
                        }
                        let _ = level.set_weather_levels(host, 1.0, 0.0);
                    }
                    WeatherMode::Thunder => {
                        if changed || level.is_thundering(host) != Some(true) {
                            let _ = level.set_weather(host, 0, 6000, true, true);
                        }
                        let _ = level.set_weather_levels(host, 1.0, 1.0);
                    }
                }
            }
        }
    }
}

// ============================================================================
// 4. Dedicated Gameplay Hooks (NoFall, FastBreak, AntiHunger, Weather, Freecam,
//    PortalChat/AutoRespawn, Timer)
// ============================================================================

/// Real Horizon `living_fall` hook: cancels fall damage for the player when `no_fall` is enabled.
pub fn on_living_fall(
    _ctx: &dyn LoopContext,
    event: &mut LivingFallEvent<'_>,
    state: &DytonState,
) -> Flow {
    if !state.server_flags.nofall_active {
        return Flow::Continue;
    }
    let mode = state.get_str("no_fall", "mode", "cancel");
    if mode == "dampen" {
        return Flow::Continue;
    }
    let is_local_player = match state.local_player_entity_id {
        Some(local_id) => local_id == event.entity,
        None => event.kind.contains("player"),
    };
    if is_local_player {
        event.distance = 0.0;
        event.multiplier = 0.0;
        event.cancelled = true;
        return Flow::Cancel;
    }
    Flow::Continue
}

/// Real Horizon `player_break_speed` hook: scales block mining speed when `fast_break` is enabled.
pub fn on_player_break_speed(
    _side: &HostSide<'_>,
    event: &mut PlayerBreakSpeedEvent,
    state: &DytonState,
) -> Flow {
    if !state.server_flags.fast_break_active {
        return Flow::Continue;
    }
    let intensity = state.get_float("fast_break", "intensity", 1.0).clamp(0.2, 5.0) as f32;
    let multiplier = 1.0 + intensity * 2.0;
    let base = event.original_speed.max(event.new_speed);
    if base.is_finite() && base > 0.0 {
        event.new_speed = (base * multiplier).min(120.0);
    }
    Flow::Continue
}

/// Real Horizon `food_level_changed` hook: cancels hunger loss for the local player when `anti_hunger` is enabled.
pub fn on_food_level_changed(
    _host: &mut dyn ServerHost,
    event: &mut FoodLevelChangedEvent<'_>,
    state: &DytonState,
) -> Flow {
    let is_local = state
        .local_player_uuid
        .map(|u| u == event.player)
        .unwrap_or(true);
    if is_local && state.server_flags.anti_hunger_active && event.to < event.from {
        event.to = event.from;
        event.cancelled = true;
        return Flow::Cancel;
    }
    Flow::Continue
}

fn armor_slot_and_tier(item_id: &str) -> Option<(EquipmentSlot, u8)> {
    let name = item_id.rsplit(':').next().unwrap_or(item_id);
    let slot = if name.ends_with("_helmet") || name == "turtle_helmet" {
        EquipmentSlot::Head
    } else if name.ends_with("_chestplate") {
        EquipmentSlot::Chest
    } else if name.ends_with("_leggings") {
        EquipmentSlot::Legs
    } else if name.ends_with("_boots") {
        EquipmentSlot::Feet
    } else {
        return None;
    };
    let tier = if name.starts_with("netherite_") {
        6
    } else if name.starts_with("diamond_") {
        5
    } else if name.starts_with("iron_") {
        4
    } else if name.starts_with("turtle_") {
        3
    } else if name.starts_with("chainmail_") || name.starts_with("golden_") {
        2
    } else if name.starts_with("leather_") {
        1
    } else {
        0
    };
    Some((slot, tier))
}

fn tick_inv_cleaner_server(host: &mut dyn ServerHost, player: PlayerRef) {
    let Some(slots) = player.inventory_slots(host) else {
        return;
    };
    let mut cleared = 0usize;
    for (slot_idx, stack) in slots {
        // Only clean main inventory (9..36), never touch hotbar (0..9) or armor/offhand.
        if !(9..36).contains(&slot_idx) || stack.count() == 0 {
            continue;
        }
        let id = stack.item().id(host).to_ascii_lowercase();
        let is_junk = matches!(
            id.as_str(),
            "minecraft:dirt"
                | "minecraft:coarse_dirt"
                | "minecraft:gravel"
                | "minecraft:rotten_flesh"
                | "minecraft:spider_eye"
                | "minecraft:poisonous_potato"
                | "minecraft:wheat_seeds"
                | "minecraft:beetroot_seeds"
                | "minecraft:kelp"
                | "minecraft:tuff"
                | "minecraft:andesite"
                | "minecraft:diorite"
                | "minecraft:granite"
                | "minecraft:cobbled_deepslate"
        );
        if is_junk {
            let _ = player.set_inventory_slot(host, slot_idx, None);
            cleared += 1;
            if cleared >= 2 {
                break;
            }
        }
    }
}

fn tick_auto_armor_server(host: &mut dyn ServerHost, player: PlayerRef) {
    let Some(living) = host.living(player.entity()) else {
        return;
    };
    let Some(slots) = player.inventory_slots(host) else {
        return;
    };
    for target_slot in [
        EquipmentSlot::Head,
        EquipmentSlot::Chest,
        EquipmentSlot::Legs,
        EquipmentSlot::Feet,
    ] {
        let current_tier = living
            .equipment(host, target_slot)
            .and_then(|s| armor_slot_and_tier(&s.item().id(host)))
            .map(|(_, t)| t)
            .unwrap_or(0);
        let best = slots
            .iter()
            .filter_map(|(inv_slot, stack)| {
                if *inv_slot >= 36 {
                    return None;
                }
                let (eq_slot, tier) = armor_slot_and_tier(&stack.item().id(host))?;
                if eq_slot == target_slot && tier > current_tier {
                    Some((*inv_slot, tier, stack.clone()))
                } else {
                    None
                }
            })
            .max_by_key(|(_, tier, _)| *tier);
        if let Some((inv_slot, _, best_stack)) = best {
            let prev = living.equipment(host, target_slot);
            if living
                .set_equipment(host, target_slot, Some(best_stack))
                .unwrap_or(false)
            {
                let _ = player.set_inventory_slot(host, inv_slot, prev);
                return; // Equip at most one armor piece per cycle for smoothness
            }
        }
    }
}

/// Real Horizon `weather_change` hook: enforces `no_weather` / `weather_control` weather state.
pub fn on_weather_change(
    _host: &mut dyn ServerHost,
    event: &mut WeatherChangeEvent<'_>,
    state: &DytonState,
) -> Flow {
    let Some(mode) = state.server_flags.weather_override else {
        return Flow::Continue;
    };
    let (want_rain, want_thunder) = match mode {
        WeatherMode::Clear => (false, false),
        WeatherMode::Rain => (true, false),
        WeatherMode::Thunder => (true, true),
    };
    if event.raining != want_rain || event.thundering != want_thunder {
        event.cancelled = true;
        return Flow::Cancel;
    }
    Flow::Continue
}

/// Real Horizon `camera_pose` hook: moves the rendered camera smoothly to `freecam_pos`.
pub fn on_camera_pose(
    _host: &dyn ClientHost,
    event: &mut CameraPoseEvent<'_>,
    state: &DytonState,
) {
    crate::features::apex_v5::on_camera_pose(event, state);
    if state.is_enabled("freecam") {
        if let Some(pos) = state.freecam_pos {
            if pos[0].is_finite() && pos[1].is_finite() && pos[2].is_finite() {
                *event.position = pos;
            }
        }
        return;
    }
    if state.is_enabled("freelook") {
        let yaw_off = state.get_float("freelook", "yaw_offset", 135.0) as f32;
        let pitch_off = state.get_float("freelook", "pitch_offset", 12.0) as f32;
        let dist = state.get_float("freelook", "distance", 4.5).clamp(1.5, 10.0);
        let next_yaw = event.yaw + yaw_off;
        let next_pitch = (event.pitch + pitch_off).clamp(-89.0, 89.0);
        if next_yaw.is_finite() && next_pitch.is_finite() {
            event.yaw = next_yaw;
            event.pitch = next_pitch;
            // Orbit camera smoothly behind the new freelook direction.
            let yaw_rad = (next_yaw as f64).to_radians();
            let pitch_rad = (next_pitch as f64).to_radians();
            let fx = -yaw_rad.sin() * pitch_rad.cos();
            let fy = -pitch_rad.sin();
            let fz = yaw_rad.cos() * pitch_rad.cos();
            event.position[0] -= fx * dist;
            event.position[1] -= fy * dist;
            event.position[2] -= fz * dist;
        }
    }
}

/// Real Horizon `screen_opening` hook: keeps chat usable inside portals (`portal_chat`)
/// and flags pending respawn on death screens (`auto_respawn`).
pub fn on_screen_opening(
    host: &dyn ClientHost,
    event: &mut ScreenOpeningEvent<'_>,
    state: &mut DytonState,
) -> Option<ScreenOpening> {
    let new_id = event.new.id.to_ascii_lowercase();
    let cur_id = event.current.id.to_ascii_lowercase();

    // AutoRespawn: detect death screen opening and arm server respawn trigger.
    if state.is_enabled("auto_respawn") && new_id.contains("death") {
        state.auto_respawn_pending = true;
    }

    // PortalChat: block vanilla from closing the Chat screen when standing in a Nether Portal.
    if state.is_enabled("portal_chat") && cur_id.contains("chat") && new_id.is_empty() {
        if let Some(player) = host.local_player() {
            let entity = player.entity();
            if let (Some(pos), Some(level)) = (entity.position(host), player.level(host)) {
                let bpos = [
                    pos[0].floor() as i32,
                    pos[1].floor() as i32,
                    pos[2].floor() as i32,
                ];
                if block_id_at(host, level, bpos).as_deref() == Some("minecraft:nether_portal") {
                    return Some(ScreenOpening::Cancel);
                }
            }
        }
    }

    None
}

/// Real Horizon `tick_target_millis` hook: scales client tick interval when `timer` is enabled.
pub fn on_tick_target_millis(
    _host: &dyn ClientHost,
    event: &mut TickTargetMillisEvent,
    state: &DytonState,
) {
    if !state.server_flags.timer_active {
        return;
    }
    let speed = state.server_flags.timer_speed.clamp(0.25, 4.0);
    let target = (50.0 / speed).clamp(12.5, 200.0);
    if target.is_finite() && target > 0.0 {
        event.millis = target;
    }
}

// ============================================================================
// Unit Tests
// ============================================================================

#[cfg(test)]
mod tests {
    use super::*;
    use mod_api::ScreenView;

    struct DummyClientHost;
    impl Host for DummyClientHost {}
    impl ClientHost for DummyClientHost {}

    struct DummyServerHost;
    impl Host for DummyServerHost {}
    impl ServerHost for DummyServerHost {}

    struct DummyLoopContext;
    impl LoopContext for DummyLoopContext {}

    fn empty_screen_view(id: &'static str) -> ScreenView<'static> {
        ScreenView {
            id,
            menu: None,
            title: None,
            rect: [0.0; 4],
            slots: 0,
            mouse: [0.0; 2],
            partial_tick: 0.0,
        }
    }

    #[test]
    fn test_fly_delta_hover_and_3d_movement() {
        // Hover: cancels gravity with zero horizontal drift
        let hover = compute_fly_delta(0.0, MoveState::default(), [0.2, -0.08, -0.1], 0.20, 0.25);
        assert!((hover[0] - (-0.2)).abs() < 1e-4);
        assert!((hover[1] - 0.12).abs() < 1e-4);
        assert!((hover[2] - 0.1).abs() < 1e-4);

        // Ascend forward (yaw=0 => +Z in Minecraft)
        let mv = MoveState {
            forward: 1.0,
            jump: true,
            ..MoveState::default()
        };
        let d = compute_fly_delta(0.0, mv, [0.0, 0.0, 0.0], 0.30, 0.25);
        assert!(d[0].abs() < 1e-4);
        assert!((d[1] - 0.25).abs() < 1e-4);
        assert!((d[2] - 0.30).abs() < 1e-4);
    }

    #[test]
    fn test_speed_delta_boost_and_zero_drift() {
        let mv_fwd = MoveState {
            forward: 1.0,
            ..MoveState::default()
        };
        let boost = compute_speed_delta(0.0, mv_fwd, [0.0, 0.0, 0.1], 0.40).unwrap();
        assert!(boost[0].abs() < 1e-4);
        assert!((boost[2] - 0.30).abs() < 1e-4);

        // Released keys: dampens residual velocity cleanly
        let stop = compute_speed_delta(0.0, MoveState::default(), [0.2, 0.0, -0.2], 0.40).unwrap();
        assert!(stop[0] < 0.0);
        assert!(stop[2] > 0.0);

        // Already stopped: no push needed
        assert!(compute_speed_delta(0.0, MoveState::default(), [0.0, 0.0, 0.0], 0.40).is_none());
    }

    #[test]
    fn test_living_fall_cancels_for_player_only() {
        let ctx = DummyLoopContext;
        let mut state = DytonState::new();
        state.set_enabled("no_fall", true, 1);

        let mut player_fall = LivingFallEvent {
            entity: 42,
            kind: "minecraft:player",
            distance: 15.0,
            multiplier: 1.0,
            cancelled: false,
        };
        assert_eq!(on_living_fall(&ctx, &mut player_fall, &state), Flow::Cancel);
        assert!(player_fall.cancelled);
        assert_eq!(player_fall.distance, 0.0);

        let mut zombie_fall = LivingFallEvent {
            entity: 99,
            kind: "minecraft:zombie",
            distance: 15.0,
            multiplier: 1.0,
            cancelled: false,
        };
        assert_eq!(on_living_fall(&ctx, &mut zombie_fall, &state), Flow::Continue);
        assert!(!zombie_fall.cancelled);
    }

    #[test]
    fn test_fast_break_multiplies_speed() {
        let mut server = DummyServerHost;
        let side = HostSide::Server(&mut server);
        let mut state = DytonState::new();
        state.set_enabled("fast_break", true, 1);

        let mut ev = PlayerBreakSpeedEvent {
            player: 1,
            pos: [0, 64, 0],
            state: 1,
            original_speed: 4.0,
            new_speed: 4.0,
            cancelled: false,
        };
        assert_eq!(on_player_break_speed(&side, &mut ev, &state), Flow::Continue);
        assert!(ev.new_speed >= 11.9);
    }

    #[test]
    fn test_anti_hunger_cancels_loss_allows_gain() {
        let mut server = DummyServerHost;
        let mut state = DytonState::new();
        state.set_enabled("anti_hunger", true, 1);

        let mut loss = FoodLevelChangedEvent {
            player: 1,
            name: "Player",
            from: 18,
            to: 17,
            cancelled: false,
        };
        assert_eq!(on_food_level_changed(&mut server, &mut loss, &state), Flow::Cancel);
        assert!(loss.cancelled);
        assert_eq!(loss.to, 18);

        let mut gain = FoodLevelChangedEvent {
            player: 1,
            name: "Player",
            from: 14,
            to: 20,
            cancelled: false,
        };
        assert_eq!(on_food_level_changed(&mut server, &mut gain, &state), Flow::Continue);
        assert!(!gain.cancelled);
    }

    #[test]
    fn test_weather_change_enforces_no_weather() {
        let mut server = DummyServerHost;
        let mut state = DytonState::new();
        state.set_enabled("no_weather", true, 1);

        let mut rain = WeatherChangeEvent {
            dimension: "minecraft:overworld",
            raining: true,
            thundering: false,
            cancelled: false,
        };
        assert_eq!(on_weather_change(&mut server, &mut rain, &state), Flow::Cancel);
        assert!(rain.cancelled);

        let mut clear = WeatherChangeEvent {
            dimension: "minecraft:overworld",
            raining: false,
            thundering: false,
            cancelled: false,
        };
        assert_eq!(on_weather_change(&mut server, &mut clear, &state), Flow::Continue);
    }

    #[test]
    fn test_freecam_movement_and_camera_pose() {
        let client = DummyClientHost;
        let mut state = DytonState::new();
        state.set_enabled("freecam", true, 1);
        state.freecam_pos = Some([10.0, 70.0, -5.0]);

        let mut input = MovementInputEvent {
            forward: 1.0,
            strafe: 0.0,
            jump: true,
            sneak: false,
            forward_key: true,
            backward_key: false,
            left_key: false,
            right_key: false,
            sprint: true,
        };
        on_movement_input(&client, &mut input, &mut state);
        assert_eq!(input.forward, 0.0);
        assert!(!input.forward_key);
        assert!(!input.jump);

        let mut pos = [0.0, 64.0, 0.0];
        let mut pose = CameraPoseEvent {
            partial: 0.5,
            position: &mut pos,
            yaw: 0.0,
            pitch: 0.0,
        };
        on_camera_pose(&client, &mut pose, &state);
        assert_eq!(*pose.position, [10.0, 70.0, -5.0]);
    }

    #[test]
    fn test_auto_walk_and_sprint_input() {
        let client = DummyClientHost;
        let mut state = DytonState::new();
        state.set_enabled("auto_walk", true, 1);
        state.set_enabled("sprint", true, 1);

        let mut input = MovementInputEvent {
            forward: 0.0,
            strafe: 0.0,
            jump: false,
            sneak: false,
            forward_key: false,
            backward_key: false,
            left_key: false,
            right_key: false,
            sprint: false,
        };
        on_movement_input(&client, &mut input, &mut state);
        assert!(input.forward_key);
        assert_eq!(input.forward, 1.0);
        assert!(input.sprint);
    }

    #[test]
    fn test_timer_and_auto_respawn_screen_hook() {
        let client = DummyClientHost;
        let mut state = DytonState::new();
        state.set_enabled("timer", true, 1);
        state.set_enabled("auto_respawn", true, 1);

        let mut tick_ev = TickTargetMillisEvent { millis: 50.0 };
        on_tick_target_millis(&client, &mut tick_ev, &state);
        assert!(tick_ev.millis < 50.0 && tick_ev.millis >= 12.5);

        let cur = empty_screen_view("");
        let new = empty_screen_view("minecraft:death_screen");
        let mut screen_ev = ScreenOpeningEvent {
            current: &cur,
            new: &new,
        };
        let _ = on_screen_opening(&client, &mut screen_ev, &mut state);
        assert!(state.auto_respawn_pending);
    }

    #[test]
    fn test_classifiers_and_scaffold_aim() {
        assert!(edible_food_priority("minecraft:golden_carrot") > edible_food_priority("minecraft:apple"));
        assert_eq!(edible_food_priority("minecraft:rotten_flesh"), 0);
        assert!(is_scaffold_block_id("minecraft:cobblestone"));
        assert!(is_scaffold_block_id("minecraft:oak_planks"));
        assert!(!is_scaffold_block_id("minecraft:diamond_sword"));
        assert!(!is_scaffold_block_id("minecraft:sand"));
        assert!(is_mature_crop("minecraft:wheat", Some("7")));
        assert!(!is_mature_crop("minecraft:wheat", Some("5")));
        assert!(is_unbreakable_block_id("minecraft:bedrock"));
        assert!(is_lawn_block_id("minecraft:short_grass"));

        let aim = scaffold_support_aim_point([10, 63, 10], [9, 63, 10]);
        assert!((aim.x - 9.98).abs() < 1e-6);
        assert!((aim.y - 63.5).abs() < 1e-6);

        // AutoArmor tier ranking
        let (slot_d, tier_d) = armor_slot_and_tier("minecraft:diamond_chestplate").unwrap();
        let (slot_n, tier_n) = armor_slot_and_tier("minecraft:netherite_chestplate").unwrap();
        assert_eq!(slot_d, EquipmentSlot::Chest);
        assert_eq!(slot_n, EquipmentSlot::Chest);
        assert!(tier_n > tier_d);
        assert!(armor_slot_and_tier("minecraft:diamond_sword").is_none());
    }

    #[test]
    fn test_local_player_filter_on_fall_and_hunger() {
        let mut state = DytonState::new();
        state.local_player_entity_id = Some(42);
        state.local_player_uuid = Some(999);
        state.set_enabled("no_fall", true, 1);
        state.set_enabled("anti_hunger", true, 1);

        let lp = DummyLoopContext;
        let mut other_fall = LivingFallEvent {
            entity: 77,
            kind: "minecraft:player",
            distance: 10.0,
            multiplier: 1.0,
            cancelled: false,
        };
        assert_eq!(on_living_fall(&lp, &mut other_fall, &state), Flow::Continue);
        assert!(!other_fall.cancelled);

        let mut srv = DummyServerHost;
        let mut other_food = FoodLevelChangedEvent {
            player: 123,
            name: "OtherPlayer",
            from: 20,
            to: 18,
            cancelled: false,
        };
        assert_eq!(on_food_level_changed(&mut srv, &mut other_food, &state), Flow::Continue);
        assert!(!other_food.cancelled);
    }
}
