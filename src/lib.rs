//! DYTON PRO+ v2.1 — Horizon 26.3 Native Rust Mod Engine.
//!
//! Pure `mod_api::Hooks` implementation (zero `[[inject]]`, zero `[[native.mixin]]`,
//! zero external crates.io dependencies) delegating every real client & server hook to:
//! - `crate::gui` (ClickGUI, `/dy` & `.dy` commands, keybinds)
//! - `crate::features::combat` (KillAura, TriggerBot, AimAssist, BowAimbot, Velocity, Criticals, Reach, AutoTotem, ShieldBreaker, CrystalAura, Surround, AnchorAura)
//! - `crate::features::movement` (Fly, Speed, Sprint, AutoWalk, SafeWalk, NoFall, Step, Jesus, Spider, Scaffold, BoatSteer, Freecam, Fullbright, FastBreak, Nuker, AutoFarm, AutoMine, AutoTool, AutoEat, AutoArmor, AntiAfk, TimeChanger, WeatherControl, AntiHunger, AutoRespawn, PortalChat, NoRotate, Timer)
//! - `crate::features::render` (3D GPU ESP, Chams, Tracers, Ore/Chest/Portal/Block/Structure ESP, BlockHighlight, Trails, Waypoints, 2D HUD, Nametags, Radar, TargetHUD, Keystrokes, Crosshair+, HitMarker, Notifications, FOV, Fog, WorldTheme, TPS/Perf/Inventory HUD)

pub mod bg_engine;
pub mod config;
pub mod features;
pub mod font;
pub mod gui;
pub mod gui_primitives;
pub mod hot_reload;
pub mod hotswap_loader;
pub mod icons;
pub mod math;
pub mod state;
pub mod ui_scale;

use crate::state::DytonState;
#[allow(unused_imports)]
use mod_api::prelude::*;
use mod_api::{
    AttackEntityEvent, CameraDistanceEvent, CameraPoseEvent, CameraSubmersionEvent,
    ClientAttackTargetEvent, ClientChatEvent, ClientHost, ClientTickPreEvent, CommandEvent,
    ComputeFogColorEvent, ComputeFovEvent, CriticalHitEvent, ExplosionKnockbackEvent, Flow,
    FoodLevelChangedEvent, GuiRenderPostEvent, Hooks, HostSide, InputKeyEvent, LevelRandomHost,
    LivingDeathEvent, LivingFallEvent, LivingKnockbackEvent, LoopContext, MouseButtonPreEvent,
    MouseScrollingEvent, MovementInputEvent, PlayerBreakSpeedEvent, PlayerTickPostEvent,
    RenderFogEvent, RenderLevelStageEvent, ScreenCharTypedPreEvent, ScreenClosingEvent,
    ScreenKeyPressedPreEvent, ScreenMouseScrolledPreEvent, ScreenOpening, ScreenOpeningEvent,
    ScreenRenderPostEvent, ServerHost, ServerStartedEvent, ServerTickEvent, ServerTickPhase,
    TickTargetMillisEvent, WeatherChangeEvent,
};
use std::cell::Cell;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::{OnceLock, RwLock, TryLockError};
use std::time::{Duration, Instant};

const MOD_SCREEN_ID: &str = "dyton_pro";

static STATE: OnceLock<RwLock<DytonState>> = OnceLock::new();

thread_local! {
    /// Prevents same-thread re-entrant lock deadlocks if Horizon synchronously
    /// dispatches a nested hook (e.g. `screen_opening`, `screen_closing`, `client_attack_target`)
    /// during a `ClientHost` / `ServerHost` call.
    static LOCKED_ON_THREAD: Cell<bool> = const { Cell::new(false) };
}

struct ThreadLockReset;
impl Drop for ThreadLockReset {
    fn drop(&mut self) {
        LOCKED_ON_THREAD.with(|c| c.set(false));
    }
}

/// Accessor to the global thread-safe `DytonState` (automatically loads disk config on first access).
pub fn global_state() -> &'static RwLock<DytonState> {
    STATE.get_or_init(|| {
        let mut st = DytonState::new();
        let _ = config::load_from_disk(&mut st);
        RwLock::new(st)
    })
}

/// Runs `f` with a write-locked `DytonState`, guarding against same-thread re-entrancy deadlocks,
/// lock poisoning, and panics crossing the FFI boundary.
fn with_state<R>(hook_name: &str, default: R, f: impl FnOnce(&mut DytonState) -> R) -> R {
    if LOCKED_ON_THREAD.with(|c| c.get()) {
        return default;
    }
    match catch_unwind(AssertUnwindSafe(|| {
        LOCKED_ON_THREAD.with(|c| c.set(true));
        let _reset = ThreadLockReset;
        let mut guard = match global_state().write() {
            Ok(g) => g,
            Err(poisoned) => poisoned.into_inner(),
        };
        f(&mut guard)
    })) {
        Ok(val) => val,
        Err(_) => {
            eprintln!("[DYTON PRO+] caught panic inside `{hook_name}` (recovered safely)");
            default
        }
    }
}

