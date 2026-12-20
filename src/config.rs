//! Zero-dependency disk persistence (`~/.local/share/horizon/config/dyton_pro.json`),
//! 6 presets, and 6-locale i18n catalog.

use crate::state::{DytonState, SettingValue};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

/// Supported 8 presets.
pub const PRESET_NAMES: [&str; 8] = [
    "default",
    "legit",
    "pvp",
    "vfx",
    "anarchy",
    "builder",
    "exploration",
    "performance",
];

/// Supported 6 language codes.
pub const LOCALES: [&str; 6] = ["tr_tr", "en_us", "ru_ru", "de_de", "fr_fr", "uk_ua"];

/// Default config path: respects `HORIZON_HOME` / `XDG_DATA_HOME`, falling back to
/// `~/.local/share/horizon/config/dyton_pro.json`.
pub fn default_config_path() -> PathBuf {
    if let Ok(horizon_home) = std::env::var("HORIZON_HOME") {
        if !horizon_home.trim().is_empty() {
            return PathBuf::from(horizon_home).join("config").join("dyton_pro.json");
        }
    }
    if let Ok(xdg) = std::env::var("XDG_DATA_HOME") {
        if !xdg.trim().is_empty() {
            return PathBuf::from(xdg)
                .join("horizon")
                .join("config")
                .join("dyton_pro.json");
        }
    }
    let home = std::env::var("HOME").unwrap_or_else(|_| ".".to_string());
    PathBuf::from(home)
        .join(".local")
        .join("share")
        .join("horizon")
        .join("config")
        .join("dyton_pro.json")
}

/// Applies one of the 6 named presets to `DytonState`.
pub fn apply_preset(state: &mut DytonState, preset_name: &str, now_ms: u64) -> bool {
    let key = preset_name.to_ascii_lowercase();
    if !PRESET_NAMES.contains(&key.as_str()) {
        return false;
    }

    let enable_ids: &[&str] = match key.as_str() {
        "default" => &[
            "sprint", "fullbright", "block_highlight", "custom_font", "china_hat",
            "jump_circles", "target_esp", "hit_particles", "watermark", "array_list",
            "coords_hud", "fps_hud", "keystrokes_hud", "speed_meter", "target_hud",
            "click_gui", "theme_engine", "notifications", "hit_marker", "auto_save",
        ],
        "legit" => &[
            "aim_assist", "trigger_bot", "w_tap", "auto_block", "keep_sprint",
            "sprint", "fullbright", "block_highlight", "nametags", "armor_hud",
            "target_hud", "watermark", "array_list", "coords_hud", "keystrokes_hud",
            "totem_counter", "cps_hud", "hit_marker", "custom_font",
            "click_gui", "theme_engine", "notifications", "auto_save",
        ],
        "pvp" => &[
            "kill_aura", "velocity", "criticals", "reach", "auto_totem", "shield_breaker",
            "sprint", "speed", "no_fall", "player_esp", "esp_overlay", "nametags",
            "custom_font", "china_hat", "jump_circles", "target_esp", "hit_particles",
            "kill_effects", "fullbright", "watermark", "array_list", "target_hud",
            "armor_hud", "keystrokes_hud", "hit_marker", "notifications", "auto_save",
        ],
        "vfx" => &[
            "custom_font", "china_hat", "jump_circles", "target_esp", "hit_particles",
            "kill_effects", "halo_ring", "player_wings", "orbit_aura", "world_particles",
            "ribbon_trail", "footstep_rings", "custom_sky", "pearl_predict", "hole_esp",
            "head_cosmetic", "voxel_pet", "loot_esp", "sprint", "fullbright", "block_highlight",
            "watermark", "array_list", "target_hud", "coords_hud", "fps_hud",
            "click_gui", "theme_engine", "notifications", "hit_marker", "animations",
            "blur_background", "auto_save",
        ],
        "anarchy" => &[
            "kill_aura", "crystal_aura", "surround", "anchor_aura", "velocity", "auto_totem",
            "fly", "speed", "step", "no_fall", "scaffold", "boat_steer", "esp_overlay",
            "player_esp", "ore_esp", "chest_esp", "end_portal_esp", "nametags", "chams",
            "fullbright", "watermark", "array_list", "coords_hud", "notifications", "auto_save",
        ],
        "builder" => &[
            "fly", "step", "no_fall", "safe_walk", "scaffold", "fast_place",
            "auto_tool", "auto_build", "fullbright", "block_highlight", "coords_hud",
            "watermark", "notifications", "auto_save",
        ],
        "exploration" => &[
            "fly", "speed", "step", "no_fall", "boat_steer", "esp_overlay",
            "ore_esp", "chest_esp", "end_portal_esp", "waypoints", "fullbright",
            "trails", "world_theme", "radar_hud", "coords_hud", "watermark", "notifications",
        ],
        "performance" => &[
            "sprint", "fullbright", "no_weather", "fps_hud", "coords_hud",
            "perf_monitor", "memory_guard", "watermark", "auto_save",
        ],
        _ => return false,
    };

    for m in &mut state.modules {
        m.enabled = enable_ids.iter().any(|id| m.id.eq_ignore_ascii_case(id));
    }
    state.active_preset = key.clone();
    state.konami_stealth = false;
    state.dirty_config = true;
    state.sync_server_flags();
    state.push_notification(format!("Preset: {key}"), now_ms);
    true
}

