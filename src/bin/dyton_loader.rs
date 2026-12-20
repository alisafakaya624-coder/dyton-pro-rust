//! DYTON PRO+ — Pure Rust Direct-Launch & Live .so Hot-Swap Loader (Linux GTK3 via dlopen)
//!
//! Strict minimalist Swiss design:
//! - Palette: Matte Black (#0B0B0C), Crisp White (#FFFFFF), Solid Orange (#F97316) ONLY.
//! - Zero gradients, zero emojis, compact precision controls, zero external crates.
//! - Bypasses `horizon-launcher` completely: launches our pinned `horizon-client` directly
//!   with AMD R5 M445 turbo environment variables.
//! - Compiles `libdyton_pro.so` with Horizon's exact `rustc 1.99.1` and hot-swaps it into
//!   the running game while automatically evicting (`dlclose` + unlink) the old `.so` file.

use std::collections::VecDeque;
use std::ffi::{CStr, CString, c_char, c_int, c_uint, c_ulong, c_void};
use std::fs;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Mutex, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

// ============================================================================
// Minimal Linux dlopen FFI for GTK3 / GObject / GLib (Zero external crates!)
// ============================================================================

const RTLD_NOW: c_int = 0x00002;
const RTLD_GLOBAL: c_int = 0x00100;

unsafe extern "C" {
    fn dlopen(filename: *const c_char, flags: c_int) -> *mut c_void;
    fn dlsym(handle: *mut c_void, symbol: *const c_char) -> *mut c_void;
}

type GCallback = extern "C" fn(*mut c_void, *mut c_void);
type GSourceFunc = extern "C" fn(*mut c_void) -> c_int;

#[allow(non_snake_case)]
struct GtkApi {
    gtk_init: extern "C" fn(*mut c_int, *mut *mut *mut c_char),
    gtk_main: extern "C" fn(),
    gtk_main_quit: extern "C" fn(),
    gtk_window_new: extern "C" fn(c_int) -> *mut c_void,
    gtk_window_set_title: extern "C" fn(*mut c_void, *const c_char),
    gtk_window_set_default_size: extern "C" fn(*mut c_void, c_int, c_int),
    gtk_window_set_resizable: extern "C" fn(*mut c_void, c_int),
    gtk_container_add: extern "C" fn(*mut c_void, *mut c_void),
    gtk_container_set_border_width: extern "C" fn(*mut c_void, c_uint),
    gtk_box_new: extern "C" fn(c_int, c_int) -> *mut c_void,
    gtk_box_pack_start: extern "C" fn(*mut c_void, *mut c_void, c_int, c_int, c_uint),
    gtk_box_pack_end: extern "C" fn(*mut c_void, *mut c_void, c_int, c_int, c_uint),
    gtk_label_new: extern "C" fn(*const c_char) -> *mut c_void,
    gtk_label_set_text: extern "C" fn(*mut c_void, *const c_char),
    gtk_label_set_xalign: extern "C" fn(*mut c_void, f32),
    gtk_button_new_with_label: extern "C" fn(*const c_char) -> *mut c_void,
    gtk_combo_box_text_new: extern "C" fn() -> *mut c_void,
    gtk_combo_box_text_append_text: extern "C" fn(*mut c_void, *const c_char),
    gtk_combo_box_set_active: extern "C" fn(*mut c_void, c_int),
    gtk_combo_box_get_active: extern "C" fn(*mut c_void) -> c_int,
    gtk_progress_bar_new: extern "C" fn() -> *mut c_void,
    gtk_progress_bar_set_fraction: extern "C" fn(*mut c_void, f64),
    gtk_scrolled_window_new: extern "C" fn(*mut c_void, *mut c_void) -> *mut c_void,
    gtk_scrolled_window_set_policy: extern "C" fn(*mut c_void, c_int, c_int),
    gtk_text_view_new: extern "C" fn() -> *mut c_void,
    gtk_text_view_set_editable: extern "C" fn(*mut c_void, c_int),
    gtk_text_view_set_cursor_visible: extern "C" fn(*mut c_void, c_int),
    gtk_text_view_set_wrap_mode: extern "C" fn(*mut c_void, c_int),
    gtk_text_view_get_buffer: extern "C" fn(*mut c_void) -> *mut c_void,
    gtk_text_buffer_set_text: extern "C" fn(*mut c_void, *const c_char, c_int),
    gtk_separator_new: extern "C" fn(c_int) -> *mut c_void,
    gtk_widget_show_all: extern "C" fn(*mut c_void),
    gtk_widget_set_sensitive: extern "C" fn(*mut c_void, c_int),
    gtk_widget_set_name: extern "C" fn(*mut c_void, *const c_char),
    gtk_widget_set_size_request: extern "C" fn(*mut c_void, c_int, c_int),
    gtk_widget_get_style_context: extern "C" fn(*mut c_void) -> *mut c_void,
    gtk_style_context_add_class: extern "C" fn(*mut c_void, *const c_char),
    gtk_css_provider_new: extern "C" fn() -> *mut c_void,
    gtk_css_provider_load_from_data: extern "C" fn(*mut c_void, *const c_char, isize, *mut *mut c_void) -> c_int,
    gtk_style_context_add_provider_for_screen: extern "C" fn(*mut c_void, *mut c_void, c_uint),
    gdk_screen_get_default: extern "C" fn() -> *mut c_void,
    g_signal_connect_data: extern "C" fn(*mut c_void, *const c_char, GCallback, *mut c_void, *mut c_void, c_int) -> c_ulong,
    g_timeout_add: extern "C" fn(c_uint, GSourceFunc, *mut c_void) -> c_uint,
}

unsafe impl Send for GtkApi {}
unsafe impl Sync for GtkApi {}

static GTK: OnceLock<GtkApi> = OnceLock::new();

unsafe fn load_sym<T>(handle: *mut c_void, name: &CStr) -> T {
    let ptr = unsafe { dlsym(handle, name.as_ptr()) };
    if ptr.is_null() {
        panic!("Missing GTK3 symbol: {}", name.to_string_lossy());
    }
    unsafe { std::mem::transmute_copy(&ptr) }
}