/// Non-blocking write variant (`try_write`) with brief cross-thread spin-yield (<= 6ms)
/// so render hooks (`gui_render_post`, `screen_render_post`) NEVER drop frames when
/// `Server thread` performs a <5µs state commit, while still preventing same-thread deadlocks.
fn with_state_try<R>(hook_name: &str, default: R, f: impl FnOnce(&mut DytonState) -> R) -> R {
    if LOCKED_ON_THREAD.with(|c| c.get()) {
        return default;
    }
    let mut guard = match global_state().try_write() {
        Ok(g) => g,
        Err(TryLockError::Poisoned(p)) => p.into_inner(),
        Err(TryLockError::WouldBlock) => {
            let deadline = Instant::now() + Duration::from_millis(6);
            loop {
                std::thread::yield_now();
                match global_state().try_write() {
                    Ok(g) => break g,
                    Err(TryLockError::Poisoned(p)) => break p.into_inner(),
                    Err(TryLockError::WouldBlock) => {
                        if Instant::now() >= deadline {
                            return default;
                        }
                    }
                }
            }
        }
    };
    match catch_unwind(AssertUnwindSafe(|| {
        LOCKED_ON_THREAD.with(|c| c.set(true));
        let _reset = ThreadLockReset;
        f(&mut guard)
    })) {
        Ok(val) => val,
        Err(_) => {
            eprintln!("[DYTON PRO+] caught panic inside `{hook_name}` (recovered safely)");
            default
        }
    }
}

/// Shared read-lock variant (`try_read`) with brief cross-thread spin-yield (<= 6ms) for
/// high-frequency render & query hooks (`render_level_stage`, `compute_fog_color`, etc.).
/// Guarantees zero dropped HUD / 3D VFX / Custom Sky frames while remaining 100% deadlock-free.
fn with_state_try_read<R>(hook_name: &str, default: R, f: impl FnOnce(&DytonState) -> R) -> R {
    if LOCKED_ON_THREAD.with(|c| c.get()) {
        return default;
    }
    let guard = match global_state().try_read() {
        Ok(g) => g,
        Err(TryLockError::Poisoned(p)) => p.into_inner(),
        Err(TryLockError::WouldBlock) => {
            let deadline = Instant::now() + Duration::from_millis(6);
            loop {
                std::thread::yield_now();
                match global_state().try_read() {
                    Ok(g) => break g,
                    Err(TryLockError::Poisoned(p)) => break p.into_inner(),
                    Err(TryLockError::WouldBlock) => {
                        if Instant::now() >= deadline {
                            return default;
                        }
                    }
                }
            }
        }
    };
    match catch_unwind(AssertUnwindSafe(|| {
        LOCKED_ON_THREAD.with(|c| c.set(true));
        let _reset = ThreadLockReset;
        f(&guard)
    })) {
        Ok(val) => val,
        Err(_) => {
            eprintln!("[DYTON PRO+] caught panic inside `{hook_name}` (recovered safely)");
            default
        }
    }
}

/// Executes any deferred `mod_screen_open` / `mod_screen_close` request strictly AFTER
/// `global_state()`'s lock guard has been dropped so synchronous `screen_opening` /
/// `screen_closing` callbacks never contend on or deadlock the lock.
fn flush_pending_screen_action(host: &mut dyn ClientHost, action: Option<bool>) {
    let _ = catch_unwind(AssertUnwindSafe(|| match action {
        Some(true) => {
            if host.mod_screen().is_none() && host.screen_title().is_some() {
                let _ = host.close_screen();
            }
            let opened = host.mod_screen_open(MOD_SCREEN_ID);
            if !opened {
                with_state_try("flush_screen_open_retry", (), |state| {
                    // Retry cleanly on next client tick if Chat screen was still dismissing.
                    if state.gui.open_gui_delay_ticks == 0 {
                        state.gui.open = false;
                        state.gui.palette_open = false;
                    }
                });
            }
        }
        Some(false) => {
            host.mod_screen_close(MOD_SCREEN_ID);
        }
        None => {}
    }));
}

/// Real DYTON PRO+ Hooks implementation (used both as builtin fallback and inside hot-swapped `.so` payloads).
pub struct DytonInner;

impl Default for DytonInner {
    fn default() -> Self {
        let _ = global_state();
        Self
    }
}

/// C-ABI entrypoints exported by `libdyton_pro.so` for zero-restart Linux `dlopen`/`dlclose` hot-swap.
#[unsafe(no_mangle)]
pub extern "C" fn dyton_hotswap_abi_version() -> u32 {
    hotswap_loader::DYTON_HOTSWAP_ABI_VERSION
}

#[unsafe(no_mangle)]
pub extern "C" fn dyton_hotswap_create() -> *mut Box<dyn hotswap_loader::DynHooks> {
    let boxed: Box<dyn hotswap_loader::DynHooks> = Box::new(DytonInner::default());
    Box::into_raw(Box::new(boxed))
}

