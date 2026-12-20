//! True Linux `dlopen` / `dlclose` Live `.so` Hot-Swap Loader for DYTON PRO+.
//!
//! Allows loading, replacing, and completely unloading (`dlclose` + old file eviction)
//! external `libdyton_pro_gen<N>.so` client payloads **while Horizon is running** with
//! zero restart, zero state loss, and zero leftover `.so` files.
//!
//! Protocol (`<horizon_home>/hot_mods/`):
//! - External Loader GUI writes `<horizon_home>/hot_mods/command.txt`:
//!     `LOAD <nonce> <absolute_so_path>`
//!     `UNLOAD <nonce>`
//!     `BUILTIN <nonce>`
//! - Running game polls `command.txt` (~4 Hz in `client_tick_pre` and on menus),
//!   acquires an exclusive `RwLock` write guard (guaranteeing zero threads are
//!   executing inside the old `.so`), calls `dyton_hotswap_prepare_unload()` +
//!   `dyton_hotswap_destroy()` + `dlclose(old_handle)` + `fs::remove_file(old_so)`,
//!   then `dlopen(new_so, RTLD_NOW | RTLD_LOCAL)` and writes live telemetry to
//!   `<horizon_home>/hot_mods/status.json`.

use crate::config;
use mod_api::{
    AttackEntityEvent, CameraDistanceEvent, CameraPoseEvent, CameraSubmersionEvent,
    ClientAttackTargetEvent, ClientChatEvent, ClientHost, ClientTickPreEvent, CommandEvent,
    ComputeFogColorEvent, ComputeFovEvent, CriticalHitEvent, ExplosionKnockbackEvent, Flow,
    FoodLevelChangedEvent, GuiRenderPostEvent, HostSide, InputKeyEvent, LevelRandomHost,
    LivingDeathEvent, LivingFallEvent, LivingKnockbackEvent, LoopContext, MouseButtonPreEvent,
    MouseScrollingEvent, MovementInputEvent, PlayerBreakSpeedEvent, PlayerTickPostEvent,
    RenderFogEvent, RenderLevelStageEvent, ScreenCharTypedPreEvent, ScreenClosingEvent,
    ScreenKeyPressedPreEvent, ScreenMouseScrolledPreEvent, ScreenOpening, ScreenOpeningEvent,
    ScreenRenderPostEvent, ServerHost, ServerStartedEvent, ServerTickEvent, TickTargetMillisEvent,
    WeatherChangeEvent,
};
use std::ffi::{CStr, CString, c_char, c_int, c_void};