fn gtk() -> &'static GtkApi {
    GTK.get_or_init(|| unsafe {
        let h_glib = dlopen(c"libglib-2.0.so.0".as_ptr(), RTLD_NOW | RTLD_GLOBAL);
        let h_gobj = dlopen(c"libgobject-2.0.so.0".as_ptr(), RTLD_NOW | RTLD_GLOBAL);
        let h_gdk = dlopen(c"libgdk-3.so.0".as_ptr(), RTLD_NOW | RTLD_GLOBAL);
        let h_gtk = dlopen(c"libgtk-3.so.0".as_ptr(), RTLD_NOW | RTLD_GLOBAL);
        if h_gtk.is_null() || h_gdk.is_null() || h_gobj.is_null() || h_glib.is_null() {
            eprintln!("GTK3 kutuphanesi bulunamadi (libgtk-3.so.0).");
            std::process::exit(1);
        }
        GtkApi {
            gtk_init: load_sym(h_gtk, c"gtk_init"),
            gtk_main: load_sym(h_gtk, c"gtk_main"),
            gtk_main_quit: load_sym(h_gtk, c"gtk_main_quit"),
            gtk_window_new: load_sym(h_gtk, c"gtk_window_new"),
            gtk_window_set_title: load_sym(h_gtk, c"gtk_window_set_title"),
            gtk_window_set_default_size: load_sym(h_gtk, c"gtk_window_set_default_size"),
            gtk_window_set_resizable: load_sym(h_gtk, c"gtk_window_set_resizable"),
            gtk_container_add: load_sym(h_gtk, c"gtk_container_add"),
            gtk_container_set_border_width: load_sym(h_gtk, c"gtk_container_set_border_width"),
            gtk_box_new: load_sym(h_gtk, c"gtk_box_new"),
            gtk_box_pack_start: load_sym(h_gtk, c"gtk_box_pack_start"),
            gtk_box_pack_end: load_sym(h_gtk, c"gtk_box_pack_end"),
            gtk_label_new: load_sym(h_gtk, c"gtk_label_new"),
            gtk_label_set_text: load_sym(h_gtk, c"gtk_label_set_text"),
            gtk_label_set_xalign: load_sym(h_gtk, c"gtk_label_set_xalign"),
            gtk_button_new_with_label: load_sym(h_gtk, c"gtk_button_new_with_label"),
            gtk_combo_box_text_new: load_sym(h_gtk, c"gtk_combo_box_text_new"),
            gtk_combo_box_text_append_text: load_sym(h_gtk, c"gtk_combo_box_text_append_text"),
            gtk_combo_box_set_active: load_sym(h_gtk, c"gtk_combo_box_set_active"),
            gtk_combo_box_get_active: load_sym(h_gtk, c"gtk_combo_box_get_active"),
            gtk_progress_bar_new: load_sym(h_gtk, c"gtk_progress_bar_new"),
            gtk_progress_bar_set_fraction: load_sym(h_gtk, c"gtk_progress_bar_set_fraction"),
            gtk_scrolled_window_new: load_sym(h_gtk, c"gtk_scrolled_window_new"),
            gtk_scrolled_window_set_policy: load_sym(h_gtk, c"gtk_scrolled_window_set_policy"),
            gtk_text_view_new: load_sym(h_gtk, c"gtk_text_view_new"),
            gtk_text_view_set_editable: load_sym(h_gtk, c"gtk_text_view_set_editable"),
            gtk_text_view_set_cursor_visible: load_sym(h_gtk, c"gtk_text_view_set_cursor_visible"),
            gtk_text_view_set_wrap_mode: load_sym(h_gtk, c"gtk_text_view_set_wrap_mode"),
            gtk_text_view_get_buffer: load_sym(h_gtk, c"gtk_text_view_get_buffer"),
            gtk_text_buffer_set_text: load_sym(h_gtk, c"gtk_text_buffer_set_text"),
            gtk_separator_new: load_sym(h_gtk, c"gtk_separator_new"),
            gtk_widget_show_all: load_sym(h_gtk, c"gtk_widget_show_all"),
            gtk_widget_set_sensitive: load_sym(h_gtk, c"gtk_widget_set_sensitive"),
            gtk_widget_set_name: load_sym(h_gtk, c"gtk_widget_set_name"),
            gtk_widget_set_size_request: load_sym(h_gtk, c"gtk_widget_set_size_request"),
            gtk_widget_get_style_context: load_sym(h_gtk, c"gtk_widget_get_style_context"),
            gtk_style_context_add_class: load_sym(h_gtk, c"gtk_style_context_add_class"),
            gtk_css_provider_new: load_sym(h_gtk, c"gtk_css_provider_new"),
            gtk_css_provider_load_from_data: load_sym(h_gtk, c"gtk_css_provider_load_from_data"),
            gtk_style_context_add_provider_for_screen: load_sym(h_gtk, c"gtk_style_context_add_provider_for_screen"),
            gdk_screen_get_default: load_sym(h_gdk, c"gdk_screen_get_default"),
            g_signal_connect_data: load_sym(h_gobj, c"g_signal_connect_data"),
            g_timeout_add: load_sym(h_glib, c"g_timeout_add"),
        }
    })
}

// ============================================================================
// Strict Flat Black / White / Orange CSS (Zero Gradients, Zero Emojis)
// ============================================================================

const LOADER_CSS: &str = r#"
window, .background {
    background-color: #0B0B0C;
    color: #FFFFFF;
    font-family: "Adwaita Sans", "Inter", "DejaVu Sans", sans-serif;
    font-size: 12px;
}

#header_title {
    color: #FFFFFF;
    font-size: 14px;
    font-weight: 700;
    letter-spacing: 1.2px;
}

#header_sub {
    color: #7A7A82;
    font-size: 10px;
    letter-spacing: 0.4px;
}

#dot_live {
    color: #F97316;
    font-size: 13px;
    font-weight: 700;
}

#dot_idle {
    color: #4A4A52;
    font-size: 13px;
    font-weight: 700;
}

#stat_box {
    background-color: #111113;
    border: 1px solid #222226;
    border-radius: 4px;
    padding: 8px 10px;
}