#[unsafe(no_mangle)]
pub extern "C" fn dyton_hotswap_prepare_unload() {
    let _ = catch_unwind(AssertUnwindSafe(|| {
        // Persist live module toggles/settings before unloading this `.so`.
        if let Ok(st) = global_state().read() {
            let _ = config::save_to_disk(&st);
        }
        // Stop `.so`-owned background threads so `dlclose` never unmaps active code pages.
        features::audio_reactive::sync_enabled(false);
        features::discord_rpc::sync_state(false, 0, 0);
    }));
}

#[unsafe(no_mangle)]
pub extern "C" fn dyton_hotswap_destroy(ptr: *mut Box<dyn hotswap_loader::DynHooks>) {
    if !ptr.is_null() {
        let _ = catch_unwind(AssertUnwindSafe(|| unsafe {
            let _ = Box::from_raw(ptr);
        }));
    }
}

/// Horizon 26.3 Native Mod Host Loader Stub — delegates all hooks to the active
/// hot-swapped `libdyton_pro_gen<N>.so` (or builtin `DytonInner` until swapped).
pub struct DytonMod {
    builtin: DytonInner,
}

impl Default for DytonMod {
    fn default() -> Self {
        hotswap_loader::init();
        Self {
            builtin: DytonInner::default(),
        }
    }
}