/// Object-safe mirror of `mod_api::Hooks` for zero-restart `dlopen` / `dlclose` hot-swap.
pub trait DynHooks: Send + Sync {
    fn server_started(&self, host: &mut dyn ServerHost, event: &mut ServerStartedEvent);
    fn server_tick(&self, host: &mut dyn ServerHost, event: &mut ServerTickEvent<'_>);
    fn client_tick_pre(&self, host: &mut dyn ClientHost, event: &mut ClientTickPreEvent);
    fn player_tick_post(&self, side: HostSide<'_>, event: &mut PlayerTickPostEvent);
    fn movement_input(&self, host: &dyn ClientHost, event: &mut MovementInputEvent);
    fn input_key(&self, host: &mut dyn ClientHost, event: &mut InputKeyEvent<'_>);
    fn mouse_button_pre(&self, host: &mut dyn ClientHost, event: &mut MouseButtonPreEvent) -> Flow;
    fn mouse_scrolling(&self, host: &mut dyn ClientHost, event: &mut MouseScrollingEvent) -> Flow;
    fn screen_render_post(&self, host: &dyn ClientHost, event: &mut ScreenRenderPostEvent<'_>);
    fn screen_mouse_scrolled_pre(
        &self,
        host: &dyn ClientHost,
        event: &mut ScreenMouseScrolledPreEvent<'_>,
    ) -> Flow;
    fn screen_key_pressed_pre(
        &self,
        host: &dyn ClientHost,
        event: &mut ScreenKeyPressedPreEvent<'_>,
    ) -> Flow;
    fn screen_char_typed_pre(
        &self,
        host: &dyn ClientHost,
        event: &mut ScreenCharTypedPreEvent<'_>,
    ) -> Flow;
    fn screen_opening(
        &self,
        host: &dyn ClientHost,
        event: &mut ScreenOpeningEvent<'_>,
    ) -> Option<ScreenOpening>;
    fn screen_closing(&self, host: &dyn ClientHost, event: &mut ScreenClosingEvent<'_>);
    fn gui_render_post(&self, host: &dyn ClientHost, event: &mut GuiRenderPostEvent<'_>);
    fn render_level_stage(&self, host: &dyn ClientHost, event: &mut RenderLevelStageEvent<'_>);
    fn compute_fov(&self, host: &dyn ClientHost, event: &mut ComputeFovEvent);
    fn compute_fog_color(&self, host: &dyn ClientHost, event: &mut ComputeFogColorEvent<'_>);
    fn render_fog(&self, host: &dyn ClientHost, event: &mut RenderFogEvent<'_>);
    fn camera_submersion(&self, host: &dyn ClientHost, event: &mut CameraSubmersionEvent<'_>);
    fn camera_distance(&self, host: &dyn ClientHost, event: &mut CameraDistanceEvent<'_>);
    fn camera_pose(&self, host: &dyn ClientHost, event: &mut CameraPoseEvent<'_>);
    fn tick_target_millis(&self, host: &dyn ClientHost, event: &mut TickTargetMillisEvent);
    fn client_chat(&self, host: &mut dyn ClientHost, event: &mut ClientChatEvent<'_>) -> Flow;
    fn command(&self, host: &mut dyn ClientHost, event: &mut CommandEvent<'_>) -> Flow;
    fn client_attack_target(
        &self,
        host: &mut dyn ClientHost,
        event: &mut ClientAttackTargetEvent<'_>,
    ) -> Flow;
    fn attack_entity(&self, host: &mut dyn ServerHost, event: &mut AttackEntityEvent<'_>) -> Flow;
    fn living_knockback(
        &self,
        host: &mut dyn LevelRandomHost,
        event: &mut LivingKnockbackEvent<'_>,
    ) -> Flow;
    fn explosion_knockback(
        &self,
        host: &mut dyn ServerHost,
        event: &mut ExplosionKnockbackEvent<'_>,
    );
    fn critical_hit(&self, host: &mut dyn ServerHost, event: &mut CriticalHitEvent<'_>);
    fn living_fall(&self, ctx: &dyn LoopContext, event: &mut LivingFallEvent<'_>) -> Flow;
    fn living_death(&self, host: &mut dyn ServerHost, event: &mut LivingDeathEvent<'_>) -> Flow;
    fn player_break_speed(&self, side: HostSide<'_>, event: &mut PlayerBreakSpeedEvent) -> Flow;
    fn food_level_changed(
        &self,
        host: &mut dyn ServerHost,
        event: &mut FoodLevelChangedEvent<'_>,
    ) -> Flow;
    fn weather_change(&self, host: &mut dyn ServerHost, event: &mut WeatherChangeEvent<'_>)
        -> Flow;
}
use std::fs;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{OnceLock, RwLock};
use std::time::{SystemTime, UNIX_EPOCH};

/// ABI version checked on every dynamically loaded `libdyton_pro_*.so`.
pub const DYTON_HOTSWAP_ABI_VERSION: u32 = 1;

#[cfg(target_os = "linux")]
const RTLD_NOW: c_int = 0x00002;
#[cfg(target_os = "linux")]
const RTLD_LOCAL: c_int = 0x00000;

#[cfg(target_os = "linux")]
unsafe extern "C" {
    fn dlopen(filename: *const c_char, flags: c_int) -> *mut c_void;
    fn dlsym(handle: *mut c_void, symbol: *const c_char) -> *mut c_void;
    fn dlclose(handle: *mut c_void) -> c_int;
    fn dlerror() -> *const c_char;
}

type AbiVersionFn = extern "C" fn() -> u32;
type CreateFn = extern "C" fn() -> *mut Box<dyn DynHooks>;
type PrepareUnloadFn = extern "C" fn();
type DestroyFn = extern "C" fn(*mut Box<dyn DynHooks>);

/// Live loaded external `.so` slot protected by `RwLock`.
struct LoadedCore {
    handle: *mut c_void,
    hooks_ptr: *mut Box<dyn DynHooks>,
    prepare_unload_fn: Option<PrepareUnloadFn>,
    destroy_fn: Option<DestroyFn>,
    so_path: Option<PathBuf>,
    evicted_so_path: Option<PathBuf>,
    generation: u64,
    unloaded: bool,
    last_nonce: String,
    last_event: String,
    last_error: String,
}

// SAFETY: Access is strictly synchronized by `CORE_LOCK: RwLock<LoadedCore>`.
// `Hooks` is `Send + Sync`, and `dlclose` / `destroy_fn` only run under exclusive write lock.
unsafe impl Send for LoadedCore {}
unsafe impl Sync for LoadedCore {}

impl Default for LoadedCore {
    fn default() -> Self {
        Self {
            handle: std::ptr::null_mut(),
            hooks_ptr: std::ptr::null_mut(),
            prepare_unload_fn: None,
            destroy_fn: None,
            so_path: None,
            evicted_so_path: None,
            generation: 0,
            unloaded: false,
            last_nonce: String::new(),
            last_event: "Builtin core ready (Hot-Swap standby)".to_string(),
            last_error: String::new(),
        }
    }
}

static CORE_LOCK: OnceLock<RwLock<LoadedCore>> = OnceLock::new();
static LAST_POLL_MS: AtomicU64 = AtomicU64::new(0);
static LAST_CMD_MTIME_NS: AtomicU64 = AtomicU64::new(0);

fn core_lock() -> &'static RwLock<LoadedCore> {
    CORE_LOCK.get_or_init(|| {
        let lock = RwLock::new(LoadedCore::default());
        if let Ok(guard) = lock.read() {
            write_status_file(&guard);
        }
        lock
    })
}

/// Returns `<horizon_home>/hot_mods`.
pub fn hot_mods_dir() -> PathBuf {
    let cfg = config::default_config_path();
    // `<horizon_home>/config/dyton_pro.json` -> `<horizon_home>/hot_mods`
    cfg.parent()
        .and_then(|p| p.parent())
        .map(|p| p.join("hot_mods"))
        .unwrap_or_else(|| PathBuf::from("hot_mods"))
}

pub fn command_file_path() -> PathBuf {
    hot_mods_dir().join("command.txt")
}

pub fn status_file_path() -> PathBuf {
    hot_mods_dir().join("status.json")
}

fn now_unix_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

fn mtime_nanos(path: &Path) -> u64 {
    fs::metadata(path)
        .ok()
        .and_then(|m| m.modified().ok())
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0)
}

fn json_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 8);
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => {}
            c => out.push(c),
        }
    }
    out
}

fn write_status_file(core: &LoadedCore) {
    let dir = hot_mods_dir();
    let _ = fs::create_dir_all(&dir);
    let mode = if core.unloaded {
        "unloaded"
    } else if !core.hooks_ptr.is_null() {
        "external_so"
    } else {
        "builtin"
    };
    let so_str = core
        .so_path
        .as_ref()
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or_default();
    let evicted_str = core
        .evicted_so_path
        .as_ref()
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or_default();
    let pid = std::process::id();
    let body = format!(
        "{{\n  \"pid\": {pid},\n  \"abi_version\": {abi},\n  \"mode\": \"{mode}\",\n  \"generation\": {gen},\n  \"so_path\": \"{so}\",\n  \"evicted_so_path\": \"{evicted}\",\n  \"last_nonce\": \"{nonce}\",\n  \"last_event\": \"{ev}\",\n  \"last_error\": \"{err}\",\n  \"updated_ms\": {ts}\n}}\n",
        abi = DYTON_HOTSWAP_ABI_VERSION,
        gen = core.generation,
        so = json_escape(&so_str),
        evicted = json_escape(&evicted_str),
        nonce = json_escape(&core.last_nonce),
        ev = json_escape(&core.last_event),
        err = json_escape(&core.last_error),
        ts = now_unix_ms(),
    );
    let tmp = dir.join("status.json.tmp");
    if fs::write(&tmp, body).is_ok() {
        let _ = fs::rename(&tmp, status_file_path());
    }
}

/// Initializes the hot-swap status file on startup.
pub fn init() {
    let _ = core_lock();
}

/// Runs `f` against the currently active `Hooks` implementation:
/// - If explicitly `UNLOAD`ed -> returns `default` (client completely inactive).
/// - If an external `.so` is loaded -> runs `f` against the loaded `.so`'s `Hooks`.
/// - Otherwise -> runs `f` against `builtin`.
#[inline]
pub fn with_active_hooks<R>(
    builtin: &dyn DynHooks,
    default: R,
    f: impl FnOnce(&dyn DynHooks) -> R,
) -> R {
    let guard = match core_lock().read() {
        Ok(g) => g,
        Err(poisoned) => poisoned.into_inner(),
    };
    if guard.unloaded {
        return default;
    }
    if !guard.hooks_ptr.is_null() {
        // SAFETY: `hooks_ptr` is valid while `CORE_LOCK` read guard is held;
        // `dlclose` and `destroy_fn` only run under exclusive write lock.
        let hooks_ref: &dyn DynHooks = unsafe { &**guard.hooks_ptr };
        return match catch_unwind(AssertUnwindSafe(|| f(hooks_ref))) {
            Ok(val) => val,
            Err(_) => {
                eprintln!("[DYTON HOT-SWAP] caught panic inside external .so hook (recovered safely)");
                default
            }
        };
    }
    f(builtin)
}

#[cfg(target_os = "linux")]
unsafe fn last_dlerror() -> String {
    let err = unsafe { dlerror() };
    if err.is_null() {
        "unknown dlopen error".to_string()
    } else {
        unsafe { CStr::from_ptr(err) }
            .to_string_lossy()
            .into_owned()
    }
}

/// Unloads the active external `.so` (`prepare_unload` -> `destroy` -> `dlclose`)
/// and deletes the old `.so` file from disk so it is no longer used.
fn evict_active_so(core: &mut LoadedCore) -> Option<PathBuf> {
    if let Some(prep) = core.prepare_unload_fn.take() {
        let _ = catch_unwind(AssertUnwindSafe(|| prep()));
    }
    if !core.hooks_ptr.is_null() {
        let ptr = core.hooks_ptr;
        core.hooks_ptr = std::ptr::null_mut();
        if let Some(destroy) = core.destroy_fn.take() {
            let _ = catch_unwind(AssertUnwindSafe(|| destroy(ptr)));
        }
    } else {
        core.destroy_fn = None;
    }

    #[cfg(target_os = "linux")]
    if !core.handle.is_null() {
        let handle = core.handle;
        core.handle = std::ptr::null_mut();
        let rc = unsafe { dlclose(handle) };
        if rc != 0 {
            let err = unsafe { last_dlerror() };
            eprintln!("[DYTON HOT-SWAP] dlclose warning: {err}");
        }
    }

    let old_path = core.so_path.take();
    if let Some(ref p) = old_path {
        // Only auto-delete files inside `hot_mods` so we never delete arbitrary system files.
        let hot_dir = hot_mods_dir();
        if p.starts_with(&hot_dir) && p.exists() {
            if let Err(e) = fs::remove_file(p) {
                eprintln!("[DYTON HOT-SWAP] could not remove old .so {}: {e}", p.display());
            } else {
                eprintln!("[DYTON HOT-SWAP] evicted & removed old .so: {}", p.display());
            }
        }
        core.evicted_so_path = Some(p.clone());
    }
    old_path
}

#[cfg(target_os = "linux")]
fn load_external_so(core: &mut LoadedCore, path: &Path) -> Result<(), String> {
    if !path.is_file() {
        return Err(format!("SO file not found: {}", path.display()));
    }
    let c_path = CString::new(path.to_string_lossy().as_bytes())
        .map_err(|_| "invalid NUL byte in .so path".to_string())?;

    // Clear any stale dlerror
    let _ = unsafe { dlerror() };
    let handle = unsafe { dlopen(c_path.as_ptr(), RTLD_NOW | RTLD_LOCAL) };
    if handle.is_null() {
        let err = unsafe { last_dlerror() };
        return Err(format!("dlopen failed: {err}"));
    }

    let sym_abi = c"dyton_hotswap_abi_version";
    let sym_create = c"dyton_hotswap_create";
    let sym_prep = c"dyton_hotswap_prepare_unload";
    let sym_destroy = c"dyton_hotswap_destroy";

    let raw_abi = unsafe { dlsym(handle, sym_abi.as_ptr()) };
    let raw_create = unsafe { dlsym(handle, sym_create.as_ptr()) };
    let raw_prep = unsafe { dlsym(handle, sym_prep.as_ptr()) };
    let raw_destroy = unsafe { dlsym(handle, sym_destroy.as_ptr()) };

    if raw_abi.is_null() || raw_create.is_null() || raw_destroy.is_null() {
        let err = unsafe { last_dlerror() };
        unsafe {
            let _ = dlclose(handle);
        }
        return Err(format!("missing dyton_hotswap_* symbols: {err}"));
    }

    let abi_fn: AbiVersionFn = unsafe { std::mem::transmute(raw_abi) };
    let create_fn: CreateFn = unsafe { std::mem::transmute(raw_create) };
    let destroy_fn: DestroyFn = unsafe { std::mem::transmute(raw_destroy) };
    let prep_fn: Option<PrepareUnloadFn> = if raw_prep.is_null() {
        None
    } else {
        Some(unsafe { std::mem::transmute(raw_prep) })
    };

    let abi = abi_fn();
    if abi != DYTON_HOTSWAP_ABI_VERSION {
        unsafe {
            let _ = dlclose(handle);
        }
        return Err(format!(
            "ABI mismatch: loader={DYTON_HOTSWAP_ABI_VERSION}, so={abi}"
        ));
    }

    let hooks_ptr = match catch_unwind(AssertUnwindSafe(|| create_fn())) {
        Ok(ptr) if !ptr.is_null() => ptr,
        _ => {
            unsafe {
                let _ = dlclose(handle);
            }
            return Err("dyton_hotswap_create panicked or returned null".to_string());
        }
    };

    core.handle = handle;
    core.hooks_ptr = hooks_ptr;
    core.prepare_unload_fn = prep_fn;
    core.destroy_fn = Some(destroy_fn);
    core.so_path = Some(path.to_path_buf());
    core.generation = core.generation.saturating_add(1);
    core.unloaded = false;
    Ok(())
}

#[cfg(not(target_os = "linux"))]
fn load_external_so(_core: &mut LoadedCore, _path: &Path) -> Result<(), String> {
    Err("dlopen live hot-swap is Linux-only".to_string())
}

#[derive(Debug, PartialEq, Eq)]
enum HotCommand {
    Load { nonce: String, path: PathBuf },
    Unload { nonce: String },
    Builtin { nonce: String },
}

fn parse_command(text: &str) -> Option<HotCommand> {
    let line = text.lines().find(|l| !l.trim().is_empty())?.trim();
    let mut parts = line.splitn(3, ' ');
    let op = parts.next()?.trim().to_ascii_uppercase();
    let nonce = parts.next()?.trim().to_string();
    if nonce.is_empty() {
        return None;
    }
    match op.as_str() {
        "LOAD" => {
            let path_str = parts.next()?.trim();
            if path_str.is_empty() {
                None
            } else {
                Some(HotCommand::Load {
                    nonce,
                    path: PathBuf::from(path_str),
                })
            }
        }
        "UNLOAD" => Some(HotCommand::Unload { nonce }),
        "BUILTIN" => Some(HotCommand::Builtin { nonce }),
        _ => None,
    }
}

/// Polls `<horizon_home>/hot_mods/command.txt` at most ~4 Hz.
/// MUST be called OUTSIDE any `CORE_LOCK` read guard!
pub fn poll_command(now_ms: u64) {
    let prev = LAST_POLL_MS.load(Ordering::Relaxed);
    if now_ms.saturating_sub(prev) < 250 {
        return;
    }
    LAST_POLL_MS.store(now_ms, Ordering::Relaxed);

    let cmd_path = command_file_path();
    let mtime = mtime_nanos(&cmd_path);
    if mtime == 0 || mtime == LAST_CMD_MTIME_NS.load(Ordering::Relaxed) {
        return;
    }
    let Ok(raw) = fs::read_to_string(&cmd_path) else {
        return;
    };
    let Some(cmd) = parse_command(&raw) else {
        LAST_CMD_MTIME_NS.store(mtime, Ordering::Relaxed);
        return;
    };

    let mut guard = match core_lock().write() {
        Ok(g) => g,
        Err(poisoned) => poisoned.into_inner(),
    };
    LAST_CMD_MTIME_NS.store(mtime, Ordering::Relaxed);

    match cmd {
        HotCommand::Load { nonce, path } => {
            if guard.last_nonce == nonce {
                return;
            }
            guard.last_nonce = nonce;
            guard.last_error.clear();
            // Save builtin config before first swap so new .so inherits live state
            if guard.hooks_ptr.is_null() {
                if let Ok(st) = crate::global_state().read() {
                    let _ = config::save_to_disk(&st);
                }
            }
            let evicted = evict_active_so(&mut guard);
            match load_external_so(&mut guard, &path) {
                Ok(()) => {
                    let ev_msg = if let Some(old) = evicted {
                        format!(
                            "HOT-SWAP OK: gen #{} aktif (eski çıkarıldı: {})",
                            guard.generation,
                            old.file_name().and_then(|s| s.to_str()).unwrap_or("old.so")
                        )
                    } else {
                        format!("HOT-SWAP OK: gen #{} aktif", guard.generation)
                    };
                    eprintln!("[DYTON HOT-SWAP] {ev_msg} -> {}", path.display());
                    guard.last_event = ev_msg;
                }
                Err(e) => {
                    eprintln!("[DYTON HOT-SWAP] LOAD ERROR: {e}");
                    guard.last_error = e.clone();
                    guard.last_event = format!("HOT-SWAP HATA: {e}");
                }
            }
            write_status_file(&guard);
        }
        HotCommand::Unload { nonce } => {
            if guard.last_nonce == nonce {
                return;
            }
            guard.last_nonce = nonce;
            guard.last_error.clear();
            let evicted = evict_active_so(&mut guard);
            guard.unloaded = true;
            guard.last_event = match evicted {
                Some(old) => format!(
                    "UNLOADED: {} çıkarıldı ve silindi",
                    old.file_name().and_then(|s| s.to_str()).unwrap_or("old.so")
                ),
                None => "UNLOADED: Client oyundan çıkarıldı".to_string(),
            };
            eprintln!("[DYTON HOT-SWAP] {}", guard.last_event);
            write_status_file(&guard);
        }
        HotCommand::Builtin { nonce } => {
            if guard.last_nonce == nonce {
                return;
            }
            guard.last_nonce = nonce;
            guard.last_error.clear();
            let _ = evict_active_so(&mut guard);
            guard.unloaded = false;
            guard.last_event = "BUILTIN: Yerleşik çekirdeğe dönüldü".to_string();
            eprintln!("[DYTON HOT-SWAP] {}", guard.last_event);
            write_status_file(&guard);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_hotswap_commands() {
        assert_eq!(
            parse_command("LOAD 12345 /tmp/libdyton_pro_gen1.so\n"),
            Some(HotCommand::Load {
                nonce: "12345".to_string(),
                path: PathBuf::from("/tmp/libdyton_pro_gen1.so"),
            })
        );
        assert_eq!(
            parse_command("UNLOAD 999"),
            Some(HotCommand::Unload {
                nonce: "999".to_string()
            })
        );
        assert_eq!(
            parse_command("BUILTIN 42"),
            Some(HotCommand::Builtin {
                nonce: "42".to_string()
            })
        );
        assert_eq!(parse_command("INVALID"), None);
    }
}