#stat_key {
    color: #7A7A82;
    font-size: 9px;
    font-weight: 700;
    letter-spacing: 0.9px;
}

#stat_val {
    color: #FFFFFF;
    font-size: 12px;
    font-weight: 600;
}

#stat_val_accent {
    color: #F97316;
    font-size: 12px;
    font-weight: 700;
}

separator {
    background-color: #1E1E22;
    min-height: 1px;
}

button {
    background-image: none;
    background-color: #141417;
    color: #FFFFFF;
    border: 1px solid #2A2A30;
    border-radius: 4px;
    padding: 4px 12px;
    min-height: 26px;
    font-size: 11px;
    font-weight: 600;
    box-shadow: none;
    text-shadow: none;
}

button:hover {
    background-color: #1C1C21;
    border-color: #FFFFFF;
}

button:disabled {
    background-color: #101012;
    color: #52525A;
    border-color: #1D1D22;
}

button.primary_orange {
    background-image: none;
    background-color: #F97316;
    color: #0B0B0C;
    border: 1px solid #F97316;
    font-weight: 700;
}

button.primary_orange:hover {
    background-color: #FFFFFF;
    color: #0B0B0C;
    border-color: #FFFFFF;
}

button.primary_orange:disabled {
    background-color: #2A1B12;
    color: #7A543C;
    border-color: #2A1B12;
}

combobox button.combo {
    background-image: none;
    background-color: #121215;
    color: #FFFFFF;
    border: 1px solid #26262C;
    border-radius: 4px;
    padding: 3px 10px;
    min-height: 24px;
    font-size: 11px;
}

progressbar trough {
    background-color: #151518;
    border: 1px solid #222226;
    border-radius: 2px;
    min-height: 4px;
}

progressbar progress {
    background-image: none;
    background-color: #F97316;
    border-radius: 2px;
    min-height: 4px;
}

textview, textview text {
    background-color: #080809;
    color: #D4D4D8;
    font-family: "DejaVu Sans Mono", monospace;
    font-size: 10px;
}

scrolledwindow {
    border: 1px solid #1E1E22;
    border-radius: 4px;
    background-color: #080809;
}

#footer_lbl {
    color: #7A7A82;
    font-size: 10px;
}
"#;

// ============================================================================
// Shared Application State & Direct Horizon Client Discovery
// ============================================================================

struct UiHandles {
    dot_lbl: *mut c_void,
    val_game: *mut c_void,
    val_ver: *mut c_void,
    val_mode: *mut c_void,
    val_gen: *mut c_void,
    val_so: *mut c_void,
    combo_inst: *mut c_void,
    btn_swap: *mut c_void,
    btn_unload: *mut c_void,
    btn_builtin: *mut c_void,
    progress: *mut c_void,
    log_buf: *mut c_void,
    footer: *mut c_void,
}

unsafe impl Send for UiHandles {}
unsafe impl Sync for UiHandles {}

struct SharedState {
    busy: bool,
    progress: f64,
    logs: VecDeque<String>,
    logs_dirty: bool,
    footer_override: Option<String>,
    ui: Option<UiHandles>,
}

impl Default for SharedState {
    fn default() -> Self {
        Self {
            busy: false,
            progress: 0.0,
            logs: VecDeque::with_capacity(200),
            logs_dirty: false,
            footer_override: None,
            ui: None,
        }
    }
}

static STATE: OnceLock<Mutex<SharedState>> = OnceLock::new();

fn app_state() -> &'static Mutex<SharedState> {
    STATE.get_or_init(|| Mutex::new(SharedState::default()))
}

fn push_log(tag: &str, msg: impl AsRef<str>) {
    let ts = now_hms();
    let line = format!("[{ts}] [{tag}] {}", msg.as_ref());
    if let Ok(mut st) = app_state().lock() {
        if st.logs.len() >= 180 {
            st.logs.pop_front();
        }
        st.logs.push_back(line);
        st.logs_dirty = true;
    }
}

fn set_progress(p: f64) {
    if let Ok(mut st) = app_state().lock() {
        st.progress = p.clamp(0.0, 1.0);
    }
}

fn set_busy(busy: bool, footer: Option<String>) {
    if let Ok(mut st) = app_state().lock() {
        st.busy = busy;
        if let Some(f) = footer {
            st.footer_override = Some(f);
        }
    }
}

fn now_unix_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

fn now_hms() -> String {
    let secs = (now_unix_ms() / 1000) % 86400;
    let h = (secs / 3600 + 3) % 24;
    let m = (secs % 3600) / 60;
    let s = secs % 60;
    format!("{h:02}:{m:02}:{s:02}")
}

fn home_dir() -> PathBuf {
    std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/home/alisafakaya"))
}

fn repo_dir() -> PathBuf {
    if let Ok(exe) = std::env::current_exe() {
        // target/release/dyton-loader -> repo root
        if let Some(root) = exe.parent().and_then(|p| p.parent()).and_then(|p| p.parent()) {
            if root.join("Cargo.toml").is_file() {
                return root.to_path_buf();
            }
        }
    }
    home_dir().join("dyton-pro-rust")
}