#[mod_api::horizon_mod]
impl Hooks for DytonMod {
    fn server_started(&self, host: &mut dyn ServerHost, event: &mut ServerStartedEvent) {
        hotswap_loader::with_active_hooks(&self.builtin, (), |h| h.server_started(host, event));
    }
    fn server_tick(&self, host: &mut dyn ServerHost, event: &mut ServerTickEvent<'_>) {
        hotswap_loader::with_active_hooks(&self.builtin, (), |h| h.server_tick(host, event));
    }
    fn client_tick_pre(&self, host: &mut dyn ClientHost, event: &mut ClientTickPreEvent) {
        hotswap_loader::poll_command(host.millis());
        hotswap_loader::with_active_hooks(&self.builtin, (), |h| h.client_tick_pre(host, event));
    }
    fn player_tick_post(&self, side: HostSide<'_>, event: &mut PlayerTickPostEvent) {
        hotswap_loader::with_active_hooks(&self.builtin, (), |h| h.player_tick_post(side, event));
    }
    fn movement_input(&self, host: &dyn ClientHost, event: &mut MovementInputEvent) {
        hotswap_loader::with_active_hooks(&self.builtin, (), |h| h.movement_input(host, event));
    }
    fn input_key(&self, host: &mut dyn ClientHost, event: &mut InputKeyEvent<'_>) {
        hotswap_loader::with_active_hooks(&self.builtin, (), |h| h.input_key(host, event));
    }
    fn mouse_button_pre(&self, host: &mut dyn ClientHost, event: &mut MouseButtonPreEvent) -> Flow {
        hotswap_loader::with_active_hooks(&self.builtin, Flow::Continue, |h| {
            h.mouse_button_pre(host, event)
        })
    }
    fn mouse_scrolling(&self, host: &mut dyn ClientHost, event: &mut MouseScrollingEvent) -> Flow {
        hotswap_loader::with_active_hooks(&self.builtin, Flow::Continue, |h| {
            h.mouse_scrolling(host, event)
        })
    }
    fn screen_render_post(&self, host: &dyn ClientHost, event: &mut ScreenRenderPostEvent<'_>) {
        hotswap_loader::poll_command(host.millis());
        hotswap_loader::with_active_hooks(&self.builtin, (), |h| h.screen_render_post(host, event));
    }
    fn screen_mouse_scrolled_pre(
        &self,
        host: &dyn ClientHost,
        event: &mut ScreenMouseScrolledPreEvent<'_>,
    ) -> Flow {
        hotswap_loader::with_active_hooks(&self.builtin, Flow::Continue, |h| {
            h.screen_mouse_scrolled_pre(host, event)
        })
    }
    fn screen_key_pressed_pre(
        &self,
        host: &dyn ClientHost,
        event: &mut ScreenKeyPressedPreEvent<'_>,
    ) -> Flow {
        hotswap_loader::with_active_hooks(&self.builtin, Flow::Continue, |h| {
            h.screen_key_pressed_pre(host, event)
        })
    }
    fn screen_char_typed_pre(
        &self,
        host: &dyn ClientHost,
        event: &mut ScreenCharTypedPreEvent<'_>,
    ) -> Flow {
        hotswap_loader::with_active_hooks(&self.builtin, Flow::Continue, |h| {
            h.screen_char_typed_pre(host, event)
        })
    }
    fn screen_opening(
        &self,
        host: &dyn ClientHost,
        event: &mut ScreenOpeningEvent<'_>,
    ) -> Option<ScreenOpening> {
        hotswap_loader::with_active_hooks(&self.builtin, None, |h| h.screen_opening(host, event))
    }
    fn screen_closing(&self, host: &dyn ClientHost, event: &mut ScreenClosingEvent<'_>) {
        hotswap_loader::with_active_hooks(&self.builtin, (), |h| h.screen_closing(host, event));
    }
    fn gui_render_post(&self, host: &dyn ClientHost, event: &mut GuiRenderPostEvent<'_>) {
        hotswap_loader::with_active_hooks(&self.builtin, (), |h| h.gui_render_post(host, event));
    }
    fn render_level_stage(&self, host: &dyn ClientHost, event: &mut RenderLevelStageEvent<'_>) {
        hotswap_loader::with_active_hooks(&self.builtin, (), |h| h.render_level_stage(host, event));
    }
    fn compute_fov(&self, host: &dyn ClientHost, event: &mut ComputeFovEvent) {
        hotswap_loader::with_active_hooks(&self.builtin, (), |h| h.compute_fov(host, event));
    }
    fn compute_fog_color(&self, host: &dyn ClientHost, event: &mut ComputeFogColorEvent<'_>) {
        hotswap_loader::with_active_hooks(&self.builtin, (), |h| h.compute_fog_color(host, event));
    }
    fn render_fog(&self, host: &dyn ClientHost, event: &mut RenderFogEvent<'_>) {
        hotswap_loader::with_active_hooks(&self.builtin, (), |h| h.render_fog(host, event));
    }
    fn camera_submersion(&self, host: &dyn ClientHost, event: &mut CameraSubmersionEvent<'_>) {
        hotswap_loader::with_active_hooks(&self.builtin, (), |h| h.camera_submersion(host, event));
    }
    fn camera_distance(&self, host: &dyn ClientHost, event: &mut CameraDistanceEvent<'_>) {
        hotswap_loader::with_active_hooks(&self.builtin, (), |h| h.camera_distance(host, event));
    }
    fn camera_pose(&self, host: &dyn ClientHost, event: &mut CameraPoseEvent<'_>) {
        hotswap_loader::with_active_hooks(&self.builtin, (), |h| h.camera_pose(host, event));
    }
    fn tick_target_millis(&self, host: &dyn ClientHost, event: &mut TickTargetMillisEvent) {
        hotswap_loader::with_active_hooks(&self.builtin, (), |h| h.tick_target_millis(host, event));
    }
    fn client_chat(&self, host: &mut dyn ClientHost, event: &mut ClientChatEvent<'_>) -> Flow {
        hotswap_loader::with_active_hooks(&self.builtin, Flow::Continue, |h| {
            h.client_chat(host, event)
        })
    }
    fn command(&self, host: &mut dyn ClientHost, event: &mut CommandEvent<'_>) -> Flow {
        hotswap_loader::with_active_hooks(&self.builtin, Flow::Continue, |h| h.command(host, event))
    }
    fn client_attack_target(
        &self,
        host: &mut dyn ClientHost,
        event: &mut ClientAttackTargetEvent<'_>,
    ) -> Flow {
        hotswap_loader::with_active_hooks(&self.builtin, Flow::Continue, |h| {
            h.client_attack_target(host, event)
        })
    }
    fn attack_entity(&self, host: &mut dyn ServerHost, event: &mut AttackEntityEvent<'_>) -> Flow {
        hotswap_loader::with_active_hooks(&self.builtin, Flow::Continue, |h| {
            h.attack_entity(host, event)
        })
    }
    fn living_knockback(
        &self,
        host: &mut dyn LevelRandomHost,
        event: &mut LivingKnockbackEvent<'_>,
    ) -> Flow {
        hotswap_loader::with_active_hooks(&self.builtin, Flow::Continue, |h| {
            h.living_knockback(host, event)
        })
    }
    fn explosion_knockback(
        &self,
        host: &mut dyn ServerHost,
        event: &mut ExplosionKnockbackEvent<'_>,
    ) {
        hotswap_loader::with_active_hooks(&self.builtin, (), |h| {
            h.explosion_knockback(host, event)
        });
    }
    fn critical_hit(&self, host: &mut dyn ServerHost, event: &mut CriticalHitEvent<'_>) {
        hotswap_loader::with_active_hooks(&self.builtin, (), |h| h.critical_hit(host, event));
    }
    fn living_fall(&self, ctx: &dyn LoopContext, event: &mut LivingFallEvent<'_>) -> Flow {
        hotswap_loader::with_active_hooks(&self.builtin, Flow::Continue, |h| {
            h.living_fall(ctx, event)
        })
    }
    fn living_death(&self, host: &mut dyn ServerHost, event: &mut LivingDeathEvent<'_>) -> Flow {
        hotswap_loader::with_active_hooks(&self.builtin, Flow::Continue, |h| {
            h.living_death(host, event)
        })
    }
    fn player_break_speed(&self, side: HostSide<'_>, event: &mut PlayerBreakSpeedEvent) -> Flow {
        hotswap_loader::with_active_hooks(&self.builtin, Flow::Continue, |h| {
            h.player_break_speed(side, event)
        })
    }
    fn food_level_changed(
        &self,
        host: &mut dyn ServerHost,
        event: &mut FoodLevelChangedEvent<'_>,
    ) -> Flow {
        hotswap_loader::with_active_hooks(&self.builtin, Flow::Continue, |h| {
            h.food_level_changed(host, event)
        })
    }
    fn weather_change(&self, host: &mut dyn ServerHost, event: &mut WeatherChangeEvent<'_>) -> Flow {
        hotswap_loader::with_active_hooks(&self.builtin, Flow::Continue, |h| {
            h.weather_change(host, event)
        })
    }
}