fn json_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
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
    out.push('"');
    out
}

/// Serializes `DytonState` (theme, preset, language, friends, waypoints, modules & settings)
/// into clean JSON with zero external crates.
pub fn serialize_config(state: &DytonState) -> String {
    let mut out = String::with_capacity(16 * 1024);
    out.push_str("{\"version\":\"2.1.0\",\"engine\":\"horizon-native-rust\"");
    out.push_str(",\"theme\":");
    out.push_str(&json_escape(state.current_theme().id));
    out.push_str(",\"preset\":");
    out.push_str(&json_escape(&state.active_preset));
    out.push_str(",\"language\":");
    out.push_str(&json_escape(&state.active_language));

    out.push_str(",\"friends\":[");
    for (i, f) in state.friends.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        out.push_str(&json_escape(f));
    }
    out.push(']');

    out.push_str(",\"waypoints\":[");
    for (i, (name, pos, color)) in state.waypoints.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        out.push_str("{\"name\":");
        out.push_str(&json_escape(name));
        out.push_str(&format!(
            ",\"x\":{:.3},\"y\":{:.3},\"z\":{:.3},\"color\":{}}}",
            pos[0], pos[1], pos[2], color
        ));
    }
    out.push_str("],\"hud_offsets\":{");
    let mut offset_keys: Vec<&String> = state.hud_offsets.keys().collect();
    offset_keys.sort();
    for (i, key) in offset_keys.iter().enumerate() {
        if let Some(&[dx, dy]) = state.hud_offsets.get(*key) {
            if i > 0 {
                out.push(',');
            }
            out.push_str(&json_escape(key));
            out.push_str(&format!(":[{dx:.1},{dy:.1}]"));
        }
    }
    out.push('}');

    out.push_str(",\"modules\":{");
    for (i, m) in state.modules.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        out.push_str(&json_escape(m.id));
        out.push_str(":{\"enabled\":");
        out.push_str(if m.enabled { "true" } else { "false" });
        out.push_str(&format!(",\"keybind\":{}", m.keybind));
        out.push_str(",\"settings\":{");
        for (si, s) in m.settings.iter().enumerate() {
            if si > 0 {
                out.push(',');
            }
            out.push_str(&json_escape(s.key));
            out.push(':');
            match &s.value {
                SettingValue::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
                SettingValue::Float { value, .. } => out.push_str(&format!("{value:.4}")),
                SettingValue::Int { value, .. } => out.push_str(&format!("{value}")),
                SettingValue::Enum { value, .. } => out.push_str(&json_escape(value)),
                SettingValue::Color(c) => out.push_str(&format!("{c}")),
            }
        }
        out.push_str("}}");
    }
    out.push_str("}}");
    out
}

/// Minimal, panic-free JSON value AST for loading `dyton_pro.json` without external crates.
#[derive(Debug, Clone)]
enum JsonVal {
    Null,
    Bool(bool),
    Num(f64),
    Str(String),
    Arr(Vec<JsonVal>),
    Obj(Vec<(String, JsonVal)>),
}

