//! Shared DYTON PRO+ v2.1 runtime state, 120 modules across 10 categories,
//! typed settings, 12 themes, server/client sync flags, waypoints, friends, and notifications.

use std::collections::{HashMap, VecDeque};

/// Maximum toast notifications kept in the HUD queue.
pub const MAX_NOTIFICATIONS: usize = 8;
/// Maximum player trail breadcrumbs kept in the ring buffer.
pub const MAX_TRAIL_POINTS: usize = 96;
/// Maximum frame delta samples used for FPS calculation.
pub const MAX_FPS_SAMPLES: usize = 40;
/// ClickGUI toggle key debounce window (ms).
pub const GUI_DEBOUNCE_MS: u64 = 200;

/// 11 primary module categories.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ModuleCategory {
    Combat,
    Movement,
    Render,
    Vfx,
    Player,
    World,
    Misc,
    Hud,
    Ui,
    Config,
    Diagnostics,
}

impl ModuleCategory {
    pub const ALL: [Self; 11] = [
        Self::Combat,
        Self::Movement,
        Self::Render,
        Self::Vfx,
        Self::Player,
        Self::World,
        Self::Misc,
        Self::Hud,
        Self::Ui,
        Self::Config,
        Self::Diagnostics,
    ];

    pub const fn display_name(self) -> &'static str {
        match self {
            Self::Combat => "Savaş",
            Self::Movement => "Hareket",
            Self::Render => "Görsel",
            Self::Vfx => "VFX",
            Self::Player => "Oyuncu",
            Self::World => "Dünya",
            Self::Misc => "Çeşitli",
            Self::Hud => "HUD",
            Self::Ui => "Arayüz",
            Self::Config => "Yapılandırma",
            Self::Diagnostics => "Tanılama",
        }
    }
}

/// Typed setting value supporting bool, float, int, enum, and ARGB color.
#[derive(Debug, Clone, PartialEq)]
pub enum SettingValue {
    Bool(bool),
    Float {
        value: f64,
        min: f64,
        max: f64,
        step: f64,
    },
    Int {
        value: i64,
        min: i64,
        max: i64,
        step: i64,
    },
    Enum {
        value: String,
        options: Vec<&'static str>,
    },
    Color(u32),
}

impl SettingValue {
    pub fn as_bool(&self) -> bool {
        match self {
            Self::Bool(b) => *b,
            Self::Float { value, .. } => *value != 0.0,
            Self::Int { value, .. } => *value != 0,
            Self::Enum { value, .. } => !value.is_empty(),
            Self::Color(c) => *c != 0,
        }
    }

    pub fn as_float(&self) -> f64 {
        match self {
            Self::Float { value, .. } => *value,
            Self::Int { value, .. } => *value as f64,
            Self::Bool(b) => if *b { 1.0 } else { 0.0 },
            Self::Color(c) => *c as f64,
            Self::Enum { .. } => 0.0,
        }
    }

    pub fn as_int(&self) -> i64 {
        match self {
            Self::Int { value, .. } => *value,
            Self::Float { value, .. } => value.round() as i64,
            Self::Bool(b) => if *b { 1 } else { 0 },
            Self::Color(c) => *c as i64,
            Self::Enum { .. } => 0,
        }
    }

    pub fn as_color(&self) -> u32 {
        match self {
            Self::Color(c) => *c,
            Self::Int { value, .. } => *value as u32,
            _ => 0xFF00_F5D4,
        }
    }

    pub fn as_str(&self) -> &str {
        match self {
            Self::Enum { value, .. } => value.as_str(),
            Self::Bool(true) => "true",
            Self::Bool(false) => "false",
            _ => "",
        }
    }

    pub fn set_float(&mut self, next: f64) {
        if let Self::Float { value, min, max, .. } = self {
            if next.is_finite() {
                *value = next.clamp(*min, *max);
            }
        }
    }

    pub fn set_int(&mut self, next: i64) {
        if let Self::Int { value, min, max, .. } = self {
            *value = next.clamp(*min, *max);
        }
    }

    pub fn set_bool(&mut self, next: bool) {
        if let Self::Bool(b) = self {
            *b = next;
        }
    }

    pub fn set_enum(&mut self, next: &str) {
        if let Self::Enum { value, options } = self {
            if let Some(matched) = options.iter().find(|o| o.eq_ignore_ascii_case(next)) {
                *value = (*matched).to_string();
            }
        }
    }

    pub fn set_color(&mut self, next: u32) {
        if let Self::Color(c) = self {
            *c = next;
        }
    }

    /// Increments numeric/enum/color value or toggles bool (used by ClickGUI `+` button).
    pub fn step_up(&mut self) {
        match self {
            Self::Bool(b) => *b = !*b,
            Self::Float { value, min, max, step } => {
                *value = ((*value + *step) * 1000.0).round() / 1000.0;
                *value = value.clamp(*min, *max);
            }
            Self::Int { value, min, max, step } => {
                *value = value.saturating_add(*step).clamp(*min, *max);
            }
            Self::Enum { value, options } => {
                if !options.is_empty() {
                    let idx = options
                        .iter()
                        .position(|o| o.eq_ignore_ascii_case(value))
                        .unwrap_or(0);
                    *value = options[(idx + 1) % options.len()].to_string();
                }
            }
            Self::Color(c) => {
                const PALETTE: [u32; 8] = [
                    0xFF00_F5D4,
                    0xFFFF_3B5C,
                    0xFF10_B981,
                    0xFF38_BDF8,
                    0xFFF5_9E0B,
                    0xFFA8_55F7,
                    0xFFFF_007F,
                    0xFFFF_FFFF,
                ];
                let idx = PALETTE.iter().position(|p| p == c).unwrap_or(0);
                *c = PALETTE[(idx + 1) % PALETTE.len()];
            }
        }
    }

    /// Decrements numeric/enum/color value or toggles bool (used by ClickGUI `-` button).
    pub fn step_down(&mut self) {
        match self {
            Self::Bool(b) => *b = !*b,
            Self::Float { value, min, max, step } => {
                *value = ((*value - *step) * 1000.0).round() / 1000.0;
                *value = value.clamp(*min, *max);
            }
            Self::Int { value, min, max, step } => {
                *value = value.saturating_sub(*step).clamp(*min, *max);
            }
            Self::Enum { value, options } => {
                if !options.is_empty() {
                    let idx = options
                        .iter()
                        .position(|o| o.eq_ignore_ascii_case(value))
                        .unwrap_or(0);
                    let prev = if idx == 0 { options.len() - 1 } else { idx - 1 };
                    *value = options[prev].to_string();
                }
            }
            Self::Color(c) => {
                const PALETTE: [u32; 8] = [
                    0xFF00_F5D4,
                    0xFFFF_3B5C,
                    0xFF10_B981,
                    0xFF38_BDF8,
                    0xFFF5_9E0B,
                    0xFFA8_55F7,
                    0xFFFF_007F,
                    0xFFFF_FFFF,
                ];
                let idx = PALETTE.iter().position(|p| p == c).unwrap_or(0);
                let prev = if idx == 0 { PALETTE.len() - 1 } else { idx - 1 };
                *c = PALETTE[prev];
            }
        }
    }

    /// Compact human-readable value string for ClickGUI rendering.
    pub fn display_value(&self) -> String {
        match self {
            Self::Bool(true) => "AÇIK".to_string(),
            Self::Bool(false) => "KAPALI".to_string(),
            Self::Float { value, .. } => format!("{value:.2}"),
            Self::Int { value, .. } => format!("{value}"),
            Self::Enum { value, .. } => value.clone(),
            Self::Color(c) => format!("#{:06X}", c & 0x00FF_FFFF),
        }
    }
}

/// Definition of a single configurable module option.
#[derive(Debug, Clone)]
pub struct SettingDef {
    pub key: &'static str,
    pub label: &'static str,
    pub description: &'static str,
    pub value: SettingValue,
}

impl SettingDef {
    pub fn bool_opt(key: &'static str, label: &'static str, description: &'static str, default: bool) -> Self {
        Self { key, label, description, value: SettingValue::Bool(default) }
    }

    pub fn float_opt(
        key: &'static str,
        label: &'static str,
        description: &'static str,
        default: f64,
        min: f64,
        max: f64,
        step: f64,
    ) -> Self {
        Self {
            key,
            label,
            description,
            value: SettingValue::Float {
                value: default.clamp(min, max),
                min,
                max,
                step: step.max(0.01),
            },
        }
    }

    pub fn int_opt(
        key: &'static str,
        label: &'static str,
        description: &'static str,
        default: i64,
        min: i64,
        max: i64,
        step: i64,
    ) -> Self {
        Self {
            key,
            label,
            description,
            value: SettingValue::Int {
                value: default.clamp(min, max),
                min,
                max,
                step: step.max(1),
            },
        }
    }

    pub fn enum_opt(
        key: &'static str,
        label: &'static str,
        description: &'static str,
        default: &'static str,
        options: &[&'static str],
    ) -> Self {
        Self {
            key,
            label,
            description,
            value: SettingValue::Enum {
                value: default.to_string(),
                options: options.to_vec(),
            },
        }
    }

    pub fn color_opt(key: &'static str, label: &'static str, description: &'static str, argb: u32) -> Self {
        Self { key, label, description, value: SettingValue::Color(argb) }
    }
}

/// Single module entry inside `DytonState`.
#[derive(Debug, Clone)]
pub struct ModuleEntry {
    pub id: &'static str,
    pub name: &'static str,
    pub description: &'static str,
    pub category: ModuleCategory,
    pub enabled: bool,
    pub keybind: i32,
    pub settings: Vec<SettingDef>,
}

impl ModuleEntry {
    pub fn get_bool(&self, key: &str, fallback: bool) -> bool {
        self.settings
            .iter()
            .find(|s| s.key == key)
            .map(|s| s.value.as_bool())
            .unwrap_or(fallback)
    }

    pub fn get_float(&self, key: &str, fallback: f64) -> f64 {
        self.settings
            .iter()
            .find(|s| s.key == key)
            .map(|s| s.value.as_float())
            .unwrap_or(fallback)
    }

    pub fn get_int(&self, key: &str, fallback: i64) -> i64 {
        self.settings
            .iter()
            .find(|s| s.key == key)
            .map(|s| s.value.as_int())
            .unwrap_or(fallback)
    }

    pub fn get_color(&self, key: &str, fallback: u32) -> u32 {
        self.settings
            .iter()
            .find(|s| s.key == key)
            .map(|s| s.value.as_color())
            .unwrap_or(fallback)
    }

    pub fn get_str<'a>(&'a self, key: &str, fallback: &'a str) -> &'a str {
        self.settings
            .iter()
            .find(|s| s.key == key)
            .map(|s| s.value.as_str())
            .unwrap_or(fallback)
    }