fn horizon_home() -> PathBuf {
    std::env::var_os("HORIZON_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| home_dir().join(".local/share/horizon"))
}

fn horizon_launcher_dir() -> PathBuf {
    home_dir().join(".local/share/horizon-launcher")
}

fn selected_instance_dirs() -> Vec<PathBuf> {
    let idx = app_state()
        .lock()
        .ok()
        .and_then(|s| s.ui.as_ref().map(|u| (gtk().gtk_combo_box_get_active)(u.combo_inst)))
        .unwrap_or(0);
    let base = horizon_home();
    let hm = base.join("instances/horizon-m");
    match idx {
        1 => vec![base],
        2 => vec![hm],
        _ => vec![base, hm],
    }
}

fn primary_launch_instance() -> PathBuf {
    let idx = app_state()
        .lock()
        .ok()
        .and_then(|s| s.ui.as_ref().map(|u| (gtk().gtk_combo_box_get_active)(u.combo_inst)))
        .unwrap_or(0);
    let base = horizon_home();
    if idx == 2 {
        base.join("instances/horizon-m")
    } else {
        base
    }
}

/// Extracts a simple JSON string value by key without external crates.
fn extract_json_str(raw: &str, key: &str) -> Option<String> {
    let needle = format!("\"{key}\"");
    let pos = raw.find(&needle)?;
    let rest = &raw[pos + needle.len()..];
    let colon = rest.find(':')?;
    let after = rest[colon + 1..].trim_start();
    if !after.starts_with('"') {
        return None;
    }
    let inner = &after[1..];
    let mut out = String::new();
    let mut esc = false;
    for ch in inner.chars() {
        if esc {
            out.push(ch);
            esc = false;
        } else if ch == '\\' {
            esc = true;
        } else if ch == '"' {
            return Some(out);
        } else {
            out.push(ch);
        }
    }
    None
}

fn extract_json_u64(raw: &str, key: &str) -> Option<u64> {
    let needle = format!("\"{key}\"");
    let pos = raw.find(&needle)?;
    let rest = &raw[pos + needle.len()..];
    let colon = rest.find(':')?;
    let after = rest[colon + 1..].trim_start();
    let digits: String = after.chars().take_while(|c| c.is_ascii_digit()).collect();
    digits.parse().ok()
}

/// Finds our pinned `native-*` client version directly from settings.json (or newest native-* dir).
fn resolve_dyton_version() -> Option<(String, PathBuf)> {
    let versions_dir = horizon_launcher_dir().join("versions");
    let settings_path = horizon_launcher_dir().join("settings.json");
    if let Ok(raw) = fs::read_to_string(&settings_path) {
        if let Some(ver) = extract_json_str(&raw, "selectedVersion") {
            let dir = versions_dir.join(&ver);
            if dir.join("horizon-client").is_file() {
                return Some((ver, dir));
            }
        }
    }
    // Fallback: pick newest native-* directory containing horizon-client
    let mut best: Option<(std::time::SystemTime, String, PathBuf)> = None;
    if let Ok(rd) = fs::read_dir(&versions_dir) {
        for ent in rd.flatten() {
            let p = ent.path();
            let name = ent.file_name().to_string_lossy().into_owned();
            if name.starts_with("native-") && p.join("horizon-client").is_file() {
                if let Ok(m) = p.join("horizon-client").metadata().and_then(|m| m.modified()) {
                    if best.as_ref().map(|b| m > b.0).unwrap_or(true) {
                        best = Some((m, name, p));
                    }
                }
            }
        }
    }
    best.map(|(_, n, p)| (n, p))
}

fn command_exists(bin: &str) -> bool {
    Command::new("which")
        .arg(bin)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

/// Locates the prepared `horizon-resources.json` directory automatically.
fn resolve_resources_dir(ver_dir: &Path) -> Option<PathBuf> {
    let local_res = ver_dir.join(".local/horizon-client/26.3");
    if local_res.join("horizon-resources.json").is_file() {
        return Some(local_res);
    }
    let versions_dir = horizon_launcher_dir().join("versions");
    if let Ok(rd) = fs::read_dir(&versions_dir) {
        for ent in rd.flatten() {
            let candidate = ent.path().join(".local/horizon-client/26.3");
            if candidate.join("horizon-resources.json").is_file() {
                return Some(candidate);
            }
        }
    }
    None
}

fn primary_instance_id() -> &'static str {
    let idx = app_state()
        .lock()
        .ok()
        .and_then(|s| s.ui.as_ref().map(|u| (gtk().gtk_combo_box_get_active)(u.combo_inst)))
        .unwrap_or(0);
    if idx == 2 {
        "horizon-m"
    } else {
        "horizon"
    }
}

/// Launches our pinned DYTON client directly (headless CLI — zero Horizon Launcher GUI window!),
/// with automatic fallback to raw `horizon-client --resources ...`, streaming live boot logs.
fn launch_client_direct() {
    let Some((ver, ver_dir)) = resolve_dyton_version() else {
        push_log("ERR", "Pinned native-* surumu bulunamadi.");
        return;
    };
    let inst_id = primary_instance_id();
    let game_dir = primary_launch_instance();
    let home = horizon_home();
    let launcher_cli = home_dir().join("İndirilenler/horizon-launcher");
    let use_headless_cli = launcher_cli.is_file();

    let mut cmd = if command_exists("gamemoderun") {
        let mut c = Command::new("gamemoderun");
        if use_headless_cli {
            c.arg(&launcher_cli);
        } else {
            c.arg(ver_dir.join("horizon-client"));
        }
        c
    } else if use_headless_cli {
        Command::new(&launcher_cli)
    } else {
        Command::new(ver_dir.join("horizon-client"))
    };

    if use_headless_cli {
        // Headless CLI launch: NO Horizon Launcher GUI opens; signs in account + passes --resources automatically!
        cmd.args([
            "play",
            "--instance",
            inst_id,
            "--version",
            &ver,
            "--arg",
            "--control",
        ]);
    } else {
        let Some(res_dir) = resolve_resources_dir(&ver_dir) else {
            push_log("ERR", "horizon-resources.json bulunamadi.");
            return;
        };
        cmd.current_dir(&ver_dir)
            .arg("--resources")
            .arg(&res_dir)
            .arg("--game-dir")
            .arg(&game_dir)
            .arg("--home")
            .arg(&home)
            .arg("--control");
    }

    // AMD Radeon R5 M445 + Dual-Core A9-9425 Turbo Environment
    cmd.env("DRI_PRIME", "1")
        .env("AMD_VULKAN_ICD", "RADV")
        .env("RADV_PERFTEST", "gpl")
        .env("MESA_SHADER_CACHE_DISABLE", "false")
        .env("MESA_SHADER_CACHE_MAX_SIZE", "2G")
        .env("vblank_mode", "0")
        .env("RAYON_NUM_THREADS", "2")
        .env("OMP_NUM_THREADS", "2")
        .env("HORIZON_HOME", &home)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    match cmd.spawn() {
        Ok(mut child) => {
            let pid = child.id();
            set_busy(false, Some(format!("Oyun baslatiliyor ({ver}, ~15 sn)...")));
            push_log(
                "LAUNCH",
                format!("Baslatildi: {ver} | instance={inst_id} | PID {pid} (kaynaklar yukleniyor...)"),
            );
            if let Some(stdout) = child.stdout.take() {
                std::thread::spawn(move || {
                    let reader = BufReader::new(stdout);
                    for line in reader.lines().map_while(Result::ok) {
                        let t = line.trim();
                        if !t.is_empty() {
                            push_log("CLIENT", t);
                        }
                    }
                });
            }
            if let Some(stderr) = child.stderr.take() {
                std::thread::spawn(move || {
                    let reader = BufReader::new(stderr);
                    for line in reader.lines().map_while(Result::ok) {
                        let t = line.trim();
                        if !t.is_empty() && !t.contains("ALSA") && !t.contains("JackShm") && !t.contains("jack server") {
                            push_log("CLIENT", t);
                        }
                    }
                });
            }
        }
        Err(e) => {
            push_log("ERR", format!("Oyun baslatilamadi: {e}"));
        }
    }
}

/// Finds Horizon's prebuilt API directory (`native/prebuilt/*-x86_64-unknown-linux-gnu`)
/// so hot-swapped `.so` payloads link against the EXACT same `libmod_api.so` & `libstd.so`.
fn resolve_prebuilt_api_dir() -> Option<PathBuf> {
    let prebuilt_root = horizon_launcher_dir().join("native/prebuilt");
    if let Ok(rd) = fs::read_dir(&prebuilt_root) {
        for ent in rd.flatten() {
            let p = ent.path();
            if p.join("runtime/deps/libmod_api.so").is_file() {
                return Some(p);
            }
        }
    }
    None
}

/// Compiles an ABI-exact `libdyton_pro.so` against Horizon's own `libmod_api.so` + `libstd.so`
/// using Horizon's `rustc 1.99.1` (`--crate-type dylib -C prefer-dynamic`) and hot-swaps it live.
fn run_build_and_hotswap(instances: Vec<PathBuf>) {
    set_busy(true, Some("ABI-exact .so derleniyor (rustc 1.99.1)...".to_string()));
    set_progress(0.10);
    push_log("BUILD", "Horizon libmod_api.so + libstd.so ile ABI-uyumlu .so derleniyor...");

    std::thread::spawn(move || {
        let repo = repo_dir();
        let rustc_bin = horizon_launcher_dir()
            .join("rust/1.99.1-x86_64-unknown-linux-gnu/bin/rustc");
        if !rustc_bin.is_file() {
            push_log("ERR", "Horizon rustc 1.99.1 bulunamadi.");
            set_busy(false, Some("rustc 1.99.1 bulunamadi.".to_string()));
            return;
        }
        let Some(prebuilt) = resolve_prebuilt_api_dir() else {
            push_log("ERR", "Horizon native/prebuilt API klasoru bulunamadi.");
            set_busy(false, Some("Prebuilt API bulunamadi.".to_string()));
            return;
        };
        let Some((_, ver_dir)) = resolve_dyton_version() else {
            push_log("ERR", "Pinned native-* surumu bulunamadi.");
            set_busy(false, Some("Surum bulunamadi.".to_string()));
            return;
        };

        let out_dir = repo.join("target_hotswap");
        let _ = fs::create_dir_all(&out_dir);
        let rpath_arg = format!("link-arg=-Wl,-rpath,{}", ver_dir.display());
        let mod_api_so = prebuilt.join("runtime/deps/libmod_api.so");
        let mod_vocab_so = prebuilt.join("runtime/deps/libmod_vocab.so");

        set_progress(0.25);
        let mut cmd = Command::new(&rustc_bin);
        cmd.current_dir(&repo)
            .args([
                "--edition",
                "2024",
                "-C",
                "prefer-dynamic",
                "-C",
                "opt-level=2",
                "-C",
                &rpath_arg,
                "--crate-type",
                "dylib",
                "--crate-name",
                "dyton_pro",
                "-C",
                "metadata=dyton_pro",
            ])
            .arg("-L")
            .arg(format!("dependency={}", prebuilt.join("api/deps").display()))
            .arg("-L")
            .arg(format!("dependency={}", prebuilt.join("api/host").display()))
            .arg("-L")
            .arg(format!("dependency={}", prebuilt.join("runtime/deps").display()))
            .arg("--extern")
            .arg(format!("mod_api={}", mod_api_so.display()))
            .arg("--extern")
            .arg(format!("mod_vocab={}", mod_vocab_so.display()))
            .arg("--out-dir")
            .arg(&out_dir)
            .arg(repo.join("src/lib.rs"))
            .env_remove("RUSTFLAGS")
            .env_remove("CARGO_ENCODED_RUSTFLAGS")
            .env_remove("RUSTUP_TOOLCHAIN")
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());

        let mut child = match cmd.spawn() {
            Ok(c) => c,
            Err(e) => {
                push_log("ERR", format!("rustc baslatilamadi: {e}"));
                set_busy(false, Some("rustc hatasi.".to_string()));
                return;
            }
        };

        if let Some(stderr) = child.stderr.take() {
            let reader = BufReader::new(stderr);
            for line in reader.lines().map_while(Result::ok) {
                let trimmed = line.trim();
                if !trimmed.is_empty() && (trimmed.contains("error") || trimmed.contains("warning")) {
                    push_log("BUILD", trimmed);
                }
            }
        }

        let status = child.wait();
        if !status.map(|s| s.success()).unwrap_or(false) {
            push_log("ERR", "ABI-exact .so derlemesi basarisiz.");
            set_progress(0.0);
            set_busy(false, Some("Derleme hatasi.".to_string()));
            return;
        }

        let so_src = out_dir.join("libdyton_pro.so");
        if !so_src.is_file() {
            push_log("ERR", format!("libdyton_pro.so bulunamadi: {}", so_src.display()));
            set_busy(false, Some("SO bulunamadi.".to_string()));
            return;
        }

        let ts = now_unix_ms();
        let nonce = format!("{ts}");
        set_progress(0.88);

        for inst in &instances {
            if !inst.exists() {
                continue;
            }
            let hot_dir = inst.join("hot_mods");
            let _ = fs::create_dir_all(&hot_dir);
            let dest_so = hot_dir.join(format!("libdyton_pro_{ts}.so"));
            if let Err(e) = fs::copy(&so_src, &dest_so) {
                push_log("ERR", format!("Kopyalama hatasi: {e}"));
                continue;
            }
            let tmp = hot_dir.join("command.txt.tmp");
            let cmd_txt = format!("LOAD {nonce} {}\n", dest_so.display());
            if fs::write(&tmp, cmd_txt).is_ok() {
                let _ = fs::rename(&tmp, hot_dir.join("command.txt"));
                push_log(
                    "SWAP",
                    format!(
                        "ABI-exact sinyal gonderildi -> {}",
                        dest_so.file_name().and_then(|s| s.to_str()).unwrap_or("so")
                    ),
                );
            }
        }

        // Wait up to 3.5s for live confirmation from running game
        let start = now_unix_ms();
        let mut confirmed = false;
        while now_unix_ms().saturating_sub(start) < 3500 {
            for inst in &instances {
                let st_path = inst.join("hot_mods/status.json");
                if let Ok(raw) = fs::read_to_string(&st_path) {
                    if extract_json_str(&raw, "last_nonce").as_deref() == Some(nonce.as_str()) {
                        if let Some(err) = extract_json_str(&raw, "last_error") {
                            if !err.is_empty() {
                                push_log("ERR", format!("Oyun hatasi: {err}"));
                                set_progress(0.0);
                                set_busy(false, Some(err));
                                return;
                            }
                        }
                        let ev = extract_json_str(&raw, "last_event")
                            .unwrap_or_else(|| "HOT-SWAP OK".to_string());
                        push_log("OK", format!("CANLI ONAY: {ev}"));
                        confirmed = true;
                        break;
                    }
                }
            }
            if confirmed {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(120));
        }

        set_progress(1.0);
        if confirmed {
            set_busy(false, Some("Hot-Swap tamamlandi (eski .so cikarildi ve silindi).".to_string()));
        } else {
            set_busy(false, Some("ABI-exact .so hazirlandi. Oyun aciksa aninda yuklenecek.".to_string()));
        }
    });
}

