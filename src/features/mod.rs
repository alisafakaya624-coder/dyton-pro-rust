//! Feature module namespace delegating real Horizon 26.3 `mod_api::Hooks`
//! to `combat`, `movement`, and `render`.
//!
//! ## `features::combat` (owned by @combat)
//! - `pub fn on_client_tick_pre(host: &mut dyn ClientHost, state: &mut DytonState)`
//! - `pub fn on_client_attack_target(host: &mut dyn ClientHost, event: &mut ClientAttackTargetEvent<'_>, state: &mut DytonState) -> Flow`
//! - `pub fn on_attack_entity(host: &mut dyn ServerHost, event: &mut AttackEntityEvent<'_>, state: &mut DytonState) -> Flow`
//! - `pub fn on_living_knockback(host: &mut dyn LevelRandomHost, event: &mut LivingKnockbackEvent<'_>, state: &DytonState) -> Flow`
//! - `pub fn on_explosion_knockback(host: &mut dyn ServerHost, event: &mut ExplosionKnockbackEvent<'_>, state: &DytonState)`
//! - `pub fn on_critical_hit(host: &mut dyn ServerHost, event: &mut CriticalHitEvent<'_>, state: &DytonState)`
//! - `pub fn on_player_tick_post_server(host: &mut dyn ServerHost, player: PlayerRef, state: &mut DytonState)`
//!
//! ## `features::movement` (owned by @movement)
//! - `pub fn on_movement_input(host: &dyn ClientHost, event: &mut MovementInputEvent, state: &mut DytonState)`
//! - `pub fn on_client_tick_pre(host: &mut dyn ClientHost, state: &mut DytonState)`
//! - `pub fn on_server_tick(host: &mut dyn ServerHost, event: &mut ServerTickEvent<'_>, state: &mut DytonState)`
//! - `pub fn on_living_fall(ctx: &dyn LoopContext, event: &mut LivingFallEvent<'_>, state: &DytonState) -> Flow`
//! - `pub fn on_player_break_speed(side: &HostSide<'_>, event: &mut PlayerBreakSpeedEvent, state: &DytonState) -> Flow`
//! - `pub fn on_food_level_changed(host: &mut dyn ServerHost, event: &mut FoodLevelChangedEvent<'_>, state: &DytonState) -> Flow`
//! - `pub fn on_weather_change(host: &mut dyn ServerHost, event: &mut WeatherChangeEvent<'_>, state: &DytonState) -> Flow`
//! - `pub fn on_camera_pose(host: &dyn ClientHost, event: &mut CameraPoseEvent<'_>, state: &DytonState)`
//! - `pub fn on_screen_opening(host: &dyn ClientHost, event: &mut ScreenOpeningEvent<'_>, state: &mut DytonState) -> Option<ScreenOpening>`
//! - `pub fn on_tick_target_millis(host: &dyn ClientHost, event: &mut TickTargetMillisEvent, state: &DytonState)`
//!
//! ## `features::render` (owned by @render)
//! - `pub fn on_client_tick(host: &dyn ClientHost, state: &mut DytonState)`
//! - `pub fn handle_render_level_stage(host: &dyn ClientHost, event: &mut RenderLevelStageEvent<'_>, state: &DytonState)`
//! - `pub fn handle_gui_render_post(host: &dyn ClientHost, event: &mut GuiRenderPostEvent<'_>, state: &mut DytonState)`
//! - `pub fn handle_compute_fov(host: &dyn ClientHost, event: &mut ComputeFovEvent, state: &DytonState)`
//! - `pub fn handle_compute_fog_color(host: &dyn ClientHost, event: &mut ComputeFogColorEvent<'_>, state: &DytonState)`
//! - `pub fn handle_render_fog(host: &dyn ClientHost, event: &mut RenderFogEvent<'_>, state: &DytonState)`
//! - `pub fn handle_camera_submersion(host: &dyn ClientHost, event: &mut CameraSubmersionEvent<'_>, state: &DytonState)`
//! - `pub fn handle_camera_distance(host: &dyn ClientHost, event: &mut CameraDistanceEvent<'_>, state: &DytonState)`

pub mod apex_v5;
pub mod audio_reactive;
pub mod builder;
pub mod combat;
pub mod combat_log;
pub mod discord_rpc;
pub mod knives;
pub mod movement;
pub mod path_bot;
pub mod pvp_bot;
pub mod render;
pub mod schematic;
pub mod schematic_catalog;
pub mod vfx;
pub mod vfx_models;