impl JsonVal {
    fn as_obj(&self) -> Option<&[(String, JsonVal)]> {
        match self {
            Self::Obj(v) => Some(v.as_slice()),
            _ => None,
        }
    }

    fn get(&self, key: &str) -> Option<&JsonVal> {
        self.as_obj()?.iter().find(|(k, _)| k == key).map(|(_, v)| v)
    }

    fn as_str(&self) -> Option<&str> {
        match self {
            Self::Str(s) => Some(s.as_str()),
            _ => None,
        }
    }

    fn as_bool(&self) -> Option<bool> {
        match self {
            Self::Bool(b) => Some(*b),
            _ => None,
        }
    }

    fn as_f64(&self) -> Option<f64> {
        match self {
            Self::Num(n) => Some(*n),
            _ => None,
        }
    }

    fn as_arr(&self) -> Option<&[JsonVal]> {
        match self {
            Self::Arr(a) => Some(a.as_slice()),
            _ => None,
        }
    }
}

struct JsonParser<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> JsonParser<'a> {
    fn new(input: &'a str) -> Self {
        Self { bytes: input.as_bytes(), pos: 0 }
    }

    fn skip_ws(&mut self) {
        while self.pos < self.bytes.len() && matches!(self.bytes[self.pos], b' ' | b'\n' | b'\r' | b'\t') {
            self.pos += 1;
        }
    }

    fn peek(&mut self) -> Option<u8> {
        self.skip_ws();
        self.bytes.get(self.pos).copied()
    }

    fn parse_val(&mut self, depth: usize) -> Option<JsonVal> {
        if depth > 32 {
            return None;
        }
        match self.peek()? {
            b'{' => self.parse_obj(depth + 1),
            b'[' => self.parse_arr(depth + 1),
            b'"' => self.parse_str().map(JsonVal::Str),
            b't' => self.consume_lit(b"true").map(|_| JsonVal::Bool(true)),
            b'f' => self.consume_lit(b"false").map(|_| JsonVal::Bool(false)),
            b'n' => self.consume_lit(b"null").map(|_| JsonVal::Null),
            b'-' | b'0'..=b'9' => self.parse_num().map(JsonVal::Num),
            _ => None,
        }
    }

    fn consume_lit(&mut self, lit: &[u8]) -> Option<()> {
        if self.bytes.get(self.pos..self.pos + lit.len()) == Some(lit) {
            self.pos += lit.len();
            Some(())
        } else {
            None
        }
    }

    fn parse_str(&mut self) -> Option<String> {
        if self.bytes.get(self.pos) != Some(&b'"') {
            return None;
        }
        self.pos += 1;
        let mut out = String::new();
        while self.pos < self.bytes.len() {
            let b = self.bytes[self.pos];
            self.pos += 1;
            if b == b'"' {
                return Some(out);
            }
            if b == b'\\' {
                let esc = *self.bytes.get(self.pos)?;
                self.pos += 1;
                match esc {
                    b'"' => out.push('"'),
                    b'\\' => out.push('\\'),
                    b'/' => out.push('/'),
                    b'b' => out.push('\u{0008}'),
                    b'f' => out.push('\u{000C}'),
                    b'n' => out.push('\n'),
                    b'r' => out.push('\r'),
                    b't' => out.push('\t'),
                    b'u' => {
                        let hex = self.bytes.get(self.pos..self.pos + 4)?;
                        self.pos += 4;
                        let hex_str = std::str::from_utf8(hex).ok()?;
                        let code = u32::from_str_radix(hex_str, 16).ok()?;
                        if let Some(ch) = char::from_u32(code) {
                            out.push(ch);
                        }
                    }
                    other => out.push(other as char),
                }
            } else {
                // Handle UTF-8 multi-byte slices safely
                let start = self.pos - 1;
                if b < 0x80 {
                    out.push(b as char);
                } else {
                    let mut end = start + 1;
                    while end < self.bytes.len() && (self.bytes[end] & 0xC0) == 0x80 {
                        end += 1;
                    }
                    if let Ok(s) = std::str::from_utf8(&self.bytes[start..end]) {
                        out.push_str(s);
                    }
                    self.pos = end;
                }
            }
        }
        None
    }

    fn parse_num(&mut self) -> Option<f64> {
        let start = self.pos;
        if self.bytes.get(self.pos) == Some(&b'-') {
            self.pos += 1;
        }
        while self.pos < self.bytes.len()
            && matches!(self.bytes[self.pos], b'0'..=b'9' | b'.' | b'e' | b'E' | b'+' | b'-')
        {
            self.pos += 1;
        }
        let s = std::str::from_utf8(&self.bytes[start..self.pos]).ok()?;
        s.parse::<f64>().ok()
    }

    fn parse_arr(&mut self, depth: usize) -> Option<JsonVal> {
        self.pos += 1; // '['
        let mut items = Vec::new();
        if self.peek() == Some(b']') {
            self.pos += 1;
            return Some(JsonVal::Arr(items));
        }
        loop {
            items.push(self.parse_val(depth)?);
            match self.peek()? {
                b',' => self.pos += 1,
                b']' => {
                    self.pos += 1;
                    return Some(JsonVal::Arr(items));
                }
                _ => return None,
            }
        }
    }

    fn parse_obj(&mut self, depth: usize) -> Option<JsonVal> {
        self.pos += 1; // '{'
        let mut entries = Vec::new();
        if self.peek() == Some(b'}') {
            self.pos += 1;
            return Some(JsonVal::Obj(entries));
        }
        loop {
            self.skip_ws();
            let k = self.parse_str()?;
            if self.peek() != Some(b':') {
                return None;
            }
            self.pos += 1;
            let v = self.parse_val(depth)?;
            entries.push((k, v));
            match self.peek()? {
                b',' => self.pos += 1,
                b'}' => {
                    self.pos += 1;
                    return Some(JsonVal::Obj(entries));
                }
                _ => return None,
            }
        }
    }
}