fn send_hot_command(op: &str, tag: &str, msg: &str) {
    let nonce = format!("{}_{}", now_unix_ms(), op.to_ascii_lowercase());
    for inst in selected_instance_dirs() {
        if !inst.exists() {
            continue;
        }
        let hot_dir = inst.join("hot_mods");
        let _ = fs::create_dir_all(&hot_dir);
        let tmp = hot_dir.join("command.txt.tmp");
        if fs::write(&tmp, format!("{op} {nonce}\n")).is_ok() {
            let _ = fs::rename(&tmp, hot_dir.join("command.txt"));
        }
    }
    push_log(tag, msg);
}

fn trigger_config_reload() {
    let ts = now_unix_ms().to_string();
    for inst in selected_instance_dirs() {
        if !inst.exists() {
            continue;
        }
        let cfg_dir = inst.join("config");
        let _ = fs::create_dir_all(&cfg_dir);
        let _ = fs::write(cfg_dir.join("dyton_reload.trigger"), &ts);
    }
    push_log("OK", "Config / HUD canli reload tetiklendi.");
}

// ============================================================================
// GTK Callbacks & Live 450ms Poll Loop
// ============================================================================

fn set_label(lbl: *mut c_void, text: &str) {
    if let Ok(c) = CString::new(text) {
        (gtk().gtk_label_set_text)(lbl, c.as_ptr());
    }
}