impl hotswap_loader::DynHooks for DytonInner {
    fn server_started(&self, _host: &mut dyn ServerHost, _event: &mut ServerStartedEvent) {
        let (active, total) = with_state_try_read("server_started", (0, 132), |s| {
            (s.enabled_count(), s.modules.len())
        });
        eprintln!("[DYTON PRO+ v2.1] Horizon Native Rust motoru hazır ({active}/{total} modül aktif)");
    }

    fn server_tick(&self, host: &mut dyn ServerHost, event: &mut ServerTickEvent<'_>) {
        // Skip ServerTickStart completely without acquiring any lock (halves lock traffic).
        match event.phase {
            ServerTickPhase::ServerTickEnd { world_running, .. } if world_running => {}
            _ => return,
        }
        let _ = catch_unwind(AssertUnwindSafe(|| features::builder::on_server_tick(host)));
        let (tps, mspt) = host.tick_stats();
        // Phase 1 (~1µs shared read-lock): snapshot compact server config.
        let Some(input) = with_state_try_read("server_tick_read", None, |state| {
            Some(features::movement::ServerTickInput::from_state(state))
        }) else {
            return;
        };
        // Phase 2 (ZERO `DytonState` lock held): run all ServerHost FFI & entity/block queries.
        let output = match catch_unwind(AssertUnwindSafe(|| {
            features::movement::on_server_tick_unlocked(host, event, &input)
        })) {
            Ok(out) => out,
            Err(_) => {
                eprintln!("[DYTON PRO+] caught panic inside `server_tick_unlocked` (recovered safely)");
                return;
            }
        };
        // Phase 3 (<5µs write-lock): commit pure memory snapshots cleanly.
        with_state("server_tick_commit", (), |state| {
            output.apply_to_state(state, tps, mspt);
        });
    }