/// Loads saved state from a JSON string into `DytonState`.
pub fn deserialize_config(state: &mut DytonState, raw: &str) -> bool {
    let mut parser = JsonParser::new(raw);
    let Some(root) = parser.parse_val(0) else {
        return false;
    };

    if let Some(theme) = root.get("theme").and_then(JsonVal::as_str) {
        let _ = state.set_theme(theme);
    }
    if let Some(preset) = root.get("preset").and_then(JsonVal::as_str) {
        if PRESET_NAMES.iter().any(|p| p.eq_ignore_ascii_case(preset)) {
            state.active_preset = preset.to_ascii_lowercase();
        }
    }
    if let Some(lang) = root.get("language").and_then(JsonVal::as_str) {
        if LOCALES.iter().any(|l| l.eq_ignore_ascii_case(lang)) {
            state.active_language = lang.to_ascii_lowercase();
        }
    }
    if let Some(friends) = root.get("friends").and_then(JsonVal::as_arr) {
        state.friends.clear();
        for f in friends {
            if let Some(name) = f.as_str() {
                if !name.is_empty() {
                    state.friends.push(name.to_string());
                }
            }
        }
    }
    if let Some(wps) = root.get("waypoints").and_then(JsonVal::as_arr) {
        state.waypoints.clear();
        for wp in wps {
            if let (Some(name), Some(x), Some(y), Some(z)) = (
                wp.get("name").and_then(JsonVal::as_str),
                wp.get("x").and_then(JsonVal::as_f64),
                wp.get("y").and_then(JsonVal::as_f64),
                wp.get("z").and_then(JsonVal::as_f64),
            ) {
                let color = wp
                    .get("color")
                    .and_then(JsonVal::as_f64)
                    .map(|c| c as u32)
                    .unwrap_or(0xFF00_F5D4);
                state.waypoints.push((name.to_string(), [x, y, z], color));
            }
        }
    }
    if let Some(offsets) = root.get("hud_offsets").and_then(JsonVal::as_obj) {
        state.hud_offsets.clear();
        for (k, v) in offsets {
            if let Some(arr) = v.as_arr() {
                if arr.len() >= 2 {
                    if let (Some(dx), Some(dy)) = (arr[0].as_f64(), arr[1].as_f64()) {
                        if dx.is_finite() && dy.is_finite() {
                            state.hud_offsets.insert(
                                k.clone(),
                                [
                                    (dx as f32).clamp(-1600.0, 1600.0),
                                    (dy as f32).clamp(-1000.0, 1000.0),
                                ],
                            );
                        }
                    }
                }
            }
        }
    }
    if let Some(mods) = root.get("modules").and_then(JsonVal::as_obj) {
        for (mod_id, entry) in mods {
            if let Some(m) = state.get_module_mut(mod_id) {
                // Support both legacy `{"kill_aura": true}` and rich `{"kill_aura": {"enabled": true, "settings": {...}}}`
                if let Some(b) = entry.as_bool() {
                    m.enabled = b;
                } else {
                    if let Some(b) = entry.get("enabled").and_then(JsonVal::as_bool) {
                        m.enabled = b;
                    }
                    if let Some(kb) = entry.get("keybind").and_then(JsonVal::as_f64) {
                        if kb.is_finite() {
                            m.keybind = kb.round() as i32;
                        }
                    }
                    if let Some(settings) = entry.get("settings").and_then(JsonVal::as_obj) {
                        for (skey, sval) in settings {
                            if let Some(def) = m.setting_mut(skey) {
                                match &mut def.value {
                                    SettingValue::Bool(_) => {
                                        if let Some(b) = sval.as_bool() {
                                            def.value.set_bool(b);
                                        }
                                    }
                                    SettingValue::Float { .. } => {
                                        if let Some(n) = sval.as_f64() {
                                            def.value.set_float(n);
                                        }
                                    }
                                    SettingValue::Int { .. } => {
                                        if let Some(n) = sval.as_f64() {
                                            def.value.set_int(n.round() as i64);
                                        }
                                    }
                                    SettingValue::Enum { .. } => {
                                        if let Some(s) = sval.as_str() {
                                            def.value.set_enum(s);
                                        }
                                    }
                                    SettingValue::Color(_) => {
                                        if let Some(n) = sval.as_f64() {
                                            def.value.set_color(n as u32);
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    state.konami_stealth = state.is_enabled("konami_stealth");
    state.dirty_config = false;
    state.sync_server_flags();
    true
}

/// Saves `DytonState` atomically (temp file + rename) to a specific file path.
pub fn save_to_path(state: &DytonState, path: &Path) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("create_dir_all failed: {e}"))?;
    }
    let json = serialize_config(state);
    let tmp_path = path.with_extension("json.tmp");
    if fs::write(&tmp_path, &json).is_ok() && fs::rename(&tmp_path, path).is_ok() {
        return Ok(());
    }
    let _ = fs::remove_file(&tmp_path);
    fs::write(path, json).map_err(|e| format!("write failed: {e}"))
}

/// Loads `DytonState` from a specific file path.
pub fn load_from_path(state: &mut DytonState, path: &Path) -> bool {
    match fs::read_to_string(path) {
        Ok(raw) => deserialize_config(state, &raw),
        Err(_) => false,
    }
}

/// Saves `DytonState` to `~/.local/share/horizon/config/dyton_pro.json`.
pub fn save_to_disk(state: &DytonState) -> Result<(), String> {
    save_to_path(state, &default_config_path())
}

/// Convenience alias for `save_to_disk`.
pub fn save_state(state: &DytonState) -> Result<(), String> {
    save_to_disk(state)
}

/// Loads `DytonState` from `~/.local/share/horizon/config/dyton_pro.json`.
pub fn load_from_disk(state: &mut DytonState) -> bool {
    load_from_path(state, &default_config_path())
}

/// 6-language localization catalog.
#[derive(Debug, Clone)]
pub struct I18nCatalog {
    pub tables: HashMap<String, HashMap<String, String>>,
}

impl Default for I18nCatalog {
    fn default() -> Self {
        Self::new()
    }
}

impl I18nCatalog {
    pub fn new() -> Self {
        let mut tables = HashMap::new();
        for locale in LOCALES {
            let mut map = HashMap::new();
            let (title, ready, lang_changed, stealth_on, stealth_off) = match locale {
                "tr_tr" => ("DYTON PRO+ v5.2 Horizon Rust", "Motor hazır", "Dil güncellendi", "Hayalet kip aktif", "Hayalet kip kapalı"),
                "en_us" => ("DYTON PRO+ v5.2 Horizon Rust", "Engine ready", "Language updated", "Stealth mode active", "Stealth mode disabled"),
                "ru_ru" => ("DYTON PRO+ v5.2 Horizon Rust", "Движок готов", "Язык обновлен", "Скрытый режим активен", "Скрытый режим выключен"),
                "de_de" => ("DYTON PRO+ v5.2 Horizon Rust", "Engine bereit", "Sprache aktualisiert", "Tarnmodus aktiv", "Tarnmodus deaktiviert"),
                "fr_fr" => ("DYTON PRO+ v5.2 Horizon Rust", "Moteur prêt", "Langue mise à jour", "Mode furtif actif", "Mode furtif désactivé"),
                "uk_ua" => ("DYTON PRO+ v5.2 Horizon Rust", "Рушій готовий", "Мову оновлено", "Невидимий режим активний", "Невидимий режим вимкнено"),
                _ => ("", "", "", "", ""),
            };
            map.insert("app.title".to_string(), title.to_string());
            map.insert("app.ready".to_string(), ready.to_string());
            map.insert("ui.language_changed".to_string(), lang_changed.to_string());
            map.insert("ui.stealth_on".to_string(), stealth_on.to_string());
            map.insert("ui.stealth_off".to_string(), stealth_off.to_string());
            tables.insert(locale.to_string(), map);
        }
        Self { tables }
    }

    pub fn supports_locale(&self, locale: &str) -> bool {
        self.tables.contains_key(locale)
    }

    pub fn translate<'a>(&'a self, locale: &str, key: &'a str) -> &'a str {
        self.tables
            .get(locale)
            .and_then(|t| t.get(key))
            .map(|s| s.as_str())
            .unwrap_or(key)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_config_roundtrip_and_disk_io() {
        let mut st = DytonState::new();
        assert!(apply_preset(&mut st, "pvp", 100));
        st.set_theme("cyberpunk");
        st.toggle_friend("Steve");
        st.add_waypoint("Base".to_string(), [10.5, 64.0, -22.25], 0xFF10_B981);
        st.hud_offsets.insert("watermark".to_string(), [24.0, -12.0]);
        st.hud_offsets.insert("compass".to_string(), [0.0, 16.0]);
        if let Some(m) = st.get_module_mut("kill_aura") {
            m.keybind = 82; // R
            if let Some(s) = m.setting_mut("range") {
                s.value.set_float(5.25);
            }
        }

        let json = serialize_config(&st);
        let mut loaded = DytonState::new();
        assert!(deserialize_config(&mut loaded, &json));
        assert_eq!(loaded.current_theme().id, "cyberpunk");
        assert_eq!(loaded.active_preset, "pvp");
        assert!(loaded.is_enabled("kill_aura"));
        assert_eq!(loaded.get_module("kill_aura").unwrap().keybind, 82);
        assert!(loaded.is_friend("steve"));
        assert_eq!(loaded.waypoints.len(), 1);
        assert_eq!(loaded.hud_offsets.get("watermark").copied(), Some([24.0, -12.0]));
        assert_eq!(loaded.hud_offsets.get("compass").copied(), Some([0.0, 16.0]));
        assert!((loaded.get_float("kill_aura", "range", 0.0) - 5.25).abs() < 1e-3);

        // Verify \uXXXX escape parsing and AutoMine legacy alias
        let legacy = r#"{"modules":{"AutoMine":{"enabled":true,"keybind":77}},"friends":["\u0041li"]}"#;
        let mut loaded2 = DytonState::new();
        assert!(deserialize_config(&mut loaded2, legacy));
        assert!(loaded2.is_enabled("auto_mine"));
        assert!(loaded2.is_enabled("AutoMine"));
        assert_eq!(loaded2.get_module("auto_mine").unwrap().keybind, 77);
        assert!(loaded2.is_friend("Ali"));

        let tmp = std::env::temp_dir().join("dyton_pro_test_roundtrip.json");
        assert!(save_to_path(&st, &tmp).is_ok());
        let mut from_disk = DytonState::new();
        assert!(load_from_path(&mut from_disk, &tmp));
        assert_eq!(from_disk.current_theme().id, "cyberpunk");
        let _ = fs::remove_file(&tmp);
    }
}