    pub fn setting_mut(&mut self, key: &str) -> Option<&mut SettingDef> {
        self.settings.iter_mut().find(|s| s.key == key)
    }
}

/// Color palette for the 12 ClickGUI & HUD themes.
#[derive(Debug, Clone, Copy)]
pub struct ThemePalette {
    pub id: &'static str,
    pub name: &'static str,
    pub accent: u32,
    pub background: u32,
    pub panel: u32,
    pub text: u32,
}

pub const THEMES: [ThemePalette; 12] = [
    ThemePalette { id: "midnight_cyan", name: "Midnight Cyan", accent: 0xFF00_F5D4, background: 0xEE0D_1117, panel: 0xF016_1B22, text: 0xFFE2_E8F0 },
    ThemePalette { id: "cyberpunk", name: "Cyberpunk", accent: 0xFFFF_007F, background: 0xEE12_0428, panel: 0xF01F_093D, text: 0xFFFEE440 },
    ThemePalette { id: "emerald", name: "Emerald", accent: 0xFF10_B981, background: 0xEE06_1A14, panel: 0xF00B_2920, text: 0xFFEC_FDF5 },
    ThemePalette { id: "crimson", name: "Crimson", accent: 0xFFEF_4444, background: 0xEE1A_0808, panel: 0xF02B_0E0E, text: 0xFFFE_E2E2 },
    ThemePalette { id: "amethyst", name: "Amethyst", accent: 0xFFA8_55F7, background: 0xEE13_0924, panel: 0xF01E_1136, text: 0xFFF3_E8FF },
    ThemePalette { id: "gold", name: "Royal Gold", accent: 0xFFF5_9E0B, background: 0xEE1C_1608, panel: 0xF029_200B, text: 0xFFFE_F3C7 },
    ThemePalette { id: "ocean", name: "Deep Ocean", accent: 0xFF38_BDF8, background: 0xEE08_1420, panel: 0xF00F_2336, text: 0xFFE0_F2FE },
    ThemePalette { id: "sunset", name: "Sunset", accent: 0xFFFB_7185, background: 0xEE1F_0D18, panel: 0xF030_1524, text: 0xFFFF_E4E6 },
    ThemePalette { id: "nord", name: "Nord Frost", accent: 0xFF88_C0D0, background: 0xEE2E_3440, panel: 0xF03B_4252, text: 0xFFEC_EFF4 },
    ThemePalette { id: "dracula", name: "Dracula", accent: 0xFFBD_93F9, background: 0xEE28_2A36, panel: 0xF034_3746, text: 0xFFF8_F8F2 },
    ThemePalette { id: "monokai", name: "Monokai Pro", accent: 0xFFA6_E22E, background: 0xEE1E_1F1C, panel: 0xF027_2822, text: 0xFFF8_F8F2 },
    ThemePalette { id: "sakura", name: "Sakura Blossom", accent: 0xFFF4_72B6, background: 0xEE1F_121B, panel: 0xF02E_1A28, text: 0xFFFC_E7F3 },
];

/// Live client movement & mouse key state captured every tick.
#[derive(Debug, Clone, Copy, Default)]
pub struct MoveState {
    pub forward: f32,
    pub strafe: f32,
    pub jump: bool,
    pub sneak: bool,
    pub sprint: bool,
    pub forward_key: bool,
    pub backward_key: bool,
    pub left_key: bool,
    pub right_key: bool,
    pub mouse_left_down: bool,
    pub mouse_right_down: bool,
}

/// Weather override mode shared with `ServerHost` hooks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WeatherMode {
    Clear,
    Rain,
    Thunder,
}

/// Synchronized flags read by ServerHost / LoopContext / LevelRandomHost hooks.
#[derive(Debug, Clone, Copy)]
pub struct ServerFlags {
    pub nofall_active: bool,
    pub fullbright_active: bool,
    pub velocity_active: bool,
    pub velocity_h_scale: f64,
    pub velocity_v_scale: f64,
    pub reach_active: bool,
    pub reach_dist: f64,
    pub step_active: bool,
    pub step_height: f64,
    pub fly_enabled: bool,
    pub fly_speed: f32,
    pub criticals_active: bool,
    pub anti_hunger_active: bool,
    pub auto_respawn_active: bool,
    pub fast_break_active: bool,
    pub timer_active: bool,
    pub timer_speed: f32,
    pub time_override: Option<i64>,
    pub weather_override: Option<WeatherMode>,
}

impl Default for ServerFlags {
    fn default() -> Self {
        Self {
            nofall_active: false,
            fullbright_active: true,
            velocity_active: false,
            velocity_h_scale: 0.0,
            velocity_v_scale: 0.0,
            reach_active: false,
            reach_dist: 4.5,
            step_active: false,
            step_height: 1.25,
            fly_enabled: false,
            fly_speed: 0.12,
            criticals_active: false,
            anti_hunger_active: false,
            auto_respawn_active: false,
            fast_break_active: false,
            timer_active: false,
            timer_speed: 1.0,
            time_override: None,
            weather_override: None,
        }
    }
}

/// Cached ESP block entry discovered by the throttled block scanner.
#[derive(Debug, Clone, Copy)]
pub struct EspBlockEntry {
    pub pos: [i32; 3],
    pub color: u32,
    pub filled: bool,
    pub category: &'static str,
}

/// Latest combat/crosshair target snapshot displayed by `target_hud`.
#[derive(Debug, Clone)]
pub struct TargetSnapshot {
    pub entity_id: u32,
    pub name: String,
    pub health: f32,
    pub max_health: f32,
    pub distance: f64,
    pub updated_ms: u64,
}

/// Authoritative server-side metadata snapshot for an entity near the local player.
/// Bridges server-only Horizon APIs (`host.living`, `kind`, `classification`, `health`,
/// `alive`, `is_blocking`, armor, food, held item, and attack cooldown) to `ClientHost` hooks.
#[derive(Debug, Clone, Default)]
pub struct EntityInfoSnapshot {
    pub is_living: bool,
    pub is_player: bool,
    pub is_hostile: bool,
    pub alive: bool,
    pub health: f32,
    pub max_health: f32,
    pub is_blocking: bool,
    pub is_end_crystal: bool,
    pub kind_id: String,
    pub armor_points: u8,
    pub armor_pieces: u8,
    pub food_level: Option<i32>,
    pub held_item: String,
    pub gear_slots: [String; 6],
    pub cooldown_scale: f32,
    pub weapon_cooldown_sec: f32,
}

/// Authoritative server-side movement/combat snapshot for the local player.
/// Bridges server-only `EntityRef`/`PlayerRef` fields (`on_ground`, `is_in_water`,
/// `is_passenger`, `attack_strength_scale`, `food_level`, `armor_points`) to client tick hooks.
#[derive(Debug, Clone, Copy, Default)]
pub struct LocalServerSnapshot {
    pub on_ground: Option<bool>,
    pub is_in_water: bool,
    pub is_in_lava: bool,
    pub is_passenger: bool,
    pub attack_strength_scale: Option<f32>,
    pub food_level: Option<i32>,
    pub armor_points: u8,
    pub armor_pieces: u8,
    pub weapon_cooldown_sec: f32,
}

/// Returns vanilla armor defense points (0..=8) for an armor item registry ID.
pub fn armor_points_for_item_id(raw_id: &str) -> u8 {
    let id = raw_id.to_ascii_lowercase();
    if id.contains("netherite_helmet") || id.contains("diamond_helmet") {
        3
    } else if id.contains("netherite_chestplate") || id.contains("diamond_chestplate") {
        8
    } else if id.contains("netherite_leggings") || id.contains("diamond_leggings") {
        6
    } else if id.contains("netherite_boots") || id.contains("diamond_boots") {
        3
    } else if id.contains("iron_helmet")
        || id.contains("golden_helmet")
        || id.contains("chainmail_helmet")
        || id.contains("turtle_helmet")
    {
        2
    } else if id.contains("iron_chestplate") {
        6
    } else if id.contains("iron_leggings") {
        5
    } else if id.contains("iron_boots") {
        2
    } else if id.contains("chainmail_chestplate") || id.contains("golden_chestplate") {
        5
    } else if id.contains("chainmail_leggings") {
        4
    } else if id.contains("golden_leggings") {
        3
    } else if id.contains("leather_chestplate") {
        3
    } else if id.contains("leather_leggings") {
        2
    } else if id.contains("helmet") || id.contains("boots") || id.contains("chestplate") || id.contains("leggings") {
        1
    } else {
        0
    }
}

/// Returns vanilla attack cooldown duration (seconds) for the held weapon ID.
pub fn weapon_cooldown_seconds(raw_id: &str) -> f32 {
    let id = raw_id.to_ascii_lowercase();
    if id.contains("_sword") {
        0.625
    } else if id.contains("netherite_axe") || id.contains("diamond_axe") || id.contains("golden_axe") {
        1.00
    } else if id.contains("iron_axe") {
        1.11
    } else if id.contains("_axe") {
        1.25
    } else if id.contains("_pickaxe") {
        0.83
    } else if id.contains("_shovel") {
        1.00
    } else if id.contains("trident") {
        0.91
    } else if id.contains("mace") {
        1.67
    } else {
        0.25
    }
}