extern "C" fn on_destroy(_w: *mut c_void, _d: *mut c_void) {
    (gtk().gtk_main_quit)();
}

extern "C" fn on_click_launch(_w: *mut c_void, _d: *mut c_void) {
    launch_client_direct();
}

extern "C" fn on_click_swap(_w: *mut c_void, _d: *mut c_void) {
    let instances = selected_instance_dirs();
    run_build_and_hotswap(instances);
}

extern "C" fn on_click_unload(_w: *mut c_void, _d: *mut c_void) {
    send_hot_command("UNLOAD", "EVICT", "UNLOAD gonderildi - aktif .so cikarilip silinecek.");
}

extern "C" fn on_click_builtin(_w: *mut c_void, _d: *mut c_void) {
    send_hot_command("BUILTIN", "SWAP", "BUILTIN gonderildi - yerlesik cekirdege donuluyor.");
}

extern "C" fn on_click_cfg(_w: *mut c_void, _d: *mut c_void) {
    trigger_config_reload();
}

extern "C" fn on_poll_tick(_data: *mut c_void) -> c_int {
    let g = gtk();
    let instances = selected_instance_dirs();

    // Find newest status.json
    let mut best_raw: Option<String> = None;
    let mut best_ts: u64 = 0;
    for inst in &instances {
        let p = inst.join("hot_mods/status.json");
        if let Ok(raw) = fs::read_to_string(&p) {
            let ts = extract_json_u64(&raw, "updated_ms").unwrap_or(0);
            if ts >= best_ts {
                best_ts = ts;
                best_raw = Some(raw);
            }
        }
    }

    let pid = best_raw.as_deref().and_then(|r| extract_json_u64(r, "pid")).unwrap_or(0);
    let pid_alive = pid > 0 && Path::new(&format!("/proc/{pid}")).exists();
    let sock_live = std::env::var("XDG_RUNTIME_DIR")
        .map(|d| PathBuf::from(d).join("horizon-control.sock").exists())
        .unwrap_or(false);

    let ver_str = resolve_dyton_version()
        .map(|(v, _)| v)
        .unwrap_or_else(|| "YOK".to_string());

    if let Ok(mut st) = app_state().lock() {
        let busy = st.busy;
        let prog = st.progress;
        let logs_text = if st.logs_dirty {
            st.logs_dirty = false;
            Some(st.logs.iter().cloned().collect::<Vec<_>>().join("\n"))
        } else {
            None
        };
        let footer_override = st.footer_override.clone();

        if let Some(ref ui) = st.ui {
            (g.gtk_widget_set_sensitive)(ui.btn_swap, if busy { 0 } else { 1 });
            (g.gtk_widget_set_sensitive)(ui.btn_unload, if busy { 0 } else { 1 });
            (g.gtk_widget_set_sensitive)(ui.btn_builtin, if busy { 0 } else { 1 });
            (g.gtk_progress_bar_set_fraction)(ui.progress, prog);

            if pid_alive || sock_live {
                (g.gtk_widget_set_name)(ui.dot_lbl, c"dot_live".as_ptr());
                let txt = if pid_alive {
                    format!("ACIK (PID {pid})")
                } else {
                    "ACIK (SOCKET)".to_string()
                };
                set_label(ui.val_game, &txt);
                (g.gtk_widget_set_name)(ui.val_game, c"stat_val_accent".as_ptr());
            } else {
                (g.gtk_widget_set_name)(ui.dot_lbl, c"dot_idle".as_ptr());
                set_label(ui.val_game, "KAPALI");
                (g.gtk_widget_set_name)(ui.val_game, c"stat_val".as_ptr());
            }

            set_label(ui.val_ver, &ver_str);

            if let Some(ref raw) = best_raw {
                let mode = extract_json_str(raw, "mode").unwrap_or_else(|| "builtin".to_string());
                let gen_num = extract_json_u64(raw, "generation").unwrap_or(0);
                let so_path = extract_json_str(raw, "so_path").unwrap_or_default();
                let last_ev = extract_json_str(raw, "last_event").unwrap_or_default();

                set_label(ui.val_gen, &format!("#{gen_num}"));
                match mode.as_str() {
                    "external_so" => {
                        set_label(ui.val_mode, "HARICI .SO");
                        (g.gtk_widget_set_name)(ui.val_mode, c"stat_val_accent".as_ptr());
                        let fname = Path::new(&so_path)
                            .file_name()
                            .and_then(|s| s.to_str())
                            .unwrap_or("libdyton_pro.so");
                        set_label(ui.val_so, fname);
                    }
                    "unloaded" => {
                        set_label(ui.val_mode, "CIKARILDI");
                        (g.gtk_widget_set_name)(ui.val_mode, c"stat_val".as_ptr());
                        set_label(ui.val_so, "YOK (SILINDI)");
                    }
                    _ => {
                        set_label(ui.val_mode, "BUILTIN");
                        (g.gtk_widget_set_name)(ui.val_mode, c"stat_val".as_ptr());
                        set_label(ui.val_so, "GOMULU CEKIRDEK");
                    }
                }
                if let Some(ref fo) = footer_override {
                    set_label(ui.footer, fo);
                } else if !last_ev.is_empty() {
                    set_label(ui.footer, &last_ev);
                }
            } else if let Some(ref fo) = footer_override {
                set_label(ui.footer, fo);
            }

            if let Some(text) = logs_text {
                if let Ok(c) = CString::new(text) {
                    (g.gtk_text_buffer_set_text)(ui.log_buf, c.as_ptr(), -1);
                }
            }
        }
    }
    1 // keep timer running
}

