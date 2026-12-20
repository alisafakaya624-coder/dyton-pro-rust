//! Live in-game hot-reload watcher for DYTON PRO+.
//!
//! Monitors `dyton_pro.json` and an optional `dyton_reload.trigger` file in the Horizon
//! config directory (~2 Hz in `client_tick_pre`). When `dyton-reload` or an external tool
//! touches the trigger or edits the config file, all module states, settings, theme,
//! HUD offsets, friends, and waypoints reload **instantly inside the running game** with
//! zero restart and zero frame hitch.

use crate::config;
use crate::state::DytonState;
use std::fs;
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};
use std::time::SystemTime;

#[derive(Default)]
struct HotReloadTracker {
    last_config_mtime: Option<SystemTime>,
    last_trigger_mtime: Option<SystemTime>,
    initialized: bool,
}

static TRACKER: OnceLock<Mutex<HotReloadTracker>> = OnceLock::new();

fn tracker() -> &'static Mutex<HotReloadTracker> {
    TRACKER.get_or_init(|| Mutex::new(HotReloadTracker::default()))
}

/// Path to the optional live reload signal file (`~/.local/share/horizon/config/dyton_reload.trigger`).
pub fn trigger_path() -> PathBuf {
    let cfg = config::default_config_path();
    cfg.parent()
        .map(|p| p.join("dyton_reload.trigger"))
        .unwrap_or_else(|| PathBuf::from("dyton_reload.trigger"))
}

fn file_mtime(path: &PathBuf) -> Option<SystemTime> {
    fs::metadata(path).ok().and_then(|m| m.modified().ok())
}

/// Polls disk for external config edits or a `dyton_reload.trigger` pulse.
/// Returns `true` if a live reload was applied to `state`.
pub fn poll_live_reload(state: &mut DytonState, now_ms: u64) -> bool {
    let cfg_path = config::default_config_path();
    let trig_path = trigger_path();
    let cur_cfg_m = file_mtime(&cfg_path);
    let cur_trig_m = file_mtime(&trig_path);

    let should_reload = {
        let Ok(mut tr) = tracker().lock() else {
            return false;
        };
        if !tr.initialized {
            tr.last_config_mtime = cur_cfg_m;
            tr.last_trigger_mtime = cur_trig_m;
            tr.initialized = true;
            return false;
        }
        let cfg_changed = cur_cfg_m.is_some() && cur_cfg_m != tr.last_config_mtime;
        let trig_changed = cur_trig_m.is_some() && cur_trig_m != tr.last_trigger_mtime;
        if cfg_changed || trig_changed {
            tr.last_config_mtime = cur_cfg_m;
            tr.last_trigger_mtime = cur_trig_m;
            true
        } else {
            false
        }
    };

    if !should_reload {
        return false;
    }

    // Avoid clobbering unsaved in-memory edits during normal auto-save
    let ok = config::load_from_disk(state);
    if ok {
        state.dirty_config = false;
        state.sync_server_flags();
        state.push_notification("Hot-Reload: Config & UI synced".to_string(), now_ms);
    }
    ok
}

/// Updates the recorded mtime right after our own `save_to_disk` so auto-save never
/// triggers a redundant reload cycle on the very next tick.
pub fn notify_self_saved() {
    let cfg_path = config::default_config_path();
    let cur_m = file_mtime(&cfg_path);
    if let Ok(mut tr) = tracker().lock() {
        tr.last_config_mtime = cur_m;
        tr.initialized = true;
    }
}