/// Formats a Minecraft registry item ID (e.g., `"minecraft:netherite_sword"`) into a crisp short display name.
pub fn pretty_item_name(raw_id: &str) -> String {
    let clean = raw_id.strip_prefix("minecraft:").unwrap_or(raw_id).trim();
    if clean.is_empty() || clean == "air" {
        return "Boş El".to_string();
    }
    match clean {
        "netherite_sword" => return "Netherite Kılıç".to_string(),
        "diamond_sword" => return "Elmas Kılıç".to_string(),
        "iron_sword" => return "Demir Kılıç".to_string(),
        "golden_sword" => return "Altın Kılıç".to_string(),
        "stone_sword" => return "Taş Kılıç".to_string(),
        "wooden_sword" => return "Tahta Kılıç".to_string(),
        "netherite_axe" => return "Netherite Balta".to_string(),
        "diamond_axe" => return "Elmas Balta".to_string(),
        "iron_axe" => return "Demir Balta".to_string(),
        "bow" => return "Yay".to_string(),
        "crossbow" => return "Arbalet".to_string(),
        "trident" => return "Üçlü Mızrak".to_string(),
        "mace" => return "Gürz".to_string(),
        "shield" => return "Kalkan".to_string(),
        "totem_of_undying" => return "Ölümsüzlük Totemi".to_string(),
        "ender_pearl" => return "Ender İncisi".to_string(),
        "end_crystal" => return "End Kristali".to_string(),
        "golden_apple" => return "Altın Elma".to_string(),
        "enchanted_golden_apple" => return "Büyülü Elma".to_string(),
        _ => {}
    }
    clean
        .split('_')
        .filter(|w| !w.is_empty())
        .map(|w| {
            let mut chars = w.chars();
            match chars.next() {
                Some(first) => format!("{}{}", first.to_ascii_uppercase(), chars.as_str()),
                None => String::new(),
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// Interactive ClickGUI screen state.
#[derive(Debug, Clone)]
pub struct GuiState {
    pub open: bool,
    pub active_category: ModuleCategory,
    pub expanded_module: Option<&'static str>,
    pub binding_module: Option<&'static str>,
    pub scroll_offset: f32,
    pub search_query: String,
    pub search_focused: bool,
    pub last_screen_size: [f32; 2],
    pub last_toggle_ms: u64,
    pub open_anim_ms: u64,
    /// Deferred screen action flushed by `src/lib.rs` AFTER dropping `global_state()` lock:
    /// `Some(true)` -> `host.mod_screen_open("dyton_pro")`, `Some(false)` -> `host.mod_screen_close("dyton_pro")`.
    pub pending_screen_action: Option<bool>,
    /// Delayed tick countdown before opening ClickGUI (used when invoked from `/dy` while Chat screen is closing).
    pub open_gui_delay_ticks: u8,
    /// Spotlight Quick Command Palette (`Ctrl+K`) open state, query, and highlighted index.
    pub palette_open: bool,
    pub palette_query: String,
    pub palette_selected: usize,
    /// Full-pane Smoked-Glass Schematic Browser & Building Bot Studio tab inside ClickGUI.
    pub schematic_browser_open: bool,
}

impl Default for GuiState {
    fn default() -> Self {
        Self {
            open: false,
            active_category: ModuleCategory::Combat,
            expanded_module: None,
            binding_module: None,
            scroll_offset: 0.0,
            search_query: String::new(),
            search_focused: false,
            last_screen_size: [1280.0, 720.0],
            last_toggle_ms: 0,
            open_anim_ms: 0,
            pending_screen_action: None,
            open_gui_delay_ticks: 0,
            palette_open: false,
            palette_query: String::new(),
            palette_selected: 0,
            schematic_browser_open: false,
        }
    }
}

/// Central thread-safe (via global `Mutex`) DYTON PRO+ v2.1 state shared across
/// core, ClickGUI, combat, movement, and render modules.
pub struct DytonState {
    pub modules: Vec<ModuleEntry>,
    pub active_theme: usize,
    pub active_preset: String,
    pub active_language: String,
    pub konami_stealth: bool,
    pub notifications: VecDeque<(String, u64)>,
    pub waypoints: Vec<(String, [f64; 3], u32)>,
    pub friends: Vec<String>,
    pub last_attack_ms: u64,
    pub hit_marker_until_ms: u64,
    pub last_target: Option<TargetSnapshot>,
    pub fps_samples: VecDeque<u64>,
    pub last_fps_frame_ms: u64,
    pub current_fps: u32,
    pub last_frame_delta_ms: f32,
    pub server_tps: f32,
    pub server_mspt: f64,
    pub last_cam_pos: Option<[f64; 3]>,
    pub last_cam_ms: u64,
    pub bps_speed: f64,
    pub move_state: MoveState,
    pub trail_points: VecDeque<[f64; 3]>,
    pub cached_esp_blocks: Vec<EspBlockEntry>,
    pub last_block_scan_tick: u64,
    pub client_tick_count: u64,
    pub server_tick_count: u64,
    pub local_player_entity_id: Option<u32>,
    pub local_player_uuid: Option<u128>,
    pub local_player_name: Option<String>,
    pub server_entity_cache: HashMap<u32, EntityInfoSnapshot>,
    pub local_server_snapshot: LocalServerSnapshot,
    pub local_held_item: String,
    pub local_gear_slots: [String; 6],
    pub local_totem_count: u32,
    pub local_on_fire: bool,
    pub freelook_yaw: f32,
    pub freelook_pitch: f32,
    pub freelook_initialized: bool,
    pub zoom_fov_current: f32,
    pub incoming_pearl_alert: Option<(f64, u64)>,
    pub w_tap_ticks_remaining: u8,
    pub jump_reset_ticks: u8,
    pub last_local_health: f32,
    pub fake_player_pos: Option<[f64; 3]>,
    pub crash_shield_recoveries: u32,
    /// Per-widget `(dx, dy)` user-dragged HUD offsets edited via live `hud_editor` and persisted in JSON.
    pub hud_offsets: HashMap<String, [f32; 2]>,
    pub last_chat_msg: String,
    pub last_chat_ms: u64,
    pub last_rotation: Option<[f32; 2]>,
    pub freecam_pos: Option<[f64; 3]>,
    pub freecam_yaw: f32,
    pub freecam_pitch: f32,
    pub auto_respawn_pending: bool,
    pub server_flags: ServerFlags,
    pub gui: GuiState,
    pub dirty_config: bool,
}

impl Default for DytonState {
    fn default() -> Self {
        Self::new()
    }
}

impl DytonState {
    pub fn new() -> Self {
        let mut modules = Vec::with_capacity(200);
        register_all_modules(&mut modules);
        let mut state = Self {
            modules,
            active_theme: 0,
            active_preset: "default".to_string(),
            active_language: "tr_tr".to_string(),
            konami_stealth: false,
            notifications: VecDeque::with_capacity(MAX_NOTIFICATIONS),
            waypoints: Vec::new(),
            friends: Vec::new(),
            last_attack_ms: 0,
            hit_marker_until_ms: 0,
            last_target: None,
            fps_samples: VecDeque::with_capacity(MAX_FPS_SAMPLES),
            last_fps_frame_ms: 0,
            current_fps: 60,
            last_frame_delta_ms: 16.6,
            server_tps: 20.0,
            server_mspt: 50.0,
            last_cam_pos: None,
            last_cam_ms: 0,
            bps_speed: 0.0,
            move_state: MoveState::default(),
            trail_points: VecDeque::with_capacity(MAX_TRAIL_POINTS),
            cached_esp_blocks: Vec::new(),
            last_block_scan_tick: 0,
            client_tick_count: 0,
            server_tick_count: 0,
            local_player_entity_id: None,
            local_player_uuid: None,
            local_player_name: None,
            server_entity_cache: HashMap::new(),
            local_server_snapshot: LocalServerSnapshot::default(),
            local_held_item: "Boş El".to_string(),
            local_gear_slots: Default::default(),
            local_totem_count: 0,
            local_on_fire: false,
            freelook_yaw: 0.0,
            freelook_pitch: 0.0,
            freelook_initialized: false,
            zoom_fov_current: 70.0,
            incoming_pearl_alert: None,
            w_tap_ticks_remaining: 0,
            jump_reset_ticks: 0,
            last_local_health: 20.0,
            fake_player_pos: None,
            crash_shield_recoveries: 0,
            hud_offsets: HashMap::new(),
            last_chat_msg: String::new(),
            last_chat_ms: 0,
            last_rotation: None,
            freecam_pos: None,
            freecam_yaw: 0.0,
            freecam_pitch: 0.0,
            auto_respawn_pending: false,
            server_flags: ServerFlags::default(),
            gui: GuiState::default(),
            dirty_config: false,
        };
        state.sync_server_flags();
        state
    }

    fn canonical_id(id: &str) -> &str {
        if id.eq_ignore_ascii_case("AutoMine") {
            "auto_mine"
        } else {
            id
        }
    }

    pub fn get_module(&self, id: &str) -> Option<&ModuleEntry> {
        let target = Self::canonical_id(id);
        self.modules.iter().find(|m| m.id.eq_ignore_ascii_case(target))
    }

    pub fn get_module_mut(&mut self, id: &str) -> Option<&mut ModuleEntry> {
        let target = Self::canonical_id(id);
        self.modules.iter_mut().find(|m| m.id.eq_ignore_ascii_case(target))
    }

    #[inline]
    pub fn is_enabled(&self, id: &str) -> bool {
        self.get_module(id).map(|m| m.enabled).unwrap_or(false)
    }

    pub fn get_bool(&self, mod_id: &str, key: &str, fallback: bool) -> bool {
        self.get_module(mod_id)
            .map(|m| m.get_bool(key, fallback))
            .unwrap_or(fallback)
    }

    pub fn get_float(&self, mod_id: &str, key: &str, fallback: f64) -> f64 {
        self.get_module(mod_id)
            .map(|m| m.get_float(key, fallback))
            .unwrap_or(fallback)
    }

    pub fn get_int(&self, mod_id: &str, key: &str, fallback: i64) -> i64 {
        self.get_module(mod_id)
            .map(|m| m.get_int(key, fallback))
            .unwrap_or(fallback)
    }

    pub fn get_color(&self, mod_id: &str, key: &str, fallback: u32) -> u32 {
        self.get_module(mod_id)
            .map(|m| m.get_color(key, fallback))
            .unwrap_or(fallback)
    }

    pub fn get_str<'a>(&'a self, mod_id: &str, key: &str, fallback: &'a str) -> &'a str {
        self.get_module(mod_id)
            .map(|m| m.get_str(key, fallback))
            .unwrap_or(fallback)
    }

    pub fn set_enabled(&mut self, id: &str, enabled: bool, now_ms: u64) -> bool {
        let mut label_opt: Option<&'static str> = None;
        let mut changed = false;
        if id.eq_ignore_ascii_case("self_test") && enabled {
            let mut seen = std::collections::HashSet::new();
            let unique_ok = self.modules.iter().all(|m| seen.insert(m.id));
            let count = self.modules.len();
            if let Some(m) = self.get_module_mut("self_test") {
                m.enabled = false;
            }
            self.push_notification(
                format!(
                    "Öz-Doğrulama: {count}/{count} modül {}",
                    if unique_ok && count == 200 { "BAŞARILI" } else { "UYARI" }
                ),
                now_ms,
            );
            return true;
        }
        if id.eq_ignore_ascii_case("backup_restore") && enabled {
            let dir = std::env::var("HOME")
                .or_else(|_| std::env::var("USERPROFILE"))
                .map(std::path::PathBuf::from)
                .unwrap_or_else(|_| std::path::PathBuf::from("."))
                .join(".local/share/horizon/dyton_backups");
            let _ = std::fs::create_dir_all(&dir);
            let dst = dir.join(format!("dyton_backup_{now_ms}.json"));
            let _ = crate::config::save_to_disk(self);
            let src = std::env::var("HOME")
                .or_else(|_| std::env::var("USERPROFILE"))
                .map(std::path::PathBuf::from)
                .unwrap_or_else(|_| std::path::PathBuf::from("."))
                .join(".local/share/horizon/dyton_pro.json");
            let ok = std::fs::copy(&src, &dst).is_ok();
            if let Some(m) = self.get_module_mut("backup_restore") {
                m.enabled = false;
            }
            self.push_notification(
                if ok {
                    format!("Yedek alındı: dyton_backup_{now_ms}.json")
                } else {
                    "Yedekleme başarısız (önce ayar kaydedin)".to_string()
                },
                now_ms,
            );
            return true;
        }
        if id.eq_ignore_ascii_case("cloud_export") && enabled {
            let dst = std::env::var("HOME")
                .or_else(|_| std::env::var("USERPROFILE"))
                .map(std::path::PathBuf::from)
                .unwrap_or_else(|_| std::path::PathBuf::from("."))
                .join(".local/share/horizon/dyton_export.json");
            let _ = crate::config::save_to_disk(self);
            let src = std::env::var("HOME")
                .or_else(|_| std::env::var("USERPROFILE"))
                .map(std::path::PathBuf::from)
                .unwrap_or_else(|_| std::path::PathBuf::from("."))
                .join(".local/share/horizon/dyton_pro.json");
            let ok = std::fs::copy(&src, &dst).is_ok();
            if let Some(m) = self.get_module_mut("cloud_export") {
                m.enabled = false;
            }
            self.push_notification(
                if ok {
                    "Ayarlar dyton_export.json olarak dışa aktarıldı".to_string()
                } else {
                    "Dışa aktarım başarısız".to_string()
                },
                now_ms,
            );
            return true;
        }
        if id.eq_ignore_ascii_case("panic_mode") && enabled {
            for m in &mut self.modules {
                match m.category {
                    ModuleCategory::Combat
                    | ModuleCategory::Movement
                    | ModuleCategory::Render
                    | ModuleCategory::Vfx
                    | ModuleCategory::Player
                    | ModuleCategory::World => {
                        m.enabled = false;
                    }
                    _ => {}
                }
                if m.id == "panic_mode" {
                    m.enabled = false;
                }
            }
            self.dirty_config = true;
            self.sync_server_flags();
            self.push_notification("PANIC: Tüm aktif modüller kapatıldı!".to_string(), now_ms);
            return true;
        }
        if let Some(m) = self.get_module_mut(id) {
            if m.enabled != enabled {
                m.enabled = enabled;
                changed = true;
                label_opt = Some(m.name);
            }
            let mid = m.id;
            if mid == "konami_stealth" {
                self.konami_stealth = enabled;
            }
            if mid == "fake_player" && !enabled {
                self.fake_player_pos = None;
            }
        } else {
            return false;
        }
        if changed {
            self.dirty_config = true;
            self.sync_server_flags();
            let mod_notify = self.get_bool(id, "notify", true);
            if self.is_enabled("notifications") && mod_notify {
                if let Some(name) = label_opt {
                    self.push_notification(
                        format!("{name}: {}", if enabled { "AÇIK" } else { "KAPALI" }),
                        now_ms,
                    );
                }
            }
        }
        true
    }

    /// Resets all 120 modules, settings, keybinds, theme, and preset back to factory defaults.
    pub fn reset_to_defaults(&mut self, now_ms: u64) {
        let mut fresh = Vec::with_capacity(132);
        register_all_modules(&mut fresh);
        self.modules = fresh;
        self.active_theme = 0;
        self.active_preset = "default".to_string();
        self.active_language = "tr_tr".to_string();
        self.konami_stealth = false;
        self.dirty_config = true;
        self.sync_server_flags();
        self.push_notification("Fabrika ayarları geri yüklendi", now_ms);
    }

    pub fn toggle_module(&mut self, id: &str, now_ms: u64) -> Option<bool> {
        let next = !self.is_enabled(id);
        if self.set_enabled(id, next, now_ms) {
            Some(next)
        } else {
            None
        }
    }

    pub fn enabled_count(&self) -> usize {
        self.modules.iter().filter(|m| m.enabled).count()
    }

    pub fn current_theme(&self) -> ThemePalette {
        THEMES[self.active_theme % THEMES.len()]
    }

    pub fn set_theme(&mut self, id_or_name: &str) -> bool {
        if let Some(idx) = THEMES.iter().position(|t| {
            t.id.eq_ignore_ascii_case(id_or_name) || t.name.eq_ignore_ascii_case(id_or_name)
        }) {
            self.active_theme = idx;
            self.dirty_config = true;
            return true;
        }
        false
    }

    pub fn cycle_theme(&mut self, now_ms: u64) -> ThemePalette {
        self.active_theme = (self.active_theme + 1) % THEMES.len();
        self.dirty_config = true;
        let theme = self.current_theme();
        self.push_notification(format!("Tema: {}", theme.name), now_ms);
        theme
    }

    pub fn push_notification(&mut self, msg: impl Into<String>, now_ms: u64) {
        if self.notifications.len() >= MAX_NOTIFICATIONS {
            self.notifications.pop_front();
        }
        self.notifications.push_back((msg.into(), now_ms));
    }

    pub fn prune_notifications(&mut self, now_ms: u64, ttl_ms: u64) {
        while let Some((_, ts)) = self.notifications.front() {
            if now_ms.saturating_sub(*ts) > ttl_ms {
                self.notifications.pop_front();
            } else {
                break;
            }
        }
    }

    pub fn is_friend(&self, name: &str) -> bool {
        self.friends.iter().any(|f| f.eq_ignore_ascii_case(name))
    }

    pub fn toggle_friend(&mut self, name: &str) -> bool {
        if let Some(idx) = self.friends.iter().position(|f| f.eq_ignore_ascii_case(name)) {
            self.friends.remove(idx);
            self.dirty_config = true;
            false
        } else {
            self.friends.push(name.to_string());
            self.dirty_config = true;
            true
        }
    }

    pub fn add_waypoint(&mut self, name: String, pos: [f64; 3], color: u32) {
        if let Some(existing) = self
            .waypoints
            .iter_mut()
            .find(|(n, _, _)| n.eq_ignore_ascii_case(&name))
        {
            existing.1 = pos;
            existing.2 = color;
        } else {
            self.waypoints.push((name, pos, color));
        }
        self.dirty_config = true;
    }

    pub fn remove_waypoint(&mut self, name: &str) -> bool {
        if let Some(idx) = self
            .waypoints
            .iter()
            .position(|(n, _, _)| n.eq_ignore_ascii_case(name))
        {
            self.waypoints.remove(idx);
            self.dirty_config = true;
            true
        } else {
            false
        }
    }

    /// Updates rolling FPS estimate from frame timestamps (`host.millis()`).
    pub fn record_frame(&mut self, now_ms: u64) {
        if self.last_fps_frame_ms > 0 && now_ms > self.last_fps_frame_ms {
            let dt = (now_ms - self.last_fps_frame_ms).min(1000);
            if self.fps_samples.len() >= MAX_FPS_SAMPLES {
                self.fps_samples.pop_front();
            }
            self.fps_samples.push_back(dt);
            let sum: u64 = self.fps_samples.iter().sum();
            if sum > 0 {
                let avg_ms = sum as f64 / self.fps_samples.len() as f64;
                self.last_frame_delta_ms = avg_ms as f32;
                self.current_fps = (1000.0 / avg_ms).round().clamp(1.0, 9999.0) as u32;
            }
        }
        self.last_fps_frame_ms = now_ms;
    }

    /// Updates horizontal blocks-per-second (BPS) speed from camera/player world position deltas.
    pub fn record_camera_pos(&mut self, pos: [f64; 3], now_ms: u64) {
        if let Some(prev) = self.last_cam_pos {
            let dt_ms = now_ms.saturating_sub(self.last_cam_ms);
            if dt_ms >= 50 {
                let dx = pos[0] - prev[0];
                let dz = pos[2] - prev[2];
                let horiz = (dx * dx + dz * dz).sqrt();
                let inst_bps = horiz / (dt_ms as f64 / 1000.0);
                if inst_bps.is_finite() && inst_bps < 200.0 {
                    self.bps_speed = self.bps_speed * 0.7 + inst_bps * 0.3;
                }
                self.last_cam_pos = Some(pos);
                self.last_cam_ms = now_ms;
            }
        } else {
            self.last_cam_pos = Some(pos);
            self.last_cam_ms = now_ms;
        }
    }

    /// Appends a trail breadcrumb if moved at least `0.25` blocks from the last point.
    pub fn push_trail_point(&mut self, pos: [f64; 3]) {
        if let Some(last) = self.trail_points.back() {
            let dx = pos[0] - last[0];
            let dy = pos[1] - last[1];
            let dz = pos[2] - last[2];
            if dx * dx + dy * dy + dz * dz < 0.0625 {
                return;
            }
        }
        if self.trail_points.len() >= MAX_TRAIL_POINTS {
            self.trail_points.pop_front();
        }
        self.trail_points.push_back(pos);
    }

    /// Recomputes `server_flags` from current module states and typed settings.
    pub fn sync_server_flags(&mut self) {
        let time_override = if self.is_enabled("time_changer") {
            Some(self.get_int("time_changer", "time", 6000))
        } else {
            None
        };

        let weather_override = if self.is_enabled("no_weather") {
            Some(WeatherMode::Clear)
        } else if self.is_enabled("weather_control") {
            match self.get_str("weather_control", "weather", "clear") {
                "rain" => Some(WeatherMode::Rain),
                "thunder" => Some(WeatherMode::Thunder),
                _ => Some(WeatherMode::Clear),
            }
        } else {
            None
        };

        let reach_on = self.is_enabled("reach");
        let aura_on = self.is_enabled("kill_aura");
        let reach_base = if reach_on {
            self.get_float("reach", "distance", 4.5).clamp(3.0, 6.5)
        } else {
            3.0
        };
        let aura_range = if aura_on {
            self.get_float("kill_aura", "range", 4.2).clamp(3.0, 6.5)
        } else {
            3.0
        };
        let effective_reach = reach_base.max(aura_range);

        self.server_flags = ServerFlags {
            nofall_active: self.is_enabled("no_fall"),
            fullbright_active: self.is_enabled("fullbright"),
            velocity_active: self.is_enabled("velocity"),
            velocity_h_scale: self.get_float("velocity", "horizontal", 0.0).clamp(0.0, 1.0),
            velocity_v_scale: self.get_float("velocity", "vertical", 0.0).clamp(0.0, 1.0),
            reach_active: reach_on || aura_on,
            reach_dist: effective_reach,
            step_active: self.is_enabled("step"),
            step_height: self.get_float("step", "height", 1.25).clamp(0.6, 2.5),
            fly_enabled: self.is_enabled("fly"),
            fly_speed: self.get_float("fly", "speed", 0.12).clamp(0.04, 0.5) as f32,
            criticals_active: self.is_enabled("criticals"),
            anti_hunger_active: self.is_enabled("anti_hunger"),
            auto_respawn_active: self.is_enabled("auto_respawn"),
            fast_break_active: self.is_enabled("fast_break"),
            timer_active: self.is_enabled("timer"),
            timer_speed: self.get_float("timer", "speed", 1.25).clamp(0.25, 4.0) as f32,
            time_override,
            weather_override,
        };
    }
}

fn register_all_modules(out: &mut Vec<ModuleEntry>) {
    let specs: &[(ModuleCategory, &[(&str, &str, &str, bool)])] = &[
        (
            ModuleCategory::Combat,
            &[
                ("kill_aura", "Kılıç Aurası", "Menzildeki hedeflere otomatik yönelir ve saldırır", false),
                ("velocity", "Geri Tepme Koruması", "Alınan geri tepmeyi yatay/dikey ölçekler", false),
                ("criticals", "Kritik Vuruş", "Saldırı anında kritik vuruş uygular", false),
                ("reach", "Uzanma Menzili", "Varlık ve blok etkileşim menzilini genişletir", false),
                ("auto_totem", "Otomatik Totem", "Sol elde Ölümsüzlük Totemi tutar", false),
                ("shield_breaker", "Kalkan Kırıcı", "Kalkan açan hedefe balta ile vurur", false),
                ("aim_assist", "Nişan Yardımcısı", "Bakış açısını yumuşakça hedefe hizalar", false),
                ("trigger_bot", "Tetik Botu", "Nişangâh üzerindeki hedefe otomatik vurur", false),
                ("crystal_aura", "Kristal Aurası", "End kristallerini yerleştirir ve patlatır", false),
                ("surround", "Ayak Çevreleme", "Oyuncunun etrafını obsidyen ile kapatır", false),
                ("bow_aimbot", "Yay Nişancısı", "Balistik yörünge hesaplayarak ok nişanı alır", false),
                ("anchor_aura", "Çapa Aurası", "Yeniden doğma çapası döngüsünü yönetir", false),
                ("pvp_bot", "Otonom PvP Botu", "Dairesel strafe, kalkan kırma, W-Tap, gapple/pot ve 3B taktik botu", false),
                ("w_tap", "W-Tap Sprint Reset", "Her vuruştan sonra 2 tick ileri bırakıp ekstra geri tepme verir", false),
                ("auto_pot", "Otomatik İksir", "Can eşik altına düştüğünde sıcak çubuktan iyileştirme iksiri atar", false),
                ("combat_log", "PvP Maç Özeti", "Canlı düello istatistikleri (hasar, kritik, CPS, totem) ve rapor kaydı", true),
                ("hitboxes", "Geniş Hitbox", "Hedef ray-AABB seçim zarfını genişletir", false),
                ("auto_weapon", "Otomatik Silah", "Saldırı anında sıcak çubuktaki en güçlü kılıca/baltaya geçer", false),
                ("auto_gapple", "Otomatik Altın Elma", "Can düştüğünde otomatik Altın Elma yer", false),
                ("auto_shield", "Otomatik Kalkan", "Yakın tehdit algılandığında sol el kalkanını kaldırır", false),
                ("self_trap", "Kendini Kapatma", "Kristal PvP için baş ve ayak çevresine obsidyen kafes kurar", false),
            ],
        ),
        (
            ModuleCategory::Movement,
            &[
                ("fly", "Uçuş", "3B WASD+Space+Shift uçuş ve dikey süzülme", false),
                ("speed", "Hız", "W/A/S/D yönlü yatay hızlanma sağlar", false),
                ("step", "Basamak Atlama", "Blok basamaklarını zıplamadan çıkar", false),
                ("no_fall", "Düşme Koruması", "Düşme hasarını sunucu/istemci tarafında iptal eder", false),
                ("scaffold", "Otomatik Köprü", "Ayak altına otomatik blok yerleştirir", false),
                ("boat_steer", "Tekne Kontrolü", "Binek araç ve tekne hızını doğrudan yönetir", false),
                ("sprint", "Otomatik Koşu", "İleri hareket ederken koşuyu aktif tutar", true),
                ("auto_walk", "Otomatik Yürüyüş", "Kesintisiz ileri yürüyüş sağlar", false),
                ("safe_walk", "Güvenli Yürüyüş", "Blok kenarlarında otomatik eğilerek düşmeyi önler", false),
                ("freecam", "Serbest Kamera", "Kamerayı bedenden bağımsız hareket ettirir", false),
                ("jesus", "Su Üstü Yürüyüş", "Su ve lav yüzeyinde batmadan yürür", false),
                ("spider", "Duvar Tırmanışı", "Katı duvarlara bakarak yukarı tırmanır", false),
                ("auto_jump_reset", "Zıplama Reset", "Hasar alındığında otomatik zıplayarak geri tepmeyi keser", false),
                ("keep_sprint", "Koşu Koruma", "Saldırı anında koşunun bozulmasını engeller", false),
                ("sprint_jump", "Otomatik BunnyHop", "İleri koşarken yerdeyken ritmik zıplar", false),
                ("high_jump", "Yüksek Zıplama", "Zıplama dikey ivmesini artırır", false),
                ("long_jump", "Uzun Zıplama", "Zıplarken ileri hız patlaması ekler", false),
                ("no_slow", "Yavaşlama Önleyici", "Eşya kullanırken veya eğilirken hareket hızını korur", false),
                ("air_jump", "Havada Zıplama", "Havadayken tekrar zıplamana izin verir", false),
            ],
        ),
        (
            ModuleCategory::Render,
            &[
                ("esp_overlay", "ESP Kaplama", "Varlıkların etrafında 3B GPU kutu ve iz çizer", false),
                ("fullbright", "Tam Parlaklık", "Gece Görüşü ve sis uzaklaştırma ile karanlığı kaldırır", true),
                ("ore_esp", "Maden ESP", "Elmas, zümrüt, altın ve antik kalıntı madenlerini gösterir", false),
                ("chest_esp", "Sandık ESP", "Sandık, varil, ender sandığı ve shulker kutularını vurgular", false),
                ("end_portal_esp", "Portal ESP", "End ve Nether portal çerçevelerini gösterir", false),
                ("xray", "X-Ray Görünümü", "Değerli cevherleri duvar arkasından vurgular", false),
                ("trails", "Hareket İzi", "Oyuncu arkasında parlayan 3B iz şeridi bırakır", false),
                ("world_theme", "Dünya Teması", "Sis ve atmosfer renklerini özelleştirir", false),
                ("fov_modifier", "Görüş Açısı (FOV)", "Dinamik FOV çarpanını uygular", false),
                ("block_highlight", "Blok Vurgulama", "Bakılan bloğun 12 ayrıtını 3B çizer", true),
                ("waypoints", "Yol Noktaları", "Kaydedilen koordinatlara 3B ışık sütunu çizer", false),
                ("no_weather", "Hava Temizleyici", "Yağmur, fırtına ve su altı sisini temizler", false),
                ("mob_esp", "Canavar ESP", "Yalnızca düşman mobların etrafına 3B kutu çizer", false),
                ("item_esp", "Eşya ESP+", "Yerdeki eşyaları parlayan 3B kutu ile vurgular", false),
                ("tracers", "Hedef Çizgileri", "Nişangâhtan oyunculara/moblara 3B iz çizgisi çeker", false),
                ("breadcrumbs", "Ekmek Kırıntısı", "Yürüdüğün yolu 3B nokta izleriyle uzun süre gösterir", false),
                ("search_esp", "Özel Blok Arama", "Belirlenen blok türünü 3B neon kutuyla işaretler", false),
            ],
        ),
        (
            ModuleCategory::Vfx,
            &[
                ("custom_font", "Özel Font", "Anti-aliased Inter / Mono özel client yazı tipini etkinleştirir", true),
                ("china_hat", "Çin Şapkası", "Baş üstünde dönen gradyan 3B koni şapka (Corz / Expensive)", true),
                ("jump_circles", "Zıplama Halkası", "Zıpladığınızda zeminde genişleyen neon halka ve rünler çizer", true),
                ("target_esp", "Hedef VFX", "Kilitli hedefin etrafında dönen Soul Orbit / Halo / Marker efekti", true),
                ("hit_particles", "Vuruş Parçacıkları", "Her vuruşta hedeften 3B kıvılcım, yıldız ve küp saçar", true),
                ("kill_effects", "Ölüm Efektleri", "Hedef öldüğünde 3B neon yıldırım veya ruh patlaması oluşturur", false),
                ("halo_ring", "Melek Halesi", "Baş üstünde süzülen parlayan melek halesi veya taç çizer", false),
                ("player_wings", "3B Kanatlar", "Sırtta hareketle çırpınan siber / melek / ejderha kanatları", false),
                ("orbit_aura", "Yörünge Aurası", "Karakterin etrafında dönen enerji küreleri veya DNA sarmalı", false),
                ("world_particles", "Dünya Parçacıkları", "Çevrede süzülen ateş böceği, kar, sakura veya kor parçacıkları", false),
                ("ribbon_trail", "Şerit İzi", "Oyuncu arkasında akışkan 3B dikey gradyan neon şerit bırakır", false),
                ("footstep_rings", "Adım Halkaları", "Yürürken ve koşarken ayak altında neon dalga halkaları oluşturur", false),
                ("custom_sky", "Özel Gökyüzü", "Corz tarzı soluk voksel Kuzey Işıkları, Satürn, Kara Delik ve Nebula", true),
                ("pearl_predict", "İnci Yörüngesi", "Corz tarzı Ender İnci / Yay / Üç Dişli Mızrak 3B uçuş yayı ve iniş karesi", true),
                ("hole_esp", "Güvenli Çukur ESP", "Corz PvP Obsidyen/Katman Kayası 1x1 güvenli çukurları vurgular", false),
                ("head_cosmetic", "Baş Aksesuarı", "Blender kare Şeytan Boynuzu, Kedi Kulağı ve Siber Vizör", false),
                ("voxel_pet", "Uçan Küp Pet", "Omzunun yanında süzülen soluk Blender Minecraft küp yoldaşı", false),
                ("loot_esp", "Ganimet ESP", "Corz tarzı yerdeki düşmüş eşyaları soluk kare çerçeveyle gösterir", false),
                ("spotify_hud", "Spotify HUD", "Linux MPRIS/Spotify çalan parça kartı (DYTON Smoked-Obsidian)", false),
                ("spawner_finder", "Spawner Bulucu", "Yakındaki spawnerlara 3B neon kutu, ışık sütunu ve etiket çizer", false),
                ("pearl_catch", "İnci Alarmı", "Yakınınıza düşecek Ender İncisi için 3B tehlike halkası ve alarm", false),
                ("heat_color", "Isı Rengi ESP", "Varlıkları canlı sağlık oranına göre yeşilden kırmızıya vurgular", false),
                ("totem_counter", "Totem Sayacı", "Envanter ve sol eldeki Totem sayısını piksel ikonla gösterir", false),
                ("freelook", "Serbest Bakış", "Karakterin yönünü bozmadan kamerayı 360° özgürce döndürür", false),
                ("capes_library", "Pelerin Kütüphanesi", "Sırtta hareketle dalgalanan 3B fiziksel DYTON pelerinleri", false),
                ("custom_flame", "Özel Alev PvP", "Yanarken ekranı kaplayan alev yerine alçak profil DYTON şeridi çizer", false),
                ("zoom", "Optik Yakınlaştırma", "Yumuşak geçişli optik kamera yakınlaştırması (FOV Zoom)", false),
                ("hand_glow", "El Parıltısı", "Eldeki silah/eşyaya DYTON prizma enerji aurası ve inceleme kartı ekler", false),
                ("audio_reactive", "Müzik Reaktif VFX", "Linux sistem sesini/basını okuyup 3B VFX ve HUD'u ritme göre nabızlandırır", false),
                ("ghost_replay", "Hayalet Yarışçı", "Hareketini kaydeder (/dy rec) ve 3B hayalet klonunu oynatır", false),
                ("cinematic_cam", "Sinematik Kamera", "Catmull-Rom spline ile ReplayMod tarzı akıcı 3B kamera (/dy cam)", false),
                ("damage_numbers", "Hasar Sayıları", "Vuruşlarda hedef üstünde yüzen hasar etiketi gösterir", false),
                ("totem_pop_vfx", "Totem Patlama VFX", "Totem patladığında genişleyen 3B altın-zümrüt şok dalgası çizer", false),
                ("crosshair_aura", "Nişangâh Aurası", "Nişangâh etrafında müzik bası ve bekleme süresine göre dönen halka", false),
                ("rain_glow", "Atmosfer Parıltısı", "Dünya sisini canlı neon siber tona boyar", false),
            ],
        ),
        (
            ModuleCategory::Player,
            &[
                ("player_esp", "Oyuncu ESP", "Oyuncuları ve tek oyunculuda mobları 3B kutuyla çizer", false),
                ("nametags", "İsim Etiketleri", "Varlıkların üzerinde sağlık ve mesafe etiketi gösterir", false),
                ("chams", "Chams Vurgusu", "Varlıkları yarı saydam dolgulu 3B kutu ile boyar", false),
                ("fast_place", "Hızlı Yerleştirme", "Blok koyma bekleme süresini hızlandırır", false),
                ("auto_tool", "Otomatik Alet", "Kırılan bloğa en uygun aleti sıcak çubuktan seçer", false),
                ("inv_cleaner", "Envanter Temizleyici", "Gereksiz eşyaları otomatik ayıklar", false),
                ("auto_armor", "Otomatik Zırh", "En yüksek korumalı zırhı giyer", false),
                ("auto_eat", "Otomatik Beslenme", "Açlık düştüğünde sıcak çubuktan yiyecek yer", false),
                ("no_rotate", "Rotasyon Kilidi", "Ani kafa çevirme geri dönüşlerini korur", false),
                ("anti_hunger", "Açlık Koruyucu", "Açlık ve bitkinlik kaybını önler", false),
                ("gear_manager", "Zırh & Kit Yöneticisi", "Eksik/kırılan zırh uyarısı ve otomatik yedek zırh", true),
                ("fish_bot", "Otonom Balıkçı", "Şamandıra batışını yakalayıp otomatik balık ve XP kasar", false),
                ("auto_drop", "Otomatik Eşya Atma", "Seçili çöp eşyaları periyodik olarak temizler", false),
                ("auto_repair", "Otomatik Mending", "Hasarlı zırh/eşyayı XP toplarken otomatik öne alır", false),
                ("no_push", "İtilme Koruması", "Varlık ve su itmesini iptal eder", false),
                ("reach_place", "Uzak Blok Koyma", "Blok yerleştirme etkileşim menzilini genişletir", false),
            ],
        ),
        (
            ModuleCategory::World,
            &[
                ("nuker", "Alan Kazıcı", "Çevredeki blokları otomatik kırar", false),
                ("timer", "Zaman Çarpanı", "Sunucu tick hızını ölçekler", false),
                ("auto_build", "Otomatik İnşa", "Şematik (.schem/.litematic/.nbt), 8 hazır farm ve şekil inşa botu", false),
                ("block_esp", "Blok ESP", "Seçili blok türlerini 3B çerçeve ile gösterir", false),
                ("structure_esp", "Yapı ESP", "Spawner ve önemli yapı bloklarını işaretler", false),
                ("time_changer", "Zaman Değiştirici", "Dünya saatini (gündüz/gece) sabitler", false),
                ("weather_control", "Hava Kontrolü", "Dünya hava durumunu (açık/yağmur/fırtına) ayarlar", false),
                ("auto_farm", "Otomatik Tarım", "Olgun ekinleri hasat eder", false),
                ("auto_mine", "Otomatik Madenci", "Öndeki blokları otomatik kazar", false),
                ("liquid_interact", "Sıvı Yerleştirici", "Sıvı yüzeylerini hedeflenebilir yapar", false),
                ("fast_break", "Hızlı Kırma", "Blok kırmayı hızlandırır", false),
                ("lawn_mower", "Çim Temizleyici", "Uzun ot ve çiçekleri otomatik temizler", false),
                ("path_bot", "3B A* Yol Bulucu", "Baritone tarzı /dy goto X Y Z ve /dy mine <cevher> otonom yol bulucu", false),
                ("scaffold_tower", "Otomatik Kule", "Space basılıyken ayak altına hızla blok koyup yükselir", false),
                ("auto_tunnel", "Otomatik Tünel", "Önünde düz 1x2 maden tüneli kazar", false),
                ("auto_torch", "Otomatik Meşale", "Yürürken belirli aralıklarla ayak altına meşale koyar", false),
                ("tree_feller", "Ağaç Kesici", "Kırılan ağacın üst gövde kütüklerini otomatik temizler", false),
                ("scaffold_safe", "Güvenli Köprü", "Köprü kurarken blok kenarından düşmeyi engeller", false),
            ],
        ),
        (
            ModuleCategory::Misc,
            &[
                ("anti_afk", "AFK Önleyici", "Periyodik mikro hareket ve dönüşle atılmayı önler", false),
                ("fake_player", "Sahte Oyuncu", "Test amaçlı 3B holografik oyuncu klonu oluşturur", false),
                ("middle_click_friend", "Orta Tık Dost", "Orta tıklanan oyuncuyu dost listesine ekler", true),
                ("chat_suffix", "Sohbet İmzası", "Mesaj sonuna DYTON PRO+ imzası ekler", false),
                ("auto_respawn", "Otomatik Doğuş", "Ölüm ekranını beklemeden yeniden doğar", false),
                ("name_protect", "İsim Gizleyici", "Ekranda oyuncu adını maskeler", false),
                ("discord_rpc", "Discord RPC", "Linux Discord IPC soketi üzerinden canlı durum yayınlar", false),
                ("sound_locator", "Ses Konumlayıcı", "Patlama ve tehlike seslerinin yönünü 2B/3B gösterir", false),
                ("portal_chat", "Portal Sohbeti", "Nether portalı içindeyken sohbeti açık tutar", true),
                ("anti_spam", "Spam Filtresi", "Tekrarlayan sohbet mesajlarını gruplar", true),
                ("afk_alerts", "AFK Güvenlik Uyarısı", "Oyuncu yaklaşınca Linux masaüstü bildirimi (notify-send) gönderir", false),
                ("auto_gg", "Otomatik GG", "Düello bitiminde otomatik GG bildirimi gönderir", false),
                ("auto_excuse", "Hızlı Mesaj", "Ölüm sonrası özelleştirilebilir hızlı mesaj hazırlar", false),
                ("death_coords", "Ölüm Koordinatı", "Öldüğün yeri otomatik waypoint olarak kaydeder", false),
                ("auto_screenshot", "Anlık Kayıt", "Totem patlaması veya zaferde otomatik durum kaydı alır", false),
            ],
        ),
        (
            ModuleCategory::Hud,
            &[
                ("watermark", "Filigran", "DYTON PRO+ v2.1 Horizon Rust başlığını gösterir", true),
                ("array_list", "Aktif Modüller", "Açık modülleri sağ üstte genişliğe göre sıralar", true),
                ("coords_hud", "Koordinatlar", "X/Y/Z, yön ve Nether karşılıklarını çizer", true),
                ("fps_hud", "FPS Sayacı", "Gerçek kare hızını gösterir", true),
                ("armor_hud", "Zırh Durumu", "Kuşanılan zırh dayanıklılığını gösterir", true),
                ("target_hud", "Hedef Paneli", "Hedefin isim ve sağlık kartını çizer", true),
                ("radar_hud", "2B Radar", "Çevredeki varlıkları mini radarda gösterir", false),
                ("keystrokes_hud", "Tuş Göstergesi", "W/A/S/D/Space basım durumunu canlı çizer", true),
                ("ping_hud", "Gecikme (Ping)", "Sunucu gecikmesini milisaniye olarak gösterir", false),
                ("tps_hud", "TPS Ölçer", "Sunucu saniye başı tick hızını gösterir", true),
                ("speed_meter", "Hız Ölçer", "Anlık blok/saniye (BPS) hızını çizer", true),
                ("inventory_hud", "Envanter Önizleme", "Ana envanter slotlarını ekranda gösterir", false),
                ("minimap_hud", "Canlı Mini-Harita", "Gerçek blok renkli kuşbakışı mini-harita (oyuncu, spawner ve waypoint)", false),
                ("sys_graph_hud", "Sistem & FPS Grafiği", "Canlı FPS eğri grafiği ve Linux RAM/CPU kullanımı", false),
                ("clock_hud", "Saat & Oturum", "Canlı saat ve oyun süresi göstergesi", false),
                ("biome_hud", "Pusula Şeridi", "Ekran üstünde kayan PUBG/Corz tarzı 360° pusula şeridi", false),
                ("cps_hud", "CPS Sayacı", "Canlı sol tık CPS ve zirve CPS kutusu", false),
                ("potion_hud", "Durum Rozetleri", "Aktif hayatta kalma durumlarını (Ateş, Su, Zırh, Totem) gösterir", false),
            ],
        ),
        (
            ModuleCategory::Ui,
            &[
                ("click_gui", "ClickGUI", "RShift/Insert ile açılan 12 temalı etkileşimli menü", true),
                ("theme_engine", "Tema Motoru", "Midnight Cyan dahil 12 renk paletini yönetir", true),
                ("hud_editor", "HUD Düzenleyici", "HUD bileşenlerinin konumlarını ayarlar", false),
                ("command_palette", "Komut Paleti", "/dy ve .dy komutlarını işler", true),
                ("notifications", "Bildirimler", "Modül değişimlerini sağ altta gösterir", true),
                ("crosshair_plus", "Özel Nişangâh", "Dinamik geri bildirimli nişangâh çizer", false),
                ("hit_marker", "İsabet İşaretçisi", "Vuruş anında nişangâhta X efekti gösterir", true),
                ("tooltips", "Ayar İpuçları", "Modül açıklamalarını fare üzerinde gösterir", true),
                ("blur_background", "Arka Plan & Video", "Cyberpunk videosu, canlı sahneler ve özel resim/video arka plan düzenleyici", true),
                ("grid_snap", "Izgara Hizalama", "Panelleri piksel ızgarasına hizalar", true),
                ("animations", "Akıcı Animasyonlar", "Panel ve bildirim geçişlerini yumuşatır", true),
                ("logo_widget", "Logo Bileşeni", "DYTON PRO+ rozetini çizer", true),
                ("rainbow_ui", "Gökkuşağı Arayüz", "HUD ve ClickGUI vurgu rengini akıcı şekilde döndürür", false),
                ("compact_gui", "Kompakt Menü", "Küçük ekranlar için daha sıkı ClickGUI kart düzeni", false),
            ],
        ),
        (
            ModuleCategory::Config,
            &[
                ("preset_manager", "Preset Yöneticisi", "6 hazır profili (pvp, anarchy, builder vb.) uygular", true),
                ("auto_save", "Otomatik Kayıt", "Değişiklikleri dyton_pro.json dosyasına saklar", true),
                ("keybind_profiles", "Tuş Profilleri", "Tuş atamalarını çakışmasız yönetir", true),
                ("i18n_language", "Dil Yöneticisi", "6 dil (TR/EN/RU/DE/FR/UK) arasında geçiş yapar", true),
                ("cloud_export", "Kod Dışa Aktarım", "Yapılandırmayı tek satır JSON olarak dışa aktarır", false),
                ("backup_restore", "Yedekleme", "Yapılandırma dosyalarını geri yükler", true),
                ("friend_manager", "Dost Listesi", "Savaş modüllerinin vurmayacağı oyuncuları tutar", true),
                ("macro_engine", "Makro Motoru", "Tek tuşla çoklu komut dizisi çalıştırır", false),
                ("waypoint_store", "Nokta Kaydedici", "Dünya yol noktalarını diske yazar", true),
                ("search_blocks", "Blok Filtresi", "BlockESP için aranacak blok listesini yönetir", true),
                ("xray_blocks", "XRay Listesi", "X-Ray modunda görünecek cevherleri belirler", true),
                ("reset_defaults", "Fabrika Ayarları", "Tüm modülleri varsayılan şemaya döndürür", false),
                ("panic_mode", "Acil Kapatma (Panic)", "Tek tıkla tüm aktif modülleri anında kapatır", false),
                ("profile_hotkey", "Hızlı Profil Geçişi", "Tek komutla (/dy do) profiller arası geçiş sağlar", false),
            ],
        ),
        (
            ModuleCategory::Diagnostics,
            &[
                ("perf_monitor", "Performans İzleyici", "Tick ve Render sürelerini izler", true),
                ("memory_guard", "Bellek Koruyucu", "Sınırlı önbellek ve O(n) döngü koruması", true),
                ("mixin_audit", "API Denetçisi", "Horizon mod_api::Hooks kancalarını doğrular", false),
                ("event_profiler", "Olay Profilleyici", "Render ve tick çağrılarını sayar", false),
                ("network_inspector", "Ağ Denetçisi", "Ağ etkileşim sıklığını izler", false),
                ("entity_inspector", "Varlık Analizcisi", "Yakındaki varlıkların AABB ve sağlık verisini inceler", false),
                ("chunk_debugger", "Chunk Analizcisi", "Blok tarama bütçesini ve hızını raporlar", false),
                ("opengl_vulkan_info", "Grafik Backend", "Aktif Horizon wgpu grafik bilgisini izler", false),
                ("thread_watchdog", "İş Parçacığı Bekçisi", "Kilitlenme ve gecikme anomalilerini yakalar", false),
                ("crash_shield", "Çökme Kalkanı", "Modül hatalarını güvenli sınırlarla izole eder", true),
                ("konami_stealth", "Hayalet Kip", "/dy konami ile tüm görsel arayüzü gizler", false),
                ("self_test", "Öz-Doğrulama", "155 modülün şema ve parite testini çalıştırır", false),
                ("fps_governor", "Adaptif FPS Koruyucu", "FPS düştüğünde 3B VFX çizim bütçesini otomatik dengeler", true),
            ],
        ),
    ];

    for (cat, list) in specs {
        for (id, name, desc, default_on) in *list {
            out.push(ModuleEntry {
                id,
                name,
                description: desc,
                category: *cat,
                enabled: *default_on,
                keybind: if *id == "click_gui" { 344 } else { -1 },
                settings: default_settings_for(id),
            });
        }
    }
}

fn default_settings_for(id: &str) -> Vec<SettingDef> {
    match id {
        "kill_aura" => vec![
            SettingDef::float_opt("range", "Menzil", "Saldırı mesafesi (blok)", 4.2, 2.5, 6.0, 0.25),
            SettingDef::int_opt("cooldown_ms", "Bekleme (ms)", "Vuruş aralığı", 550, 100, 1200, 50),
            SettingDef::bool_opt("rotate", "Rotasyon", "Hedefe otomatik bakış", true),
            SettingDef::bool_opt("smooth_rot", "Yumuşak Dönüş", "Bakışı kademeli çevir", false),
            SettingDef::bool_opt("target_mobs", "Moblar", "Düşman moblara saldır", true),
            SettingDef::bool_opt("target_players", "Oyuncular", "Oyunculara saldır", true),
        ],
        "aim_assist" => vec![
            SettingDef::float_opt("range", "Menzil", "Hedef tarama mesafesi", 5.5, 2.5, 10.0, 0.5),
            SettingDef::float_opt("fov", "FOV Açısı", "Maksimum hedef sapma açısı", 75.0, 15.0, 180.0, 5.0),
            SettingDef::float_opt("speed", "Hız", "Yumuşak hizalama faktörü", 0.28, 0.05, 1.0, 0.05),
            SettingDef::bool_opt("target_mobs", "Moblar", "Moblara da hizala", true),
        ],
        "trigger_bot" => vec![
            SettingDef::int_opt("cooldown_ms", "Bekleme (ms)", "Saldırı aralığı", 550, 100, 1200, 50),
            SettingDef::bool_opt("only_charged", "Tam Şarj", "Sadece saldırı çubuğu doluyken vur", true),
        ],
        "velocity" => vec![
            SettingDef::enum_opt("mode", "Kip", "hybrid: Telafi + JumpReset | cancel: Anında telafi | jump_reset: Sunucu güvenli zıplama", "hybrid", &["hybrid", "cancel", "jump_reset"]),
            SettingDef::float_opt("horizontal", "Yatay Çarpan", "Yatay geri tepme oranı", 0.0, 0.0, 1.0, 0.1),
            SettingDef::float_opt("vertical", "Dikey Çarpan", "Dikey geri tepme oranı", 0.0, 0.0, 1.0, 0.1),
        ],
        "reach" => vec![
            SettingDef::float_opt("distance", "Uzanma", "Etkileşim menzili (blok)", 4.5, 3.0, 6.5, 0.25),
        ],
        "auto_build" => vec![
            SettingDef::int_opt("blocks_per_tick", "İnşa Hızı", "Tick başına yerleştirilecek blok sayısı", 6, 1, 32, 1),
            SettingDef::bool_opt("require_materials", "Malzeme Zorunlu", "Survival kipinde envanterden blok kontrol et ve harca", false),
            SettingDef::bool_opt("skip_missing", "Eksiği Atla", "Malzeme yoksa duraklamak yerine o bloğu atla", false),
            SettingDef::bool_opt("preview_3d", "3B Önizleme", "Seçili şematiğin 3B hologram kutusunu dünyada çiz", true),
        ],
        "criticals" => vec![
            SettingDef::enum_opt("mode", "Kip", "Kritik uygulama yöntemi", "hook", &["hook", "mini_hop", "both"]),
        ],
        "auto_totem" => vec![
            SettingDef::float_opt("min_health", "Can Eşiği", "Bu canın altında totem kuşan", 14.0, 2.0, 20.0, 1.0),
        ],
        "crystal_aura" => vec![
            SettingDef::float_opt("range", "Menzil", "Kristal etkileşim menzili", 4.5, 2.5, 6.0, 0.25),
        ],
        "fly" => vec![
            SettingDef::float_opt("speed", "Uçuş Hızı", "3B uçuş ivmesi", 0.18, 0.05, 0.60, 0.03),
            SettingDef::float_opt("vertical_speed", "Dikey Hız", "Space/Shift yükselme hızı", 0.22, 0.05, 0.60, 0.03),
            SettingDef::enum_opt("mode", "Kip", "Uçuş motoru kipi", "both", &["both", "abilities", "velocity"]),
        ],
        "speed" => vec![
            SettingDef::float_opt("speed", "Hareket Hızı", "W/A/S/D yönlü hız", 0.36, 0.15, 1.20, 0.05),
            SettingDef::bool_opt("auto_jump", "Otomatik Zıplama", "Zeminde zıplayarak hızlan", false),
        ],
        "step" => vec![
            SettingDef::float_opt("height", "Basamak Yüksekliği", "Maksimum basamak yüksekliği", 1.25, 0.6, 2.5, 0.15),
        ],
        "no_fall" => vec![
            SettingDef::float_opt("min_fall_velocity", "Tetikleme Hızı", "Düşüş hızı eşiği", -0.35, -2.0, -0.15, 0.05),
            SettingDef::enum_opt("mode", "Kip", "Düşme koruma yöntemi", "cancel", &["cancel", "dampen", "both"]),
        ],
        "boat_steer" => vec![
            SettingDef::float_opt("speed", "Araç Hızı", "Tekne/binek itme hızı", 0.45, 0.15, 1.50, 0.05),
        ],
        "esp_overlay" | "player_esp" => vec![
            SettingDef::float_opt("max_distance", "Azami Mesafe", "Çizim menzili", 96.0, 16.0, 256.0, 16.0),
            SettingDef::bool_opt("filled", "Dolu Kutu", "Yarı saydam iç dolgu", false),
            SettingDef::bool_opt("tracers", "İzleyici Çizgi", "Kameradan hedefe çizgi", true),
            SettingDef::color_opt("color", "Kutu Rengi", "3B ESP rengi", 0xFF00_F5D4),
        ],
        "chest_esp" | "end_portal_esp" | "structure_esp" => vec![
            SettingDef::int_opt("scan_radius", "Tarama Yarıçapı", "Blok tarama yatay yarıçapı (blok)", 48, 12, 64, 4),
            SettingDef::bool_opt("filled", "Dolu Kutu", "Blok yüzeylerini doldur", false),
        ],
        "ore_esp" | "xray" | "block_esp" => vec![
            SettingDef::int_opt("scan_radius", "Tarama Yarıçapı", "Blok tarama yatay yarıçapı (blok)", 32, 8, 64, 4),
            SettingDef::bool_opt("filled", "Dolu Kutu", "Blok yüzeylerini doldur", false),
        ],
        "fullbright" => vec![
            SettingDef::float_opt("gamma", "Parlaklık", "Hedef parlaklık seviyesi", 10.0, 1.0, 15.0, 1.0),
            SettingDef::bool_opt("clear_fog", "Sis Temizle", "Uzaklık sisini geri it", true),
        ],
        "world_theme" => vec![
            SettingDef::color_opt("sky_color", "Gökyüzü Rengi", "Üst gradyan rengi", 0xFF1A_1B3A),
            SettingDef::color_opt("fog_color", "Sis Rengi", "Alt ufuk rengi", 0xFF00_F5D4),
        ],
        "fov_modifier" => vec![
            SettingDef::float_opt("multiplier", "FOV Çarpanı", "Görüş açısı ölçeği", 1.15, 0.5, 1.6, 0.05),
        ],
        "time_changer" => vec![
            SettingDef::int_opt("time", "Dünya Saati", "0=Sabah, 6000=Öğle, 18000=Gece", 6000, 0, 24000, 1000),
        ],
        "weather_control" => vec![
            SettingDef::enum_opt("weather", "Hava Durumu", "Hedef hava durumu", "clear", &["clear", "rain", "thunder"]),
        ],
        "timer" => vec![
            SettingDef::float_opt("speed", "Tick Çarpanı", "Oyun hızı ölçeği", 1.25, 0.5, 3.0, 0.25),
        ],
        "nuker" => vec![
            SettingDef::int_opt("radius", "Yarıçap", "Kazma yarıçapı (blok)", 3, 1, 5, 1),
        ],
        "auto_eat" => vec![
            SettingDef::int_opt("min_food", "Açlık Eşiği", "Bu seviyenin altında ye", 16, 4, 19, 1),
        ],
        "radar_hud" => vec![
            SettingDef::float_opt("range", "Radar Menzili", "Gösterilen blok mesafesi", 48.0, 16.0, 128.0, 8.0),
            SettingDef::int_opt("size", "Radar Boyutu", "Piksel boyutu", 88, 60, 140, 8),
        ],
        "custom_font" => vec![
            SettingDef::enum_opt("style", "Yazı Tipi", "Özel font ailesi", "inter", &["inter", "mono", "vanilla"]),
            SettingDef::float_opt("scale", "Boyut", "Yazı tipi ölçek çarpanı", 1.0, 0.75, 1.35, 0.05),
            SettingDef::bool_opt("shadow", "Gölge", "Yumuşak metin gölgesi", true),
        ],
        "china_hat" => vec![
            SettingDef::float_opt("radius", "Yarıçap", "Şapka taban yarıçapı (blok)", 0.62, 0.35, 1.05, 0.05),
            SettingDef::float_opt("height", "Yükseklik", "Koni yüksekliği (blok)", 0.34, 0.16, 0.65, 0.03),
            SettingDef::float_opt("spin_speed", "Dönüş Hızı", "Renk ve ışık dönüş hızı", 1.5, 0.0, 5.0, 0.25),
            SettingDef::enum_opt("color_mode", "Renk Kipi", "Gradyan paleti", "rainbow", &["rainbow", "theme", "astolfo", "sunset", "cyber"]),
            SettingDef::bool_opt("first_person", "1. Şahıs", "Birinci şahıs kamerasında da göster", false),
        ],
        "jump_circles" => vec![
            SettingDef::float_opt("radius", "Azami Yarıçap", "Halkanın genişleme yarıçapı", 1.55, 0.8, 2.6, 0.15),
            SettingDef::enum_opt("style", "Stil", "Halka geometrisi", "rune", &["rune", "ring", "shockwave", "star"]),
            SettingDef::enum_opt("color_mode", "Renk Kipi", "Renk paleti", "theme", &["theme", "rainbow", "astolfo", "sunset"]),
        ],
        "target_esp" => vec![
            SettingDef::enum_opt("style", "Efekt Stili", "Hedef etrafındaki 3B animasyon", "soul", &["soul", "circle", "marker"]),
            SettingDef::float_opt("speed", "Animasyon Hızı", "Dönüş hızı çarpanı", 1.4, 0.4, 3.5, 0.2),
            SettingDef::enum_opt("color_mode", "Renk Kipi", "Renk paleti", "theme", &["theme", "rainbow", "crimson"]),
        ],
        "hit_particles" => vec![
            SettingDef::int_opt("amount", "Miktar", "Vuruş başına parçacık sayısı", 18, 6, 32, 2),
            SettingDef::enum_opt("shape", "Şekil", "3B parçacık geometrisi", "spark", &["spark", "star", "cube", "heart"]),
            SettingDef::enum_opt("color_mode", "Renk Kipi", "Renk paleti", "rainbow", &["rainbow", "theme", "blood", "gold"]),
        ],
        "kill_effects" => vec![
            SettingDef::enum_opt("style", "Efekt", "Ölüm anı 3B efekti", "lightning", &["lightning", "soul_burst", "shockwave"]),
            SettingDef::enum_opt("color_mode", "Renk Kipi", "Renk paleti", "theme", &["theme", "rainbow", "crimson"]),
        ],
        "halo_ring" => vec![
            SettingDef::float_opt("radius", "Yarıçap", "Hale yarıçapı", 0.38, 0.24, 0.65, 0.04),
            SettingDef::enum_opt("style", "Stil", "Hale şekli", "angel", &["angel", "cyber", "crown"]),
            SettingDef::enum_opt("color_mode", "Renk Kipi", "Renk paleti", "gold", &["gold", "theme", "rainbow"]),
        ],
        "player_wings" => vec![
            SettingDef::float_opt("scale", "Ölçek", "Kanat açıklığı çarpanı", 1.0, 0.5, 1.8, 0.1),
            SettingDef::enum_opt("style", "Stil", "Kanat tasarımı", "cyber", &["cyber", "angel", "dragon"]),
            SettingDef::enum_opt("color_mode", "Renk Kipi", "Renk paleti", "theme", &["theme", "rainbow", "astolfo"]),
        ],
        "orbit_aura" => vec![
            SettingDef::int_opt("orbs", "Küre Sayısı", "Yörüngedeki enerji küresi sayısı", 3, 2, 6, 1),
            SettingDef::float_opt("radius", "Yarıçap", "Yörünge yarıçapı", 1.15, 0.7, 1.8, 0.1),
            SettingDef::enum_opt("style", "Stil", "Yörünge deseni", "helix", &["helix", "orbs", "runes"]),
            SettingDef::enum_opt("color_mode", "Renk Kipi", "Renk paleti", "astolfo", &["astolfo", "theme", "rainbow"]),
        ],
        "world_particles" => vec![
            SettingDef::enum_opt("type", "Tür", "Ortam parçacık türü", "firefly", &["firefly", "snow", "sakura", "ember", "matrix"]),
            SettingDef::int_opt("density", "Yoğunluk", "Aktif parçacık havuzu boyutu", 40, 16, 72, 8),
        ],
        "ribbon_trail" => vec![
            SettingDef::float_opt("height", "Yükseklik", "Şerit yüksekliği (blok)", 1.35, 0.4, 1.9, 0.1),
            SettingDef::int_opt("length", "Uzunluk", "İz noktası sayısı", 48, 16, 84, 8),
            SettingDef::enum_opt("color_mode", "Renk Kipi", "Renk paleti", "rainbow", &["rainbow", "theme", "astolfo", "sunset"]),
        ],
        "footstep_rings" => vec![
            SettingDef::float_opt("radius", "Yarıçap", "Adım halkası yarıçapı", 0.48, 0.25, 0.85, 0.05),
            SettingDef::enum_opt("color_mode", "Renk Kipi", "Renk paleti", "theme", &["theme", "rainbow", "astolfo"]),
        ],
        "custom_sky" => vec![
            SettingDef::enum_opt(
                "style",
                "Gökyüzü",
                "1920x1080 GPU WGSL gökyüzü efekti (17 sahne)",
                "aurora",
                &[
                    "aurora",
                    "nebula",
                    "plasma",
                    "saturn",
                    "black_hole",
                    "blood_eclipse",
                    "solar_system",
                    "milky_way",
                    "meteor_shower",
                    "supernova",
                    "synthwave",
                    "binary_stars",
                    "pulsar",
                    "wormhole",
                    "cyber_grid",
                    "crimson_moon",
                    "sakura_twilight",
                ],
            ),
            SettingDef::enum_opt("color_mode", "Renk Kipi", "Gökyüzü renk paleti", "theme", &["theme", "rainbow", "astolfo", "sunset"]),
        ],
        "nametags" => vec![
            SettingDef::bool_opt("show_self_f5", "F5 Kendini Göster", "3. şahıs (F5) bakışta kendi 3B oyuncu kartını göster", true),
            SettingDef::bool_opt("show_mobs", "Mob Kartları", "Diğer canlı varlıkların üstünde de kompakt 3B kart göster", true),
            SettingDef::float_opt("card_scale", "Kart Ölçeği", "3B üst oyuncu kartı boyut çarpanı", 1.0, 0.75, 1.35, 0.05),
        ],
        "coords_hud" => vec![
            SettingDef::bool_opt("compass", "Üst Pusula Barı", "Ekran üst ortasında Skyrim/Apex tarzı kayan pusula + Waypoint barı", true),
        ],
        "logo_widget" => vec![
            SettingDef::bool_opt("now_playing", "Müzik Widget (MPRIS)", "Arka planda çalan şarkıyı Prism Liquid Glass kartında gösterir", true),
        ],
        "pearl_predict" => vec![
            SettingDef::enum_opt("color_mode", "Renk Kipi", "Yörünge küp rengi", "theme", &["theme", "rainbow", "astolfo"]),
        ],
        "hole_esp" => vec![
            SettingDef::int_opt("radius", "Tarama Yarıçapı", "Çukur tarama mesafesi (blok)", 10, 6, 16, 2),
        ],
        "head_cosmetic" => vec![
            SettingDef::enum_opt("style", "Aksesuar", "Blender Minecraft baş aksesuarı", "horns", &["horns", "cat_ears", "cyber_visor"]),
            SettingDef::enum_opt("color_mode", "Renk Kipi", "Soluk renk paleti", "crimson", &["crimson", "theme", "rainbow", "astolfo", "gold"]),
        ],
        "voxel_pet" => vec![
            SettingDef::enum_opt("color_mode", "Renk Kipi", "Pet rengi", "theme", &["theme", "rainbow", "astolfo", "gold"]),
        ],
        "blur_background" => vec![
            SettingDef::enum_opt(
                "mode",
                "Sahne / Video",
                "auto: Cyberpunk temasında Synthwave araba videosu; custom_file: kendi eklediğin video/resim",
                "auto",
                &[
                    "auto",
                    "cyberpunk_video",
                    "synthwave_vector",
                    "custom_file",
                    "aurora_waves",
                    "starfield_warp",
                    "neon_matrix",
                    "none",
                ],
            ),
            SettingDef::enum_opt(
                "scope",
                "Uygulama Alanı",
                "Arka planın sadece ClickGUI penceresinde mi, tam ekranda mı yoksa ikisinde de mi görüneceği",
                "window",
                &["window", "backdrop", "both"],
            ),
            SettingDef::float_opt("opacity", "Opaklık", "Arka plan görünürlük seviyesi", 0.92, 0.15, 1.0, 0.05),
            SettingDef::float_opt("dim", "Karartma", "Yazı okunabilirliği için koyulaştırma katmanı", 0.26, 0.0, 0.85, 0.05),
            SettingDef::float_opt("speed", "Oynatma Hızı", "Video / animasyon hızı (0 = duraklat)", 1.0, 0.0, 3.0, 0.25),
            SettingDef::float_opt("brightness", "Parlaklık", "Arka plan parlaklık ve renk canlılığı", 1.0, 0.4, 1.6, 0.1),
            SettingDef::enum_opt(
                "scale",
                "Ölçekleme",
                "Özel video/resim dosyasının ekrana sığdırılma biçimi",
                "cover",
                &["cover", "fit", "stretch"],
            ),
            SettingDef::color_opt("tint", "Renk Filtresi", "Karartma katmanına karışan prizma tonu", 0xFFFF_2A85),
            SettingDef::int_opt(
                "custom_index",
                "Özel Slot",
                "dyton_backgrounds klasöründeki ekli arka planlar arasında geçiş yap",
                0,
                0,
                32,
                1,
            ),
        ],
        "click_gui" => vec![
            SettingDef::bool_opt("prism_glass", "Prism Liquid Glass", "ClickGUI yüzeylerinde Prism Liquid Glass kırılma efektini açar", true),
            SettingDef::bool_opt("hud_prism_glass", "HUD Liquid Glass", "Watermark, TargetHUD, Keystrokes, Radar, Coords ve Bildirimlerde Liquid Glass kullanır", true),
            SettingDef::float_opt("prism_intensity", "Prizma Yoğunluğu", "Sıvı cam parlaklık ve kromatik kırılma şiddeti", 1.0, 0.3, 1.5, 0.1),
            SettingDef::float_opt("prism_speed", "Akış Hızı", "Sıvı cam ışık akışı animasyon hızı", 1.0, 0.0, 2.5, 0.25),
        ],
        "loot_esp" => vec![
            SettingDef::float_opt("max_distance", "Menzil", "Ganimet gösterim menzili", 36.0, 12.0, 64.0, 4.0),
            SettingDef::enum_opt("color_mode", "Renk Kipi", "Çerçeve rengi", "gold", &["gold", "theme", "rainbow"]),
        ],
        "spotify_hud" => vec![
            SettingDef::bool_opt("equalizer", "Ekolayzır Çubukları", "Canlı ses ritmi çubuklarını gösterir", true),
            SettingDef::bool_opt("progress_bar", "İlerleme Çubuğu", "Parça ilerleme çubuğunu gösterir", true),
        ],
        "spawner_finder" => vec![
            SettingDef::float_opt("beam_height", "Işık Sütunu", "Spawner dikey ışık sütunu yüksekliği", 32.0, 8.0, 64.0, 4.0),
            SettingDef::bool_opt("labels", "2B Etiketler", "Spawner mesafe ve etiket kartını gösterir", true),
        ],
        "pearl_catch" => vec![
            SettingDef::float_opt("alert_radius", "Alarm Yarıçapı", "İnci bu menzile düşecekse alarm verir (blok)", 14.0, 4.0, 32.0, 2.0),
            SettingDef::bool_opt("ground_ring", "3B İniş Halkası", "İniş noktasında nabız atan 3B halka çizer", true),
        ],
        "heat_color" => vec![
            SettingDef::float_opt("max_distance", "Menzil", "Isı rengi görünüm mesafesi", 48.0, 12.0, 96.0, 4.0),
            SettingDef::bool_opt("low_hp_pulse", "Düşük Can Nabzı", "Can %30 altındayken kırmızı nabız efekti verir", true),
        ],
        "totem_counter" => vec![
            SettingDef::bool_opt("warn_low", "Düşük Totem Uyarısı", "Totem 1 veya 0 iken kırmızı çerçeve yakar", true),
        ],
        "freelook" => vec![
            SettingDef::float_opt("yaw_offset", "Yatay Açı", "Serbest kamera yatay açısı (derece)", 135.0, -180.0, 180.0, 15.0),
            SettingDef::float_opt("pitch_offset", "Dikey Açı", "Serbest kamera dikey açısı (derece)", 12.0, -60.0, 60.0, 5.0),
            SettingDef::float_opt("distance", "Kamera Mesafesi", "3. şahıs serbest bakış mesafesi", 4.5, 2.0, 10.0, 0.5),
        ],
        "capes_library" => vec![
            SettingDef::enum_opt(
                "style",
                "Pelerin Tasarımı",
                "DYTON 3B pelerin teması",
                "dyton_cyber",
                &[
                    "dyton_cyber",
                    "obsidian_prism",
                    "aurora_wave",
                    "sakura_gold",
                    "crimson_pulse",
                    "void_starfield",
                ],
            ),
            SettingDef::float_opt("wave_amp", "Dalgalanma", "Pelerin rüzgar ve hareket fiziği şiddeti", 1.0, 0.2, 2.0, 0.2),
        ],
        "custom_flame" => vec![
            SettingDef::float_opt("height", "Alev Yüksekliği", "Ekran altındaki şerit yüksekliği (px)", 26.0, 10.0, 64.0, 4.0),
            SettingDef::enum_opt("color_mode", "Renk Kipi", "Alev paleti", "prism", &["prism", "ember", "cyan", "crimson"]),
        ],
        "zoom" => vec![
            SettingDef::float_opt("target_fov", "Hedef FOV", "Yakınlaştırma görüş açısı (derece)", 24.0, 10.0, 55.0, 2.0),
            SettingDef::float_opt("smooth", "Yumuşatma", "FOV geçiş yumuşaklığı", 0.22, 0.05, 1.0, 0.05),
        ],
        "hand_glow" => vec![
            SettingDef::enum_opt("style", "Aura Stili", "Eldeki eşya enerji stili", "prism", &["prism", "flame", "cyan", "gold"]),
            SettingDef::bool_opt("inspect_badge", "İnceleme Rozeti", "Sağ altta şık silah inceleme kartı gösterir", true),
        ],
        "pvp_bot" => vec![
            SettingDef::enum_opt("profile", "Savaş Profili", "Bot saldırganlık ve taktik profili", "aggressive", &["legit", "aggressive", "crystal", "tank"]),
            SettingDef::float_opt("acquire_range", "Takip Menzili", "Hedef tarama ve kovalama menzili (blok)", 24.0, 6.0, 48.0, 2.0),
            SettingDef::float_opt("combat_range", "Vuruş Menzili", "Optimal dairesel strafe mesafesi (blok)", 2.9, 2.0, 4.5, 0.1),
            SettingDef::float_opt("heal_hp", "İyileşme Eşiği", "Bu canın altında geri çekilip gapple/iksir kullanır", 9.0, 4.0, 16.0, 1.0),
            SettingDef::bool_opt("strafe", "Dairesel Strafe", "Hedef etrafında yön değiştirerek döner", true),
            SettingDef::bool_opt("shield_break", "Kalkan Kırıcı", "Kalkan açan rakibe otomatik balta geçirir", true),
            SettingDef::bool_opt("target_players", "Oyunculara Saldır", "Diğer oyuncuları hedef al", true),
            SettingDef::bool_opt("target_mobs", "Canavarlara Saldır", "Tek oyunculu test için düşman mobları hedef al", true),
            SettingDef::bool_opt("debug_3d", "3B Taktik Halka", "Hedef etrafında optimal strafe çemberi çizer", true),
        ],
        "w_tap" => vec![
            SettingDef::int_opt("pulse_ticks", "Bırakma Süresi", "Vuruş sonrası ileri bırakma tick sayısı", 2, 1, 5, 1),
        ],
        "auto_pot" => vec![
            SettingDef::float_opt("health_threshold", "Can Eşiği", "Bu canın altında iyileştirme iksiri atar", 10.0, 4.0, 16.0, 1.0),
            SettingDef::int_opt("cooldown_ticks", "Bekleme (Tick)", "İki iksir arasındaki minimum süre", 16, 6, 40, 2),
        ],
        "auto_jump_reset" => vec![
            SettingDef::float_opt("chance", "Tetikleme %", "Hasar anında zıplama olasılığı (100 = her zaman)", 100.0, 25.0, 100.0, 5.0),
        ],
        "path_bot" => vec![
            SettingDef::bool_opt("allow_mine", "Yol Kazma", "Engel bloklarını kırarak geçmesine izin ver", true),
            SettingDef::bool_opt("avoid_lava", "Lav & Uçurum Koruması", "Lav, ateş ve derin çukurlardan otomatik kaçın", true),
            SettingDef::bool_opt("draw_path_3d", "3B Rota Çizgisi", "Hesaplanan A* rotasını 3B neon hat olarak gösterir", true),
            SettingDef::int_opt("max_nodes", "Arama Bütçesi", "A* düğüm arama sınırı", 2400, 400, 6000, 400),
        ],
        "minimap_hud" => vec![
            SettingDef::int_opt("radius", "Harita Yarıçapı", "Taranacak blok yarıçapı", 20, 12, 28, 2),
            SettingDef::float_opt("size", "Harita Boyutu", "Ekran boyutu (px)", 104.0, 76.0, 148.0, 8.0),
            SettingDef::bool_opt("rotate", "Bakışa Göre Döndür", "Haritayı oyuncunun baktığı yöne döndürür", true),
            SettingDef::bool_opt("show_entities", "Varlık Noktaları", "Oyuncu ve mobları haritada gösterir", true),
        ],
        "audio_reactive" => vec![
            SettingDef::float_opt("sensitivity", "Bas Hassasiyeti", "Müzik nabız çarpanı", 1.4, 0.4, 3.0, 0.2),
            SettingDef::bool_opt("show_visualizer", "Spektrum Çubuğu", "Alt-sol köşede canlı 12 bant ses spektrumu çizer", true),
            SettingDef::bool_opt("affect_vfx", "3B VFX Nabzı", "Pelerin, halka ve parçacıkları müzikle senkronlar", true),
        ],
        "combat_log" => vec![
            SettingDef::bool_opt("show_card", "İstatistik Kartı", "Canlı PvP maç özeti kartını ekranda gösterir", true),
            SettingDef::int_opt("auto_reset_sec", "Sıfırlama Süresi", "Savaş bittikten kaç saniye sonra oturum sıfırlansın", 45, 15, 180, 15),
        ],
        "gear_manager" => vec![
            SettingDef::bool_opt("warn_missing", "Zırh Uyarısı", "Eksik zırh parçası varsa ekranda uyarı gösterir", true),
            SettingDef::bool_opt("auto_swap_backup", "Yedek Zırh Giy", "Kırılan/eksik zırhı envanterden otomatik takar", true),
        ],
        _ => vec![
            SettingDef::bool_opt("notify", "Bildirim", "Durum değişiminde uyar", true),
            SettingDef::float_opt("intensity", "Yoğunluk", "Modül etki çarpanı", 1.0, 0.1, 5.0, 0.2),
        ],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_200_modules_11_categories() {
        let st = DytonState::new();
        assert_eq!(st.modules.len(), 200);
        for cat in ModuleCategory::ALL {
            let count = st.modules.iter().filter(|m| m.category == cat).count();
            let expected = match cat {
                ModuleCategory::Combat => 21,
                ModuleCategory::Movement => 19,
                ModuleCategory::Render => 17,
                ModuleCategory::Vfx => 35,
                ModuleCategory::Player => 16,
                ModuleCategory::World => 18,
                ModuleCategory::Misc => 15,
                ModuleCategory::Hud => 18,
                ModuleCategory::Ui => 14,
                ModuleCategory::Config => 14,
                ModuleCategory::Diagnostics => 13,
            };
            assert_eq!(count, expected, "Category {:?} must have {expected} modules", cat);
        }
    }

    #[test]
    fn test_toggle_and_server_flags_sync() {
        let mut st = DytonState::new();
        assert!(!st.server_flags.fly_enabled);
        st.toggle_module("fly", 100);
        assert!(st.server_flags.fly_enabled);
        st.toggle_module("no_fall", 200);
        assert!(st.server_flags.nofall_active);
        st.toggle_module("time_changer", 300);
        assert_eq!(st.server_flags.time_override, Some(6000));
    }

    #[test]
    fn test_setting_step_up_down() {
        let mut s = SettingDef::float_opt("range", "Range", "", 4.0, 2.0, 6.0, 0.5);
        s.value.step_up();
        assert!((s.value.as_float() - 4.5).abs() < 1e-6);
        s.value.step_down();
        assert!((s.value.as_float() - 4.0).abs() < 1e-6);

        let mut e = SettingDef::enum_opt("mode", "Mode", "", "a", &["a", "b", "c"]);
        e.value.step_up();
        assert_eq!(e.value.as_str(), "b");
        e.value.step_down();
        assert_eq!(e.value.as_str(), "a");
    }
}