fn make_stat_card(key: &str, init_val: &str) -> (*mut c_void, *mut c_void) {
    let g = gtk();
    let box_v = (g.gtk_box_new)(1, 2); // vertical
    (g.gtk_widget_set_name)(box_v, c"stat_box".as_ptr());

    let k_c = CString::new(key).unwrap();
    let v_c = CString::new(init_val).unwrap();
    let k_lbl = (g.gtk_label_new)(k_c.as_ptr());
    let v_lbl = (g.gtk_label_new)(v_c.as_ptr());
    (g.gtk_label_set_xalign)(k_lbl, 0.0);
    (g.gtk_label_set_xalign)(v_lbl, 0.0);
    (g.gtk_widget_set_name)(k_lbl, c"stat_key".as_ptr());
    (g.gtk_widget_set_name)(v_lbl, c"stat_val".as_ptr());

    (g.gtk_box_pack_start)(box_v, k_lbl, 0, 0, 0);
    (g.gtk_box_pack_start)(box_v, v_lbl, 0, 0, 0);
    (box_v, v_lbl)
}

fn make_button(label: &str, primary: bool, cb: GCallback) -> *mut c_void {
    let g = gtk();
    let c = CString::new(label).unwrap();
    let btn = (g.gtk_button_new_with_label)(c.as_ptr());
    if primary {
        let ctx = (g.gtk_widget_get_style_context)(btn);
        (g.gtk_style_context_add_class)(ctx, c"primary_orange".as_ptr());
    }
    (g.g_signal_connect_data)(btn, c"clicked".as_ptr(), cb, std::ptr::null_mut(), std::ptr::null_mut(), 0);
    btn
}