    fn client_tick_pre(&self, host: &mut dyn ClientHost, _event: &mut ClientTickPreEvent) {
        let now = host.millis();
        let (should_autosave, pending_screen) =
            with_state("client_tick_pre", (false, None), |state| {
                state.client_tick_count = state.client_tick_count.wrapping_add(1);
                if let Some(lp) = host.local_player() {
                    state.local_player_entity_id = Some(lp.entity().id());
                    let uuid = lp.uuid();
                    if uuid != 0 {
                        state.local_player_uuid = Some(uuid);
                    }
                    if state.local_player_name.is_none() || state.client_tick_count % 100 == 0 {
                        if let Some(name) = lp.entity().name(host).or_else(|| lp.name(host)) {
                            if !name.is_empty() {
                                state.local_player_name = Some(name);
                            }
                        }
                    }
                }
                if let Some(cam) = host.camera() {
                    state.record_camera_pos(cam.position, now);
                }

                // Delayed ClickGUI open countdown (used when `/dy` ran while Chat screen was closing).
                if state.gui.open_gui_delay_ticks > 0 {
                    state.gui.open_gui_delay_ticks -= 1;
                    if state.gui.open_gui_delay_ticks == 0 && state.gui.pending_screen_action.is_none() {
                        state.gui.open = true;
                        state.gui.open_anim_ms = now;
                        state.gui.pending_screen_action = Some(true);
                    }
                }

                // Poll live external hot-reload trigger / dyton_pro.json edits (~2 Hz)
                if state.client_tick_count % 10 == 0 && !state.dirty_config {
                    let _ = hot_reload::poll_live_reload(state, now);
                }

                // Sync background Linux audio capture thread & Discord IPC Rich Presence (1 Hz)
                if state.client_tick_count % 20 == 0 {
                    features::audio_reactive::sync_enabled(state.is_enabled("audio_reactive"));
                    let active_cnt = state.modules.iter().filter(|m| m.enabled).count() as u32;
                    features::discord_rpc::sync_state(
                        state.is_enabled("discord_rpc"),
                        active_cnt,
                        state.modules.len() as u32,
                    );
                }
                if state.is_enabled("fake_player") && state.fake_player_pos.is_none() {
                    if let Some(lp) = host.local_player() {
                        state.fake_player_pos = lp.entity().position(host);
                    }
                }

                // Track local HP drops for AutoJumpReset + AutoPot + CombatLog telemetry
                if let Some(lp) = host.local_player() {
                    if state.is_enabled("combat_log") {
                        features::combat_log::observe_totem_count(now, state.local_totem_count);
                    }
                    if let Some(hp) = host.living(lp.entity()).and_then(|l| l.health(host)) {
                        if hp < state.last_local_health - 0.15 {
                            if state.is_enabled("auto_jump_reset") {
                                state.jump_reset_ticks = 2;
                            }
                            if state.is_enabled("combat_log") {
                                let reset_s = state.get_int("combat_log", "auto_reset_sec", 45).max(10) as u64;
                                features::combat_log::record_damage_taken(now, state.last_local_health - hp, reset_s);
                            }
                            if state.is_enabled("damage_numbers") {
                                features::apex_v5::record_damage_popup(state.last_local_health - hp, now);
                            }
                        }
                        state.last_local_health = hp;
                        if state.is_enabled("auto_pot")
                            && !state.gui.open
                            && hp <= state.get_float("auto_pot", "health_threshold", 10.0) as f32
                        {
                            let cd = state.get_int("auto_pot", "cooldown_ticks", 16).max(6) as u64;
                            if state.client_tick_count % cd == 0 {
                                if let Some(inv) = lp.inventory(host) {
                                    for slot in 0..9usize {
                                        if let Some(stack) = inv.get(slot) {
                                            if stack.count() > 0
                                                && stack.item().id(host).to_ascii_lowercase().contains("splash_potion")
                                            {
                                                let prev = lp.selected_slot(host).unwrap_or(0).min(8) as u8;
                                                let _ = host.select_hotbar_slot(slot as u8);
                                                if let Some([yaw, _]) = lp.entity().rotation(host) {
                                                    let _ = host.set_local_rotation(yaw, 84.0);
                                                }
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
                }

                features::combat::on_client_tick_pre(host, state);
                features::pvp_bot::on_client_tick_pre(host, state);
                features::path_bot::on_client_tick_pre(host, state);
                features::apex_v5::on_client_tick_pre(host, state);
                features::movement::on_client_tick_pre(host, state);
                let builder_cfg = features::builder::BuilderSettings {
                    enabled: state.is_enabled("auto_build"),
                    blocks_per_tick: state.get_int("auto_build", "blocks_per_tick", 6).clamp(1, 32) as usize,
                    require_materials: state.get_bool("auto_build", "require_materials", false),
                    skip_missing: state.get_bool("auto_build", "skip_missing", false),
                    preview_3d: state.get_bool("auto_build", "preview_3d", true),
                };
                features::builder::on_client_tick_pre(host, builder_cfg, state.client_tick_count);
                features::render::on_client_tick(host, state);
                features::vfx::on_client_tick(host, state);
                features::knives::on_client_tick(host, state);

                let pending = state.gui.pending_screen_action.take();
                let mut autosave = false;
                if state.dirty_config
                    && state.is_enabled("auto_save")
                    && state.client_tick_count % 60 == 0
                {
                    state.dirty_config = false;
                    autosave = true;
                }
                (autosave, pending)
            });

        flush_pending_screen_action(host, pending_screen);

        if should_autosave {
            with_state_try_read("client_tick_autosave", (), |state| {
                let _ = config::save_to_disk(state);
            });
            hot_reload::notify_self_saved();
        }
    }

    fn player_tick_post(&self, side: HostSide<'_>, event: &mut PlayerTickPostEvent) {
        if let HostSide::Server(server_host) = side {
            let Some(cfg) = with_state_try_read("player_tick_post_read", None, |state| {
                Some(features::combat::PlayerTickServerConfig::from_state(state))
            }) else {
                return;
            };
            let _ = catch_unwind(AssertUnwindSafe(|| {
                features::combat::on_player_tick_post_server_unlocked(server_host, event.player, cfg);
            }));
        }
    }

    fn movement_input(&self, host: &dyn ClientHost, event: &mut MovementInputEvent) {
        with_state("movement_input", (), |state| {
            state.move_state.forward = event.forward;
            state.move_state.strafe = event.strafe;
            state.move_state.jump = event.jump;
            state.move_state.sneak = event.sneak;
            state.move_state.sprint = event.sprint;
            state.move_state.forward_key = event.forward_key;
            state.move_state.backward_key = event.backward_key;
            state.move_state.left_key = event.left_key;
            state.move_state.right_key = event.right_key;
            features::movement::on_movement_input(host, event, state);
            features::pvp_bot::on_movement_input(event, state);
            features::path_bot::on_movement_input(event, state);
            features::apex_v5::on_movement_input(event, state);
        });
    }

    fn input_key(&self, host: &mut dyn ClientHost, event: &mut InputKeyEvent<'_>) {
        let pending_screen = with_state("input_key", None, |state| {
            gui::handle_input_key(host, event, state);
            state.gui.pending_screen_action.take()
        });
        flush_pending_screen_action(host, pending_screen);
    }

    fn mouse_button_pre(&self, host: &mut dyn ClientHost, event: &mut MouseButtonPreEvent) -> Flow {
        let (flow, pending_screen) =
            with_state("mouse_button_pre", (Flow::Continue, None), |state| {
                if event.button == 0 {
                    state.move_state.mouse_left_down = event.pressed;
                } else if event.button == 1 {
                    state.move_state.mouse_right_down = event.pressed;
                }
                let flow = gui::handle_mouse_button_pre(host, event, state);
                let pending = state.gui.pending_screen_action.take();
                (flow, pending)
            });
        flush_pending_screen_action(host, pending_screen);
        flow
    }

    fn mouse_scrolling(&self, host: &mut dyn ClientHost, event: &mut MouseScrollingEvent) -> Flow {
        let (flow, pending_screen) =
            with_state("mouse_scrolling", (Flow::Continue, None), |state| {
                let flow = gui::handle_mouse_scrolling(host, event, state);
                let pending = state.gui.pending_screen_action.take();
                (flow, pending)
            });
        flush_pending_screen_action(host, pending_screen);
        flow
    }

    fn screen_render_post(&self, host: &dyn ClientHost, event: &mut ScreenRenderPostEvent<'_>) {
        with_state_try("screen_render_post", (), |state| {
            gui::handle_screen_render_post(host, event, state);
        });
    }

    fn screen_mouse_scrolled_pre(
        &self,
        host: &dyn ClientHost,
        event: &mut ScreenMouseScrolledPreEvent<'_>,
    ) -> Flow {
        with_state_try("screen_mouse_scrolled_pre", Flow::Continue, |state| {
            gui::handle_screen_mouse_scrolled_pre(host, event, state)
        })
    }

    fn screen_key_pressed_pre(
        &self,
        host: &dyn ClientHost,
        event: &mut ScreenKeyPressedPreEvent<'_>,
    ) -> Flow {
        with_state_try("screen_key_pressed_pre", Flow::Continue, |state| {
            gui::handle_screen_key_pressed_pre(host, event, state)
        })
    }

    fn screen_char_typed_pre(
        &self,
        host: &dyn ClientHost,
        event: &mut ScreenCharTypedPreEvent<'_>,
    ) -> Flow {
        with_state_try("screen_char_typed_pre", Flow::Continue, |state| {
            gui::handle_screen_char_typed_pre(host, event, state)
        })
    }

    fn screen_opening(
        &self,
        host: &dyn ClientHost,
        event: &mut ScreenOpeningEvent<'_>,
    ) -> Option<ScreenOpening> {
        with_state_try("screen_opening", None, |state| {
            features::movement::on_screen_opening(host, event, state)
        })
    }

    fn screen_closing(&self, host: &dyn ClientHost, event: &mut ScreenClosingEvent<'_>) {
        with_state_try("screen_closing", (), |state| {
            gui::handle_screen_closing(host, event, state);
        });
    }

    fn gui_render_post(&self, host: &dyn ClientHost, event: &mut GuiRenderPostEvent<'_>) {
        with_state_try("gui_render_post", (), |state| {
            state.record_frame(host.millis());
            features::render::handle_gui_render_post(host, event, state);
        });
    }

    fn render_level_stage(&self, host: &dyn ClientHost, event: &mut RenderLevelStageEvent<'_>) {
        with_state_try_read("render_level_stage", (), |state| {
            features::render::handle_render_level_stage(host, event, state);
            features::vfx::on_render_level_stage(host, event, state);
            features::knives::on_render_level_stage(host, event, state);
        });
        features::builder::on_render_level_stage(event);
    }

    fn compute_fov(&self, host: &dyn ClientHost, event: &mut ComputeFovEvent) {
        with_state_try_read("compute_fov", (), |state| {
            features::render::handle_compute_fov(host, event, state);
        });
    }

    fn compute_fog_color(&self, host: &dyn ClientHost, event: &mut ComputeFogColorEvent<'_>) {
        let applied = with_state_try_read("compute_fog_color", false, |state| {
            features::render::handle_compute_fog_color(host, event, state);
            true
        });
        if !applied {
            features::render::apply_cached_fog_color(event);
        }
    }

    fn render_fog(&self, host: &dyn ClientHost, event: &mut RenderFogEvent<'_>) {
        with_state_try_read("render_fog", (), |state| {
            features::render::handle_render_fog(host, event, state);
        });
    }

    fn camera_submersion(&self, host: &dyn ClientHost, event: &mut CameraSubmersionEvent<'_>) {
        with_state_try_read("camera_submersion", (), |state| {
            features::render::handle_camera_submersion(host, event, state);
        });
    }

    fn camera_distance(&self, host: &dyn ClientHost, event: &mut CameraDistanceEvent<'_>) {
        with_state_try_read("camera_distance", (), |state| {
            features::render::handle_camera_distance(host, event, state);
        });
    }

    fn camera_pose(&self, host: &dyn ClientHost, event: &mut CameraPoseEvent<'_>) {
        with_state_try_read("camera_pose", (), |state| {
            features::movement::on_camera_pose(host, event, state);
        });
    }

    fn tick_target_millis(&self, host: &dyn ClientHost, event: &mut TickTargetMillisEvent) {
        with_state_try_read("tick_target_millis", (), |state| {
            features::movement::on_tick_target_millis(host, event, state);
        });
    }

    fn client_chat(&self, host: &mut dyn ClientHost, event: &mut ClientChatEvent<'_>) -> Flow {
        let (flow, pending_screen) = with_state("client_chat", (Flow::Continue, None), |state| {
            let flow = gui::handle_client_chat(host, event, state);
            let pending = state.gui.pending_screen_action.take();
            (flow, pending)
        });
        flush_pending_screen_action(host, pending_screen);
        flow
    }

    fn command(&self, host: &mut dyn ClientHost, event: &mut CommandEvent<'_>) -> Flow {
        let (flow, pending_screen) = with_state("command", (Flow::Continue, None), |state| {
            let flow = gui::handle_command(host, event, state);
            let pending = state.gui.pending_screen_action.take();
            (flow, pending)
        });
        flush_pending_screen_action(host, pending_screen);
        flow
    }

    fn client_attack_target(
        &self,
        host: &mut dyn ClientHost,
        event: &mut ClientAttackTargetEvent<'_>,
    ) -> Flow {
        with_state_try("client_attack_target", Flow::Continue, |state| {
            features::combat::on_client_attack_target(host, event, state)
        })
    }

    fn attack_entity(&self, host: &mut dyn ServerHost, event: &mut AttackEntityEvent<'_>) -> Flow {
        with_state("attack_entity", Flow::Continue, |state| {
            features::combat::on_attack_entity(host, event, state)
        })
    }

    fn living_knockback(
        &self,
        host: &mut dyn LevelRandomHost,
        event: &mut LivingKnockbackEvent<'_>,
    ) -> Flow {
        with_state_try_read("living_knockback", Flow::Continue, |state| {
            features::combat::on_living_knockback(host, event, state)
        })
    }

    fn explosion_knockback(
        &self,
        host: &mut dyn ServerHost,
        event: &mut ExplosionKnockbackEvent<'_>,
    ) {
        with_state_try_read("explosion_knockback", (), |state| {
            features::combat::on_explosion_knockback(host, event, state);
        });
    }

    fn critical_hit(&self, host: &mut dyn ServerHost, event: &mut CriticalHitEvent<'_>) {
        with_state_try_read("critical_hit", (), |state| {
            features::combat::on_critical_hit(host, event, state);
        });
    }

    fn living_fall(&self, ctx: &dyn LoopContext, event: &mut LivingFallEvent<'_>) -> Flow {
        with_state_try_read("living_fall", Flow::Continue, |state| {
            features::movement::on_living_fall(ctx, event, state)
        })
    }

    fn living_death(
        &self,
        host: &mut dyn ServerHost,
        event: &mut LivingDeathEvent<'_>,
    ) -> Flow {
        let kill_fx = with_state_try_read("living_death", false, |state| {
            state.is_enabled("kill_effects")
        });
        if kill_fx {
            if let Some(ent) = host.entity(event.entity) {
                if let Some(pos) = ent.position(host) {
                    features::vfx::queue_kill_effect(pos);
                }
            }
        }
        Flow::Continue
    }

    fn player_break_speed(
        &self,
        side: HostSide<'_>,
        event: &mut PlayerBreakSpeedEvent,
    ) -> Flow {
        with_state_try_read("player_break_speed", Flow::Continue, |state| {
            features::movement::on_player_break_speed(&side, event, state)
        })
    }

    fn food_level_changed(
        &self,
        host: &mut dyn ServerHost,
        event: &mut FoodLevelChangedEvent<'_>,
    ) -> Flow {
        with_state_try_read("food_level_changed", Flow::Continue, |state| {
            features::movement::on_food_level_changed(host, event, state)
        })
    }

    fn weather_change(
        &self,
        host: &mut dyn ServerHost,
        event: &mut WeatherChangeEvent<'_>,
    ) -> Flow {
        with_state_try_read("weather_change", Flow::Continue, |state| {
            features::movement::on_weather_change(host, event, state)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Mutex, OnceLock};

    fn state_test_lock() -> &'static Mutex<()> {
        static LOCK: OnceLock<Mutex<()>> = OnceLock::new();
        LOCK.get_or_init(|| Mutex::new(()))
    }

    #[test]
    fn test_reentrant_with_state_does_not_deadlock() {
        let _g = state_test_lock().lock().unwrap_or_else(|e| e.into_inner());
        let outer = with_state("outer_test", 0, |_state| {
            let nested = with_state("inner_test", 42, |_| 99);
            let nested_try = with_state_try("inner_try_test", 77, |_| 88);
            let nested_read = with_state_try_read("inner_read_test", 55, |_| 66);
            assert_eq!(nested, 42);
            assert_eq!(nested_try, 77);
            assert_eq!(nested_read, 55);
            123
        });
        assert_eq!(outer, 123);
    }

    #[test]
    fn test_catch_unwind_recovers_and_resets_thread_lock() {
        let _g = state_test_lock().lock().unwrap_or_else(|e| e.into_inner());
        let val = with_state("panic_test", -1, |_| -> i32 {
            panic!("intentional test panic");
        });
        assert_eq!(val, -1);
        let after = with_state_try_read("post_panic_test", 0, |_| 7);
        assert_eq!(after, 7);
    }
}