fn main() {
    let g = gtk();
    let mut argc: c_int = 0;
    let mut argv: *mut *mut c_char = std::ptr::null_mut();
    (g.gtk_init)(&mut argc, &mut argv);

    // Load strict flat Black/White/Orange CSS
    let css_provider = (g.gtk_css_provider_new)();
    let css_c = CString::new(LOADER_CSS).unwrap();
    (g.gtk_css_provider_load_from_data)(css_provider, css_c.as_ptr(), -1, std::ptr::null_mut());
    let screen = (g.gdk_screen_get_default)();
    (g.gtk_style_context_add_provider_for_screen)(screen, css_provider, 800);

    let win = (g.gtk_window_new)(0); // GTK_WINDOW_TOPLEVEL
    (g.gtk_window_set_title)(win, c"DYTON PRO+ // DIRECT LOADER".as_ptr());
    (g.gtk_window_set_default_size)(win, 680, 440);
    (g.gtk_window_set_resizable)(win, 1);
    (g.gtk_container_set_border_width)(win, 16);
    (g.g_signal_connect_data)(win, c"destroy".as_ptr(), on_destroy, std::ptr::null_mut(), std::ptr::null_mut(), 0);

    let root = (g.gtk_box_new)(1, 10); // vertical
    (g.gtk_container_add)(win, root);

    // --- Header Bar (Compact) ---
    let header = (g.gtk_box_new)(0, 8);
    let dot_lbl = (g.gtk_label_new)(c"●".as_ptr());
    (g.gtk_widget_set_name)(dot_lbl, c"dot_idle".as_ptr());
    (g.gtk_box_pack_start)(header, dot_lbl, 0, 0, 0);

    let title_box = (g.gtk_box_new)(1, 1);
    let title = (g.gtk_label_new)(c"DYTON PRO+ LOADER".as_ptr());
    (g.gtk_label_set_xalign)(title, 0.0);
    (g.gtk_widget_set_name)(title, c"header_title".as_ptr());
    let sub = (g.gtk_label_new)(c"DIRECT CLIENT LAUNCHER  /  LINUX DLOPEN HOT-SWAP".as_ptr());
    (g.gtk_label_set_xalign)(sub, 0.0);
    (g.gtk_widget_set_name)(sub, c"header_sub".as_ptr());
    (g.gtk_box_pack_start)(title_box, title, 0, 0, 0);
    (g.gtk_box_pack_start)(title_box, sub, 0, 0, 0);
    (g.gtk_box_pack_start)(header, title_box, 1, 1, 0);

    let combo_inst = (g.gtk_combo_box_text_new)();
    (g.gtk_combo_box_text_append_text)(combo_inst, c"HER IKI INSTANCE".as_ptr());
    (g.gtk_combo_box_text_append_text)(combo_inst, c"horizon".as_ptr());
    (g.gtk_combo_box_text_append_text)(combo_inst, c"horizon-m".as_ptr());
    (g.gtk_combo_box_set_active)(combo_inst, 0);
    (g.gtk_box_pack_end)(header, combo_inst, 0, 0, 0);
    (g.gtk_box_pack_start)(root, header, 0, 0, 0);

    let sep1 = (g.gtk_separator_new)(0);
    (g.gtk_box_pack_start)(root, sep1, 0, 0, 0);

    // --- Compact Telemetry Row ---
    let stats_row = (g.gtk_box_new)(0, 8);
    let (c_game, val_game) = make_stat_card("OYUN", "KAPALI");
    let (c_ver, val_ver) = make_stat_card("SURUM", "...");
    let (c_mode, val_mode) = make_stat_card("CEKIRDEK", "BUILTIN");
    let (c_gen, val_gen) = make_stat_card("GEN", "#0");
    let (c_so, val_so) = make_stat_card("PAYLOAD", "GOMULU");

    (g.gtk_box_pack_start)(stats_row, c_game, 1, 1, 0);
    (g.gtk_box_pack_start)(stats_row, c_ver, 1, 1, 0);
    (g.gtk_box_pack_start)(stats_row, c_mode, 1, 1, 0);
    (g.gtk_box_pack_start)(stats_row, c_gen, 0, 0, 0);
    (g.gtk_box_pack_start)(stats_row, c_so, 1, 1, 0);
    (g.gtk_box_pack_start)(root, stats_row, 0, 0, 0);

    // --- Compact Action Bar (Single clean row, no giant buttons!) ---
    let actions = (g.gtk_box_new)(0, 6);
    let _btn_launch = make_button("OYUNU BASLAT", true, on_click_launch);
    let btn_swap = make_button("DERLE & YUKLE", false, on_click_swap);
    let btn_unload = make_button("CIKAR (UNLOAD)", false, on_click_unload);
    let btn_builtin = make_button("BUILTIN", false, on_click_builtin);
    let _btn_cfg = make_button("CONFIG RELOAD", false, on_click_cfg);

    (g.gtk_box_pack_start)(actions, _btn_launch, 0, 0, 0);
    (g.gtk_box_pack_start)(actions, btn_swap, 0, 0, 0);
    (g.gtk_box_pack_start)(actions, btn_unload, 0, 0, 0);
    (g.gtk_box_pack_start)(actions, btn_builtin, 0, 0, 0);
    (g.gtk_box_pack_end)(actions, _btn_cfg, 0, 0, 0);
    (g.gtk_box_pack_start)(root, actions, 0, 0, 0);

    // --- Thin 4px Flat Orange Progress Bar ---
    let progress = (g.gtk_progress_bar_new)();
    (g.gtk_box_pack_start)(root, progress, 0, 0, 0);

    // --- Minimal Console Log ---
    let scrolled = (g.gtk_scrolled_window_new)(std::ptr::null_mut(), std::ptr::null_mut());
    (g.gtk_scrolled_window_set_policy)(scrolled, 1, 1); // automatic
    (g.gtk_widget_set_size_request)(scrolled, -1, 200);
    let text_view = (g.gtk_text_view_new)();
    (g.gtk_text_view_set_editable)(text_view, 0);
    (g.gtk_text_view_set_cursor_visible)(text_view, 0);
    (g.gtk_text_view_set_wrap_mode)(text_view, 3); // word-char
    let log_buf = (g.gtk_text_view_get_buffer)(text_view);
    (g.gtk_container_add)(scrolled, text_view);
    (g.gtk_box_pack_start)(root, scrolled, 1, 1, 0);

    // --- Footer ---
    let footer = (g.gtk_label_new)(c"Hazir. Horizon Launcher olmadan dogrudan client baslatilir.".as_ptr());
    (g.gtk_label_set_xalign)(footer, 0.0);
    (g.gtk_widget_set_name)(footer, c"footer_lbl".as_ptr());
    (g.gtk_box_pack_start)(root, footer, 0, 0, 0);

    if let Ok(mut st) = app_state().lock() {
        st.ui = Some(UiHandles {
            dot_lbl,
            val_game,
            val_ver,
            val_mode,
            val_gen,
            val_so,
            combo_inst,
            btn_swap,
            btn_unload,
            btn_builtin,
            progress,
            log_buf,
            footer,
        });
    }

    push_log("INFO", "DYTON PRO+ Rust Direct Loader hazir.");
    push_log("INFO", "Yeni .so yuklendiginde eski .so dlclose edilir ve diskten silinir.");
    on_poll_tick(std::ptr::null_mut());

    (g.g_timeout_add)(450, on_poll_tick, std::ptr::null_mut());
    (g.gtk_widget_show_all)(win);
    (g.gtk_main)();
}
