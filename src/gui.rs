//! DYTON PRO+ v2.1 — High-Craft Horizon 26.3 ClickGUI, Keybind Engine & `/dy`/`.dy` Command Dispatcher.
//!
//! Built strictly on verified Horizon 26.3 `mod_api::DrawContext` primitives (`fill`, `fill_gradient`,
//! `quad`, `push_clip`, `pop_clip`, `text`, `text_width`, `size`, `gui_tooltip`) and
//! `mod_screen_open("dyton_pro")`, with zero external crate dependencies and zero panics/unwraps.

use crate::bg_engine;
use crate::config::{self, PRESET_NAMES};
use crate::font::{self, StyledDrawExt};
use crate::gui_primitives::{
    draw_circle, draw_circle_outline, draw_modern_category_icon, draw_rounded_border,
    draw_rounded_rect, draw_rounded_rect_gradient, draw_rounded_shadow,
};
use crate::state::{
    DytonState, GUI_DEBOUNCE_MS, ModuleCategory, ModuleEntry, SettingValue, ThemePalette, THEMES,
};
#[allow(unused_imports)]
use mod_api::prelude::*;
use mod_api::{
    ClientChatEvent, ClientHost, CommandEvent, CrosshairTarget, DrawContext, Flow, InputKeyEvent,
    KeyAction, MouseButtonPreEvent, MouseScrollingEvent, ScreenCharTypedPreEvent,
    ScreenClosingEvent, ScreenKeyPressedPreEvent, ScreenMouseScrolledPreEvent,
    ScreenRenderPostEvent, Text,
};
use std::collections::{HashMap, HashSet};
use std::sync::{Mutex, OnceLock};

/// Registered Horizon mod screen identifier for the DYTON PRO+ ClickGUI.
pub const MOD_SCREEN_ID: &str = "dyton_pro";

/// Debounce window (ms) for Right Shift / Insert ClickGUI toggle so it never double-toggles.
pub const TOGGLE_DEBOUNCE_MS: u64 = GUI_DEBOUNCE_MS;

/// Maximum length of the ClickGUI search query.
const MAX_SEARCH_LEN: usize = 32;

/// Curated 8-swatch pro color palette for `SettingValue::Color` controls (White/Orange/Blue/Red first).
pub const COLOR_SWATCHES: [u32; 8] = [
    0xFFF8_FAFC,
    0xFFFF_7A1A,
    0xFF3B_82F6,
    0xFFEF_4444,
    0xFF38_BDF8,
    0xFF10_B981,
    0xFFF5_9E0B,
    0xFFA8_55F7,
];

/// Primary 4 pro esports accent swatches shown in the floating ClickGUI top bar.
const PRO_THEME_SWATCHES: [(&str, u32); 4] = [
    ("arctic_white", 0xFFF8_FAFC),
    ("solar_orange", 0xFFFF_7A1A),
    ("cobalt_blue", 0xFF3B_82F6),
    ("crimson", 0xFFEF_4444),
];

/// Two clean 5-column pages covering all 11 categories (200 modules total).
const COLUMN_PAGES: [[(&str, ModuleCategory, &[ModuleCategory]); 5]; 2] = [
    [
        ("Combat", ModuleCategory::Combat, &[ModuleCategory::Combat]),
        ("Movement", ModuleCategory::Movement, &[ModuleCategory::Movement]),
        ("Render", ModuleCategory::Render, &[ModuleCategory::Render]),
        ("Player", ModuleCategory::Player, &[ModuleCategory::Player]),
        ("Misc", ModuleCategory::Misc, &[ModuleCategory::Misc]),
    ],
    [
        ("VFX", ModuleCategory::Vfx, &[ModuleCategory::Vfx]),
        ("World", ModuleCategory::World, &[ModuleCategory::World]),
        ("HUD", ModuleCategory::Hud, &[ModuleCategory::Hud]),
        ("UI", ModuleCategory::Ui, &[ModuleCategory::Ui]),
        (
            "System",
            ModuleCategory::Config,
            &[ModuleCategory::Config, ModuleCategory::Diagnostics],
        ),
    ],
];

// ============================================================================
// Pure Geometry & Rect Helpers
// ============================================================================

/// Axis-aligned rectangle in Horizon GUI pixel space.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
    #[inline]
    pub const fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self { x, y, w, h }
    }

    #[inline]
    pub fn contains(self, px: f32, py: f32) -> bool {
        self.w > 0.0
            && self.h > 0.0
            && px >= self.x
            && px <= self.x + self.w
            && py >= self.y
            && py <= self.y + self.h
    }

    #[inline]
    pub fn right(self) -> f32 {
        self.x + self.w
    }

    #[inline]
    pub fn bottom(self) -> f32 {
        self.y + self.h
    }

    #[inline]
    pub fn as_array(self) -> [f32; 4] {
        [
            self.x,
            self.y,
            self.w.max(0.0),
            self.h.max(0.0),
        ]
    }

    #[inline]
    pub fn inset(self, pad: f32) -> Self {
        Self {
            x: self.x + pad,
            y: self.y + pad,
            w: (self.w - pad * 2.0).max(0.0),
            h: (self.h - pad * 2.0).max(0.0),
        }
    }
}

/// Complete computed ClickGUI layout for a given screen resolution and inspector animation progress.
#[derive(Debug, Clone)]
pub struct GuiLayout {
    pub screen_w: f32,
    pub screen_h: f32,
    pub win: Rect,
    pub header: Rect,
    pub brand_rect: Rect,
    pub active_pill_rect: Rect,
    pub search_rect: Rect,
    pub search_clear_rect: Rect,
    pub theme_rect: Rect,
    pub close_rect: Rect,
    pub preset_rects: [Rect; 8],
    pub body: Rect,
    pub rail: Rect,
    pub cat_rects: [Rect; 11],
    pub grid_area: Rect,
    pub grid_viewport: Rect,
    pub scrollbar_rect: Rect,
    pub grid_cols: usize,
    pub card_w: f32,
    pub card_h: f32,
    pub card_gap: f32,
    pub inspector_area: Rect,
    pub inspector_close_rect: Rect,
    pub inspector_toggle_rect: Rect,
    pub inspector_keybind_rect: Rect,
    pub inspector_settings_viewport: Rect,
    pub footer: Rect,
    pub hud_rect: Rect,
    pub schem_rect: Rect,
    pub bg_rect: Rect,
    pub waypoint_rect: Rect,
    pub save_rect: Rect,
}

/// Computes a responsive, overlap-free layout for any screen resolution (`427x240` up to 4K scaled).
pub fn compute_layout(screen_w: f32, screen_h: f32, open_t: f32, inspector_t: f32) -> GuiLayout {
    compute_layout_compact(screen_w, screen_h, open_t, inspector_t, false)
}

/// Computes the ClickGUI layout with optional `compact_gui` high-density 3-column card mode.
pub fn compute_layout_compact(
    screen_w: f32,
    screen_h: f32,
    open_t: f32,
    inspector_t: f32,
    compact: bool,
) -> GuiLayout {
    let sw = if screen_w.is_finite() && screen_w >= 320.0 {
        screen_w
    } else {
        854.0
    };
    let sh = if screen_h.is_finite() && screen_h >= 200.0 {
        screen_h
    } else {
        480.0
    };
    let open_t = open_t.clamp(0.0, 1.0);
    let insp_t = inspector_t.clamp(0.0, 1.0);

    let win_w = safe_clamp(sw * 0.84, 380.0, 764.0).min((sw - 12.0).max(300.0));
    let win_h = safe_clamp(sh * 0.88, 240.0, 456.0).min((sh - 12.0).max(188.0));
    let slide_offset = (1.0 - ease_out_cubic(open_t)) * 12.0;
    let win_x = ((sw - win_w) * 0.5).floor().max(0.0);
    let win_y = safe_clamp(((sh - win_h) * 0.5 + slide_offset).floor(), 4.0, (sh - win_h).max(4.0));
    let win = Rect::new(win_x, win_y, win_w, win_h);

    // Header: Row 1 (30px) + Row 2 preset bar (24px) = 54px
    let header_h = 54.0;
    let header = Rect::new(win.x, win.y, win.w, header_h);

    // Row 1 controls
    let r1_y = header.y + 6.0;
    let r1_h = 20.0;
    let close_w = 22.0;
    let close_rect = Rect::new(header.right() - close_w - 8.0, r1_y, close_w, r1_h);

    let theme_w = (win.w * 0.19).clamp(72.0, 128.0);
    let theme_rect = Rect::new(close_rect.x - theme_w - 6.0, r1_y, theme_w, r1_h);

    let brand_w = if win.w >= 540.0 {
        126.0
    } else if win.w >= 380.0 {
        96.0
    } else {
        76.0
    };
    let brand_rect = Rect::new(header.x + 8.0, r1_y, brand_w, r1_h);

    let active_w = if win.w >= 520.0 {
        64.0
    } else if win.w >= 380.0 {
        50.0
    } else {
        38.0
    };
    let active_pill_rect = Rect::new(brand_rect.right() + 6.0, r1_y + 1.0, active_w, r1_h - 2.0);

    let search_x = active_pill_rect.right() + 6.0;
    let max_search_w = (theme_rect.x - search_x - 6.0).max(0.0);
    let search_w = max_search_w.min((win.w * 0.34).max(max_search_w));
    let search_rect = Rect::new(search_x, r1_y + 1.0, search_w, r1_h - 2.0);
    let search_clear_rect = Rect::new(
        (search_rect.right() - 16.0).max(search_rect.x),
        search_rect.y + 1.0,
        15.0_f32.min(search_rect.w),
        search_rect.h - 2.0,
    );

    // Row 2 preset pills (8 presets including Legit)
    let r2_y = header.y + 30.0;
    let r2_h = 18.0;
    let preset_label_w = 46.0;
    let preset_start_x = header.x + 10.0 + preset_label_w;
    let preset_avail_w = (header.right() - 10.0 - preset_start_x).max(120.0);
    let preset_gap = 3.0;
    let preset_w = ((preset_avail_w - preset_gap * 7.0) / 8.0).clamp(24.0, 74.0);
    let mut preset_rects = [Rect::default(); 8];
    for (i, slot) in preset_rects.iter_mut().enumerate() {
        *slot = Rect::new(
            preset_start_x + i as f32 * (preset_w + preset_gap),
            r2_y,
            preset_w,
            r2_h,
        );
    }

    // Footer (with 1-click [HUD] editor button!)
    let footer_h = 26.0;
    let footer = Rect::new(win.x, win.bottom() - footer_h, win.w, footer_h);
    let compact_ft = win.w < 500.0;
    let save_w = if compact_ft { 48.0 } else { 62.0 };
    let wp_w = if compact_ft { 62.0 } else { 82.0 };
    let bg_w = if compact_ft { 56.0 } else { 72.0 };
    let schem_w = if compact_ft { 52.0 } else { 66.0 };
    let hud_w = if compact_ft { 38.0 } else { 52.0 };
    let save_rect = Rect::new(footer.right() - save_w - 8.0, footer.y + 4.0, save_w, 18.0);
    let waypoint_rect = Rect::new(save_rect.x - wp_w - 4.0, footer.y + 4.0, wp_w, 18.0);
    let bg_rect = Rect::new(waypoint_rect.x - bg_w - 4.0, footer.y + 4.0, bg_w, 18.0);
    let schem_rect = Rect::new(bg_rect.x - schem_w - 4.0, footer.y + 4.0, schem_w, 18.0);
    let hud_rect = Rect::new(schem_rect.x - hud_w - 4.0, footer.y + 4.0, hud_w, 18.0);

    // Body between header and footer
    let body = Rect::new(
        win.x,
        header.bottom(),
        win.w,
        (footer.y - header.bottom()).max(40.0),
    );

    // Left Navigation Rail
    let rail_w = (win.w * 0.20).clamp(96.0, 132.0);
    let rail = Rect::new(body.x, body.y, rail_w, body.h);
    let rail_pad_y = if rail.h < 180.0 { 3.0 } else { 6.0 };
    let rail_inner_h = (rail.h - rail_pad_y * 2.0).max(60.0);
    let cat_gap = if rail.h < 180.0 { 1.0 } else { 2.0 };
    let cat_h = ((rail_inner_h - cat_gap * 10.0) / 11.0).clamp(10.0, 30.0);
    let mut cat_rects = [Rect::default(); 11];
    for (i, slot) in cat_rects.iter_mut().enumerate() {
        *slot = Rect::new(
            rail.x + 6.0,
            rail.y + rail_pad_y + i as f32 * (cat_h + cat_gap),
            (rail.w - 12.0).max(40.0),
            cat_h,
        );
    }

    // Main content right of rail: split between Module Grid & Settings Inspector Drawer
    let content_x = rail.right() + 1.0;
    let content_w = (body.right() - content_x).max(120.0);
    let target_inspector_w = (content_w * 0.43).clamp(176.0, 248.0).min((content_w - 130.0).max(0.0));
    let inspector_w = (target_inspector_w * ease_out_cubic(insp_t)).floor();

    let grid_w = (content_w - inspector_w).max(100.0);
    let grid_area = Rect::new(content_x, body.y, grid_w, body.h);
    let scrollbar_w = 5.0;
    let grid_pad = 8.0;
    let grid_viewport = Rect::new(
        grid_area.x + grid_pad,
        grid_area.y + grid_pad,
        (grid_area.w - grid_pad * 2.0 - scrollbar_w - 4.0).max(80.0),
        (grid_area.h - grid_pad * 2.0).max(40.0),
    );
    let scrollbar_rect = Rect::new(
        grid_area.right() - scrollbar_w - 4.0,
        grid_viewport.y,
        scrollbar_w,
        grid_viewport.h,
    );

    let card_gap = if compact { 5.0 } else { 7.0 };
    let grid_cols = if compact && grid_viewport.w >= 390.0 {
        3
    } else if grid_viewport.w >= 268.0 {
        2
    } else {
        1
    };
    let card_w = ((grid_viewport.w - card_gap * (grid_cols as f32 - 1.0)) / grid_cols as f32)
        .floor()
        .max(90.0);
    let card_h = if compact { 44.0 } else { 54.0 };

    // Settings Inspector Drawer layout
    let inspector_area = Rect::new(grid_area.right(), body.y, inspector_w, body.h);
    let inspector_close_rect = Rect::new(
        inspector_area.right() - 22.0,
        inspector_area.y + 8.0,
        16.0,
        16.0,
    );
    let inspector_toggle_rect = Rect::new(
        inspector_close_rect.x - 36.0,
        inspector_area.y + 9.0,
        30.0,
        14.0,
    );
    let inspector_keybind_rect = Rect::new(
        inspector_area.x + 10.0,
        inspector_area.y + 60.0,
        (inspector_area.w - 20.0).max(0.0),
        22.0,
    );
    let inspector_settings_viewport = Rect::new(
        inspector_area.x + 8.0,
        inspector_keybind_rect.bottom() + 8.0,
        (inspector_area.w - 16.0).max(0.0),
        (inspector_area.bottom() - inspector_keybind_rect.bottom() - 14.0).max(0.0),
    );

    GuiLayout {
        screen_w: sw,
        screen_h: sh,
        win,
        header,
        brand_rect,
        active_pill_rect,
        search_rect,
        search_clear_rect,
        theme_rect,
        close_rect,
        preset_rects,
        body,
        rail,
        cat_rects,
        grid_area,
        grid_viewport,
        scrollbar_rect,
        grid_cols,
        card_w,
        card_h,
        card_gap,
        inspector_area,
        inspector_close_rect,
        inspector_toggle_rect,
        inspector_keybind_rect,
        inspector_settings_viewport,
        footer,
        hud_rect,
        schem_rect,
        bg_rect,
        waypoint_rect,
        save_rect,
    }
}

/// Computes the exact rectangle for card `index` inside the scrollable module grid.
pub fn card_rect_for_index(layout: &GuiLayout, index: usize, scroll: f32) -> Rect {
    let cols = layout.grid_cols.max(1);
    let col = index % cols;
    let row = index / cols;
    let x = layout.grid_viewport.x + col as f32 * (layout.card_w + layout.card_gap);
    let y = layout.grid_viewport.y + row as f32 * (layout.card_h + layout.card_gap) - scroll;
    Rect::new(x, y, layout.card_w, layout.card_h)
}

/// Sub-rectangle for the `⚙` settings button inside a module card.
pub fn card_settings_badge_rect(card: Rect) -> Rect {
    Rect::new(card.right() - 56.0, card.bottom() - 17.0, 50.0, 13.0)
}

/// Computes total scrollable content height for `count` module cards.
pub fn grid_content_height(layout: &GuiLayout, count: usize) -> f32 {
    if count == 0 {
        return 0.0;
    }
    let cols = layout.grid_cols.max(1);
    let rows = count.div_ceil(cols);
    rows as f32 * layout.card_h + rows.saturating_sub(1) as f32 * layout.card_gap
}

/// Computes vertical row height for a single setting inside the Settings Inspector drawer.
pub fn setting_row_height(value: &SettingValue) -> f32 {
    match value {
        SettingValue::Bool(_) => 28.0,
        SettingValue::Float { .. } | SettingValue::Int { .. } => 42.0,
        SettingValue::Enum { .. } => 38.0,
        SettingValue::Color(_) => 40.0,
    }
}

/// Computes sub-rectangles for a Float/Int slider row (`minus_btn`, `track`, `plus_btn`).
pub fn slider_controls_rects(row: Rect) -> (Rect, Rect, Rect) {
    let ctrl_y = row.y + 19.0;
    let ctrl_h = 16.0;
    let btn_w = 16.0;
    let minus = Rect::new(row.x + 6.0, ctrl_y, btn_w, ctrl_h);
    let plus = Rect::new(row.right() - btn_w - 6.0, ctrl_y, btn_w, ctrl_h);
    let track_x = minus.right() + 5.0;
    let track_w = (plus.x - track_x - 5.0).max(20.0);
    let track = Rect::new(track_x, ctrl_y, track_w, ctrl_h);
    (minus, track, plus)
}

/// Computes total content height of all settings for a module in the Inspector drawer.
pub fn inspector_content_height(module: &ModuleEntry) -> f32 {
    if module.settings.is_empty() {
        return 0.0;
    }
    let gap = 6.0;
    let total: f32 = module.settings.iter().map(|s| setting_row_height(&s.value)).sum();
    total + module.settings.len().saturating_sub(1) as f32 * gap
}

// ============================================================================
// UI Runtime Animation & Interaction State (Local to gui.rs)
// ============================================================================

#[derive(Debug, Clone, Copy)]
struct SliderDrag {
    module_id: &'static str,
    setting_index: usize,
    track_x: f32,
    track_w: f32,
}

#[derive(Debug, Clone, Copy)]
struct HudDrag {
    widget_id: &'static str,
    start_mx: f32,
    start_my: f32,
    orig_dx: f32,
    orig_dy: f32,
}

#[derive(Debug, Default)]
struct UiRuntime {
    active_slider_drag: Option<SliderDrag>,
    active_hud_drag: Option<HudDrag>,
    target_scroll: f32,
    smooth_scroll: f32,
    #[allow(dead_code)]
    inspector_target_scroll: f32,
    #[allow(dead_code)]
    inspector_smooth_scroll: f32,
    #[allow(dead_code)]
    inspector_open_t: f32,
    col_page: usize,
    page_pill_anim: f32,
    col_target_scroll: [f32; 5],
    col_smooth_scroll: [f32; 5],
    expanded_modules: HashSet<&'static str>,
    module_expand_anim: HashMap<&'static str, f32>,
    slider_smooth_ratio: HashMap<(&'static str, usize), f32>,
    smooth_accent_rgb: Option<[f32; 3]>,
    card_toggle_anim: HashMap<&'static str, f32>,
    card_hover_anim: HashMap<&'static str, f32>,
    last_frame_ms: u64,
    last_search_clear_ms: u64,
    last_scroll_ms: u64,
}

impl UiRuntime {
    fn reset_transient(&mut self) {
        self.active_slider_drag = None;
        self.active_hud_drag = None;
    }

    fn reset_grid_scroll(&mut self) {
        self.target_scroll = 0.0;
        self.smooth_scroll = 0.0;
        self.col_target_scroll = [0.0; 5];
        self.col_smooth_scroll = [0.0; 5];
    }
}

/// Complete 5-Column Animated Dropdown ClickGUI layout (floating search pill + 5 columns).
#[derive(Debug, Clone)]
pub struct ColumnLayout {
    pub screen_w: f32,
    pub screen_h: f32,
    pub top_bar: Rect,
    pub search_rect: Rect,
    pub search_clear_rect: Rect,
    pub page_rects: [Rect; 2],
    pub swatch_rects: [Rect; 4],
    pub hud_rect: Rect,
    pub build_rect: Rect,
    pub close_rect: Rect,
    pub cols: [Rect; 5],
    pub col_headers: [Rect; 5],
    pub col_viewports: [Rect; 5],
    pub studio_win: Rect,
}

/// Computes the responsive 5-column floating dropdown ClickGUI geometry for any screen resolution.
pub fn compute_column_layout(screen_w: f32, screen_h: f32, open_t: f32) -> ColumnLayout {
    let sw = if screen_w.is_finite() && screen_w >= 320.0 { screen_w } else { 854.0 };
    let sh = if screen_h.is_finite() && screen_h >= 200.0 { screen_h } else { 480.0 };
    let open_t = open_t.clamp(0.0, 1.0);
    let slide = (1.0 - ease_out_cubic(open_t)) * 10.0;

    let total_w = safe_clamp(sw * 0.90, 308.0, 840.0).min((sw - 12.0).max(300.0));
    let left_x = ((sw - total_w) * 0.5).floor().max(6.0);

    // Floating minimal top bar (Search + Core/More + 4 Pro Color Dots + HUD + Build + X)
    let bar_h = 26.0_f32;
    let bar_y = safe_clamp(12.0 + slide * 0.5, 4.0, (sh - bar_h - 40.0).max(4.0));
    let top_bar = Rect::new(left_x, bar_y, total_w, bar_h);

    let compact = total_w < 480.0;
    let close_w = 20.0;
    let close_rect = Rect::new(top_bar.right() - close_w - 4.0, bar_y + 3.0, close_w, 20.0);

    let build_w = if compact { 34.0 } else { 42.0 };
    let build_rect = Rect::new(close_rect.x - build_w - 4.0, bar_y + 3.0, build_w, 20.0);

    let hud_w = if compact { 30.0 } else { 36.0 };
    let hud_rect = Rect::new(build_rect.x - hud_w - 4.0, bar_y + 3.0, hud_w, 20.0);

    // 4 Pro accent color dots (White, Orange, Blue, Red)
    let dot_sz = 12.0;
    let dot_gap = if compact { 3.0 } else { 5.0 };
    let dots_w = 4.0 * dot_sz + 3.0 * dot_gap;
    let dots_start_x = hud_rect.x - dots_w - 8.0;
    let mut swatch_rects = [Rect::default(); 4];
    for (i, slot) in swatch_rects.iter_mut().enumerate() {
        *slot = Rect::new(
            dots_start_x + i as f32 * (dot_sz + dot_gap),
            bar_y + (bar_h - dot_sz) * 0.5,
            dot_sz,
            dot_sz,
        );
    }

    // Core / More 2-page toggle
    let page_w = if compact { 34.0 } else { 44.0 };
    let page_gap = 2.0;
    let pages_total_w = page_w * 2.0 + page_gap;
    let pages_x = (dots_start_x - pages_total_w - 8.0).max(top_bar.x + 80.0);
    let page_rects = [
        Rect::new(pages_x, bar_y + 3.5, page_w, 19.0),
        Rect::new(pages_x + page_w + page_gap, bar_y + 3.5, page_w, 19.0),
    ];

    let search_x = top_bar.x + 4.0;
    let search_w = (pages_x - search_x - 8.0).max(40.0);
    let search_rect = Rect::new(search_x, bar_y + 3.0, search_w, 20.0);
    let search_clear_rect = Rect::new(
        (search_rect.right() - 16.0).max(search_rect.x),
        search_rect.y + 1.0,
        15.0_f32.min(search_rect.w),
        search_rect.h - 2.0,
    );

    // 5 floating vertical columns
    let col_gap = if total_w < 460.0 { 4.0 } else { 9.0 };
    let col_w = ((total_w - col_gap * 4.0) / 5.0).floor().max(56.0);
    let col_y = top_bar.bottom() + 9.0;
    let col_h = safe_clamp(sh - col_y - 12.0, 120.0, 446.0);
    let hdr_h = 28.0_f32;
    let pad = 4.0_f32;

    let mut cols = [Rect::default(); 5];
    let mut col_headers = [Rect::default(); 5];
    let mut col_viewports = [Rect::default(); 5];
    for i in 0..5 {
        let cx = left_x + i as f32 * (col_w + col_gap);
        cols[i] = Rect::new(cx, col_y, col_w, col_h);
        col_headers[i] = Rect::new(cx, col_y, col_w, hdr_h);
        col_viewports[i] = Rect::new(
            cx + pad,
            col_y + hdr_h + 4.0,
            (col_w - pad * 2.0).max(40.0),
            (col_h - hdr_h - 8.0).max(40.0),
        );
    }

    let studio_win = Rect::new(left_x, col_y, total_w, col_h);

    ColumnLayout {
        screen_w: sw,
        screen_h: sh,
        top_bar,
        search_rect,
        search_clear_rect,
        page_rects,
        swatch_rects,
        hud_rect,
        build_rect,
        close_rect,
        cols,
        col_headers,
        col_viewports,
        studio_win,
    }
}

/// Returns module indices belonging to column `col_idx` on `page` (or filtered by live search).
fn column_module_indices(state: &DytonState, page: usize, col_idx: usize) -> Vec<usize> {
    let query = fold_turkish_lower(state.gui.search_query.trim());
    let cats = COLUMN_PAGES[page.min(1)][col_idx.min(4)].2;
    if query.is_empty() {
        state
            .modules
            .iter()
            .enumerate()
            .filter(|(_, m)| cats.contains(&m.category))
            .map(|(i, _)| i)
            .collect()
    } else {
        // When searching, route ALL 200 matching modules into the 5 columns so results are visible immediately!
        state
            .modules
            .iter()
            .enumerate()
            .filter(|(_, m)| {
                let matches_q = fold_turkish_lower(m.id).contains(&query)
                    || fold_turkish_lower(m.name).contains(&query)
                    || fold_turkish_lower(m.description).contains(&query)
                    || fold_turkish_lower(m.category.display_name()).contains(&query);
                if !matches_q {
                    return false;
                }
                let bucket = match m.category {
                    ModuleCategory::Combat => 0,
                    ModuleCategory::Movement => 1,
                    ModuleCategory::Render | ModuleCategory::Vfx => 2,
                    ModuleCategory::Player | ModuleCategory::World => 3,
                    ModuleCategory::Misc
                    | ModuleCategory::Hud
                    | ModuleCategory::Ui
                    | ModuleCategory::Config
                    | ModuleCategory::Diagnostics => 4,
                };
                bucket == col_idx
            })
            .map(|(i, _)| i)
            .collect()
    }
}

/// Computes wrapped inline option rows inside a Mode/Enum inset box of width `box_w`.
fn enum_inline_rows(options: &[&'static str], box_w: f32) -> Vec<Vec<(usize, &'static str, f32)>> {
    let avail = (box_w - 8.0).max(24.0);
    let mut rows: Vec<Vec<(usize, &'static str, f32)>> = Vec::new();
    let mut cur: Vec<(usize, &'static str, f32)> = Vec::new();
    let mut cur_w = 0.0_f32;
    for (idx, &opt) in options.iter().enumerate() {
        let est_w = (opt.chars().count() as f32 * 4.4 + 6.0).min(avail);
        if !cur.is_empty() && cur_w + est_w + 3.0 > avail {
            rows.push(cur);
            cur = Vec::new();
            cur_w = 0.0;
        }
        cur.push((idx, opt, est_w));
        cur_w += est_w + 3.0;
    }
    if !cur.is_empty() {
        rows.push(cur);
    }
    rows
}

/// Height of a single inline setting inside an expanded column module.
fn inline_setting_height(value: &SettingValue, inner_w: f32) -> f32 {
    match value {
        SettingValue::Bool(_) => 15.0,
        SettingValue::Float { .. } | SettingValue::Int { .. } => 23.0,
        SettingValue::Enum { options, .. } => {
            let rows = enum_inline_rows(options, inner_w).len().max(1);
            11.0 + (rows as f32) * 12.0 + 6.0
        }
        SettingValue::Color(_) => 20.0,
    }
}

/// Full expanded height of all inline settings + Bind row for a module inside a column.
fn inline_module_settings_height(module: &ModuleEntry, inner_w: f32) -> f32 {
    let mut h = 5.0_f32;
    for s in &module.settings {
        h += inline_setting_height(&s.value, inner_w) + 3.0;
    }
    // Minimal Bind row at the bottom
    h += 17.0 + 4.0;
    h
}

/// Total scrollable content height of one column given current per-module accordion animations.
fn column_content_height(
    state: &DytonState,
    indices: &[usize],
    col_inner_w: f32,
    expand_anims: &HashMap<&'static str, f32>,
) -> f32 {
    let row_h = 22.0_f32;
    let gap = 4.0_f32;
    let inner_w = (col_inner_w - 10.0).max(36.0);
    let mut total = 0.0_f32;
    for (i, &mi) in indices.iter().enumerate() {
        if let Some(m) = state.modules.get(mi) {
            let exp_t = expand_anims.get(m.id).copied().unwrap_or(0.0);
            let extra = if exp_t > 0.005 {
                (inline_module_settings_height(m, inner_w) * ease_out_cubic(exp_t)).floor()
            } else {
                0.0
            };
            total += row_h + extra;
            if i + 1 < indices.len() {
                total += gap;
            }
        }
    }
    total
}

static UI_RT: OnceLock<Mutex<UiRuntime>> = OnceLock::new();

fn ui_runtime() -> &'static Mutex<UiRuntime> {
    UI_RT.get_or_init(|| Mutex::new(UiRuntime::default()))
}

// ============================================================================
// Color Math & Easing Utilities
// ============================================================================

#[inline]
fn safe_clamp(v: f32, lo: f32, hi: f32) -> f32 {
    if !v.is_finite() {
        return lo;
    }
    if lo > hi {
        hi
    } else {
        v.clamp(lo, hi)
    }
}

#[inline]
fn safe_push_clip(draw: &mut dyn DrawContext, r: Rect) -> bool {
    let arr = r.as_array();
    if arr[2] > 0.0 && arr[3] > 0.0 && arr.iter().all(|v| v.is_finite()) {
        draw.push_clip(arr).is_ok()
    } else {
        false
    }
}

#[inline]
fn ease_out_cubic(t: f32) -> f32 {
    let inv = 1.0 - t.clamp(0.0, 1.0);
    1.0 - inv * inv * inv
}

#[inline]
fn smooth_approach(current: f32, target: f32, dt_sec: f32, speed: f32, animated: bool) -> f32 {
    if !animated || (current - target).abs() < 0.002 {
        return target;
    }
    let alpha = 1.0 - (-dt_sec * speed).exp();
    current + (target - current) * alpha.clamp(0.0, 1.0)
}

#[inline]
pub fn with_alpha(argb: u32, alpha: u8) -> u32 {
    (argb & 0x00FF_FFFF) | ((alpha as u32) << 24)
}

#[inline]
pub fn scale_alpha(argb: u32, factor: f32) -> u32 {
    let a = ((argb >> 24) & 0xFF) as f32;
    let na = (a * factor.clamp(0.0, 1.0)).round().clamp(0.0, 255.0) as u32;
    (argb & 0x00FF_FFFF) | (na << 24)
}

#[inline]
pub fn lerp_color(a: u32, b: u32, t: f32) -> u32 {
    let t = t.clamp(0.0, 1.0);
    let ca = |c: u32, shift: u32| ((c >> shift) & 0xFF) as f32;
    let mix = |shift: u32| -> u32 {
        let v = ca(a, shift) + (ca(b, shift) - ca(a, shift)) * t;
        v.round().clamp(0.0, 255.0) as u32
    };
    (mix(24) << 24) | (mix(16) << 16) | (mix(8) << 8) | mix(0)
}

#[inline]
pub fn lighten(argb: u32, amount: f32) -> u32 {
    let target = (argb & 0xFF00_0000) | 0x00FF_FFFF;
    lerp_color(argb, target, amount)
}

#[inline]
pub fn darken(argb: u32, amount: f32) -> u32 {
    let target = argb & 0xFF00_0000;
    lerp_color(argb, target, amount)
}

// ============================================================================
// Search, Filtering & Slider Value Math
// ============================================================================

/// Turkish-aware lowercase ASCII fold so `"kilic"` matches `"Kılıç Aurası"` and `"ucus"` matches `"Uçuş"`.
pub fn fold_turkish_lower(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        match ch {
            'İ' | 'I' | 'ı' => out.push('i'),
            'Ğ' | 'ğ' => out.push('g'),
            'Ş' | 'ş' => out.push('s'),
            'Ö' | 'ö' => out.push('o'),
            'Ü' | 'ü' => out.push('u'),
            'Ç' | 'ç' => out.push('c'),
            c => {
                for lc in c.to_lowercase() {
                    out.push(lc);
                }
            }
        }
    }
    out
}

/// Returns indices into `state.modules` visible in the current ClickGUI grid.
/// When `search_query` is non-empty, searches across ALL 120 modules regardless of category.
pub fn visible_module_indices(state: &DytonState) -> Vec<usize> {
    let query = fold_turkish_lower(state.gui.search_query.trim());
    if query.is_empty() {
        state
            .modules
            .iter()
            .enumerate()
            .filter(|(_, m)| m.category == state.gui.active_category)
            .map(|(idx, _)| idx)
            .collect()
    } else {
        state
            .modules
            .iter()
            .enumerate()
            .filter(|(_, m)| {
                fold_turkish_lower(m.id).contains(&query)
                    || fold_turkish_lower(m.name).contains(&query)
                    || fold_turkish_lower(m.description).contains(&query)
                    || fold_turkish_lower(m.category.display_name()).contains(&query)
            })
            .map(|(idx, _)| idx)
            .collect()
    }
}

/// Applies a normalized `[0.0..=1.0]` slider ratio to a `Float` or `Int` setting with step quantization.
pub fn apply_slider_ratio(value: &mut SettingValue, ratio: f32) -> bool {
    let r = if ratio.is_finite() {
        ratio.clamp(0.0, 1.0) as f64
    } else {
        0.0
    };
    match value {
        SettingValue::Float {
            value,
            min,
            max,
            step,
        } => {
            let span = (*max - *min).max(1e-9);
            let raw = *min + span * r;
            let step_safe = (*step).max(0.001);
            let snapped = *min + ((raw - *min) / step_safe).round() * step_safe;
            let next = ((snapped * 1000.0).round() / 1000.0).clamp(*min, *max);
            if (*value - next).abs() > 1e-6 {
                *value = next;
                true
            } else {
                false
            }
        }
        SettingValue::Int {
            value,
            min,
            max,
            step,
        } => {
            let span = (*max - *min).max(1) as f64;
            let raw = *min as f64 + span * r;
            let step_safe = (*step).max(1) as f64;
            let snapped = *min as f64 + ((raw - *min as f64) / step_safe).round() * step_safe;
            let next = (snapped.round() as i64).clamp(*min, *max);
            if *value != next {
                *value = next;
                true
            } else {
                false
            }
        }
        _ => false,
    }
}

/// Computes normalized `[0.0..=1.0]` fill ratio for a `Float` or `Int` setting.
pub fn slider_ratio(value: &SettingValue) -> f32 {
    match value {
        SettingValue::Float {
            value, min, max, ..
        } => {
            let span = *max - *min;
            if span.abs() < 1e-9 {
                0.0
            } else {
                ((*value - *min) / span).clamp(0.0, 1.0) as f32
            }
        }
        SettingValue::Int {
            value, min, max, ..
        } => {
            let span = *max - *min;
            if span <= 0 {
                0.0
            } else {
                ((*value - *min) as f64 / span as f64).clamp(0.0, 1.0) as f32
            }
        }
        _ => 0.0,
    }
}

// ============================================================================
// Keybind Name <-> GLFW Key Code Mapping
// ============================================================================

/// Maps Horizon/vanilla key name (`key.keyboard.*`) to standard GLFW key code.
pub fn key_name_to_glfw(key: &str) -> Option<i32> {
    let k = key.to_ascii_lowercase();
    let short = k.strip_prefix("key.keyboard.").unwrap_or(k.as_str());
    match short {
        "a" => Some(65),
        "b" => Some(66),
        "c" => Some(67),
        "d" => Some(68),
        "e" => Some(69),
        "f" => Some(70),
        "g" => Some(71),
        "h" => Some(72),
        "i" => Some(73),
        "j" => Some(74),
        "k" => Some(75),
        "l" => Some(76),
        "m" => Some(77),
        "n" => Some(78),
        "o" => Some(79),
        "p" => Some(80),
        "q" => Some(81),
        "r" => Some(82),
        "s" => Some(83),
        "t" => Some(84),
        "u" => Some(85),
        "v" => Some(86),
        "w" => Some(87),
        "x" => Some(88),
        "y" => Some(89),
        "z" => Some(90),
        "0" => Some(48),
        "1" => Some(49),
        "2" => Some(50),
        "3" => Some(51),
        "4" => Some(52),
        "5" => Some(53),
        "6" => Some(54),
        "7" => Some(55),
        "8" => Some(56),
        "9" => Some(57),
        "f1" => Some(290),
        "f2" => Some(291),
        "f3" => Some(292),
        "f4" => Some(293),
        "f5" => Some(294),
        "f6" => Some(295),
        "f7" => Some(296),
        "f8" => Some(297),
        "f9" => Some(298),
        "f10" => Some(299),
        "f11" => Some(300),
        "f12" => Some(301),
        "space" => Some(32),
        "tab" => Some(258),
        "enter" | "keypad.enter" => Some(257),
        "insert" | "ins" => Some(260),
        "delete" | "del" => Some(261),
        "home" => Some(268),
        "end" => Some(269),
        "page.up" => Some(266),
        "page.down" => Some(267),
        "left.shift" | "lshift" => Some(340),
        "left.control" | "lctrl" => Some(341),
        "left.alt" | "lalt" => Some(342),
        "right.shift" | "rshift" => Some(344),
        "right.control" | "rctrl" => Some(345),
        "right.alt" | "ralt" => Some(346),
        "grave.accent" | "grave" => Some(96),
        "minus" => Some(45),
        "equal" => Some(61),
        "left.bracket" => Some(91),
        "right.bracket" => Some(93),
        "semicolon" => Some(59),
        "apostrophe" => Some(39),
        "comma" => Some(44),
        "period" => Some(46),
        "slash" => Some(47),
        "backslash" => Some(92),
        _ => None,
    }
}

/// Converts a GLFW key code to a crisp badge label for the ClickGUI.
pub fn glfw_key_label(code: i32) -> &'static str {
    match code {
        65 => "A",
        66 => "B",
        67 => "C",
        68 => "D",
        69 => "E",
        70 => "F",
        71 => "G",
        72 => "H",
        73 => "I",
        74 => "J",
        75 => "K",
        76 => "L",
        77 => "M",
        78 => "N",
        79 => "O",
        80 => "P",
        81 => "Q",
        82 => "R",
        83 => "S",
        84 => "T",
        85 => "U",
        86 => "V",
        87 => "W",
        88 => "X",
        89 => "Y",
        90 => "Z",
        48 => "0",
        49 => "1",
        50 => "2",
        51 => "3",
        52 => "4",
        53 => "5",
        54 => "6",
        55 => "7",
        56 => "8",
        57 => "9",
        290 => "F1",
        291 => "F2",
        292 => "F3",
        293 => "F4",
        294 => "F5",
        295 => "F6",
        296 => "F7",
        297 => "F8",
        298 => "F9",
        299 => "F10",
        300 => "F11",
        301 => "F12",
        32 => "SPACE",
        258 => "TAB",
        257 => "ENTER",
        260 => "INS",
        261 => "DEL",
        268 => "HOME",
        269 => "END",
        266 => "PGUP",
        267 => "PGDN",
        340 => "LSHIFT",
        341 => "LCTRL",
        342 => "LALT",
        344 => "RSHIFT",
        345 => "RCTRL",
        346 => "RALT",
        96 => "`",
        45 => "-",
        61 => "=",
        91 => "[",
        93 => "]",
        59 => ";",
        39 => "'",
        44 => ",",
        46 => ".",
        47 => "/",
        92 => "\\",
        _ => "—",
    }
}

fn is_toggle_gui_key(key: &str) -> bool {
    let k = key.to_ascii_lowercase();
    matches!(
        k.as_str(),
        "key.keyboard.right.shift" | "key.keyboard.insert" | "right.shift" | "insert"
    )
}

fn is_escape_key(key: &str) -> bool {
    key.eq_ignore_ascii_case("key.keyboard.escape") || key.eq_ignore_ascii_case("escape")
}

fn is_clear_bind_key(key: &str) -> bool {
    let k = key.to_ascii_lowercase();
    matches!(
        k.as_str(),
        "key.keyboard.escape"
            | "key.keyboard.delete"
            | "key.keyboard.backspace"
            | "escape"
            | "delete"
            | "backspace"
    )
}

fn is_our_screen_active(host: &dyn ClientHost, state: &DytonState) -> bool {
    host.mod_screen() == Some(MOD_SCREEN_ID) && (state.gui.open || state.gui.palette_open)
}

fn hud_widget_label(id: &str) -> &'static str {
    match id {
        "watermark" => "Filigran",
        "telemetry" => "FPS / Hız",
        "compass" => "Pusula",
        "coords" => "Koordinatlar",
        "keystrokes" => "Tuş Göstergesi",
        "radar" => "2B Radar",
        "now_playing" => "Şimdi Çalan",
        "inventory" => "Envanter",
        "array_list" => "Aktif Modüller",
        "target_hud" => "Hedef Paneli",
        _ => "HUD Kartı",
    }
}

fn persist_now(state: &mut DytonState) {
    // Mark dirty for the periodic read-locked auto_save in `client_tick_pre` instead of
    // performing blocking synchronous disk writes on every UI click.
    state.dirty_config = true;
    state.sync_server_flags();
}

fn open_click_gui(state: &mut DytonState, now_ms: u64) {
    state.gui.open = true;
    state.gui.palette_open = false;
    state.gui.open_anim_ms = now_ms;
    state.gui.last_toggle_ms = now_ms;
    state.gui.search_focused = false;
    state.gui.binding_module = None;
    state.gui.pending_screen_action = Some(true);
    if let Ok(mut rt) = ui_runtime().lock() {
        rt.reset_transient();
        rt.last_frame_ms = now_ms;
    }
}

fn close_click_gui(state: &mut DytonState, now_ms: u64) {
    state.gui.open = false;
    state.gui.palette_open = false;
    state.gui.last_toggle_ms = now_ms;
    state.gui.search_focused = false;
    state.gui.binding_module = None;
    state.gui.pending_screen_action = Some(false);
    if let Ok(mut rt) = ui_runtime().lock() {
        rt.reset_transient();
    }
}

fn open_command_palette(state: &mut DytonState, now_ms: u64) {
    state.gui.open = false;
    state.gui.palette_open = true;
    state.gui.palette_query.clear();
    state.gui.palette_selected = 0;
    state.gui.open_anim_ms = now_ms;
    state.gui.last_toggle_ms = now_ms;
    state.gui.search_focused = false;
    state.gui.binding_module = None;
    state.gui.pending_screen_action = Some(true);
    if let Ok(mut rt) = ui_runtime().lock() {
        rt.reset_transient();
        rt.last_frame_ms = now_ms;
    }
}

fn close_command_palette(state: &mut DytonState, now_ms: u64) {
    state.gui.palette_open = false;
    state.gui.palette_query.clear();
    state.gui.palette_selected = 0;
    state.gui.last_toggle_ms = now_ms;
    state.gui.pending_screen_action = Some(false);
    if let Ok(mut rt) = ui_runtime().lock() {
        rt.reset_transient();
    }
}

fn read_player_pos(host: &dyn ClientHost, state: &DytonState) -> [f64; 3] {
    if let Some(player) = host.local_player() {
        if let Some(pos) = player.entity().position(host) {
            return pos;
        }
    }
    if let Some(cam) = host.camera() {
        return cam.position;
    }
    state.last_cam_pos.unwrap_or([0.0, 64.0, 0.0])
}

// ============================================================================
// Horizon 26.3 Hook Entrypoints (Exact Signatures Wired in src/lib.rs)
// ============================================================================

/// Handles raw keyboard presses: RShift/Insert ClickGUI toggle (200ms debounce),
/// keybind recorder capture, ESC close, and in-game bound module hotkeys.
pub fn handle_input_key(
    host: &mut dyn ClientHost,
    event: &mut InputKeyEvent<'_>,
    state: &mut DytonState,
) {
    if event.action != KeyAction::Press {
        return;
    }

    let now_ms = host.millis();
    let on_our_screen = host.mod_screen() == Some(MOD_SCREEN_ID);
    if !on_our_screen && (state.gui.open || state.gui.palette_open) {
        state.gui.open = false;
        state.gui.palette_open = false;
        state.gui.search_focused = false;
        state.gui.binding_module = None;
        if let Ok(mut rt) = ui_runtime().lock() {
            rt.reset_transient();
        }
    }

    // 1. Keybind recorder mode takes priority while ClickGUI is open.
    if on_our_screen {
        if let Some(mod_id) = state.gui.binding_module {
            state.gui.binding_module = None;
            if is_clear_bind_key(event.key) {
                let mut cleared_name = None;
                if let Some(m) = state.get_module_mut(mod_id) {
                    m.keybind = -1;
                    cleared_name = Some(m.name);
                }
                if let Some(name) = cleared_name {
                    state.push_notification(format!("{name}: Tuş temizlendi"), now_ms);
                    persist_now(state);
                }
                return;
            }
            if let Some(code) = key_name_to_glfw(event.key) {
                let mut bound_name = None;
                if let Some(m) = state.get_module_mut(mod_id) {
                    m.keybind = code;
                    bound_name = Some(m.name);
                }
                if let Some(name) = bound_name {
                    state.push_notification(
                        format!("{name} -> [{}]", glfw_key_label(code)),
                        now_ms,
                    );
                    persist_now(state);
                }
            }
            return;
        }
    }

    // 2. Toggle ClickGUI with RShift / Insert or custom `click_gui` keybind (strict 200ms debounce).
    let effective_key = event.layout_key.unwrap_or(event.key);
    let custom_gui_bind = state
        .get_module("click_gui")
        .map(|m| m.keybind)
        .unwrap_or(344);
    let pressed_code = key_name_to_glfw(effective_key).or_else(|| key_name_to_glfw(event.key));
    let matches_gui_key = is_toggle_gui_key(event.key)
        || is_toggle_gui_key(effective_key)
        || (custom_gui_bind > 0 && pressed_code == Some(custom_gui_bind));
    let no_vanilla_screen = host.playing() && host.screen_title().is_none();

    // 2a. Spotlight Quick Command Palette (`Ctrl+K`)
    let ctrl_down = (event.modifiers & 2) != 0;
    let is_k_key = event.key.eq_ignore_ascii_case("key.keyboard.k")
        || effective_key.eq_ignore_ascii_case("key.keyboard.k")
        || event.key.eq_ignore_ascii_case("k")
        || effective_key.eq_ignore_ascii_case("k")
        || event.raw_code == 75;
    if ctrl_down && is_k_key && state.is_enabled("command_palette") {
        if now_ms.saturating_sub(state.gui.last_toggle_ms) >= TOGGLE_DEBOUNCE_MS {
            if state.gui.palette_open && on_our_screen {
                close_command_palette(state, now_ms);
            } else if on_our_screen {
                // Switch seamlessly from ClickGUI to Spotlight Palette without closing screen
                state.gui.open = false;
                state.gui.palette_open = true;
                state.gui.palette_query.clear();
                state.gui.palette_selected = 0;
                state.gui.last_toggle_ms = now_ms;
                state.gui.open_anim_ms = now_ms;
            } else if host.mod_screen().is_none() && no_vanilla_screen {
                open_command_palette(state, now_ms);
            }
        }
        return;
    }

    if matches_gui_key {
        if now_ms.saturating_sub(state.gui.last_toggle_ms) < TOGGLE_DEBOUNCE_MS {
            return;
        }
        if on_our_screen && state.gui.palette_open {
            // RShift/Insert from Palette transitions directly into full ClickGUI
            state.gui.palette_open = false;
            state.gui.open = true;
            state.gui.open_anim_ms = now_ms;
            state.gui.last_toggle_ms = now_ms;
        } else if on_our_screen {
            close_click_gui(state, now_ms);
        } else if state.is_enabled("click_gui") && host.mod_screen().is_none() && no_vanilla_screen {
            open_click_gui(state, now_ms);
        }
        return;
    }

    // 3. ESC closes Palette or ClickGUI when open (unless search was just cleared by ESC in screen_key_pressed_pre).
    if on_our_screen && is_escape_key(event.key) {
        if state.gui.palette_open {
            close_command_palette(state, now_ms);
            return;
        }
        let recently_cleared = ui_runtime()
            .lock()
            .map(|rt| now_ms.saturating_sub(rt.last_search_clear_ms) < 80)
            .unwrap_or(false);
        if recently_cleared {
            return;
        }
        if state.gui.search_focused && !state.gui.search_query.is_empty() {
            state.gui.search_query.clear();
            state.gui.search_focused = false;
            if let Ok(mut rt) = ui_runtime().lock() {
                rt.last_search_clear_ms = now_ms;
                rt.reset_grid_scroll();
            }
            return;
        }
        close_click_gui(state, now_ms);
        return;
    }

    // 4. In-game module hotkeys (ONLY when in-world and NO vanilla or mod screen is open).
    if !on_our_screen && host.mod_screen().is_none() && no_vanilla_screen {
        if let Some(code) = pressed_code {
            let matching_ids: Vec<&'static str> = state
                .modules
                .iter()
                .filter(|m| m.id != "click_gui" && m.keybind == code)
                .map(|m| m.id)
                .collect();
            let mut changed = false;
            for id in matching_ids {
                if state.toggle_module(id, now_ms).is_some() {
                    changed = true;
                }
            }
            if changed {
                persist_now(state);
            }
        }
    }
}

/// Handles raw mouse button press & release while the ClickGUI screen is open.
pub fn handle_mouse_button_pre(
    host: &mut dyn ClientHost,
    event: &mut MouseButtonPreEvent,
    state: &mut DytonState,
) -> Flow {
    let on_our_screen = host.mod_screen() == Some(MOD_SCREEN_ID);
    if !on_our_screen {
        if state.gui.open || state.gui.palette_open {
            state.gui.open = false;
            state.gui.palette_open = false;
            state.gui.search_focused = false;
            state.gui.binding_module = None;
        }
        if let Ok(mut rt) = ui_runtime().lock() {
            rt.reset_transient();
        }
        // MiddleClickFriend: middle-clicking an entity toggles it in `state.friends`.
        if event.pressed
            && event.button == 2
            && state.is_enabled("middle_click_friend")
            && host.playing()
            && host.screen_title().is_none()
        {
            if let Some(CrosshairTarget::Entity { entity, .. }) = host.crosshair_target() {
                if let Some(name) = entity.name(host) {
                    if !name.is_empty() {
                        let added = state.toggle_friend(&name);
                        let now_ms = host.millis();
                        let msg = if added {
                            format!("[DYTON+] Dost eklendi: {name}")
                        } else {
                            format!("[DYTON+] Dost kaldırıldı: {name}")
                        };
                        state.push_notification(msg.clone(), now_ms);
                        let _ = host.chat_line(Text::literal(msg));
                        event.cancelled = true;
                        return Flow::Cancel;
                    }
                }
            }
        }
        return Flow::Continue;
    }

    let now_ms = host.millis();
    let [mx, my] = host.cursor();
    let [sw, sh] = state.gui.last_screen_size;

    // Release clears active drags and persists slider / HUD position changes cleanly.
    if !event.pressed {
        let mut had_drag = false;
        if let Ok(mut rt) = ui_runtime().lock() {
            had_drag = rt.active_slider_drag.is_some() || rt.active_hud_drag.is_some();
            rt.active_slider_drag = None;
            rt.active_hud_drag = None;
        }
        if had_drag {
            persist_now(state);
        }
        event.cancelled = true;
        return Flow::Cancel;
    }

    // Spotlight Quick Command Palette mouse interaction
    if state.gui.palette_open {
        let pal = palette_window_rect(sw, sh);
        if !pal.contains(mx, my) {
            if event.button == 0 {
                close_command_palette(state, now_ms);
            }
            event.cancelled = true;
            return Flow::Cancel;
        }
        if event.button == 0 {
            let items = palette_results(state);
            let list_y = pal.y + 44.0;
            let row_h = 28.0;
            for (idx, item) in items.iter().enumerate() {
                let rr = Rect::new(pal.x + 8.0, list_y + idx as f32 * row_h, pal.w - 16.0, row_h - 2.0);
                if rr.contains(mx, my) {
                    let pos = read_player_pos(host, state);
                    let opened_gui = execute_palette_action(&item.action, pos, now_ms, state);
                    if !opened_gui {
                        close_command_palette(state, now_ms);
                    }
                    break;
                }
            }
        }
        event.cancelled = true;
        return Flow::Cancel;
    }

    let (col_page, col_scrolls, expand_anims, studio_scroll) = ui_runtime()
        .lock()
        .map(|rt| {
            (
                rt.col_page.min(1),
                rt.col_smooth_scroll,
                rt.module_expand_anim.clone(),
                rt.smooth_scroll,
            )
        })
        .unwrap_or((0, [0.0; 5], HashMap::new(), state.gui.scroll_offset));
    let cl = compute_column_layout(sw, sh, 1.0);

    // Check if click landed inside Top Bar, Schematic Studio, or any of the 5 Columns
    let in_any_col = if state.gui.schematic_browser_open {
        cl.studio_win.contains(mx, my)
    } else {
        cl.cols.iter().any(|c| c.contains(mx, my))
    };
    let in_ui = cl.top_bar.contains(mx, my) || in_any_col;

    // Interactive Drag-and-Drop HUD Editor: drag or reset HUD cards sitting outside ClickGUI columns
    if !in_ui && state.is_enabled("hud_editor") {
        let rects = crate::features::render::snapshot_hud_widget_rects();
        if let Some((wid, label, _)) = rects.iter().rev().find(|(_, _, r)| {
            Rect::new(r[0] - 4.0, r[1] - 4.0, r[2] + 8.0, r[3] + 8.0).contains(mx, my)
        }) {
            if event.button == 0 {
                let [orig_dx, orig_dy] = state
                    .hud_offsets
                    .get(*wid)
                    .copied()
                    .unwrap_or([0.0, 0.0]);
                if let Ok(mut rt) = ui_runtime().lock() {
                    rt.active_hud_drag = Some(HudDrag {
                        widget_id: *wid,
                        start_mx: mx,
                        start_my: my,
                        orig_dx,
                        orig_dy,
                    });
                }
                event.cancelled = true;
                return Flow::Cancel;
            } else if event.button == 1 {
                state.hud_offsets.remove(*wid);
                state.push_notification(format!("{label}: Reset"), now_ms);
                persist_now(state);
                event.cancelled = true;
                return Flow::Cancel;
            }
        }
    }

    // Left click outside top bar & all columns closes ClickGUI cleanly.
    if !in_ui {
        if event.button == 0 {
            close_click_gui(state, now_ms);
        }
        event.cancelled = true;
        return Flow::Cancel;
    }

    // Top bar interactions
    if cl.top_bar.contains(mx, my) {
        state.gui.binding_module = None;

        if event.button == 0 && cl.close_rect.contains(mx, my) {
            close_click_gui(state, now_ms);
            event.cancelled = true;
            return Flow::Cancel;
        }

        if cl.search_rect.contains(mx, my) {
            if event.button == 0 {
                if !state.gui.search_query.is_empty() && cl.search_clear_rect.contains(mx, my) {
                    state.gui.search_query.clear();
                    if let Ok(mut rt) = ui_runtime().lock() {
                        rt.reset_grid_scroll();
                    }
                } else {
                    state.gui.search_focused = true;
                }
            } else if event.button == 1 {
                state.gui.search_query.clear();
                state.gui.search_focused = false;
                if let Ok(mut rt) = ui_runtime().lock() {
                    rt.reset_grid_scroll();
                }
            }
            event.cancelled = true;
            return Flow::Cancel;
        } else if event.button == 0 {
            state.gui.search_focused = false;
        }

        // Core / More 2-page toggle
        if event.button == 0 {
            for (pi, prect) in cl.page_rects.iter().enumerate() {
                if prect.contains(mx, my) {
                    state.gui.schematic_browser_open = false;
                    if let Ok(mut rt) = ui_runtime().lock() {
                        rt.col_page = pi;
                        rt.col_target_scroll = [0.0; 5];
                    }
                    event.cancelled = true;
                    return Flow::Cancel;
                }
            }
            // 4 Pro accent color swatches (White / Orange / Blue / Red)
            for (si, srect) in cl.swatch_rects.iter().enumerate() {
                if srect.contains(mx, my) {
                    if let Some(&(tid, _)) = PRO_THEME_SWATCHES.get(si) {
                        if state.set_theme(tid) {
                            persist_now(state);
                        }
                    }
                    event.cancelled = true;
                    return Flow::Cancel;
                }
            }
        }

        // [HUD] toggle button (RMB resets all HUD positions)
        if (event.button == 0 || event.button == 1) && cl.hud_rect.contains(mx, my) {
            if event.button == 0 {
                if state.toggle_module("hud_editor", now_ms).is_some() {
                    persist_now(state);
                }
            } else {
                state.hud_offsets.clear();
                state.push_notification("HUD positions reset", now_ms);
                persist_now(state);
            }
            event.cancelled = true;
            return Flow::Cancel;
        }

        // [Build] Schematic Studio toggle button
        if (event.button == 0 || event.button == 1) && cl.build_rect.contains(mx, my) {
            if event.button == 0 {
                state.gui.schematic_browser_open = !state.gui.schematic_browser_open;
                if state.gui.schematic_browser_open {
                    crate::features::schematic_catalog::ensure_initialized();
                }
                if let Ok(mut rt) = ui_runtime().lock() {
                    rt.reset_grid_scroll();
                }
            } else {
                let n = crate::features::schematic_catalog::refresh_local_catalog();
                state.push_notification(format!("Schematics refreshed ({n})"), now_ms);
            }
            event.cancelled = true;
            return Flow::Cancel;
        }

        event.cancelled = true;
        return Flow::Cancel;
    }

    if event.button == 0 {
        state.gui.search_focused = false;
    }

    // Schematic Studio mode when opened via [Build] or `/dy build gui`
    if state.gui.schematic_browser_open && cl.studio_win.contains(mx, my) {
        if event.button == 0 {
            let pos = read_player_pos(host, state);
            if let Some(rot) = host.local_player().and_then(|p| p.entity().rotation(host)) {
                crate::features::builder::set_view(pos, rot[0]);
            } else {
                crate::features::builder::set_view(pos, 0.0);
            }
            let compat = compute_layout(sw, sh, 1.0, 0.0);
            handle_schematic_studio_click(&compat, mx, my, studio_scroll, now_ms, state);
        }
        event.cancelled = true;
        return Flow::Cancel;
    }

    // 5-Column Dropdown module & inline settings hit-testing
    for col_i in 0..5 {
        let vp = cl.col_viewports[col_i];
        if !vp.contains(mx, my) {
            continue;
        }
        let indices = column_module_indices(state, col_page, col_i);
        let scroll = col_scrolls[col_i];
        let row_h = 22.0_f32;
        let gap = 4.0_f32;
        let inner_w = (vp.w - 10.0).max(36.0);
        let mut cur_y = vp.y - scroll;

        for &mod_idx in &indices {
            let Some(m_snap) = state.modules.get(mod_idx) else { continue };
            let mod_id = m_snap.id;
            let exp_t = expand_anims.get(mod_id).copied().unwrap_or(0.0);
            let full_sh = inline_module_settings_height(m_snap, inner_w);
            let extra_h = if exp_t > 0.005 {
                (full_sh * ease_out_cubic(exp_t)).floor()
            } else {
                0.0
            };
            let card_rect = Rect::new(vp.x, cur_y, vp.w, row_h + extra_h);
            let hdr_rect = Rect::new(vp.x, cur_y, vp.w, row_h);
            cur_y += card_rect.h + gap;

            if card_rect.bottom() < vp.y || card_rect.y > vp.bottom() || !card_rect.contains(mx, my) {
                continue;
            }

            if hdr_rect.contains(mx, my) {
                state.gui.binding_module = None;
                if event.button == 1 {
                    // Right-click smoothly expands/collapses inline accordion settings!
                    if let Ok(mut rt) = ui_runtime().lock() {
                        if rt.expanded_modules.contains(mod_id) {
                            rt.expanded_modules.remove(mod_id);
                            if state.gui.expanded_module == Some(mod_id) {
                                state.gui.expanded_module = None;
                            }
                        } else {
                            rt.expanded_modules.insert(mod_id);
                            state.gui.expanded_module = Some(mod_id);
                        }
                    }
                } else if event.button == 0 {
                    if mod_id == "reset_defaults" {
                        state.reset_to_defaults(now_ms);
                        persist_now(state);
                    } else if state.toggle_module(mod_id, now_ms).is_some() {
                        persist_now(state);
                    }
                }
                event.cancelled = true;
                return Flow::Cancel;
            }

            // Click inside expanded inline settings area!
            if extra_h > 4.0 && exp_t > 0.25 {
                let settings_rect = Rect::new(vp.x + 5.0, hdr_rect.bottom(), inner_w, extra_h);
                handle_inline_settings_click(
                    mx,
                    my,
                    event.button,
                    mod_id,
                    settings_rect,
                    now_ms,
                    state,
                );
                event.cancelled = true;
                return Flow::Cancel;
            }
        }
    }

    state.gui.binding_module = None;
    event.cancelled = true;
    Flow::Cancel
}

#[allow(clippy::too_many_arguments)]
fn handle_inline_settings_click(
    mx: f32,
    my: f32,
    button: i32,
    mod_id: &'static str,
    area: Rect,
    now_ms: u64,
    state: &mut DytonState,
) {
    let Some(mod_idx) = state.modules.iter().position(|m| m.id == mod_id) else {
        return;
    };
    let mut cur_y = area.y + 4.0;
    let mut changed = false;
    let mut start_drag: Option<SliderDrag> = None;
    let mut bind_action: Option<i32> = None;

    if let Some(module) = state.modules.get_mut(mod_idx) {
        for (s_idx, setting) in module.settings.iter_mut().enumerate() {
            let rh = inline_setting_height(&setting.value, area.w);
            let row = Rect::new(area.x, cur_y, area.w, rh);
            cur_y += rh + 3.0;
            if !row.contains(mx, my) {
                continue;
            }

            match &mut setting.value {
                SettingValue::Bool(val) => {
                    if button == 0 || button == 1 {
                        *val = !*val;
                        changed = true;
                    }
                }
                SettingValue::Float { .. } | SettingValue::Int { .. } => {
                    let track_x = row.x + 2.0;
                    let track_w = (row.w - 4.0).max(20.0);
                    if button == 0 {
                        let ratio = ((mx - track_x) / track_w).clamp(0.0, 1.0);
                        if apply_slider_ratio(&mut setting.value, ratio) {
                            changed = true;
                        }
                        start_drag = Some(SliderDrag {
                            module_id: mod_id,
                            setting_index: s_idx,
                            track_x,
                            track_w,
                        });
                    } else if button == 1 {
                        setting.value.step_down();
                        changed = true;
                    }
                }
                SettingValue::Enum { value, options } => {
                    if !options.is_empty() {
                        let box_r = Rect::new(row.x, row.y + 11.0, row.w, (row.h - 11.0).max(12.0));
                        let mut picked = false;
                        if button == 0 && box_r.contains(mx, my) {
                            let rows = enum_inline_rows(options, box_r.w);
                            for (ri, r_items) in rows.iter().enumerate() {
                                let oy = box_r.y + 3.0 + ri as f32 * 12.0;
                                let mut ox = box_r.x + 4.0;
                                for &(_, opt, ow) in r_items {
                                    let or = Rect::new(ox, oy, ow, 11.0);
                                    if or.contains(mx, my) {
                                        *value = opt.to_string();
                                        changed = true;
                                        picked = true;
                                        break;
                                    }
                                    ox += ow + 3.0;
                                }
                                if picked {
                                    break;
                                }
                            }
                        }
                        if !picked {
                            if button == 1 {
                                setting.value.step_down();
                            } else {
                                setting.value.step_up();
                            }
                            changed = true;
                        }
                    }
                }
                SettingValue::Color(c) => {
                    let dot_sz = 10.0;
                    let dot_gap = 3.0;
                    let start_x = row.x + 2.0;
                    let dy = row.y + 9.0;
                    let mut picked = false;
                    if button == 0 {
                        for (ci, &sw_col) in COLOR_SWATCHES.iter().enumerate() {
                            let sx = start_x + ci as f32 * (dot_sz + dot_gap);
                            if sx + dot_sz > row.right() {
                                break;
                            }
                            if Rect::new(sx, dy, dot_sz, dot_sz).contains(mx, my) {
                                *c = sw_col;
                                changed = true;
                                picked = true;
                                break;
                            }
                        }
                    }
                    if !picked {
                        if button == 1 {
                            setting.value.step_down();
                        } else {
                            setting.value.step_up();
                        }
                        changed = true;
                    }
                }
            }
            break;
        }

        // Check Bind row at bottom of inline accordion
        let bind_r = Rect::new(area.x, cur_y, area.w, 17.0);
        if bind_r.contains(mx, my) {
            bind_action = Some(button);
        }
    }

    if let Some(btn) = bind_action {
        if btn == 1 {
            if let Some(m) = state.get_module_mut(mod_id) {
                m.keybind = -1;
                let nm = m.name;
                state.push_notification(format!("{nm}: Unbound"), now_ms);
            }
            state.gui.binding_module = None;
            persist_now(state);
        } else if btn == 0 {
            state.gui.binding_module = if state.gui.binding_module == Some(mod_id) {
                None
            } else {
                Some(mod_id)
            };
        }
        return;
    }

    if let Some(drag) = start_drag {
        if let Ok(mut rt) = ui_runtime().lock() {
            rt.active_slider_drag = Some(drag);
        }
    }
    if changed {
        if mod_id == "blur_background" {
            let mode_is_none = state.get_str("blur_background", "mode", "auto") == "none";
            if let Some(m) = state.get_module_mut("blur_background") {
                m.enabled = !mode_is_none;
            }
        }
        persist_now(state);
    }
}

/// Shared scroll delta handler for per-column independent smooth scrolling (or Schematic Studio).
fn apply_scroll_input(mx: f32, my: f32, scroll_y: f64, state: &mut DytonState) {
    let [sw, sh] = state.gui.last_screen_size;
    let cl = compute_column_layout(sw, sh, 1.0);
    let step = -(scroll_y as f32) * 26.0;

    if state.gui.schematic_browser_open {
        let (entries, _, _, _, _) =
            crate::features::schematic_catalog::snapshot_for_gui(&state.gui.search_query);
        let list_h = (cl.studio_win.h - 28.0).max(24.0);
        let max_list = (entries.len() as f32 * 38.0 - list_h).max(0.0);
        if let Ok(mut rt) = ui_runtime().lock() {
            rt.target_scroll = safe_clamp(rt.target_scroll + step, 0.0, max_list);
            state.gui.scroll_offset = rt.target_scroll;
        }
        return;
    }

    let (page, expand_anims) = ui_runtime()
        .lock()
        .map(|rt| (rt.col_page.min(1), rt.module_expand_anim.clone()))
        .unwrap_or((0, HashMap::new()));

    for col_i in 0..5 {
        if cl.cols[col_i].contains(mx, my) {
            let indices = column_module_indices(state, page, col_i);
            let content_h = column_content_height(state, &indices, cl.col_viewports[col_i].w, &expand_anims);
            let max_s = (content_h - cl.col_viewports[col_i].h).max(0.0);
            if let Ok(mut rt) = ui_runtime().lock() {
                rt.col_target_scroll[col_i] = safe_clamp(rt.col_target_scroll[col_i] + step, 0.0, max_s);
            }
            break;
        }
    }
}

/// Handles screen-space mouse wheel scrolling while our ClickGUI screen is open.
pub fn handle_screen_mouse_scrolled_pre(
    host: &dyn ClientHost,
    event: &mut ScreenMouseScrolledPreEvent<'_>,
    state: &mut DytonState,
) -> Flow {
    if !is_our_screen_active(host, state) {
        return Flow::Continue;
    }
    let now_ms = host.millis();
    let should_apply = ui_runtime()
        .lock()
        .map(|mut rt| {
            if now_ms.saturating_sub(rt.last_scroll_ms) >= 4 || rt.last_scroll_ms == 0 {
                rt.last_scroll_ms = now_ms;
                true
            } else {
                false
            }
        })
        .unwrap_or(true);
    if should_apply {
        let [mx, my] = event.screen.mouse;
        apply_scroll_input(mx, my, event.scroll[1], state);
    }
    event.cancelled = true;
    Flow::Cancel
}

/// Fallback gameplay mouse scrolling hook (cancels & deduplicates scrolling if our ClickGUI screen is open).
pub fn handle_mouse_scrolling(
    host: &mut dyn ClientHost,
    event: &mut MouseScrollingEvent,
    state: &mut DytonState,
) -> Flow {
    if !is_our_screen_active(host, state) {
        return Flow::Continue;
    }
    let now_ms = host.millis();
    let should_apply = ui_runtime()
        .lock()
        .map(|mut rt| {
            if now_ms.saturating_sub(rt.last_scroll_ms) >= 4 || rt.last_scroll_ms == 0 {
                rt.last_scroll_ms = now_ms;
                true
            } else {
                false
            }
        })
        .unwrap_or(true);
    if should_apply {
        let [mx, my] = event.cursor;
        let dy = if event.scroll[1].abs() > 1e-4 {
            event.scroll[1]
        } else {
            event.accumulated[1] as f64
        };
        apply_scroll_input(mx, my, dy, state);
    }
    event.cancelled = true;
    Flow::Cancel
}

/// Handles key presses routed through Horizon's open-screen pipeline (Backspace, Tab, Enter, Ctrl+V, ESC).
pub fn handle_screen_key_pressed_pre(
    host: &dyn ClientHost,
    event: &mut ScreenKeyPressedPreEvent<'_>,
    state: &mut DytonState,
) -> Flow {
    if !is_our_screen_active(host, state) {
        return Flow::Continue;
    }

    // While capturing a keybind, block default screen Escape/Tab behaviour.
    if state.gui.binding_module.is_some() {
        event.cancelled = true;
        return Flow::Cancel;
    }

    let k = event.key.to_ascii_lowercase();
    let ctrl = (event.modifiers & 2) != 0;

    // Spotlight Quick Command Palette keyboard navigation & execution
    if state.gui.palette_open {
        let now_ms = host.millis();
        let items = palette_results(state);
        match k.as_str() {
            "key.keyboard.escape" => {
                close_command_palette(state, now_ms);
            }
            "key.keyboard.up" => {
                if !items.is_empty() {
                    let cur = state.gui.palette_selected.min(items.len() - 1);
                    state.gui.palette_selected = if cur == 0 { items.len() - 1 } else { cur - 1 };
                }
            }
            "key.keyboard.down" | "key.keyboard.tab" => {
                if !items.is_empty() {
                    state.gui.palette_selected = (state.gui.palette_selected + 1) % items.len();
                }
            }
            "key.keyboard.backspace" => {
                if ctrl {
                    state.gui.palette_query.clear();
                } else {
                    state.gui.palette_query.pop();
                }
                state.gui.palette_selected = 0;
            }
            "key.keyboard.v" if ctrl => {
                if let Some(clip) = host.clipboard_text() {
                    for ch in clip.chars() {
                        if !ch.is_control() && state.gui.palette_query.chars().count() < 48 {
                            state.gui.palette_query.push(ch);
                        }
                    }
                    state.gui.palette_selected = 0;
                }
            }
            "key.keyboard.enter" | "key.keyboard.keypad.enter" => {
                if let Some(item) = items.get(state.gui.palette_selected).or_else(|| items.first()) {
                    let pos = read_player_pos(host, state);
                    let opened_gui = execute_palette_action(&item.action, pos, now_ms, state);
                    if !opened_gui {
                        close_command_palette(state, now_ms);
                    }
                } else {
                    close_command_palette(state, now_ms);
                }
            }
            _ => {}
        }
        event.cancelled = true;
        return Flow::Cancel;
    }

    if state.gui.search_focused {
        match k.as_str() {
            "key.keyboard.backspace" => {
                if ctrl {
                    state.gui.search_query.clear();
                } else {
                    state.gui.search_query.pop();
                }
                state.gui.scroll_offset = 0.0;
                if let Ok(mut rt) = ui_runtime().lock() {
                    rt.reset_grid_scroll();
                }
                event.cancelled = true;
                return Flow::Cancel;
            }
            "key.keyboard.enter" | "key.keyboard.keypad.enter" => {
                state.gui.search_focused = false;
                if state.gui.schematic_browser_open && !state.gui.search_query.trim().is_empty() {
                    let (_, _, active_tab, _, _) =
                        crate::features::schematic_catalog::snapshot_for_gui(&state.gui.search_query);
                    if active_tab == 5 || state.gui.search_query.contains('/') {
                        let _ = crate::features::schematic_catalog::search_github_async(
                            &state.gui.search_query,
                        );
                    }
                }
                event.cancelled = true;
                return Flow::Cancel;
            }
            "key.keyboard.escape" => {
                if !state.gui.search_query.is_empty() {
                    state.gui.search_query.clear();
                    state.gui.search_focused = false;
                    state.gui.scroll_offset = 0.0;
                    if let Ok(mut rt) = ui_runtime().lock() {
                        rt.last_search_clear_ms = host.millis();
                        rt.reset_grid_scroll();
                    }
                    event.cancelled = true;
                    return Flow::Cancel;
                }
                return Flow::Continue;
            }
            "key.keyboard.v" if ctrl => {
                if let Some(clip) = host.clipboard_text() {
                    for ch in clip.chars() {
                        if !ch.is_control() && state.gui.search_query.chars().count() < MAX_SEARCH_LEN {
                            state.gui.search_query.push(ch);
                        }
                    }
                    state.gui.scroll_offset = 0.0;
                    if let Ok(mut rt) = ui_runtime().lock() {
                        rt.reset_grid_scroll();
                    }
                }
                event.cancelled = true;
                return Flow::Cancel;
            }
            _ => {}
        }
    } else if k == "key.keyboard.tab" && !event.repeat {
        // Tab smoothly toggles between Core (5 main columns) and More (5 extra columns)!
        if let Ok(mut rt) = ui_runtime().lock() {
            rt.col_page = (rt.col_page + 1) % 2;
            rt.col_target_scroll = [0.0; 5];
        }
        event.cancelled = true;
        return Flow::Cancel;
    }

    Flow::Continue
}

/// Handles typed characters into the ClickGUI Search Bar for instant cross-category live filtering.
pub fn handle_screen_char_typed_pre(
    host: &dyn ClientHost,
    event: &mut ScreenCharTypedPreEvent<'_>,
    state: &mut DytonState,
) -> Flow {
    if !is_our_screen_active(host, state) {
        return Flow::Continue;
    }
    if state.gui.binding_module.is_some() {
        event.cancelled = true;
        return Flow::Cancel;
    }
    if state.gui.palette_open {
        if !event.c.is_control() && state.gui.palette_query.chars().count() < 48 {
            state.gui.palette_query.push(event.c);
            state.gui.palette_selected = 0;
        }
        event.cancelled = true;
        return Flow::Cancel;
    }
    if state.gui.search_focused && !event.c.is_control() {
        if state.gui.search_query.chars().count() < MAX_SEARCH_LEN {
            state.gui.search_query.push(event.c);
            state.gui.scroll_offset = 0.0;
            if let Ok(mut rt) = ui_runtime().lock() {
                rt.reset_grid_scroll();
            }
        }
        event.cancelled = true;
        return Flow::Cancel;
    }
    Flow::Continue
}

/// Synchronizes ClickGUI state cleanly when Horizon closes the mod screen (via ESC or screen switch).
pub fn handle_screen_closing(
    host: &dyn ClientHost,
    event: &mut ScreenClosingEvent<'_>,
    state: &mut DytonState,
) {
    if event.screen.id == "mod" || host.mod_screen() == Some(MOD_SCREEN_ID) {
        state.gui.open = false;
        state.gui.palette_open = false;
        state.gui.search_focused = false;
        state.gui.binding_module = None;
        if let Ok(mut rt) = ui_runtime().lock() {
            rt.reset_transient();
        }
    }
}

/// Main ClickGUI / Spotlight Command Palette rendering hook invoked every frame while
/// `mod_screen_open("dyton_pro")` is active.
pub fn handle_screen_render_post(
    host: &dyn ClientHost,
    event: &mut ScreenRenderPostEvent<'_>,
    state: &mut DytonState,
) {
    if host.mod_screen() != Some(MOD_SCREEN_ID) {
        return;
    }

    let now_ms = host.millis();
    let [sw, sh] = event.draw.size();
    state.gui.last_screen_size = [sw, sh];
    let [mx, my] = event.screen.mouse;

    if state.gui.palette_open {
        render_command_palette_frame(event.draw, mx, my, now_ms, state);
    } else {
        state.gui.open = true;
        render_click_gui_frame(event.draw, mx, my, now_ms, state);
    }
}

// ============================================================================
// Core Rendering Pipeline (Testable with Mock DrawContext!)
// ============================================================================

/// Computes a harmonious Rise 6 / Nurik dual-tone companion accent color for gradients & glows.
#[inline]
fn secondary_accent(accent: u32) -> u32 {
    let r = ((accent >> 16) & 0xFF) as f32;
    let g = ((accent >> 8) & 0xFF) as f32;
    let b = (accent & 0xFF) as f32;
    // Shift hue harmoniously toward violet/cyan/amber depending on dominant channel
    let (sr, sg, sb) = if b > r && g > r {
        // Cyan/Teal -> Electric Violet-Blue
        (132.0, 92.0, 255.0)
    } else if r > g && b > g {
        // Magenta/Purple -> Vibrant Cyan
        (46.0, 214.0, 255.0)
    } else if r > b && g < 120.0 {
        // Crimson -> Warm Coral-Amber
        (255.0, 148.0, 68.0)
    } else {
        // Gold/Emerald/Neutral -> Soft Sky-Indigo
        (86.0, 168.0, 255.0)
    };
    let nr = (r * 0.25 + sr * 0.75).clamp(0.0, 255.0) as u32;
    let ng = (g * 0.25 + sg * 0.75).clamp(0.0, 255.0) as u32;
    let nb = (b * 0.25 + sb * 0.75).clamp(0.0, 255.0) as u32;
    0xFF00_0000 | (nr << 16) | (ng << 8) | nb
}

/// Renders one complete 5-Column Animated Dropdown ClickGUI frame into `draw`.
pub fn render_click_gui_frame(
    draw: &mut dyn DrawContext,
    mx: f32,
    my: f32,
    now_ms: u64,
    state: &mut DytonState,
) {
    font::sync_click_gui_font(state);
    let [sw, sh] = draw.size();
    state.gui.last_screen_size = [sw, sh];
    let animated = state.is_enabled("animations");
    let theme = state.current_theme();
    let time_sec = now_ms as f32 * 0.001;

    // Smooth open progress (0.0 -> 1.0 over 180ms)
    let elapsed_ms = if state.gui.open_anim_ms == 0 {
        1000
    } else {
        now_ms.saturating_sub(state.gui.open_anim_ms)
    };
    let open_t = if !animated || state.gui.open_anim_ms == 0 {
        1.0
    } else {
        (elapsed_ms as f32 / 180.0).clamp(0.0, 1.0)
    };
    let alpha_mul = ease_out_cubic(open_t);

    // Advance all fluid animations (accordion, toggles, hover, smooth scroll, accent color lerp, drags)
    let anim = update_runtime_and_drags(mx, my, now_ms, animated, theme.accent, state);
    let accent = anim.smooth_accent;
    let accent2 = secondary_accent(accent);
    let cl = compute_column_layout(sw, sh, open_t);

    // 1. Clean Subtle Matte Dark Backdrop (or custom user video if explicitly configured for backdrop)
    let bg_cfg = bg_engine::BackgroundSettings::from_state(state);
    let drew_custom_backdrop = bg_cfg.draws_backdrop()
        && bg_engine::draw_background_rect(
            draw,
            0.0,
            0.0,
            sw,
            sh,
            &bg_cfg,
            accent,
            accent2,
            time_sec,
            alpha_mul,
        );
    if !drew_custom_backdrop {
        let dim_a = if state.is_enabled("blur_background") { 0x62 } else { 0x38 };
        draw.fill([0.0, 0.0, sw, sh], scale_alpha(with_alpha(0x0005_070C, dim_a), alpha_mul));
    }

    // 2. Floating Minimal Top Bar (Search + Core/More + 4 Pro Swatches + HUD + Build + X)
    draw_column_top_bar(draw, &cl, mx, my, now_ms, accent, anim.page, anim.page_pill_anim, alpha_mul, state);

    // 3. Either Full-Pane Schematic Studio OR 5 Floating Vertical Dropdown Columns!
    if state.gui.schematic_browser_open {
        let compat = compute_layout(sw, sh, open_t, 0.0);
        let (entries, _, _, _, _) =
            crate::features::schematic_catalog::snapshot_for_gui(&state.gui.search_query);
        let studio = schematic_studio_area(&compat);
        let max_s = (entries.len() as f32 * 38.0 - (studio.h - 28.0).max(24.0)).max(0.0);
        draw_rounded_shadow(draw, compat.win.x, compat.win.y, compat.win.w, compat.win.h, 8.0, 10.0, 3.0, 0x48, alpha_mul);
        draw_rounded_rect(draw, compat.win.x, compat.win.y, compat.win.w, compat.win.h, 8.0, scale_alpha(0xEC0B_0D12, alpha_mul));
        draw_rounded_border(draw, compat.win.x, compat.win.y, compat.win.w, compat.win.h, 8.0, 1.0, scale_alpha(0x18FF_FFFF, alpha_mul));
        let mut dummy_hint = None;
        draw_schematic_studio(
            draw,
            &compat,
            safe_clamp(anim.studio_scroll, 0.0, max_s),
            max_s,
            mx,
            my,
            ThemePalette { accent, ..theme },
            alpha_mul,
            state,
            &mut dummy_hint,
        );
    } else {
        for col_i in 0..5 {
            // Staggered smooth column cascade on open!
            let col_open_t = if !animated || state.gui.open_anim_ms == 0 {
                1.0
            } else {
                let delay = (col_i as u64) * 24;
                (elapsed_ms.saturating_sub(delay) as f32 / 190.0).clamp(0.0, 1.0)
            };
            let col_alpha = ease_out_cubic(col_open_t);
            let col_slide_y = (1.0 - col_alpha) * 14.0;
            draw_dropdown_column(
                draw,
                &cl,
                anim.page,
                col_i,
                col_slide_y,
                col_alpha,
                mx,
                my,
                now_ms,
                accent,
                &anim,
                state,
            );
        }
    }

    // 4. Interactive Drag-and-Drop HUD Editor Overlays when [HUD] is toggled on
    if state.is_enabled("hud_editor") {
        draw_hud_editor_overlay(draw, &cl, mx, my, accent, alpha_mul, state);
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_hud_editor_overlay(
    draw: &mut dyn DrawContext,
    cl: &ColumnLayout,
    mx: f32,
    my: f32,
    accent: u32,
    alpha_mul: f32,
    state: &DytonState,
) {
    let active_drag_id = ui_runtime()
        .lock()
        .ok()
        .and_then(|rt| rt.active_hud_drag.map(|d| d.widget_id));
    let rects = crate::features::render::snapshot_hud_widget_rects();

    for (wid, label, r) in &rects {
        let rect = Rect::new(r[0] - 2.0, r[1] - 2.0, r[2] + 4.0, r[3] + 4.0);
        let is_dragged = active_drag_id == Some(*wid);
        let in_ui = cl.top_bar.contains(mx, my) || cl.cols.iter().any(|c| c.contains(mx, my));
        let hovered = !in_ui && rect.contains(mx, my);
        let border_col = if is_dragged {
            with_alpha(lighten(accent, 0.2), 0xFF)
        } else if hovered {
            with_alpha(accent, 0xEE)
        } else {
            with_alpha(accent, 0x80)
        };
        if is_dragged || hovered {
            draw_rounded_rect(
                draw,
                rect.x,
                rect.y,
                rect.w,
                rect.h,
                5.0,
                scale_alpha(with_alpha(accent, if is_dragged { 0x30 } else { 0x1A }), alpha_mul),
            );
        }
        draw_rounded_border(draw, rect.x, rect.y, rect.w, rect.h, 5.0, 1.1, scale_alpha(border_col, alpha_mul));

        let tw = draw.styled_text_width_scaled(label, 0.74) + 8.0;
        let ty = if rect.y >= 16.0 { rect.y - 12.0 } else { rect.bottom() + 2.0 };
        draw_rounded_rect(
            draw,
            rect.x,
            ty,
            tw,
            11.0,
            3.5,
            scale_alpha(if is_dragged { with_alpha(accent, 0xEE) } else { 0xDC0B_0D12 }, alpha_mul),
        );
        draw.styled_text_scaled(
            label,
            [rect.x + 4.0, ty + 2.0],
            scale_alpha(if is_dragged { 0xFF0A_0C10 } else { 0xFFE2_E8F0 }, alpha_mul),
            0.74,
            false,
        );
    }

    let banner = if let Some(wid) = active_drag_id {
        let [dx, dy] = state.hud_offsets.get(wid).copied().unwrap_or([0.0, 0.0]);
        format!("HUD: {} ({:+.0}, {:+.0}) • RMB Reset", hud_widget_label(wid), dx, dy)
    } else {
        "HUD Editor • Drag widgets • RMB Reset".to_string()
    };
    let bw = draw.styled_text_width_scaled(&banner, 0.78) + 16.0;
    let bx = ((cl.screen_w - bw) * 0.5).max(8.0);
    let by = (cl.screen_h - 22.0).max(40.0);
    draw_rounded_rect(draw, bx, by, bw, 15.0, 5.0, scale_alpha(0xE60B_0D12, alpha_mul));
    draw_rounded_border(draw, bx, by, bw, 15.0, 5.0, 1.0, scale_alpha(with_alpha(accent, 0x88), alpha_mul));
    draw.styled_text_scaled(&banner, [bx + 8.0, by + 4.0], scale_alpha(0xFFF1_F5F9, alpha_mul), 0.78, false);
}

struct ColumnAnimSnapshot {
    page: usize,
    page_pill_anim: f32,
    col_scrolls: [f32; 5],
    studio_scroll: f32,
    smooth_accent: u32,
    toggle_anims: HashMap<&'static str, f32>,
    hover_anims: HashMap<&'static str, f32>,
    expand_anims: HashMap<&'static str, f32>,
    slider_ratios: HashMap<(&'static str, usize), f32>,
}

fn update_runtime_and_drags(
    mx: f32,
    my: f32,
    now_ms: u64,
    animated: bool,
    target_accent: u32,
    state: &mut DytonState,
) -> ColumnAnimSnapshot {
    let mut slider_update: Option<(&'static str, usize, f32)> = None;
    let mut hud_drag_update: Option<(&'static str, f32, f32)> = None;
    let [sw, sh] = state.gui.last_screen_size;
    let cl = compute_column_layout(sw, sh, 1.0);

    let (dt_sec, page) = if let Ok(mut rt) = ui_runtime().lock() {
        let dt_ms = if rt.last_frame_ms == 0 {
            16
        } else {
            now_ms.saturating_sub(rt.last_frame_ms).clamp(1, 100)
        };
        rt.last_frame_ms = now_ms;
        let dt_sec = dt_ms as f32 / 1000.0;

        // Sync single expanded_module (if set externally by tests/commands) into expanded_modules set
        if let Some(ext_id) = state.gui.expanded_module {
            rt.expanded_modules.insert(ext_id);
        }

        if let Some(drag) = rt.active_slider_drag {
            let ratio = ((mx - drag.track_x) / drag.track_w.max(1.0)).clamp(0.0, 1.0);
            slider_update = Some((drag.module_id, drag.setting_index, ratio));
        }

        if let Some(hdrag) = rt.active_hud_drag {
            let mut dx = hdrag.orig_dx + (mx - hdrag.start_mx);
            let mut dy = hdrag.orig_dy + (my - hdrag.start_my);
            if state.is_enabled("grid_snap") {
                dx = (dx / 8.0).round() * 8.0;
                dy = (dy / 8.0).round() * 8.0;
            }
            hud_drag_update = Some((
                hdrag.widget_id,
                dx.clamp(-1600.0, 1600.0),
                dy.clamp(-1000.0, 1000.0),
            ));
        }

        rt.smooth_scroll = smooth_approach(rt.smooth_scroll, rt.target_scroll, dt_sec, 18.0, animated);
        rt.page_pill_anim = smooth_approach(rt.page_pill_anim, rt.col_page as f32, dt_sec, 16.0, animated);

        // Smooth accent color transition when switching themes (White / Orange / Blue / Red)
        let tr = ((target_accent >> 16) & 0xFF) as f32;
        let tg = ((target_accent >> 8) & 0xFF) as f32;
        let tb = (target_accent & 0xFF) as f32;
        let cur_rgb = rt.smooth_accent_rgb.unwrap_or([tr, tg, tb]);
        rt.smooth_accent_rgb = Some([
            smooth_approach(cur_rgb[0], tr, dt_sec, 12.0, animated),
            smooth_approach(cur_rgb[1], tg, dt_sec, 12.0, animated),
            smooth_approach(cur_rgb[2], tb, dt_sec, 12.0, animated),
        ]);

        // Smooth per-module toggle, accordion expand, and slider fill animations
        for m in &state.modules {
            let t_target = if m.enabled { 1.0 } else { 0.0 };
            let te = rt.card_toggle_anim.entry(m.id).or_insert(t_target);
            *te = smooth_approach(*te, t_target, dt_sec, 15.0, animated);

            let exp_target = if rt.expanded_modules.contains(m.id) { 1.0 } else { 0.0 };
            let ee = rt.module_expand_anim.entry(m.id).or_insert(exp_target);
            *ee = smooth_approach(*ee, exp_target, dt_sec, 16.0, animated);

            if *ee > 0.01 {
                for (si, s) in m.settings.iter().enumerate() {
                    if matches!(s.value, SettingValue::Float { .. } | SettingValue::Int { .. }) {
                        let sr = slider_ratio(&s.value);
                        let se = rt.slider_smooth_ratio.entry((m.id, si)).or_insert(sr);
                        *se = smooth_approach(*se, sr, dt_sec, 22.0, animated);
                    }
                }
            }
        }

        (dt_sec, rt.col_page.min(1))
    } else {
        (0.016, 0)
    };

    if let Some((mod_id, s_idx, ratio)) = slider_update {
        let mut changed = false;
        if let Some(m) = state.get_module_mut(mod_id) {
            if let Some(setting) = m.settings.get_mut(s_idx) {
                changed = apply_slider_ratio(&mut setting.value, ratio);
            }
        }
        if changed {
            state.dirty_config = true;
            state.sync_server_flags();
        }
    }

    if let Some((wid, dx, dy)) = hud_drag_update {
        state.hud_offsets.insert(wid.to_string(), [dx, dy]);
        state.dirty_config = true;
    }

    // Clamp per-column scrolls and update per-module hover animations cleanly
    let mut snap = ColumnAnimSnapshot {
        page,
        page_pill_anim: page as f32,
        col_scrolls: [0.0; 5],
        studio_scroll: state.gui.scroll_offset,
        smooth_accent: target_accent,
        toggle_anims: HashMap::new(),
        hover_anims: HashMap::new(),
        expand_anims: HashMap::new(),
        slider_ratios: HashMap::new(),
    };

    if let Ok(mut rt) = ui_runtime().lock() {
        for col_i in 0..5 {
            let vp = cl.col_viewports[col_i];
            let indices = column_module_indices(state, page, col_i);
            let content_h = column_content_height(state, &indices, vp.w, &rt.module_expand_anim);
            let max_s = (content_h - vp.h).max(0.0);
            rt.col_target_scroll[col_i] = safe_clamp(rt.col_target_scroll[col_i], 0.0, max_s);
            rt.col_smooth_scroll[col_i] = smooth_approach(
                rt.col_smooth_scroll[col_i],
                rt.col_target_scroll[col_i],
                dt_sec,
                18.0,
                animated,
            );
            let scroll = rt.col_smooth_scroll[col_i];
            let in_vp = vp.contains(mx, my);
            let mut cur_y = vp.y - scroll;
            let inner_w = (vp.w - 10.0).max(36.0);
            for &mi in &indices {
                if let Some(m) = state.modules.get(mi) {
                    let exp_t = rt.module_expand_anim.get(m.id).copied().unwrap_or(0.0);
                    let extra = if exp_t > 0.005 {
                        (inline_module_settings_height(m, inner_w) * ease_out_cubic(exp_t)).floor()
                    } else {
                        0.0
                    };
                    let hdr = Rect::new(vp.x, cur_y, vp.w, 22.0);
                    cur_y += 22.0 + extra + 4.0;
                    let target = if in_vp && hdr.contains(mx, my) { 1.0 } else { 0.0 };
                    let he = rt.card_hover_anim.entry(m.id).or_insert(0.0);
                    *he = smooth_approach(*he, target, dt_sec, 16.0, animated);
                }
            }
        }

        let rgb = rt.smooth_accent_rgb.unwrap_or([248.0, 250.0, 252.0]);
        snap.smooth_accent = 0xFF00_0000
            | ((rgb[0].round().clamp(0.0, 255.0) as u32) << 16)
            | ((rgb[1].round().clamp(0.0, 255.0) as u32) << 8)
            | (rgb[2].round().clamp(0.0, 255.0) as u32);
        snap.page_pill_anim = rt.page_pill_anim;
        snap.col_scrolls = rt.col_smooth_scroll;
        snap.studio_scroll = rt.smooth_scroll;
        snap.toggle_anims = rt.card_toggle_anim.clone();
        snap.hover_anims = rt.card_hover_anim.clone();
        snap.expand_anims = rt.module_expand_anim.clone();
        snap.slider_ratios = rt.slider_smooth_ratio.clone();
    }

    snap
}

// ============================================================================
// Spotlight Quick Command Palette (`Ctrl+K`)
// ============================================================================

/// Executable action produced by a Spotlight Quick Command Palette selection.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PaletteAction {
    ToggleModule(&'static str),
    SetTheme(&'static str),
    SetSky(&'static str),
    RunCommand(String),
}

/// One searchable entry in the `Ctrl+K` Spotlight Command Palette.
#[derive(Debug, Clone)]
pub struct PaletteItem {
    pub title: String,
    pub subtitle: String,
    pub badge: String,
    pub active: bool,
    pub action: PaletteAction,
}

const SKY_PALETTE_ENTRIES: [(&str, &str); 17] = [
    ("milky_way", "Samanyolu Galaksisi (GPU)"),
    ("solar_system", "Güneş Sistemi — 7 Gezegen (GPU)"),
    ("black_hole", "Gargantua Kara Delik (GPU)"),
    ("saturn", "Halkalı Satürn Gezegeni (GPU)"),
    ("blood_eclipse", "Kanlı Güneş Tutulması (GPU)"),
    ("meteor_shower", "Meteor Yağmuru (GPU)"),
    ("supernova", "Süpernova Patlaması (GPU)"),
    ("synthwave", "Siber Günbatımı — Synthwave (GPU)"),
    ("binary_stars", "İkiz Güneşler — Tatooine (GPU)"),
    ("pulsar", "Kuasar & Pulsar Jetleri (GPU)"),
    ("wormhole", "Solucan Deliği — Wormhole (GPU)"),
    ("cyber_grid", "Siber Matris Kubbesi (GPU)"),
    ("crimson_moon", "Dev Kızıl Dolunay (GPU)"),
    ("sakura_twilight", "Sakura Alacakaranlığı (GPU)"),
    ("aurora", "Kutup Işıkları Aurora (GPU)"),
    ("nebula", "Kozmik Nebula (GPU)"),
    ("plasma", "Plazma Fırtınası (GPU)"),
];

/// Computes the centered Spotlight Command Palette window rectangle.
pub fn palette_window_rect(screen_w: f32, screen_h: f32) -> Rect {
    let sw = if screen_w.is_finite() && screen_w >= 320.0 { screen_w } else { 854.0 };
    let sh = if screen_h.is_finite() && screen_h >= 200.0 { screen_h } else { 480.0 };
    let w = 440.0_f32.min((sw - 28.0).max(260.0));
    let h = 290.0_f32.min((sh - 28.0).max(180.0));
    let x = ((sw - w) * 0.5).floor();
    let y = ((sh - h) * 0.34).floor().max(10.0);
    Rect::new(x, y, w, h)
}

/// Fuzzy-searches modules, themes, GPU skies, and `/dy` commands for the `Ctrl+K` palette.
pub fn palette_results(state: &DytonState) -> Vec<PaletteItem> {
    let raw_q = state.gui.palette_query.trim();
    let mut scored: Vec<(i32, PaletteItem)> = Vec::new();

    if raw_q.starts_with("/dy") || raw_q.starts_with(".dy") {
        scored.push((
            1000,
            PaletteItem {
                title: format!("Komutu Çalıştır: {raw_q}"),
                subtitle: "DYTON+ Komut Satırı".to_string(),
                badge: "ENTER".to_string(),
                active: true,
                action: PaletteAction::RunCommand(raw_q.to_string()),
            },
        ));
    }

    if raw_q.is_empty() {
        // Curated fast-access deck when opening Ctrl+K
        for &(sky_id, sky_label) in &SKY_PALETTE_ENTRIES[..3] {
            let cur_sky = state.is_enabled("custom_sky")
                && state.get_str("custom_sky", "style", "black_hole").eq_ignore_ascii_case(sky_id);
            scored.push((
                90,
                PaletteItem {
                    title: format!("Gökyüzü: {sky_label}"),
                    subtitle: format!("custom_sky → {sky_id}"),
                    badge: if cur_sky { "AKTİF" } else { "GÖKYÜZÜ" }.to_string(),
                    active: cur_sky,
                    action: PaletteAction::SetSky(sky_id),
                },
            ));
        }
        for id in ["nametags", "hud_editor", "coords_hud", "pearl_predict"] {
            if let Some(m) = state.get_module(id) {
                scored.push((
                    80,
                    PaletteItem {
                        title: m.name.to_string(),
                        subtitle: format!("{} • {}", m.category.display_name(), m.description),
                        badge: if m.enabled { "AÇIK" } else { "KAPALI" }.to_string(),
                        active: m.enabled,
                        action: PaletteAction::ToggleModule(m.id),
                    },
                ));
            }
        }
        scored.push((
            70,
            PaletteItem {
                title: "HUD Konumlarını Sıfırla".to_string(),
                subtitle: "/dy hud reset".to_string(),
                badge: "KOMUT".to_string(),
                active: false,
                action: PaletteAction::RunCommand("/dy hud reset".to_string()),
            },
        ));
        return scored.into_iter().take(8).map(|(_, it)| it).collect();
    }

    let q = fold_turkish_lower(raw_q);

    // 1. All 138 modules
    for m in &state.modules {
        let id_f = fold_turkish_lower(m.id);
        let name_f = fold_turkish_lower(m.name);
        let desc_f = fold_turkish_lower(m.description);
        let score = if id_f == q || name_f == q {
            500
        } else if name_f.starts_with(&q) || id_f.starts_with(&q) {
            380
        } else if name_f.contains(&q) || id_f.contains(&q) {
            240
        } else if desc_f.contains(&q) {
            120
        } else {
            0
        };
        if score > 0 {
            scored.push((
                score,
                PaletteItem {
                    title: m.name.to_string(),
                    subtitle: format!("{} • {}", m.category.display_name(), m.id),
                    badge: if m.enabled { "AÇIK" } else { "KAPALI" }.to_string(),
                    active: m.enabled,
                    action: PaletteAction::ToggleModule(m.id),
                },
            ));
        }
    }

    // 2. All 6 GPU Skies
    let active_sky = state.get_str("custom_sky", "style", "black_hole");
    let sky_on = state.is_enabled("custom_sky");
    for &(sky_id, sky_label) in &SKY_PALETTE_ENTRIES {
        let id_f = fold_turkish_lower(sky_id);
        let lbl_f = fold_turkish_lower(sky_label);
        if id_f.contains(&q) || lbl_f.contains(&q) || q == "sky" || q == "gokyuzu" {
            let active = sky_on && active_sky.eq_ignore_ascii_case(sky_id);
            let score = if id_f.starts_with(&q) || lbl_f.starts_with(&q) { 360 } else { 220 };
            scored.push((
                score,
                PaletteItem {
                    title: format!("Gökyüzü: {sky_label}"),
                    subtitle: format!("Vulkan WGSL 1080p • {sky_id}"),
                    badge: if active { "AKTİF" } else { "GÖKYÜZÜ" }.to_string(),
                    active,
                    action: PaletteAction::SetSky(sky_id),
                },
            ));
        }
    }

    // 3. All 12 Themes
    let cur_theme_id = state.current_theme().id;
    for t in &THEMES {
        let id_f = fold_turkish_lower(t.id);
        let name_f = fold_turkish_lower(t.name);
        if id_f.contains(&q) || name_f.contains(&q) || q == "tema" || q == "theme" {
            let active = cur_theme_id == t.id;
            let score = if id_f.starts_with(&q) || name_f.starts_with(&q) { 340 } else { 200 };
            scored.push((
                score,
                PaletteItem {
                    title: format!("Tema: {}", t.name),
                    subtitle: format!("Renk paleti • {}", t.id),
                    badge: if active { "AKTİF" } else { "TEMA" }.to_string(),
                    active,
                    action: PaletteAction::SetTheme(t.id),
                },
            ));
        }
    }

    // 4. Built-in quick actions
    let builtins: [(&str, &str, &str); 3] = [
        ("HUD Konumlarını Sıfırla", "Tüm sürüklenen HUD kartlarını varsayılana döndür", "/dy hud reset"),
        ("Yapılandırmayı Kaydet", "dyton_pro.json dosyasına anında yaz", "/dy save"),
        ("ClickGUI Menüsünü Aç", "Tam modül ayar penceresine geç", "/dy gui"),
    ];
    for (title, sub, cmd) in builtins {
        if fold_turkish_lower(title).contains(&q) || fold_turkish_lower(cmd).contains(&q) {
            scored.push((
                210,
                PaletteItem {
                    title: title.to_string(),
                    subtitle: sub.to_string(),
                    badge: "KOMUT".to_string(),
                    active: false,
                    action: PaletteAction::RunCommand(cmd.to_string()),
                },
            ));
        }
    }

    scored.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.title.cmp(&b.1.title)));
    scored.into_iter().take(8).map(|(_, it)| it).collect()
}

/// Executes a selected `PaletteAction`. Returns `true` if the action transitioned to ClickGUI.
pub fn execute_palette_action(
    action: &PaletteAction,
    player_pos: [f64; 3],
    now_ms: u64,
    state: &mut DytonState,
) -> bool {
    match action {
        PaletteAction::ToggleModule(id) => {
            if state.toggle_module(id, now_ms).is_some() {
                persist_now(state);
            }
            false
        }
        PaletteAction::SetTheme(id) => {
            if state.set_theme(id) {
                let t = state.current_theme();
                if t.id == "cyberpunk" && state.get_str("blur_background", "mode", "auto") != "none" {
                    if let Some(m) = state.get_module_mut("blur_background") {
                        m.enabled = true;
                    }
                }
                state.push_notification(format!("Tema: {}", t.name), now_ms);
                persist_now(state);
            }
            false
        }
        PaletteAction::SetSky(style) => {
            if let Some(m) = state.get_module_mut("custom_sky") {
                m.enabled = true;
                if let Some(s) = m.setting_mut("style") {
                    s.value.set_enum(style);
                }
            }
            state.push_notification(format!("Gökyüzü: {style}"), now_ms);
            persist_now(state);
            false
        }
        PaletteAction::RunCommand(cmd) => {
            if let Some(outcome) = execute_dy_command(cmd, player_pos, now_ms, state) {
                if outcome.save_disk {
                    persist_now(state);
                }
                state.push_notification(outcome.message, now_ms);
                if outcome.open_gui {
                    state.gui.palette_open = false;
                    state.gui.open = true;
                    state.gui.open_anim_ms = now_ms;
                    return true;
                }
            }
            false
        }
    }
}

/// Renders the centered Prism Liquid Glass `Ctrl+K` Spotlight Quick Command Palette.
pub fn render_command_palette_frame(
    draw: &mut dyn DrawContext,
    mx: f32,
    my: f32,
    now_ms: u64,
    state: &mut DytonState,
) {
    font::sync_click_gui_font(state);
    let [sw, sh] = draw.size();
    state.gui.last_screen_size = [sw, sh];
    let theme = state.current_theme();
    let accent2 = secondary_accent(theme.accent);
    let time_sec = now_ms as f32 * 0.001;
    let animated = state.is_enabled("animations");
    let open_t = if !animated || state.gui.open_anim_ms == 0 {
        1.0
    } else {
        (now_ms.saturating_sub(state.gui.open_anim_ms) as f32 / 140.0).clamp(0.0, 1.0)
    };
    let alpha_mul = ease_out_cubic(open_t);

    // Subtle dimmed backdrop
    draw.fill([0.0, 0.0, sw, sh], scale_alpha(0x6404_0710, alpha_mul));

    // Smoked obsidian glass card shell (clean Linear/Raycast style, zero neon rainbow)
    let _ = (accent2, time_sec);
    let mut pal = palette_window_rect(sw, sh);
    pal.y += (1.0 - alpha_mul) * 10.0;
    let radius = 7.0;
    draw_rounded_shadow(draw, pal.x, pal.y, pal.w, pal.h, radius, 10.0, 3.0, 0x48, alpha_mul);
    draw_rounded_rect_gradient(
        draw,
        pal.x,
        pal.y,
        pal.w,
        pal.h,
        radius,
        scale_alpha(0xF20C_0F16, alpha_mul),
        scale_alpha(0xF609_0B10, alpha_mul),
    );
    draw_rounded_border(
        draw,
        pal.x,
        pal.y,
        pal.w,
        pal.h,
        radius,
        1.0,
        scale_alpha(0x26FF_FFFF, alpha_mul),
    );
    draw.fill(
        [pal.x + radius, pal.y + 1.0, (pal.w - radius * 2.0).max(0.0), 1.0],
        scale_alpha(0x1AFF_FFFF, alpha_mul),
    );

    // Top search input bar (crisp 5px architectural input)
    let search_r = Rect::new(pal.x + 10.0, pal.y + 10.0, pal.w - 20.0, 26.0);
    draw_glass_pill(
        draw,
        search_r,
        5.0,
        scale_alpha(0xE808_0A0F, alpha_mul),
        scale_alpha(0xEC07_090D, alpha_mul),
        scale_alpha(with_alpha(theme.accent, 0x99), alpha_mul),
    );
    draw.styled_text(
        ">",
        [search_r.x + 9.0, search_r.y + 8.0],
        scale_alpha(with_alpha(theme.accent, 0xFF), alpha_mul),
        false,
    );

    let kbd_badge = "Ctrl+K";
    let kbd_w = draw.styled_text_width_scaled(kbd_badge, 0.78) + 10.0;
    let kbd_r = Rect::new(search_r.right() - kbd_w - 5.0, search_r.y + 5.5, kbd_w, 15.0);
    draw_glass_pill(
        draw,
        kbd_r,
        5.0,
        scale_alpha(0x8814_1C2E, alpha_mul),
        scale_alpha(0x980D_1220, alpha_mul),
        scale_alpha(0x30FF_FFFF, alpha_mul),
    );
    draw.styled_text_scaled(
        kbd_badge,
        [kbd_r.x + 5.0, kbd_r.y + 3.8],
        scale_alpha(0xFF94_A3B8, alpha_mul),
        0.78,
        false,
    );

    let input_max_w = (kbd_r.x - (search_r.x + 24.0) - 6.0).max(40.0);
    if state.gui.palette_query.is_empty() {
        let ph = truncate_text(draw, "Modül, tema, gökyüzü veya /dy komutu ara...", input_max_w);
        draw.styled_text(
            &ph,
            [search_r.x + 22.0, search_r.y + 8.0],
            scale_alpha(0xFF64_748B, alpha_mul),
            false,
        );
    } else {
        let blink = (now_ms / 480) % 2 == 0;
        let q_str = if blink {
            format!("{}|", state.gui.palette_query)
        } else {
            state.gui.palette_query.clone()
        };
        let shown = truncate_text(draw, &q_str, input_max_w);
        draw.styled_text(
            &shown,
            [search_r.x + 22.0, search_r.y + 8.0],
            scale_alpha(0xFFFF_FFFF, alpha_mul),
            false,
        );
    }

    // Divider line
    draw.fill(
        [pal.x + 12.0, pal.y + 41.0, pal.w - 24.0, 1.0],
        scale_alpha(0x1CFF_FFFF, alpha_mul),
    );

    // Search results list
    let items = palette_results(state);
    if !items.is_empty() && state.gui.palette_selected >= items.len() {
        state.gui.palette_selected = items.len() - 1;
    }
    let list_y = pal.y + 44.0;
    let row_h = 28.0;
    if items.is_empty() {
        let empty = "Sonuç bulunamadı — /dy ... komutu yazabilirsin";
        let ew = draw.styled_text_width(empty);
        draw.styled_text(
            empty,
            [pal.x + (pal.w - ew) * 0.5, list_y + 42.0],
            scale_alpha(0xFF64_748B, alpha_mul),
            false,
        );
    } else {
        for (idx, item) in items.iter().enumerate() {
            let rr = Rect::new(pal.x + 8.0, list_y + idx as f32 * row_h, pal.w - 16.0, row_h - 2.0);
            if rr.bottom() > pal.bottom() - 18.0 {
                break;
            }
            let hovered = rr.contains(mx, my);
            if hovered {
                state.gui.palette_selected = idx;
            }
            let selected = idx == state.gui.palette_selected;
            if selected {
                draw_glass_pill(
                    draw,
                    rr,
                    5.0,
                    scale_alpha(0xCC17_1C27, alpha_mul),
                    scale_alpha(0xCC13_1722, alpha_mul),
                    scale_alpha(0x22FF_FFFF, alpha_mul),
                );
                draw.fill(
                    [rr.x + 1.0, rr.y + 4.0, 2.0, (rr.h - 8.0).max(4.0)],
                    scale_alpha(with_alpha(theme.accent, 0xFF), alpha_mul),
                );
            }

            // Right status/category badge (sharp 4px keycap tag)
            let bw = draw.styled_text_width_scaled(&item.badge, 0.78) + 10.0;
            let br = Rect::new(rr.right() - bw - 6.0, rr.y + 5.5, bw, 15.0);
            draw_glass_pill(
                draw,
                br,
                4.0,
                scale_alpha(if item.active { with_alpha(theme.accent, 0x2A) } else { 0x6612_1620 }, alpha_mul),
                scale_alpha(if item.active { with_alpha(theme.accent, 0x20) } else { 0x660E_111A }, alpha_mul),
                scale_alpha(if item.active { with_alpha(theme.accent, 0x80) } else { 0x18FF_FFFF }, alpha_mul),
            );
            draw.styled_text_scaled(
                &item.badge,
                [br.x + 5.0, br.y + 3.8],
                scale_alpha(if item.active { with_alpha(lighten(theme.accent, 0.25), 0xFF) } else { 0xFF88_96AB }, alpha_mul),
                0.78,
                false,
            );

            let text_w = (br.x - (rr.x + 10.0) - 8.0).max(40.0);
            let title_s = truncate_text(draw, &item.title, text_w);
            draw.styled_text(
                &title_s,
                [rr.x + 10.0, rr.y + 4.0],
                scale_alpha(if selected { 0xFFFF_FFFF } else { 0xFFE2_E8F0 }, alpha_mul),
                false,
            );
            let sub_s = truncate_text(draw, &item.subtitle, text_w);
            draw.styled_text_scaled(
                &sub_s,
                [rr.x + 10.0, rr.y + 15.2],
                scale_alpha(0xFF7D_8FA9, alpha_mul),
                0.78,
                false,
            );
        }
    }

    // Bottom hint footer
    let hint = "↑↓ Seç • Enter Çalıştır • RShift ClickGUI • ESC Kapat";
    let hw = draw.styled_text_width_scaled(hint, 0.80);
    draw.styled_text_scaled(
        hint,
        [pal.x + (pal.w - hw) * 0.5, pal.bottom() - 13.5],
        scale_alpha(0xFF64_748B, alpha_mul),
        0.80,
        false,
    );
}

/// Draws a true smooth anti-aliased frosted glass pill/card (`gui_primitives` rounded gradient + crisp border).
#[inline]
fn draw_glass_pill(
    draw: &mut dyn DrawContext,
    r: Rect,
    radius: f32,
    top_col: u32,
    bot_col: u32,
    border_col: u32,
) {
    if r.w < 3.0 || r.h < 3.0 {
        return;
    }
    let rad = radius.min(r.w * 0.5).min(r.h * 0.5);
    draw_rounded_rect_gradient(draw, r.x, r.y, r.w, r.h, rad, top_col, bot_col);
    if (border_col >> 24) > 0 {
        draw_rounded_border(draw, r.x, r.y, r.w, r.h, rad, 1.0, border_col);
    }
}

/// Truncates `text` gracefully with `..` so it never exceeds `max_width` GUI pixels.
pub fn truncate_text(draw: &dyn DrawContext, text: &str, max_width: f32) -> String {
    if max_width <= 6.0 {
        return String::new();
    }
    if draw.styled_text_width(text) <= max_width {
        return text.to_string();
    }
    let ellipsis = "..";
    let ellipsis_w = draw.styled_text_width(ellipsis);
    if max_width <= ellipsis_w {
        return String::new();
    }
    let mut out = String::new();
    for ch in text.chars() {
        out.push(ch);
        if draw.styled_text_width(&out) + ellipsis_w > max_width {
            out.pop();
            break;
        }
    }
    out.push_str(ellipsis);
    out
}

/// Word-wraps `text` into at most `max_lines` lines fitting within `max_width` GUI pixels.
pub fn wrap_lines(draw: &dyn DrawContext, text: &str, max_width: f32, max_lines: usize) -> Vec<String> {
    if max_lines == 0 || max_width <= 12.0 {
        return Vec::new();
    }
    let mut lines = Vec::new();
    let mut current = String::new();
    for word in text.split_whitespace() {
        let candidate = if current.is_empty() {
            word.to_string()
        } else {
            format!("{current} {word}")
        };
        if draw.styled_text_width(&candidate) <= max_width {
            current = candidate;
        } else {
            if !current.is_empty() {
                lines.push(current);
                if lines.len() >= max_lines {
                    if let Some(last) = lines.last_mut() {
                        *last = truncate_text(draw, &format!("{last} {word}"), max_width);
                    }
                    return lines;
                }
            }
            current = truncate_text(draw, word, max_width);
        }
    }
    if !current.is_empty() && lines.len() < max_lines {
        lines.push(current);
    }
    lines
}

// ============================================================================
// 5-Column Animated Dropdown ClickGUI Renderers
// ============================================================================

/// Draws a crisp vector checkmark (`✓`) or cross (`×`) inside expanded column booleans.
fn draw_bool_glyph(draw: &mut dyn DrawContext, x: f32, y: f32, checked: bool, alpha_mul: f32) {
    if checked {
        let col = scale_alpha(0xFF4A_DE80, alpha_mul);
        draw.quad(
            [
                [x + 1.0, y + 4.4],
                [x + 2.0, y + 3.4],
                [x + 4.0, y + 5.5],
                [x + 3.2, y + 6.5],
            ],
            col,
        );
        draw.quad(
            [
                [x + 3.0, y + 5.5],
                [x + 7.2, y + 1.4],
                [x + 8.1, y + 2.3],
                [x + 3.8, y + 6.5],
            ],
            col,
        );
    } else {
        let col = scale_alpha(0xFFEF_4444, alpha_mul);
        draw.quad(
            [
                [x + 1.5, y + 1.8],
                [x + 2.4, y + 1.0],
                [x + 7.2, y + 5.8],
                [x + 6.3, y + 6.7],
            ],
            col,
        );
        draw.quad(
            [
                [x + 6.3, y + 1.0],
                [x + 7.2, y + 1.8],
                [x + 2.4, y + 6.7],
                [x + 1.5, y + 5.8],
            ],
            col,
        );
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_column_top_bar(
    draw: &mut dyn DrawContext,
    cl: &ColumnLayout,
    mx: f32,
    my: f32,
    now_ms: u64,
    accent: u32,
    page: usize,
    page_pill_anim: f32,
    alpha_mul: f32,
    state: &DytonState,
) {
    let tb = cl.top_bar;
    draw_rounded_shadow(draw, tb.x, tb.y, tb.w, tb.h, 7.0, 8.0, 2.5, 0x42, alpha_mul);
    draw_rounded_rect(draw, tb.x, tb.y, tb.w, tb.h, 7.0, scale_alpha(0xEC0B_0D12, alpha_mul));
    draw_rounded_border(draw, tb.x, tb.y, tb.w, tb.h, 7.0, 1.0, scale_alpha(0x18FF_FFFF, alpha_mul));

    // Search input (Image 2 minimal style)
    let sr = cl.search_rect;
    let sr_hov = sr.contains(mx, my);
    if state.gui.search_focused || sr_hov {
        draw_rounded_rect(
            draw,
            sr.x,
            sr.y,
            sr.w,
            sr.h,
            5.0,
            scale_alpha(0xA012_151E, alpha_mul),
        );
        draw_rounded_border(
            draw,
            sr.x,
            sr.y,
            sr.w,
            sr.h,
            5.0,
            1.0,
            scale_alpha(
                if state.gui.search_focused { with_alpha(accent, 0x99) } else { 0x22FF_FFFF },
                alpha_mul,
            ),
        );
    }

    let mag_col = scale_alpha(
        if state.gui.search_focused { accent } else { 0xFF7B_879C },
        alpha_mul,
    );
    let mcx = sr.x + 10.0;
    let mcy = sr.y + sr.h * 0.5 - 0.6;
    draw_circle_outline(draw, mcx, mcy, 3.0, 1.1, mag_col);
    draw.quad(
        [
            [mcx + 1.9, mcy + 1.9],
            [mcx + 2.7, mcy + 1.2],
            [mcx + 4.9, mcy + 3.5],
            [mcx + 4.1, mcy + 4.3],
        ],
        mag_col,
    );

    let max_tw = (sr.w - 34.0).max(20.0);
    if state.gui.search_query.is_empty() && !state.gui.search_focused {
        let ph = truncate_text(draw, "Search modules...", max_tw);
        draw.styled_text_scaled(&ph, [sr.x + 19.0, sr.y + 6.0], scale_alpha(0xFF64_7084, alpha_mul), 0.90, false);
    } else {
        let blink = state.gui.search_focused && ((now_ms / 480) % 2 == 0);
        let q = if blink {
            format!("{}|", state.gui.search_query)
        } else {
            state.gui.search_query.clone()
        };
        let shown = truncate_text(draw, &q, max_tw);
        draw.styled_text_scaled(&shown, [sr.x + 19.0, sr.y + 6.0], scale_alpha(0xFFF8_FAFC, alpha_mul), 0.90, false);
    }
    if !state.gui.search_query.is_empty() {
        let cr = cl.search_clear_rect;
        let ch = cr.contains(mx, my);
        draw.styled_text_scaled(
            "x",
            [cr.x + 4.5, cr.y + 5.0],
            scale_alpha(if ch { 0xFFEF_4444 } else { 0xFF8C_98AB }, alpha_mul),
            0.88,
            false,
        );
    }

    // Core / More smooth gliding 2-page switch
    let p0 = cl.page_rects[0];
    let p1 = cl.page_rects[1];
    let track = Rect::new(p0.x - 1.5, p0.y - 1.0, (p1.right() - p0.x) + 3.0, p0.h + 2.0);
    draw_rounded_rect(draw, track.x, track.y, track.w, track.h, 5.0, scale_alpha(0xA008_0A0F, alpha_mul));
    let glide_x = p0.x + (p1.x - p0.x) * page_pill_anim.clamp(0.0, 1.0);
    draw_rounded_rect(
        draw,
        glide_x,
        p0.y,
        p0.w,
        p0.h,
        4.5,
        scale_alpha(with_alpha(accent, 0x26), alpha_mul),
    );
    draw_rounded_border(
        draw,
        glide_x,
        p0.y,
        p0.w,
        p0.h,
        4.5,
        1.0,
        scale_alpha(with_alpha(accent, 0x88), alpha_mul),
    );

    let labels = ["Core", "More"];
    for (pi, &pr) in cl.page_rects.iter().enumerate() {
        let active = !state.gui.schematic_browser_open && page == pi;
        let hov = pr.contains(mx, my);
        let tw = draw.styled_text_width_scaled(labels[pi], 0.84);
        let col = if active {
            0xFFF8_FAFC
        } else if hov {
            0xFFCB_D5E1
        } else {
            0xFF6B_778C
        };
        draw.styled_text_scaled(
            labels[pi],
            [pr.x + (pr.w - tw) * 0.5, pr.y + 5.5],
            scale_alpha(col, alpha_mul),
            0.84,
            false,
        );
    }

    // 4 Pro Accent Swatches (White, Orange, Blue, Red)
    let cur_tid = state.current_theme().id;
    for (si, &swr) in cl.swatch_rects.iter().enumerate() {
        let (tid, col) = PRO_THEME_SWATCHES[si];
        let active = cur_tid == tid;
        let hov = swr.contains(mx, my);
        let cx = swr.x + swr.w * 0.5;
        let cy = swr.y + swr.h * 0.5;
        if active || hov {
            draw_circle_outline(
                draw,
                cx,
                cy,
                5.4,
                1.1,
                scale_alpha(if active { 0xE8FF_FFFF } else { 0x66FF_FFFF }, alpha_mul),
            );
        }
        draw_circle(draw, cx, cy, 3.6, scale_alpha(col, alpha_mul));
    }

    // [HUD] minimal button
    let hr = cl.hud_rect;
    let h_on = state.is_enabled("hud_editor");
    let h_hov = hr.contains(mx, my);
    draw_rounded_rect(
        draw,
        hr.x,
        hr.y,
        hr.w,
        hr.h,
        4.5,
        scale_alpha(if h_on { with_alpha(accent, 0x2A) } else if h_hov { 0xA017_1C28 } else { 0x7011_151E }, alpha_mul),
    );
    draw_rounded_border(
        draw,
        hr.x,
        hr.y,
        hr.w,
        hr.h,
        4.5,
        1.0,
        scale_alpha(if h_on { with_alpha(accent, 0xAA) } else { 0x16FF_FFFF }, alpha_mul),
    );
    let hw = draw.styled_text_width_scaled("HUD", 0.80);
    draw.styled_text_scaled(
        "HUD",
        [hr.x + (hr.w - hw) * 0.5, hr.y + 6.0],
        scale_alpha(if h_on || h_hov { 0xFFF8_FAFC } else { 0xFF8C_98AB }, alpha_mul),
        0.80,
        false,
    );

    // [Build] minimal button
    let br = cl.build_rect;
    let b_on = state.gui.schematic_browser_open;
    let b_hov = br.contains(mx, my);
    draw_rounded_rect(
        draw,
        br.x,
        br.y,
        br.w,
        br.h,
        4.5,
        scale_alpha(if b_on { with_alpha(accent, 0x2A) } else if b_hov { 0xA017_1C28 } else { 0x7011_151E }, alpha_mul),
    );
    draw_rounded_border(
        draw,
        br.x,
        br.y,
        br.w,
        br.h,
        4.5,
        1.0,
        scale_alpha(if b_on { with_alpha(accent, 0xAA) } else { 0x16FF_FFFF }, alpha_mul),
    );
    let bw = draw.styled_text_width_scaled("Build", 0.80);
    draw.styled_text_scaled(
        "Build",
        [br.x + (br.w - bw) * 0.5, br.y + 6.0],
        scale_alpha(if b_on || b_hov { 0xFFF8_FAFC } else { 0xFF8C_98AB }, alpha_mul),
        0.80,
        false,
    );

    // [x] close button
    let cr = cl.close_rect;
    let c_hov = cr.contains(mx, my);
    draw_rounded_rect(
        draw,
        cr.x,
        cr.y,
        cr.w,
        cr.h,
        4.5,
        scale_alpha(if c_hov { 0xD8EF_4444 } else { 0x7011_151E }, alpha_mul),
    );
    let xw = draw.styled_text_width_scaled("x", 0.86);
    draw.styled_text_scaled(
        "x",
        [cr.x + (cr.w - xw) * 0.5, cr.y + 5.5],
        scale_alpha(if c_hov { 0xFFFF_FFFF } else { 0xFF8C_98AB }, alpha_mul),
        0.86,
        false,
    );
}

#[allow(clippy::too_many_arguments)]
fn draw_dropdown_column(
    draw: &mut dyn DrawContext,
    cl: &ColumnLayout,
    page: usize,
    col_i: usize,
    slide_y: f32,
    alpha_mul: f32,
    mx: f32,
    my: f32,
    now_ms: u64,
    accent: u32,
    anim: &ColumnAnimSnapshot,
    state: &DytonState,
) {
    let mut col = cl.cols[col_i];
    let mut hdr = cl.col_headers[col_i];
    let mut vp = cl.col_viewports[col_i];
    col.y += slide_y;
    hdr.y += slide_y;
    vp.y += slide_y;

    let indices = column_module_indices(state, page, col_i);
    let content_h = column_content_height(state, &indices, vp.w, &anim.expand_anims);
    // Shrink column cleanly when searching and only a few hits exist, while keeping clean min height
    let searching = !state.gui.search_query.trim().is_empty();
    if searching {
        let fit_h = (hdr.h + 10.0 + content_h).clamp(64.0, col.h);
        col.h = fit_h;
        vp.h = (col.h - hdr.h - 8.0).max(20.0);
    }

    // Matte dark rounded column container (exact Image 1 aesthetic)
    draw_rounded_shadow(draw, col.x, col.y, col.w, col.h, 8.0, 9.0, 3.0, 0x44, alpha_mul);
    draw_rounded_rect(draw, col.x, col.y, col.w, col.h, 8.0, scale_alpha(0xEC0B_0D12, alpha_mul));
    draw_rounded_border(draw, col.x, col.y, col.w, col.h, 8.0, 1.0, scale_alpha(0x16FF_FFFF, alpha_mul));

    // Column Header: Centered clean icon + Category Name
    let (title, icon_cat, _) = COLUMN_PAGES[page.min(1)][col_i.min(4)];
    let tw = draw.styled_text_width(title);
    let icon_gap = 14.0;
    let group_w = icon_gap + tw;
    let start_x = hdr.x + (hdr.w - group_w) * 0.5;
    draw_modern_category_icon(
        draw,
        icon_cat,
        start_x + 4.5,
        hdr.y + hdr.h * 0.5,
        scale_alpha(accent, alpha_mul),
        scale_alpha(with_alpha(accent, 0x99), alpha_mul),
    );
    draw.styled_text(
        title,
        [start_x + icon_gap, hdr.y + (hdr.h - 8.5) * 0.5],
        scale_alpha(0xFFF3_F6FC, alpha_mul),
        false,
    );
    // Crisp 1px header hairline separator
    draw.fill(
        [col.x + 6.0, hdr.bottom(), (col.w - 12.0).max(0.0), 1.0],
        scale_alpha(0x14FF_FFFF, alpha_mul),
    );

    // Module List Viewport
    let clipped_col = safe_push_clip(draw, vp);
    let scroll = anim.col_scrolls[col_i];
    let row_h = 22.0_f32;
    let gap = 4.0_f32;
    let inner_w = (vp.w - 10.0).max(36.0);
    let mut cur_y = vp.y - scroll;

    // Detect if accent is near-white so active white theme still gets unmistakable contrast
    let accent_is_white = ((accent >> 16) & 0xFF) > 225
        && ((accent >> 8) & 0xFF) > 225
        && (accent & 0xFF) > 225;

    for &mod_idx in &indices {
        let Some(m) = state.modules.get(mod_idx) else { continue };
        let tog_t = anim.toggle_anims.get(m.id).copied().unwrap_or(if m.enabled { 1.0 } else { 0.0 });
        let hov_t = anim.hover_anims.get(m.id).copied().unwrap_or(0.0);
        let exp_t = anim.expand_anims.get(m.id).copied().unwrap_or(0.0);
        let full_sh = inline_module_settings_height(m, inner_w);
        let extra_h = if exp_t > 0.005 {
            (full_sh * ease_out_cubic(exp_t)).floor()
        } else {
            0.0
        };
        let card = Rect::new(vp.x, cur_y, vp.w, row_h + extra_h);
        let row = Rect::new(vp.x, cur_y, vp.w, row_h);
        cur_y += card.h + gap;

        if card.bottom() < vp.y - 2.0 || card.y > vp.bottom() + 2.0 {
            continue;
        }

        // Smooth animated module card fill & border
        let base_bg = lerp_color(0xE012_151E, 0xE818_1C28, hov_t);
        let active_tint = if accent_is_white { 0xEA20_2533 } else { lerp_color(0xE412_151E, with_alpha(accent, 0xE8), 0.16) };
        let card_bg = lerp_color(base_bg, active_tint, tog_t);
        let card_border = if extra_h > 2.0 {
            lerp_color(0x1CFF_FFFF, with_alpha(accent, 0x77), tog_t.max(0.35))
        } else {
            lerp_color(
                lerp_color(0x10FF_FFFF, 0x24FF_FFFF, hov_t),
                with_alpha(accent, if accent_is_white { 0x66 } else { 0x58 }),
                tog_t,
            )
        };

        draw_rounded_rect(draw, card.x, card.y, card.w, card.h, 5.5, scale_alpha(card_bg, alpha_mul));
        draw_rounded_border(draw, card.x, card.y, card.w, card.h, 5.5, 1.0, scale_alpha(card_border, alpha_mul));

        // Centered real module name (zero Turkish descriptions or clutter!)
        let max_name_w = (row.w - 22.0).max(20.0);
        let name_shown = truncate_text(draw, m.name, max_name_w);
        let nw = draw.styled_text_width_scaled(&name_shown, 0.90);
        let name_col = lerp_color(
            lerp_color(0xFF8C_97AB, 0xFFE2_E8F0, hov_t),
            if accent_is_white { 0xFFFF_FFFF } else { accent },
            tog_t,
        );
        draw.styled_text_scaled(
            &name_shown,
            [row.x + (row.w - nw) * 0.5, row.y + 7.0],
            scale_alpha(name_col, alpha_mul),
            0.90,
            false,
        );

        // Right-edge status dot (emerald when expanded, crisp dot when collapsed — Image 1 style)
        let dot_x = row.right() - 8.0;
        let dot_y = row.y + row.h * 0.5;
        let dot_col = if exp_t > 0.25 {
            lerp_color(0xFFEF_4444, 0xFF4A_DE80, exp_t)
        } else if !m.settings.is_empty() {
            lerp_color(0x885A_657A, 0xFFEF_4444, tog_t.max(hov_t))
        } else {
            0x0000_0000
        };
        if (dot_col >> 24) > 8 {
            draw_circle(draw, dot_x, dot_y, 2.0, scale_alpha(dot_col, alpha_mul));
        }

        // Smoothly clipped inline accordion settings underneath the module title
        if extra_h > 3.0 {
            let s_area = Rect::new(card.x + 5.0, row.bottom(), inner_w, extra_h);
            draw.fill(
                [s_area.x, s_area.y, s_area.w, 1.0],
                scale_alpha(0x14FF_FFFF, alpha_mul * exp_t),
            );
            let clipped_acc = safe_push_clip(draw, Rect::new(card.x + 1.0, row.bottom(), card.w - 2.0, extra_h));
            draw_inline_settings(
                draw,
                m,
                s_area,
                mx,
                my,
                now_ms,
                accent,
                alpha_mul * exp_t,
                anim,
                state,
            );
            if clipped_acc {
                let _ = draw.pop_clip();
            }
        }
    }

    if clipped_col {
        let _ = draw.pop_clip();
    }

    // Minimal 2.5px scrollbar thumb on right edge when column overflows
    let max_s = (content_h - vp.h).max(0.0);
    if max_s > 1.0 && vp.h > 12.0 {
        let thumb_h = safe_clamp((vp.h / content_h.max(1.0)) * vp.h, 18.0_f32.min(vp.h), vp.h);
        let thumb_y = vp.y + safe_clamp(scroll / max_s, 0.0, 1.0) * (vp.h - thumb_h).max(0.0);
        draw_rounded_rect(
            draw,
            col.right() - 3.2,
            thumb_y,
            2.2,
            thumb_h,
            1.1,
            scale_alpha(with_alpha(accent, 0x77), alpha_mul),
        );
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_inline_settings(
    draw: &mut dyn DrawContext,
    module: &ModuleEntry,
    area: Rect,
    mx: f32,
    my: f32,
    now_ms: u64,
    accent: u32,
    alpha_mul: f32,
    anim: &ColumnAnimSnapshot,
    state: &DytonState,
) {
    let mut cur_y = area.y + 4.0;
    for (s_idx, setting) in module.settings.iter().enumerate() {
        let rh = inline_setting_height(&setting.value, area.w);
        let row = Rect::new(area.x, cur_y, area.w, rh);
        cur_y += rh + 3.0;
        let hov = row.contains(mx, my);

        match &setting.value {
            SettingValue::Bool(val) => {
                draw_bool_glyph(draw, row.x + 1.0, row.y + 3.5, *val, alpha_mul);
                let lbl = truncate_text(draw, setting.label, (row.w - 14.0).max(16.0));
                let col = if *val {
                    0xFFF1_F5F9
                } else if hov {
                    0xFFCB_D5E1
                } else {
                    0xFF7D_889C
                };
                draw.styled_text_scaled(&lbl, [row.x + 12.0, row.y + 4.0], scale_alpha(col, alpha_mul), 0.78, false);
            }
            SettingValue::Float { .. } | SettingValue::Int { .. } => {
                let val_str = setting.value.display_value();
                let vw = draw.styled_text_width_scaled(&val_str, 0.76);
                let lbl = truncate_text(draw, setting.label, (row.w - vw - 8.0).max(16.0));
                draw.styled_text_scaled(
                    &lbl,
                    [row.x + 1.0, row.y + 1.5],
                    scale_alpha(if hov { 0xFFF8_FAFC } else { 0xFFCB_D5E1 }, alpha_mul),
                    0.76,
                    false,
                );
                draw.styled_text_scaled(
                    &val_str,
                    [row.right() - vw - 1.0, row.y + 1.5],
                    scale_alpha(0xFFF8_FAFC, alpha_mul),
                    0.76,
                    false,
                );

                // Crisp Image 1 sleek slider track + smooth animated accent fill + white round knob
                let track_x = row.x + 2.0;
                let track_y = row.y + 14.5;
                let track_w = (row.w - 4.0).max(16.0);
                let track_h = 3.2_f32;
                let ratio = anim
                    .slider_ratios
                    .get(&(module.id, s_idx))
                    .copied()
                    .unwrap_or_else(|| slider_ratio(&setting.value))
                    .clamp(0.0, 1.0);
                draw_rounded_rect(draw, track_x, track_y, track_w, track_h, 1.6, scale_alpha(0xFF1F_2432, alpha_mul));
                let fill_w = (track_w * ratio).max(0.0);
                if fill_w > 1.5 {
                    draw_rounded_rect(draw, track_x, track_y, fill_w, track_h, 1.6, scale_alpha(accent, alpha_mul));
                }
                let knob_x = track_x + fill_w;
                let knob_y = track_y + track_h * 0.5;
                draw_circle(draw, knob_x, knob_y, if hov { 3.5 } else { 3.0 }, scale_alpha(0xFFFF_FFFF, alpha_mul));
            }
            SettingValue::Enum { value, options } => {
                let lbl = format!("{}:", setting.label);
                draw.styled_text_scaled(&lbl, [row.x + 1.0, row.y + 1.0], scale_alpha(0xFF94_A0B4, alpha_mul), 0.74, false);
                let box_r = Rect::new(row.x, row.y + 11.0, row.w, (row.h - 11.0).max(12.0));
                draw_rounded_rect(draw, box_r.x, box_r.y, box_r.w, box_r.h, 4.0, scale_alpha(0xDD09_0B10, alpha_mul));
                draw_rounded_border(draw, box_r.x, box_r.y, box_r.w, box_r.h, 4.0, 0.8, scale_alpha(0x12FF_FFFF, alpha_mul));

                let rows = enum_inline_rows(options, box_r.w);
                for (ri, r_items) in rows.iter().enumerate() {
                    let oy = box_r.y + 3.0 + ri as f32 * 12.0;
                    let mut ox = box_r.x + 4.0;
                    for &(_, opt, ow) in r_items {
                        let sel = opt.eq_ignore_ascii_case(value);
                        let or = Rect::new(ox, oy, ow, 11.0);
                        let oh = or.contains(mx, my);
                        let col = if sel {
                            accent
                        } else if oh {
                            0xFFE2_E8F0
                        } else {
                            0xFF64_7084
                        };
                        draw.styled_text_scaled(opt, [ox + 1.0, oy + 1.5], scale_alpha(col, alpha_mul), 0.74, false);
                        ox += ow + 3.0;
                    }
                }
            }
            SettingValue::Color(c) => {
                let lbl = truncate_text(draw, setting.label, row.w);
                draw.styled_text_scaled(&lbl, [row.x + 1.0, row.y + 0.5], scale_alpha(0xFF94_A0B4, alpha_mul), 0.74, false);
                let dot_sz = 10.0;
                let dot_gap = 3.0;
                let dy = row.y + 9.0;
                for (ci, &sw_col) in COLOR_SWATCHES.iter().enumerate() {
                    let sx = row.x + 2.0 + ci as f32 * (dot_sz + dot_gap);
                    if sx + dot_sz > row.right() {
                        break;
                    }
                    let active_sw = (sw_col & 0x00FF_FFFF) == (*c & 0x00FF_FFFF);
                    let cx = sx + dot_sz * 0.5;
                    let cy = dy + dot_sz * 0.5;
                    draw_circle(draw, cx, cy, 3.8, scale_alpha(sw_col, alpha_mul));
                    if active_sw {
                        draw_circle_outline(draw, cx, cy, 4.8, 1.0, scale_alpha(0xFFFF_FFFF, alpha_mul));
                    }
                }
            }
        }
    }

    // Minimal Bind row at bottom of expanded module
    let bind_r = Rect::new(area.x, cur_y, area.w, 16.0);
    let is_binding = state.gui.binding_module == Some(module.id);
    let bhov = bind_r.contains(mx, my);
    draw_rounded_rect(
        draw,
        bind_r.x,
        bind_r.y,
        bind_r.w,
        bind_r.h,
        3.5,
        scale_alpha(if is_binding { with_alpha(accent, 0x26) } else if bhov { 0x9018_1D2A } else { 0x800A_0C11 }, alpha_mul),
    );
    draw.styled_text_scaled("Bind", [bind_r.x + 4.0, bind_r.y + 4.5], scale_alpha(0xFF7D_889C, alpha_mul), 0.76, false);
    let key_txt = if is_binding {
        if (now_ms / 350) % 2 == 0 { "..." } else { "Key" }
    } else if module.keybind > 0 {
        glfw_key_label(module.keybind)
    } else {
        "None"
    };
    let kw = draw.styled_text_width_scaled(key_txt, 0.76);
    draw.styled_text_scaled(
        key_txt,
        [bind_r.right() - kw - 4.0, bind_r.y + 4.5],
        scale_alpha(if is_binding || module.keybind > 0 { accent } else { 0xFF64_7084 }, alpha_mul),
        0.76,
        false,
    );
}

// ============================================================================
// Full-Pane Smoked-Glass Schematic Browser & Building Bot Studio
// ============================================================================

fn schematic_studio_area(layout: &GuiLayout) -> Rect {
    let x = layout.rail.right() + 7.0;
    let y = layout.body.y + 6.0;
    let w = (layout.win.right() - x - 7.0).max(80.0);
    let h = (layout.body.h - 12.0).max(40.0);
    Rect::new(x, y, w, h)
}

#[derive(Debug, Clone)]
struct StudioRects {
    tabs: [Rect; 6],
    gh_btn: Rect,
    refresh_btn: Rect,
    list_vp: Rect,
    panel: Rect,
    primary_btn: Rect,
    pause_btn: Rect,
    stop_btn: Rect,
    rot_btn: Rect,
    prev_btn: Rect,
    here_btn: Rect,
    speed_btn: Rect,
    mat_btn: Rect,
}

fn compute_studio_rects(area: Rect) -> StudioRects {
    let top_h = 18.0;
    let refresh_w = 46.0;
    let gh_w = 64.0;
    let refresh_btn = Rect::new(area.right() - refresh_w, area.y, refresh_w, top_h);
    let gh_btn = Rect::new(refresh_btn.x - gh_w - 4.0, area.y, gh_w, top_h);

    let tabs_avail = (gh_btn.x - area.x - 6.0).max(108.0);
    let tab_gap = 3.0;
    let tab_w = ((tabs_avail - tab_gap * 5.0) / 6.0).clamp(16.0, 56.0);
    let mut tabs = [Rect::default(); 6];
    for (i, slot) in tabs.iter_mut().enumerate() {
        *slot = Rect::new(area.x + i as f32 * (tab_w + tab_gap), area.y, tab_w, top_h);
    }

    let body_y = area.y + top_h + 6.0;
    let body_h = (area.bottom() - body_y).max(24.0);
    let list_w = (area.w * 0.54).floor().clamp(60.0, (area.w - 70.0).max(60.0));
    let list_vp = Rect::new(area.x, body_y, list_w, body_h);
    let panel = Rect::new(
        list_vp.right() + 6.0,
        body_y,
        (area.right() - list_vp.right() - 6.0).max(40.0),
        body_h,
    );

    let px = panel.x + 7.0;
    let pw = (panel.w - 14.0).max(30.0);
    let r1_y = panel.y + 34.0;
    let btn_h = 17.0;
    let g = 4.0;
    let w3 = ((pw - g * 2.0) / 3.0).max(12.0);
    let primary_btn = Rect::new(px, r1_y, w3 * 1.25, btn_h);
    let pause_btn = Rect::new(primary_btn.right() + g, r1_y, (pw - primary_btn.w - g * 2.0) * 0.5, btn_h);
    let stop_btn = Rect::new(pause_btn.right() + g, r1_y, (panel.right() - 7.0 - pause_btn.right() - g).max(10.0), btn_h);

    let r2_y = r1_y + btn_h + 4.0;
    let rot_btn = Rect::new(px, r2_y, w3, btn_h);
    let prev_btn = Rect::new(rot_btn.right() + g, r2_y, w3, btn_h);
    let here_btn = Rect::new(prev_btn.right() + g, r2_y, (panel.right() - 7.0 - prev_btn.right() - g).max(10.0), btn_h);

    let r3_y = r2_y + btn_h + 4.0;
    let w2 = ((pw - g) * 0.5).max(14.0);
    let speed_btn = Rect::new(px, r3_y, w2 * 0.85, btn_h);
    let mat_btn = Rect::new(speed_btn.right() + g, r3_y, (panel.right() - 7.0 - speed_btn.right() - g).max(14.0), btn_h);

    StudioRects {
        tabs,
        gh_btn,
        refresh_btn,
        list_vp,
        panel,
        primary_btn,
        pause_btn,
        stop_btn,
        rot_btn,
        prev_btn,
        here_btn,
        speed_btn,
        mat_btn,
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_studio_btn(
    draw: &mut dyn DrawContext,
    rect: Rect,
    label: &str,
    mx: f32,
    my: f32,
    active_tint: Option<u32>,
    alpha_mul: f32,
) {
    if rect.w < 8.0 || rect.h < 8.0 {
        return;
    }
    let hov = rect.contains(mx, my);
    let bg = if let Some(c) = active_tint {
        if hov {
            with_alpha(lighten(c, 0.10), 0xE6)
        } else {
            with_alpha(c, 0xCC)
        }
    } else if hov {
        0xC81A_2130
    } else {
        0x9811_151E
    };
    let border = if let Some(c) = active_tint {
        with_alpha(lighten(c, 0.25), 0xEE)
    } else if hov {
        0x2EFF_FFFF
    } else {
        0x16FF_FFFF
    };
    draw_rounded_rect(draw, rect.x, rect.y, rect.w, rect.h, 4.5, scale_alpha(bg, alpha_mul));
    draw_rounded_border(draw, rect.x, rect.y, rect.w, rect.h, 4.5, 1.0, scale_alpha(border, alpha_mul));
    let shown = truncate_text(draw, label, (rect.w - 6.0).max(6.0));
    let tw = draw.styled_text_width_scaled(&shown, 0.86);
    let tc = if active_tint.is_some() {
        0xFF07_0A10
    } else if hov {
        0xFFFF_FFFF
    } else {
        0xFFCB_D5E1
    };
    draw.styled_text_scaled(
        &shown,
        [rect.x + (rect.w - tw).max(2.0) * 0.5, rect.y + 4.8],
        scale_alpha(tc, alpha_mul),
        0.86,
        false,
    );
}

#[allow(clippy::too_many_arguments)]
fn draw_schematic_studio(
    draw: &mut dyn DrawContext,
    layout: &GuiLayout,
    scroll: f32,
    max_scroll: f32,
    mx: f32,
    my: f32,
    theme: ThemePalette,
    alpha_mul: f32,
    state: &DytonState,
    hover_hint: &mut Option<String>,
) {
    let area = schematic_studio_area(layout);
    let sr = compute_studio_rects(area);
    let (entries, selected_idx, active_filter, busy, cat_status) =
        crate::features::schematic_catalog::snapshot_for_gui(&state.gui.search_query);
    let bsnap = crate::features::builder::gui_snapshot();

    // 1. Top Segmented Filter Tabs + [GitHub Ara] + [Yenile]
    for (i, &tr) in sr.tabs.iter().enumerate() {
        let lbl = crate::features::schematic_catalog::FILTER_TABS[i];
        let active = active_filter == i;
        let hov = tr.contains(mx, my);
        if active {
            draw_rounded_rect(draw, tr.x, tr.y, tr.w, tr.h, 4.0, scale_alpha(0xCC18_1E2B, alpha_mul));
            draw_rounded_border(draw, tr.x, tr.y, tr.w, tr.h, 4.0, 1.0, scale_alpha(0x1EFF_FFFF, alpha_mul));
            draw.fill(
                [tr.x + 4.0, tr.bottom() - 1.5, (tr.w - 8.0).max(4.0), 1.5],
                scale_alpha(with_alpha(theme.accent, 0xFF), alpha_mul),
            );
        } else if hov {
            draw_rounded_rect(draw, tr.x, tr.y, tr.w, tr.h, 4.0, scale_alpha(0x6814_1924, alpha_mul));
        }
        let shown = truncate_text(draw, lbl, (tr.w - 4.0).max(8.0));
        let tw = draw.styled_text_width_scaled(&shown, 0.86);
        draw.styled_text_scaled(
            &shown,
            [tr.x + (tr.w - tw) * 0.5, tr.y + 4.8],
            scale_alpha(if active { 0xFFFF_FFFF } else { 0xFF8C_98AB }, alpha_mul),
            0.86,
            false,
        );
    }

    draw_studio_btn(
        draw,
        sr.gh_btn,
        if busy { "Aranıyor" } else { "GitHub Ara" },
        mx,
        my,
        None,
        alpha_mul,
    );
    if sr.gh_btn.contains(mx, my) {
        *hover_hint = Some(
            "Üst arama kutusundaki sorguyu (örn: iron farm veya owner/repo) resmi GitHub API'de arar".into(),
        );
    }
    draw_studio_btn(draw, sr.refresh_btn, "Yenile", mx, my, None, alpha_mul);
    if sr.refresh_btn.contains(mx, my) {
        *hover_hint = Some(format!(
            "Yerel klasörü tara: {}",
            crate::features::schematic_catalog::schematics_dir().display()
        ));
    }

    // 2. Left Scrollable Schematic Catalog Cards
    let lvp = sr.list_vp;
    if lvp.w >= 30.0 && lvp.h >= 20.0 {
        let clipped = safe_push_clip(draw, lvp);
        if entries.is_empty() {
            draw_rounded_rect(draw, lvp.x, lvp.y, lvp.w, lvp.h, 5.0, scale_alpha(0x780E_121B, alpha_mul));
            draw_rounded_border(draw, lvp.x, lvp.y, lvp.w, lvp.h, 5.0, 1.0, scale_alpha(0x14FF_FFFF, alpha_mul));
            let msg = truncate_text(draw, "Eşleşen şematik yok — [GitHub Ara] deneyin", (lvp.w - 16.0).max(20.0));
            draw.styled_text_scaled(&msg, [lvp.x + 8.0, lvp.y + 12.0], scale_alpha(0xFF7B_879C, alpha_mul), 0.90, false);
        } else {
            let row_h = 34.0;
            let gap = 4.0;
            for (vis_i, (real_idx, entry)) in entries.iter().enumerate() {
                let ry = lvp.y + vis_i as f32 * (row_h + gap) - scroll;
                let card = Rect::new(lvp.x, ry, (lvp.w - 6.0).max(20.0), row_h);
                if card.bottom() < lvp.y - 2.0 || card.y > lvp.bottom() + 2.0 {
                    continue;
                }
                let sel = *real_idx == selected_idx;
                let hov = lvp.contains(mx, my) && card.contains(mx, my);
                draw_rounded_rect(
                    draw,
                    card.x,
                    card.y,
                    card.w,
                    card.h,
                    5.0,
                    scale_alpha(
                        if sel {
                            0xD417_1E2C
                        } else if hov {
                            0xB413_1823
                        } else {
                            0x900E_121A
                        },
                        alpha_mul,
                    ),
                );
                draw_rounded_border(
                    draw,
                    card.x,
                    card.y,
                    card.w,
                    card.h,
                    5.0,
                    1.0,
                    scale_alpha(
                        if sel {
                            with_alpha(theme.accent, 0xAA)
                        } else if hov {
                            0x28FF_FFFF
                        } else {
                            0x14FF_FFFF
                        },
                        alpha_mul,
                    ),
                );
                if sel {
                    draw.fill(
                        [card.x + 1.0, card.y + 5.0, 2.2, card.h - 10.0],
                        scale_alpha(with_alpha(theme.accent, 0xFF), alpha_mul),
                    );
                }

                let badge = entry.source.badge();
                let bw = draw.styled_text_width_scaled(badge, 0.78) + 8.0;
                let bx = (card.right() - bw - 6.0).max(card.x + 24.0);
                draw_rounded_rect(draw, bx, card.y + 5.0, bw, 11.5, 3.0, scale_alpha(0x9009_0C12, alpha_mul));
                draw.styled_text_scaled(
                    badge,
                    [bx + 4.0, card.y + 7.2],
                    scale_alpha(with_alpha(lighten(theme.accent, 0.25), 0xEE), alpha_mul),
                    0.78,
                    false,
                );

                let title_max = (bx - card.x - 12.0).max(20.0);
                let title = truncate_text(draw, &entry.title, title_max);
                draw.styled_text(
                    &title,
                    [card.x + 8.0, card.y + 5.5],
                    scale_alpha(if sel { 0xFFFF_FFFF } else { 0xFFDCE4F2 }, alpha_mul),
                    false,
                );

                let meta = if entry.block_count > 0 {
                    format!(
                        "{}x{}x{} • {} blok • {} ({})",
                        entry.size[0], entry.size[1], entry.size[2], entry.block_count, entry.category, entry.license
                    )
                } else {
                    format!("Uzaktan açık şematik • {} ({})", entry.author, entry.license)
                };
                let meta_shown = truncate_text(draw, &meta, (card.w - 16.0).max(20.0));
                draw.styled_text_scaled(
                    &meta_shown,
                    [card.x + 8.0, card.y + 20.0],
                    scale_alpha(0xFF7C_8A9E, alpha_mul),
                    0.82,
                    false,
                );
            }
        }
        if max_scroll > 1.0 {
            let track_h = lvp.h;
            let thumb_h = (track_h * (lvp.h / (lvp.h + max_scroll))).clamp(16.0, track_h);
            let thumb_y = lvp.y + (scroll / max_scroll) * (track_h - thumb_h);
            draw_rounded_rect(
                draw,
                lvp.right() - 3.5,
                thumb_y,
                3.0,
                thumb_h,
                1.5,
                scale_alpha(with_alpha(theme.accent, 0x99), alpha_mul),
            );
        }
        if clipped {
            let _ = draw.pop_clip();
        }
    }

    // 3. Right Control & Bill of Materials Panel
    let pn = sr.panel;
    if pn.w >= 48.0 && pn.h >= 40.0 {
        let clipped_pn = safe_push_clip(draw, pn);
        draw_rounded_rect(draw, pn.x, pn.y, pn.w, pn.h, 5.0, scale_alpha(0xB80D_1119, alpha_mul));
        draw_rounded_border(draw, pn.x, pn.y, pn.w, pn.h, 5.0, 1.0, scale_alpha(0x18FF_FFFF, alpha_mul));

        let sel_entry = crate::features::schematic_catalog::selected_entry();
        let need_download = sel_entry
            .as_ref()
            .map(|e| e.local_path.is_none() && e.download_url.is_some())
            .unwrap_or(false);

        let head_title = if !bsnap.active_title.is_empty() {
            bsnap.active_title.as_str()
        } else if let Some(ref e) = sel_entry {
            e.title.as_str()
        } else {
            "Şematik Seçin"
        };
        let ht = truncate_text(draw, head_title, (pn.w - 14.0).max(20.0));
        draw.styled_text(&ht, [pn.x + 7.0, pn.y + 6.0], scale_alpha(0xFFFF_FFFF, alpha_mul), false);

        let sub = if bsnap.queue_len > 0 || bsnap.paused {
            let done = bsnap.placed + bsnap.skipped;
            let pct = if bsnap.total > 0 { (done * 100) / bsnap.total } else { 0 };
            format!(
                "İlerleme: {}/{} (%{pct}) • Kalan: {}{}",
                done,
                bsnap.total,
                bsnap.queue_len,
                if bsnap.paused { " [DURAKLADI]" } else { "" }
            )
        } else {
            format!(
                "Konum: [{},{},{}] • Yön: {}°",
                bsnap.preview_origin[0],
                bsnap.preview_origin[1],
                bsnap.preview_origin[2],
                (bsnap.rotation_quarters as u16) * 90
            )
        };
        let sub_s = truncate_text(draw, &sub, (pn.w - 14.0).max(20.0));
        draw.styled_text_scaled(&sub_s, [pn.x + 7.0, pn.y + 19.5], scale_alpha(0xFF8B_9BB2, alpha_mul), 0.82, false);

        // Action Buttons
        draw_studio_btn(
            draw,
            sr.primary_btn,
            if need_download { "İNDİR" } else { "İNŞA ET" },
            mx,
            my,
            Some(theme.accent),
            alpha_mul,
        );
        draw_studio_btn(
            draw,
            sr.pause_btn,
            if bsnap.paused { "Devam" } else { "Duraklat" },
            mx,
            my,
            None,
            alpha_mul,
        );
        draw_studio_btn(
            draw,
            sr.stop_btn,
            "Durdur",
            mx,
            my,
            if bsnap.queue_len > 0 { Some(0xFFE1_1D48) } else { None },
            alpha_mul,
        );

        let rot_lbl = format!("Yön {}°", (bsnap.rotation_quarters as u16) * 90);
        let prev_lbl = if bsnap.preview_active { "3B: Açık" } else { "3B: Kapalı" };
        draw_studio_btn(draw, sr.rot_btn, &rot_lbl, mx, my, None, alpha_mul);
        draw_studio_btn(draw, sr.prev_btn, prev_lbl, mx, my, None, alpha_mul);
        draw_studio_btn(draw, sr.here_btn, "Hizala", mx, my, None, alpha_mul);

        let spd_lbl = format!("{} blk/t", bsnap.blocks_per_tick);
        let mat_lbl = if bsnap.require_materials {
            "Malzeme: Zorunlu"
        } else {
            "Malzeme: Serbest"
        };
        draw_studio_btn(draw, sr.speed_btn, &spd_lbl, mx, my, None, alpha_mul);
        draw_studio_btn(draw, sr.mat_btn, mat_lbl, mx, my, None, alpha_mul);

        // Bill of Materials Table
        let mat_top = sr.mat_btn.bottom() + 7.0;
        let status_h = 15.0;
        if pn.bottom() - status_h - mat_top >= 20.0 {
            draw.styled_text_scaled(
                "MALZEME LİSTESİ (ENVANTER / GEREKEN)",
                [pn.x + 7.0, mat_top],
                scale_alpha(0xFF64_748B, alpha_mul),
                0.78,
                false,
            );
            let mut my_row = mat_top + 11.0;
            if bsnap.materials.is_empty() {
                let empty_m = truncate_text(draw, "Önizlemek için soldan şematik seçin.", (pn.w - 14.0).max(20.0));
                draw.styled_text_scaled(&empty_m, [pn.x + 7.0, my_row + 2.0], scale_alpha(0xFF7B_879C, alpha_mul), 0.84, false);
            } else {
                for m in &bsnap.materials {
                    if my_row + 11.0 > pn.bottom() - status_h {
                        break;
                    }
                    let short = m.item_id.strip_prefix("minecraft:").unwrap_or(&m.item_id);
                    let ok = bsnap.is_creative || !bsnap.require_materials || m.have >= m.needed;
                    let cnt = format!("{}/{}", m.have, m.needed);
                    let cw = draw.styled_text_width_scaled(&cnt, 0.82);
                    let name_max = (pn.w - cw - 20.0).max(16.0);
                    let nm = truncate_text(draw, short, name_max);
                    draw.styled_text_scaled(&nm, [pn.x + 7.0, my_row], scale_alpha(0xFFCB_D5E1, alpha_mul), 0.82, false);
                    draw.styled_text_scaled(
                        &cnt,
                        [pn.right() - cw - 7.0, my_row],
                        scale_alpha(if ok { 0xFF34_D399 } else { 0xFFFB_7185 }, alpha_mul),
                        0.82,
                        false,
                    );
                    my_row += 11.5;
                }
            }
        }

        // Bottom live status notice inside panel
        let notice = if busy { &cat_status } else { &bsnap.last_notice };
        let ns = truncate_text(draw, notice, (pn.w - 14.0).max(20.0));
        draw.styled_text_scaled(
            &ns,
            [pn.x + 7.0, (pn.bottom() - 12.5).max(pn.y + 4.0)],
            scale_alpha(with_alpha(lighten(theme.accent, 0.22), 0xEE), alpha_mul),
            0.80,
            false,
        );

        if clipped_pn {
            let _ = draw.pop_clip();
        }
    }
}

fn handle_schematic_studio_click(
    layout: &GuiLayout,
    mx: f32,
    my: f32,
    scroll: f32,
    now_ms: u64,
    state: &mut DytonState,
) {
    let area = schematic_studio_area(layout);
    let sr = compute_studio_rects(area);

    for (i, tr) in sr.tabs.iter().enumerate() {
        if tr.contains(mx, my) {
            crate::features::schematic_catalog::set_active_filter(i);
            state.gui.scroll_offset = 0.0;
            if let Ok(mut rt) = ui_runtime().lock() {
                rt.reset_grid_scroll();
            }
            return;
        }
    }

    if sr.gh_btn.contains(mx, my) {
        crate::features::schematic_catalog::set_active_filter(5);
        let msg = crate::features::schematic_catalog::search_github_async(&state.gui.search_query);
        state.push_notification(msg, now_ms);
        return;
    }

    if sr.refresh_btn.contains(mx, my) {
        let n = crate::features::schematic_catalog::refresh_local_catalog();
        state.push_notification(format!("Şematik kataloğu yenilendi ({n})"), now_ms);
        return;
    }

    if sr.list_vp.contains(mx, my) {
        let (entries, _, _, _, _) =
            crate::features::schematic_catalog::snapshot_for_gui(&state.gui.search_query);
        let row_h = 34.0;
        let gap = 4.0;
        for (vis_i, (real_idx, entry)) in entries.iter().enumerate() {
            let ry = sr.list_vp.y + vis_i as f32 * (row_h + gap) - scroll;
            let card = Rect::new(sr.list_vp.x, ry, (sr.list_vp.w - 6.0).max(20.0), row_h);
            if card.contains(mx, my) {
                crate::features::schematic_catalog::set_selected_index(*real_idx);
                if entry.local_path.is_some() || entry.source == crate::features::schematic_catalog::SourceKind::Builtin {
                    if let Ok(msg) = crate::features::builder::select_schematic_for_preview(&entry.id) {
                        state.push_notification(msg, now_ms);
                    }
                }
                return;
            }
        }
        return;
    }

    if sr.primary_btn.contains(mx, my) {
        let sel = crate::features::schematic_catalog::selected_entry();
        let need_dl = sel
            .as_ref()
            .map(|e| e.local_path.is_none() && e.download_url.is_some())
            .unwrap_or(false);
        if need_dl {
            let (_, sel_idx, _, _, _) =
                crate::features::schematic_catalog::snapshot_for_gui(&state.gui.search_query);
            let msg = crate::features::schematic_catalog::download_entry_async(sel_idx);
            state.push_notification(msg, now_ms);
        } else {
            match crate::features::builder::start_loaded_or_selected_build() {
                Ok(m) => {
                    state.push_notification(m, now_ms);
                    // Close ClickGUI so singleplayer unpauses and building starts immediately!
                    close_click_gui(state, now_ms);
                }
                Err(e) => {
                    state.push_notification(e, now_ms);
                }
            }
        }
        return;
    }

    if sr.pause_btn.contains(mx, my) {
        let msg = crate::features::builder::toggle_pause();
        state.push_notification(msg, now_ms);
        return;
    }

    if sr.stop_btn.contains(mx, my) {
        let msg = crate::features::builder::stop_build();
        state.push_notification(msg, now_ms);
        return;
    }

    if sr.rot_btn.contains(mx, my) {
        let q = crate::features::builder::rotate_quarter_cw();
        state.push_notification(format!("Şematik yönü: {}°", (q as u16) * 90), now_ms);
        return;
    }

    if sr.prev_btn.contains(mx, my) {
        let on = crate::features::builder::toggle_preview();
        if let Some(m) = state.get_module_mut("auto_build") {
            if let Some(s) = m.settings.iter_mut().find(|s| s.key == "preview_3d") {
                s.value.set_bool(on);
            }
        }
        persist_now(state);
        state.push_notification(
            format!("3B Şematik Önizleme: {}", if on { "AÇIK" } else { "KAPALI" }),
            now_ms,
        );
        return;
    }

    if sr.here_btn.contains(mx, my) {
        crate::features::builder::reanchor_preview_here();
        state.push_notification("Önizleme konumu önünüze hizalandı", now_ms);
        return;
    }

    if sr.speed_btn.contains(mx, my) {
        let spd = crate::features::builder::cycle_speed();
        if let Some(m) = state.get_module_mut("auto_build") {
            if let Some(s) = m.settings.iter_mut().find(|s| s.key == "blocks_per_tick") {
                s.value.set_int(spd as i64);
            }
        }
        persist_now(state);
        state.push_notification(format!("İnşa hızı: {spd} blok/tick"), now_ms);
        return;
    }

    if sr.mat_btn.contains(mx, my) {
        let req = crate::features::builder::toggle_require_materials();
        if let Some(m) = state.get_module_mut("auto_build") {
            if let Some(s) = m.settings.iter_mut().find(|s| s.key == "require_materials") {
                s.value.set_bool(req);
            }
        }
        persist_now(state);
        state.push_notification(
            if req { "Malzeme kontrolü: AÇIK" } else { "Malzeme kontrolü: KAPALI" },
            now_ms,
        );
    }
}

// ============================================================================
// `/dy` and `.dy` Command Dispatcher
// ============================================================================

/// Outcome of executing a `/dy` or `.dy` command (pure & unit-testable).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommandOutcome {
    pub message: String,
    pub open_gui: bool,
    pub close_gui: bool,
    pub save_disk: bool,
}

impl CommandOutcome {
    fn info(msg: impl Into<String>) -> Self {
        Self {
            message: msg.into(),
            open_gui: false,
            close_gui: false,
            save_disk: false,
        }
    }

    fn saved(msg: impl Into<String>) -> Self {
        Self {
            message: msg.into(),
            open_gui: false,
            close_gui: false,
            save_disk: true,
        }
    }
}

/// Parses and executes a `/dy ...` or `.dy ...` command string against `DytonState`.
/// Returns `None` if `raw` does not start with `dy`, `/dy`, or `.dy`.
pub fn execute_dy_command(
    raw: &str,
    player_pos: [f64; 3],
    now_ms: u64,
    state: &mut DytonState,
) -> Option<CommandOutcome> {
    let trimmed = raw.trim();
    let rest = if let Some(r) = trimmed.strip_prefix("/dy") {
        r
    } else if let Some(r) = trimmed.strip_prefix(".dy") {
        r
    } else if let Some(r) = trimmed.strip_prefix("dy") {
        r
    } else {
        return None;
    };

    // Ensure token boundary (`dy` or `dy ...`, not `dynamic`)
    if !rest.is_empty() && !rest.starts_with(char::is_whitespace) {
        return None;
    }

    let parts: Vec<&str> = rest.split_whitespace().collect();
    if parts.is_empty() {
        return Some(CommandOutcome {
            message: "[DYTON+] ClickGUI açılıyor...".to_string(),
            open_gui: true,
            close_gui: false,
            save_disk: false,
        });
    }

    match parts[0].to_ascii_lowercase().as_str() {
        "gui" | "menu" => {
            if state.gui.open {
                Some(CommandOutcome {
                    message: "[DYTON+] ClickGUI kapatıldı.".to_string(),
                    open_gui: false,
                    close_gui: true,
                    save_disk: false,
                })
            } else {
                Some(CommandOutcome {
                    message: "[DYTON+] ClickGUI açıldı.".to_string(),
                    open_gui: true,
                    close_gui: false,
                    save_disk: false,
                })
            }
        }
        "legit" => {
            for off in ["fly", "speed", "high_jump", "long_jump", "air_jump", "kill_aura", "crystal_aura", "anchor_aura", "nuker"] {
                state.set_enabled(off, false, now_ms);
            }
            for on in ["sprint", "keep_sprint", "w_tap", "auto_jump_reset", "aim_assist", "velocity", "combat_log"] {
                state.set_enabled(on, true, now_ms);
            }
            if let Some(m) = state.get_module_mut("velocity") {
                if let Some(s) = m.settings.iter_mut().find(|s| s.key == "mode") {
                    s.value.set_enum("jump_reset");
                }
            }
            if let Some(m) = state.get_module_mut("pvp_bot") {
                if let Some(s) = m.settings.iter_mut().find(|s| s.key == "profile") {
                    s.value.set_enum("legit");
                }
            }
            Some(CommandOutcome {
                message: "[DYTON+] LEGIT Profili aktif (abartısız, doğal dönüş, JumpReset, W-Tap, KeepSprint).".to_string(),
                open_gui: false,
                close_gui: false,
                save_disk: true,
            })
        }
        "profile" => {
            let order = ["default", "legit", "pvp", "builder"];
            let cur_idx = order.iter().position(|&p| p == state.active_preset).unwrap_or(0);
            let next = order[(cur_idx + 1) % order.len()];
            state.active_preset = next.to_string();
            state.dirty_config = true;
            Some(CommandOutcome::info(format!("[DYTON+] Aktif profil: {next}")))
        }
        "rec" | "replay" => {
            let msg = crate::features::apex_v5::command_rec(&parts[1..], state, now_ms);
            Some(CommandOutcome::info(format!("[DYTON+] {msg}")))
        }
        "cam" | "cinema" => {
            let msg = crate::features::apex_v5::command_cam(&parts[1..], player_pos, state, now_ms);
            Some(CommandOutcome::info(format!("[DYTON+] {msg}")))
        }
        "do" | "yap" => {
            let msg = crate::features::apex_v5::command_do(&parts[1..], state, now_ms);
            Some(CommandOutcome::info(format!("[DYTON+] {msg}")))
        }
        "goto" => {
            let msg = crate::features::path_bot::command_goto(&parts[1..], state, now_ms);
            Some(CommandOutcome::info(format!("[DYTON+] {msg}")))
        }
        "mine" | "maden" => {
            let msg = crate::features::path_bot::command_mine(&parts[1..], state, now_ms);
            Some(CommandOutcome::info(format!("[DYTON+] {msg}")))
        }
        "path" | "rota" => {
            let msg = crate::features::path_bot::command_path(&parts[1..], state, now_ms);
            Some(CommandOutcome::info(format!("[DYTON+] {msg}")))
        }
        "stats" | "ozet" | "duel" => {
            let reset_s = state.get_int("combat_log", "auto_reset_sec", 45).max(10) as u64;
            let msg = crate::features::combat_log::handle_command(&parts[1..], now_ms, reset_s);
            Some(CommandOutcome::info(format!("[DYTON+] {msg}")))
        }
        "pvp" | "pvpbot" => {
            let arg_str = parts[1..].join(" ");
            let msg = crate::features::pvp_bot::handle_command(&arg_str, state, now_ms);
            Some(CommandOutcome {
                message: format!("[DYTON+] {msg}"),
                open_gui: false,
                close_gui: false,
                save_disk: true,
            })
        }
        "macro" => {
            if !state.is_enabled("macro_engine") {
                return Some(CommandOutcome::info("[DYTON+] Makro Motoru kapalı. Config sekmesinden açın."));
            }
            let seq = parts[1..].join(" ");
            let mut ran = 0usize;
            for piece in seq.split(';') {
                let trimmed = piece.trim();
                if !trimmed.is_empty() {
                    let cmd = if trimmed.starts_with("/dy") || trimmed.starts_with(".dy") {
                        trimmed.to_string()
                    } else {
                        format!("/dy {trimmed}")
                    };
                    let _ = execute_dy_command(&cmd, player_pos, now_ms, state);
                    ran += 1;
                }
            }
            Some(CommandOutcome::info(format!("[DYTON+] Makro çalıştırıldı ({ran} komut).")))
        }
        "lang" | "dil" => {
            if !state.is_enabled("i18n_language") {
                return Some(CommandOutcome::info("[DYTON+] Dil Yöneticisi kapalı."));
            }
            let code = parts.get(1).copied().unwrap_or("tr_tr").to_ascii_lowercase();
            state.active_language = code.clone();
            state.dirty_config = true;
            Some(CommandOutcome::info(format!("[DYTON+] Dil ayarlandı: {code}")))
        }
        "panic" => {
            state.set_enabled("panic_mode", true, now_ms);
            Some(CommandOutcome {
                message: "[DYTON+] PANIC: Tüm aktif modüller kapatıldı.".to_string(),
                open_gui: false,
                close_gui: true,
                save_disk: true,
            })
        }
        "build" | "insa" => {
            if parts.get(1).map(|s| s.eq_ignore_ascii_case("gui")) == Some(true) {
                state.gui.schematic_browser_open = true;
                state.gui.expanded_module = None;
                crate::features::schematic_catalog::ensure_initialized();
                Some(CommandOutcome {
                    message: "[DYTON+] Şematik Tarayıcı & İnşa Stüdyosu açılıyor...".to_string(),
                    open_gui: true,
                    close_gui: false,
                    save_disk: false,
                })
            } else {
                Some(CommandOutcome::info(crate::features::builder::command(&parts[1..])))
            }
        }
        "toggle" | "t" => {
            let Some(&target) = parts.get(1) else {
                return Some(CommandOutcome::info("[DYTON+] Kullanım: /dy toggle <modül_id>"));
            };
            let matched_id = state
                .modules
                .iter()
                .find(|m| {
                    m.id.eq_ignore_ascii_case(target)
                        || fold_turkish_lower(m.name) == fold_turkish_lower(target)
                })
                .map(|m| (m.id, m.name));
            if let Some((id, name)) = matched_id {
                let on = state.toggle_module(id, now_ms).unwrap_or(false);
                Some(CommandOutcome::saved(format!(
                    "[DYTON+] {name} ({id}): {}",
                    if on { "AÇIK" } else { "KAPALI" }
                )))
            } else {
                Some(CommandOutcome::info(format!(
                    "[DYTON+] Modül bulunamadı: {target}"
                )))
            }
        }
        "preset" => {
            if !state.is_enabled("preset_manager") {
                return Some(CommandOutcome::info("[DYTON+] Preset Yöneticisi kapalı."));
            }
            let Some(&name) = parts.get(1) else {
                return Some(CommandOutcome::info(format!(
                    "[DYTON+] Aktif profil: {} | Profiller: {}",
                    state.active_preset,
                    PRESET_NAMES.join(", ")
                )));
            };
            if name.eq_ignore_ascii_case("list") {
                return Some(CommandOutcome::info(format!(
                    "[DYTON+] Profiller: {}",
                    PRESET_NAMES.join(", ")
                )));
            }
            if config::apply_preset(state, name, now_ms) {
                Some(CommandOutcome::saved(format!(
                    "[DYTON+] Profil uygulandı: {} ({}/{} aktif)",
                    state.active_preset,
                    state.enabled_count(),
                    state.modules.len()
                )))
            } else {
                Some(CommandOutcome::info(format!(
                    "[DYTON+] Geçersiz profil '{name}'. Seçenekler: {}",
                    PRESET_NAMES.join(", ")
                )))
            }
        }
        "theme" => {
            let Some(&arg) = parts.get(1) else {
                let t = state.cycle_theme(now_ms);
                return Some(CommandOutcome::saved(format!(
                    "[DYTON+] Tema değiştirildi: {} ({})",
                    t.name, t.id
                )));
            };
            if arg.eq_ignore_ascii_case("list") {
                let names: Vec<&str> = THEMES.iter().map(|t| t.id).collect();
                return Some(CommandOutcome::info(format!(
                    "[DYTON+] Temalar ({}): {}",
                    THEMES.len(),
                    names.join(", ")
                )));
            }
            if arg.eq_ignore_ascii_case("next") {
                let t = state.cycle_theme(now_ms);
                return Some(CommandOutcome::saved(format!(
                    "[DYTON+] Tema: {} ({})",
                    t.name, t.id
                )));
            }
            if state.set_theme(arg) {
                let t = state.current_theme();
                state.push_notification(format!("Tema: {}", t.name), now_ms);
                Some(CommandOutcome::saved(format!(
                    "[DYTON+] Tema seçildi: {} ({})",
                    t.name, t.id
                )))
            } else {
                Some(CommandOutcome::info(format!(
                    "[DYTON+] Tema bulunamadı: {arg} (`/dy theme list`)"
                )))
            }
        }
        "konami" => {
            let next = !state.konami_stealth;
            state.konami_stealth = next;
            let _ = state.set_enabled("konami_stealth", next, now_ms);
            Some(CommandOutcome::saved(if next {
                "[DYTON+] Hayalet kip (Konami Stealth) AÇIK — tüm görsel arayüz gizlendi."
            } else {
                "[DYTON+] Hayalet kip (Konami Stealth) KAPALI."
            }))
        }
        "waypoint" | "wp" => {
            let sub = parts.get(1).copied().unwrap_or("list").to_ascii_lowercase();
            match sub.as_str() {
                "add" => {
                    let Some(&wp_name) = parts.get(2) else {
                        return Some(CommandOutcome::info(
                            "[DYTON+] Kullanım: /dy waypoint add <isim> [x y z]",
                        ));
                    };
                    let pos = if parts.len() >= 6 {
                        match (
                            parts[3].parse::<f64>(),
                            parts[4].parse::<f64>(),
                            parts[5].parse::<f64>(),
                        ) {
                            (Ok(x), Ok(y), Ok(z)) if x.is_finite() && y.is_finite() && z.is_finite() => {
                                [x, y, z]
                            }
                            _ => {
                                return Some(CommandOutcome::info(
                                    "[DYTON+] Geçersiz koordinat. Örnek: /dy waypoint add Us 100 64 -200",
                                ));
                            }
                        }
                    } else {
                        player_pos
                    };
                    let color = state.current_theme().accent;
                    state.add_waypoint(wp_name.to_string(), pos, color);
                    state.push_notification(format!("Yol Noktası: {wp_name}"), now_ms);
                    Some(CommandOutcome::saved(format!(
                        "[DYTON+] Yol noktası kaydedildi: {wp_name} ({:.1}, {:.1}, {:.1})",
                        pos[0], pos[1], pos[2]
                    )))
                }
                "del" | "remove" => {
                    let Some(&wp_name) = parts.get(2) else {
                        return Some(CommandOutcome::info(
                            "[DYTON+] Kullanım: /dy waypoint del <isim>",
                        ));
                    };
                    if state.remove_waypoint(wp_name) {
                        state.push_notification(format!("Yol Noktası silindi: {wp_name}"), now_ms);
                        Some(CommandOutcome::saved(format!(
                            "[DYTON+] Yol noktası silindi: {wp_name}"
                        )))
                    } else {
                        Some(CommandOutcome::info(format!(
                            "[DYTON+] Yol noktası bulunamadı: {wp_name}"
                        )))
                    }
                }
                "list" => {
                    if state.waypoints.is_empty() {
                        Some(CommandOutcome::info("[DYTON+] Kayıtlı yol noktası yok."))
                    } else {
                        let list: Vec<String> = state
                            .waypoints
                            .iter()
                            .map(|(n, p, _)| format!("{n}({:.0},{:.0},{:.0})", p[0], p[1], p[2]))
                            .collect();
                        Some(CommandOutcome::info(format!(
                            "[DYTON+] Yol Noktaları ({}): {}",
                            state.waypoints.len(),
                            list.join(", ")
                        )))
                    }
                }
                _ => Some(CommandOutcome::info(
                    "[DYTON+] Kullanım: /dy waypoint <add|del|list>",
                )),
            }
        }
        "friend" => {
            if !state.is_enabled("friend_manager") {
                return Some(CommandOutcome::info("[DYTON+] Dost Listesi kapalı."));
            }
            let sub = parts.get(1).copied().unwrap_or("list").to_ascii_lowercase();
            match sub.as_str() {
                "add" => {
                    let Some(&name) = parts.get(2) else {
                        return Some(CommandOutcome::info(
                            "[DYTON+] Kullanım: /dy friend add <oyuncu>",
                        ));
                    };
                    if state.is_friend(name) {
                        Some(CommandOutcome::info(format!(
                            "[DYTON+] {name} zaten dost listesinde."
                        )))
                    } else {
                        state.toggle_friend(name);
                        state.push_notification(format!("Dost eklendi: {name}"), now_ms);
                        Some(CommandOutcome::saved(format!(
                            "[DYTON+] Dost listesine eklendi: {name}"
                        )))
                    }
                }
                "del" | "remove" => {
                    let Some(&name) = parts.get(2) else {
                        return Some(CommandOutcome::info(
                            "[DYTON+] Kullanım: /dy friend del <oyuncu>",
                        ));
                    };
                    if state.is_friend(name) {
                        state.toggle_friend(name);
                        state.push_notification(format!("Dost çıkarıldı: {name}"), now_ms);
                        Some(CommandOutcome::saved(format!(
                            "[DYTON+] Dost listesinden çıkarıldı: {name}"
                        )))
                    } else {
                        Some(CommandOutcome::info(format!(
                            "[DYTON+] Dost listesinde bulunamadı: {name}"
                        )))
                    }
                }
                "list" => {
                    if state.friends.is_empty() {
                        Some(CommandOutcome::info("[DYTON+] Dost listesi boş."))
                    } else {
                        Some(CommandOutcome::info(format!(
                            "[DYTON+] Dostlar ({}): {}",
                            state.friends.len(),
                            state.friends.join(", ")
                        )))
                    }
                }
                _ => Some(CommandOutcome::info(
                    "[DYTON+] Kullanım: /dy friend <add|del|list>",
                )),
            }
        }
        "bind" => {
            if !state.is_enabled("keybind_profiles") {
                return Some(CommandOutcome::info("[DYTON+] Tuş Profilleri kapalı."));
            }
            let (Some(&mod_id), Some(&key_arg)) = (parts.get(1), parts.get(2)) else {
                return Some(CommandOutcome::info(
                    "[DYTON+] Kullanım: /dy bind <modül_id> <tuş|none>",
                ));
            };
            let code = if key_arg.eq_ignore_ascii_case("none")
                || key_arg.eq_ignore_ascii_case("clear")
            {
                -1
            } else if let Some(c) = key_name_to_glfw(key_arg) {
                c
            } else {
                return Some(CommandOutcome::info(format!(
                    "[DYTON+] Tanınmayan tuş: {key_arg}"
                )));
            };
            if let Some(m) = state.get_module_mut(mod_id) {
                m.keybind = code;
                let mname = m.name;
                Some(CommandOutcome::saved(if code > 0 {
                    format!("[DYTON+] {mname} tuşu atandı: [{}]", glfw_key_label(code))
                } else {
                    format!("[DYTON+] {mname} tuşu temizlendi.")
                }))
            } else {
                Some(CommandOutcome::info(format!(
                    "[DYTON+] Modül bulunamadı: {mod_id}"
                )))
            }
        }
        "bg" | "background" | "arkaplan" => {
            let sub = parts.get(1).copied().unwrap_or("list").to_ascii_lowercase();
            match sub.as_str() {
                "list" => {
                    let custom = bg_engine::list_custom_backgrounds();
                    let custom_str = if custom.is_empty() {
                        "yok (/dy bg add <yol>)".to_string()
                    } else {
                        custom
                            .iter()
                            .map(|(i, n, f, _, _)| format!("#{i}:{n}({f}f)"))
                            .collect::<Vec<_>>()
                            .join(", ")
                    };
                    let cur_mode = state.get_str("blur_background", "mode", "auto");
                    Some(CommandOutcome::info(format!(
                        "[DYTON+] Arka Plan ({cur_mode}) | Sahneler: auto, cyberpunk_video, aurora_waves, starfield_warp, neon_matrix, custom_file, none | Özel: {custom_str}"
                    )))
                }
                "dir" => Some(CommandOutcome::info(format!(
                    "[DYTON+] Arka plan klasörü: {}",
                    bg_engine::backgrounds_dir().display()
                ))),
                "reload" => {
                    let count = bg_engine::reload_custom_backgrounds();
                    state.push_notification(format!("Arka planlar yenilendi ({count})"), now_ms);
                    Some(CommandOutcome::info(format!(
                        "[DYTON+] {count} özel arka plan yüklendi ({}).",
                        bg_engine::backgrounds_dir().display()
                    )))
                }
                "add" => {
                    let Some(&src_path) = parts.get(2) else {
                        return Some(CommandOutcome::info(
                            "[DYTON+] Kullanım: /dy bg add <video_veya_resim_yolu> [isim]",
                        ));
                    };
                    let custom_name = parts.get(3).copied();
                    match bg_engine::import_custom_background(src_path, custom_name) {
                        Ok((idx, name, frames)) => {
                            if let Some(m) = state.get_module_mut("blur_background") {
                                m.enabled = true;
                                for s in &mut m.settings {
                                    if s.key == "mode" {
                                        if let SettingValue::Enum { ref mut value, .. } = s.value {
                                            *value = "custom_file".to_string();
                                        }
                                    } else if s.key == "custom_index" {
                                        if let SettingValue::Int { ref mut value, .. } = s.value {
                                            *value = idx as i64;
                                        }
                                    }
                                }
                            }
                            state.push_notification(format!("Arka Plan eklendi: {name}"), now_ms);
                            Some(CommandOutcome::saved(format!(
                                "[DYTON+] Arka plan eklendi ve aktif edildi: {name} ({frames} kare, slot #{idx})"
                            )))
                        }
                        Err(e) => Some(CommandOutcome::info(format!("[DYTON+] {e}"))),
                    }
                }
                "select" | "set" => {
                    let Some(&target) = parts.get(2) else {
                        return Some(CommandOutcome::info(
                            "[DYTON+] Kullanım: /dy bg select <auto|cyberpunk_video|aurora_waves|starfield_warp|neon_matrix|custom_file|none|özel_ad>",
                        ));
                    };
                    let t_low = target.to_ascii_lowercase();
                    const BUILTIN: &[&str] = &[
                        "auto",
                        "cyberpunk_video",
                        "synthwave_vector",
                        "custom_file",
                        "aurora_waves",
                        "starfield_warp",
                        "neon_matrix",
                        "none",
                    ];
                    if BUILTIN.contains(&t_low.as_str()) {
                        if let Some(m) = state.get_module_mut("blur_background") {
                            m.enabled = t_low != "none";
                            for s in &mut m.settings {
                                if s.key == "mode" {
                                    if let SettingValue::Enum { ref mut value, .. } = s.value {
                                        *value = t_low.clone();
                                    }
                                }
                            }
                        }
                        state.push_notification(format!("Arka Plan: {t_low}"), now_ms);
                        Some(CommandOutcome::saved(format!(
                            "[DYTON+] Arka plan seçildi: {t_low}"
                        )))
                    } else if let Some((idx, name)) = bg_engine::find_custom_index_by_name(target) {
                        if let Some(m) = state.get_module_mut("blur_background") {
                            m.enabled = true;
                            for s in &mut m.settings {
                                if s.key == "mode" {
                                    if let SettingValue::Enum { ref mut value, .. } = s.value {
                                        *value = "custom_file".to_string();
                                    }
                                } else if s.key == "custom_index" {
                                    if let SettingValue::Int { ref mut value, .. } = s.value {
                                        *value = idx as i64;
                                    }
                                }
                            }
                        }
                        state.push_notification(format!("Arka Plan: {name}"), now_ms);
                        Some(CommandOutcome::saved(format!(
                            "[DYTON+] Özel arka plan seçildi: {name} (slot #{idx})"
                        )))
                    } else {
                        Some(CommandOutcome::info(format!(
                            "[DYTON+] Arka plan bulunamadı: {target} (`/dy bg list`)"
                        )))
                    }
                }
                "remove" | "del" => {
                    let Some(&target) = parts.get(2) else {
                        return Some(CommandOutcome::info(
                            "[DYTON+] Kullanım: /dy bg remove <özel_ad>",
                        ));
                    };
                    match bg_engine::remove_custom_background(target) {
                        Ok(name) => {
                            state.push_notification(format!("Arka plan silindi: {name}"), now_ms);
                            Some(CommandOutcome::saved(format!(
                                "[DYTON+] Özel arka plan silindi: {name}"
                            )))
                        }
                        Err(e) => Some(CommandOutcome::info(format!("[DYTON+] {e}"))),
                    }
                }
                "edit" => {
                    let (Some(&prop), Some(&val_s)) = (parts.get(2), parts.get(3)) else {
                        return Some(CommandOutcome::info(
                            "[DYTON+] Kullanım: /dy bg edit <opacity|dim|speed|brightness|scope|scale|slot> <değer>",
                        ));
                    };
                    let prop_low = prop.to_ascii_lowercase();
                    let mut ok_msg: Option<String> = None;
                    if let Some(m) = state.get_module_mut("blur_background") {
                        m.enabled = true;
                        let key = match prop_low.as_str() {
                            "slot" => "custom_index",
                            other => other,
                        };
                        if let Some(s) = m.settings.iter_mut().find(|s| s.key == key) {
                            match &mut s.value {
                                SettingValue::Float { value, min, max, .. } => {
                                    if let Ok(v) = val_s.parse::<f64>() {
                                        if v.is_finite() {
                                            *value = v.clamp(*min, *max);
                                            ok_msg = Some(format!(
                                                "[DYTON+] Arka plan '{key}' = {:.2}",
                                                *value
                                            ));
                                        }
                                    }
                                }
                                SettingValue::Int { value, min, max, .. } => {
                                    if let Ok(v) = val_s.parse::<i64>() {
                                        *value = v.clamp(*min, *max);
                                        ok_msg = Some(format!(
                                            "[DYTON+] Arka plan '{key}' = {}",
                                            *value
                                        ));
                                    }
                                }
                                SettingValue::Enum { value, options } => {
                                    if let Some(matched) =
                                        options.iter().find(|o| o.eq_ignore_ascii_case(val_s))
                                    {
                                        *value = (*matched).to_string();
                                        ok_msg = Some(format!(
                                            "[DYTON+] Arka plan '{key}' = {value}"
                                        ));
                                    }
                                }
                                _ => {}
                            }
                        }
                    }
                    match ok_msg {
                        Some(msg) => {
                            state.push_notification(format!("Arka plan güncellendi: {prop_low}"), now_ms);
                            Some(CommandOutcome::saved(msg))
                        }
                        None => Some(CommandOutcome::info(format!(
                            "[DYTON+] Geçersiz özellik/değer: {prop} {val_s}"
                        ))),
                    }
                }
                _ => Some(CommandOutcome::info(
                    "[DYTON+] Kullanım: /dy bg <list|add|select|remove|edit|reload|dir>",
                )),
            }
        }
        "hud" => {
            let sub = parts.get(1).copied().unwrap_or("status").to_ascii_lowercase();
            match sub.as_str() {
                "reset" | "clear" => {
                    let count = state.hud_offsets.len();
                    state.hud_offsets.clear();
                    state.push_notification("HUD konumları sıfırlandı", now_ms);
                    Some(CommandOutcome::saved(format!(
                        "[DYTON+] Tüm HUD konumları sıfırlandı ({count} özel konum temizlendi)."
                    )))
                }
                _ => Some(CommandOutcome::info(format!(
                    "[DYTON+] HUD Düzenleyici: {} özel konum kayıtlı. Sıfırlamak için: /dy hud reset",
                    state.hud_offsets.len()
                ))),
            }
        }
        "status" => Some(CommandOutcome::info(format!(
            "[DYTON+ v2.1] Aktif: {}/{} | Profil: {} | Tema: {} | Yol Noktası: {} | Dost: {} | Hayalet: {}",
            state.enabled_count(),
            state.modules.len(),
            state.active_preset,
            state.current_theme().name,
            state.waypoints.len(),
            state.friends.len(),
            if state.konami_stealth { "AÇIK" } else { "KAPALI" }
        ))),
        "save" => Some(CommandOutcome::saved(
            "[DYTON+] Yapılandırma dyton_pro.json dosyasına kaydedildi.",
        )),
        "help" | "?" => Some(CommandOutcome::info(
            "[DYTON+] Komutlar: /dy gui | toggle <id> | preset <ad> | theme <id|next|list> | bg <list|add|select|edit|remove|reload> | hud reset | konami | waypoint <add|del|list> | friend <add|del|list> | bind <id> <tuş> | status | save",
        )),
        other => Some(CommandOutcome::info(format!(
            "[DYTON+] Bilinmeyen alt komut '{other}'. Yardım için: /dy help"
        ))),
    }
}

fn apply_command_outcome(
    host: &mut dyn ClientHost,
    outcome: CommandOutcome,
    now_ms: u64,
    state: &mut DytonState,
) {
    if outcome.save_disk {
        state.dirty_config = false;
        state.sync_server_flags();
        #[cfg(not(test))]
        {
            let _ = config::save_state(state);
        }
    }
    if outcome.open_gui {
        // Delay 2 client ticks when opened from Chat `/dy` so Horizon finishes closing Chat
        // before `mod_screen_open("dyton_pro")` executes.
        open_click_gui(state, now_ms);
        state.gui.open_gui_delay_ticks = 2;
    } else if outcome.close_gui {
        close_click_gui(state, now_ms);
    }
    let _ = host.chat_line(Text::literal(outcome.message));
}

/// Handles `/dy ...` client commands before server dispatch.
pub fn handle_command(
    host: &mut dyn ClientHost,
    event: &mut CommandEvent<'_>,
    state: &mut DytonState,
) -> Flow {
    let pos = read_player_pos(host, state);
    let now_ms = host.millis();
    if let Some(rot) = host.local_player().and_then(|p| p.entity().rotation(host)) {
        crate::features::builder::set_view(pos, rot[0]);
    }
    if let Some(outcome) = execute_dy_command(event.command, pos, now_ms, state) {
        apply_command_outcome(host, outcome, now_ms, state);
        event.cancelled = true;
        return Flow::Cancel;
    }
    Flow::Continue
}

/// Handles `.dy ...` chat commands (cancelling chat send so commands never leak into public chat)
/// and applies optional `chat_suffix` when enabled on normal messages.
pub fn handle_client_chat(
    host: &mut dyn ClientHost,
    event: &mut ClientChatEvent<'_>,
    state: &mut DytonState,
) -> Flow {
    let trimmed = event.original_message.trim();
    if trimmed.starts_with(".dy") {
        let pos = read_player_pos(host, state);
        let now_ms = host.millis();
        if let Some(outcome) = execute_dy_command(trimmed, pos, now_ms, state) {
            apply_command_outcome(host, outcome, now_ms, state);
            event.cancelled = true;
            return Flow::Cancel;
        }
    }

    if state.is_enabled("anti_spam")
        && !trimmed.is_empty()
        && !trimmed.starts_with('/')
        && !trimmed.starts_with('.')
    {
        let now_ms = host.millis();
        if state.last_chat_msg.eq_ignore_ascii_case(trimmed)
            && now_ms.saturating_sub(state.last_chat_ms) < 1500
        {
            event.cancelled = true;
            return Flow::Cancel;
        }
        state.last_chat_msg = trimmed.to_string();
        state.last_chat_ms = now_ms;
    }

    if state.is_enabled("chat_suffix")
        && !trimmed.is_empty()
        && !trimmed.starts_with('/')
        && !trimmed.starts_with('.')
        && !event.message.contains("DYTON")
    {
        event.message.push_str(" | DYTON+");
    }

    Flow::Continue
}

// ============================================================================
// Unit Tests (Layout, Hit-Testing, Sliders, Search, Commands, Clip Balance)
// ============================================================================

#[cfg(test)]
mod tests {
    use super::*;
    use mod_api::GuiClipRefusal;
    use std::sync::{Mutex, MutexGuard, OnceLock};

    fn lock_ui_test() -> MutexGuard<'static, ()> {
        static TEST_UI_LOCK: OnceLock<Mutex<()>> = OnceLock::new();
        let guard = TEST_UI_LOCK
            .get_or_init(|| Mutex::new(()))
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        if let Ok(mut rt) = ui_runtime().lock() {
            *rt = UiRuntime::default();
        }
        guard
    }

    #[derive(Default)]
    struct MockDraw {
        width: f32,
        height: f32,
        fills: usize,
        gradients: usize,
        quads: usize,
        texts: usize,
        clip_depth: i32,
        max_clip_depth: i32,
        clip_underflow: bool,
    }

    impl MockDraw {
        fn new(w: f32, h: f32) -> Self {
            Self {
                width: w,
                height: h,
                ..Self::default()
            }
        }
    }

    impl DrawContext for MockDraw {
        fn fill(&mut self, rect: [f32; 4], _argb: u32) {
            assert!(rect.iter().all(|v| v.is_finite()), "non-finite fill rect");
            self.fills += 1;
        }
        fn fill_gradient(&mut self, rect: [f32; 4], _top: u32, _bottom: u32) {
            assert!(rect.iter().all(|v| v.is_finite()), "non-finite gradient rect");
            self.gradients += 1;
        }
        fn quad(&mut self, corners: [[f32; 2]; 4], _argb: u32) {
            for pt in corners {
                assert!(pt[0].is_finite() && pt[1].is_finite(), "non-finite quad");
            }
            self.quads += 1;
        }
        fn text(&mut self, _text: &str, at: [f32; 2], _argb: u32, _shadow: bool) {
            assert!(at[0].is_finite() && at[1].is_finite(), "non-finite text pos");
            self.texts += 1;
        }
        fn text_width(&self, text: &str) -> f32 {
            text.chars().count() as f32 * 5.5
        }
        fn size(&self) -> [f32; 2] {
            [self.width, self.height]
        }
        fn push_clip(&mut self, rect: [f32; 4]) -> Result<(), GuiClipRefusal> {
            assert!(rect.iter().all(|v| v.is_finite()), "non-finite clip rect");
            self.clip_depth += 1;
            self.max_clip_depth = self.max_clip_depth.max(self.clip_depth);
            Ok(())
        }
        fn pop_clip(&mut self) -> Result<(), GuiClipRefusal> {
            self.clip_depth -= 1;
            if self.clip_depth < 0 {
                self.clip_underflow = true;
            }
            Ok(())
        }
    }

    #[test]
    fn test_responsive_layout_across_resolutions() {
        let resolutions = [
            (480.0, 270.0),
            (854.0, 480.0),
            (1280.0, 720.0),
            (1920.0, 1080.0),
        ];
        for (sw, sh) in resolutions {
            for insp_t in [0.0_f32, 1.0_f32] {
                let l = compute_layout(sw, sh, 1.0, insp_t);
                assert!(l.win.x >= 0.0 && l.win.right() <= sw + 0.5);
                assert!(l.win.y >= 0.0 && l.win.bottom() <= sh + 0.5);
                assert!(l.rail.right() <= l.grid_area.x);
                assert!(l.grid_viewport.w >= 80.0 && l.grid_viewport.h >= 40.0);
                assert!(l.header.bottom() <= l.body.y + 0.01);
                assert!(l.body.bottom() <= l.footer.y + 0.01);
                // Verify all 7 preset pills stay within header bounds
                for pr in l.preset_rects {
                    assert!(pr.w > 20.0 && pr.right() <= l.header.right() + 0.5);
                }
                // Verify all 11 categories stay inside rail
                for cr in l.cat_rects {
                    assert!(cr.h >= 10.0 && cr.bottom() <= l.rail.bottom() + 1.0);
                }
                if insp_t > 0.5 {
                    assert!(l.inspector_area.w >= 140.0);
                    assert!(l.inspector_area.right() <= l.win.right() + 0.5);
                }
            }
        }
    }

    #[test]
    fn test_hit_testing_and_card_geometry() {
        let l = compute_layout(1280.0, 720.0, 1.0, 0.0);
        assert_eq!(l.grid_cols, 2);
        let c0 = card_rect_for_index(&l, 0, 0.0);
        let c1 = card_rect_for_index(&l, 1, 0.0);
        let c2 = card_rect_for_index(&l, 2, 0.0);

        // Two columns side by side without overlap
        assert!(c0.right() < c1.x);
        assert!((c0.y - c1.y).abs() < 0.01);
        // Second row strictly below first row
        assert!(c2.y > c0.bottom());

        // Settings badge is strictly inside card
        let badge = card_settings_badge_rect(c0);
        assert!(c0.contains(badge.x + 2.0, badge.y + 2.0));
        assert!(c0.contains(badge.right() - 1.0, badge.bottom() - 1.0));
    }

    #[test]
    fn test_slider_value_math_float_and_int() {
        let mut fval = SettingValue::Float {
            value: 4.0,
            min: 2.0,
            max: 6.0,
            step: 0.25,
        };
        assert!((slider_ratio(&fval) - 0.5).abs() < 1e-5);
        assert!(apply_slider_ratio(&mut fval, 0.76));
        assert!((fval.as_float() - 5.0).abs() < 1e-5);
        apply_slider_ratio(&mut fval, -0.5);
        assert!((fval.as_float() - 2.0).abs() < 1e-5);
        apply_slider_ratio(&mut fval, 1.5);
        assert!((fval.as_float() - 6.0).abs() < 1e-5);

        let mut ival = SettingValue::Int {
            value: 500,
            min: 100,
            max: 1100,
            step: 50,
        };
        assert!((slider_ratio(&ival) - 0.4).abs() < 1e-5);
        assert!(apply_slider_ratio(&mut ival, 0.52));
        assert_eq!(ival.as_int(), 600);
        apply_slider_ratio(&mut ival, 1.0);
        assert_eq!(ival.as_int(), 1100);
    }

    #[test]
    fn test_search_filtering_turkish_and_cross_category() {
        let mut st = DytonState::new();
        st.gui.active_category = ModuleCategory::Combat;
        assert_eq!(visible_module_indices(&st).len(), 21);

        // Canonical real module name search matches KillAura
        st.gui.search_query = "killaura".to_string();
        let res = visible_module_indices(&st);
        assert!(res.iter().any(|&i| st.modules[i].id == "kill_aura"));

        // Cross-category match: "ucus" finds Movement::fly even while Combat is active!
        st.gui.search_query = "ucus".to_string();
        let res2 = visible_module_indices(&st);
        assert!(res2.iter().any(|&i| st.modules[i].id == "fly"));

        // Match by module ID
        st.gui.search_query = "ore_esp".to_string();
        let res3 = visible_module_indices(&st);
        assert_eq!(res3.len(), 1);
        assert_eq!(st.modules[res3[0]].id, "ore_esp");
    }

    #[test]
    fn test_dy_commands_full_suite() {
        let mut st = DytonState::new();
        let pos = [12.5, 65.0, -33.0];

        // Non-dy input ignored
        assert!(execute_dy_command("say hello", pos, 100, &mut st).is_none());
        assert!(execute_dy_command("dynamic test", pos, 100, &mut st).is_none());

        // GUI open/close
        let o = execute_dy_command("/dy gui", pos, 100, &mut st).expect("gui cmd");
        assert!(o.open_gui);
        st.gui.open = true;
        let o = execute_dy_command(".dy gui", pos, 100, &mut st).expect("gui close");
        assert!(o.close_gui);

        // Toggle
        assert!(!st.is_enabled("fly"));
        let o = execute_dy_command("/dy toggle fly", pos, 200, &mut st).expect("toggle");
        assert!(o.save_disk);
        assert!(st.is_enabled("fly"));

        // Preset
        let o = execute_dy_command(".dy preset pvp", pos, 300, &mut st).expect("preset");
        assert!(o.save_disk);
        assert_eq!(st.active_preset, "pvp");
        assert!(st.is_enabled("kill_aura"));

        // Theme
        let o = execute_dy_command("/dy theme cyberpunk", pos, 400, &mut st).expect("theme");
        assert!(o.save_disk);
        assert_eq!(st.current_theme().id, "cyberpunk");

        // Konami stealth
        let o = execute_dy_command("/dy konami", pos, 500, &mut st).expect("konami");
        assert!(o.save_disk);
        assert!(st.konami_stealth);

        // Waypoints
        let o = execute_dy_command("/dy waypoint add Us", pos, 600, &mut st).expect("wp add");
        assert!(o.save_disk);
        assert_eq!(st.waypoints.len(), 1);
        assert_eq!(st.waypoints[0].0, "Us");
        assert!((st.waypoints[0].1[0] - 12.5).abs() < 1e-6);

        let o = execute_dy_command("/dy waypoint list", pos, 610, &mut st).expect("wp list");
        assert!(o.message.contains("Us"));

        let o = execute_dy_command("/dy waypoint del Us", pos, 620, &mut st).expect("wp del");
        assert!(o.save_disk);
        assert!(st.waypoints.is_empty());

        // Friends
        st.set_enabled("friend_manager", true, 690);
        let o = execute_dy_command(".dy friend add Steve", pos, 700, &mut st).expect("friend add");
        assert!(o.save_disk);
        assert!(st.is_friend("steve"));
        let o = execute_dy_command(".dy friend del Steve", pos, 710, &mut st).expect("friend del");
        assert!(o.save_disk);
        assert!(!st.is_friend("steve"));

        // Status & Save
        let o = execute_dy_command("/dy status", pos, 800, &mut st).expect("status");
        assert!(o.message.contains("DYTON+"));
        let o = execute_dy_command("/dy save", pos, 810, &mut st).expect("save");
        assert!(o.save_disk);
    }

    #[test]
    fn test_render_frame_clip_balance_collapsed_and_expanded() {
        let _ui_guard = lock_ui_test();
        let mut st = DytonState::new();
        st.gui.open = true;
        st.gui.open_anim_ms = 1;

        // 1. Collapsed 5-column dropdown UI with custom Inter font + crisp vector geometry
        let mut mock = MockDraw::new(1280.0, 720.0);
        render_click_gui_frame(&mut mock, 400.0, 300.0, 1000, &mut st);
        assert_eq!(mock.clip_depth, 0, "push_clip / pop_clip imbalance!");
        assert!(!mock.clip_underflow);
        assert!(mock.fills > 200 && mock.quads > 50);

        // Even when HUD custom_font is toggled off, ClickGUI keeps crisp Inter typography (never vanilla bitmap!)
        st.set_enabled("custom_font", false, 1000);
        let mut mock_inter_always = MockDraw::new(1280.0, 720.0);
        render_click_gui_frame(&mut mock_inter_always, 400.0, 300.0, 1000, &mut st);
        assert!(mock_inter_always.fills > 200 && mock_inter_always.texts == 0);
        st.set_enabled("custom_font", true, 1000);

        // 2. Expanded inline accordion (kill_aura has Float, Int, Bool settings)
        st.gui.expanded_module = Some("kill_aura");
        if let Ok(mut rt) = ui_runtime().lock() {
            rt.col_page = 0;
            rt.expanded_modules.insert("kill_aura");
            rt.module_expand_anim.insert("kill_aura", 1.0);
        }
        let mut mock2 = MockDraw::new(854.0, 480.0);
        render_click_gui_frame(&mut mock2, 200.0, 120.0, 1100, &mut st);
        assert_eq!(mock2.clip_depth, 0, "accordion nested push_clip / pop_clip imbalance!");
        assert!(!mock2.clip_underflow);
        assert!(mock2.max_clip_depth >= 2);

        // 3. Expanded with Color setting (esp_overlay) + Enum setting (weather_control)
        for mod_id in ["esp_overlay", "weather_control"] {
            st.gui.expanded_module = Some(mod_id);
            let mut m = MockDraw::new(960.0, 540.0);
            render_click_gui_frame(&mut m, 700.0, 300.0, 1200, &mut st);
            assert_eq!(m.clip_depth, 0);
            assert!(!m.clip_underflow);
        }
    }

    #[test]
    fn test_keybind_mapping_and_labels() {
        assert_eq!(key_name_to_glfw("key.keyboard.right.shift"), Some(344));
        assert_eq!(glfw_key_label(344), "RSHIFT");
        assert_eq!(key_name_to_glfw("key.keyboard.insert"), Some(260));
        assert_eq!(glfw_key_label(260), "INS");
        assert_eq!(key_name_to_glfw("key.keyboard.g"), Some(71));
        assert_eq!(glfw_key_label(71), "G");
        assert_eq!(glfw_key_label(-1), "—");
    }

    #[derive(Default)]
    struct MockHost {
        now_ms: u64,
        screen_open: bool,
        vanilla_screen: Option<String>,
        cursor_pos: [f32; 2],
        chat_lines: Vec<String>,
    }

    impl mod_api::Host for MockHost {}

    impl ClientHost for MockHost {
        fn playing(&self) -> bool {
            true
        }
        fn screen_title(&self) -> Option<String> {
            self.vanilla_screen.clone()
        }
        fn cursor(&self) -> [f32; 2] {
            self.cursor_pos
        }
        fn millis(&self) -> u64 {
            self.now_ms
        }
        fn mod_screen(&self) -> Option<&str> {
            if self.screen_open {
                Some(MOD_SCREEN_ID)
            } else {
                None
            }
        }
        fn mod_screen_open(&mut self, mod_id: &str) -> bool {
            if mod_id == MOD_SCREEN_ID {
                self.screen_open = true;
                true
            } else {
                false
            }
        }
        fn mod_screen_close(&mut self, mod_id: &str) {
            if mod_id == MOD_SCREEN_ID {
                self.screen_open = false;
            }
        }
        fn chat_line(&mut self, text: Text) -> Result<(), mod_api::text::TextFormError> {
            self.chat_lines.push(text.0);
            Ok(())
        }
    }

    #[test]
    fn test_toggle_debounce_and_mouse_interactions() {
        let _ui_guard = lock_ui_test();
        let mut st = DytonState::new();
        st.gui.last_screen_size = [1280.0, 720.0];
        let mut host = MockHost {
            now_ms: 1000,
            ..MockHost::default()
        };

        // Press RShift at t=1000ms -> queues lock-free mod_screen_open("dyton_pro")
        let mut ev = InputKeyEvent {
            key: "key.keyboard.right.shift",
            layout_key: None,
            raw_code: 54,
            action: KeyAction::Press,
            modifiers: 0,
        };
        handle_input_key(&mut host, &mut ev, &mut st);
        assert_eq!(st.gui.pending_screen_action.take(), Some(true));
        assert!(host.mod_screen_open(MOD_SCREEN_ID));
        assert!(host.screen_open);
        assert!(st.gui.open);

        // Press RShift again 50ms later -> debounced (< 200ms), stays open with no pending close!
        host.now_ms = 1050;
        handle_input_key(&mut host, &mut ev, &mut st);
        assert_eq!(st.gui.pending_screen_action, None);
        assert!(host.screen_open);
        assert!(st.gui.open);

        // Right-click first Combat module row (kill_aura) in Column 0 -> expands inline accordion!
        if let Ok(mut rt) = ui_runtime().lock() {
            rt.col_page = 0;
            rt.col_smooth_scroll = [0.0; 5];
            rt.col_target_scroll = [0.0; 5];
            rt.expanded_modules.clear();
            rt.module_expand_anim.clear();
        }
        let cl = compute_column_layout(1280.0, 720.0, 1.0);
        host.cursor_pos = [cl.col_viewports[0].x + 24.0, cl.col_viewports[0].y + 10.0];
        host.now_ms = 1100;
        let mut rmb = MouseButtonPreEvent {
            button: 1,
            pressed: true,
            modifiers: 0,
            cancelled: false,
        };
        assert_eq!(handle_mouse_button_pre(&mut host, &mut rmb, &mut st), Flow::Cancel);
        assert_eq!(st.gui.expanded_module, Some("kill_aura"));

        // Left-click first Combat module row -> toggles kill_aura ON!
        assert!(!st.is_enabled("kill_aura"));
        let mut lmb = MouseButtonPreEvent {
            button: 0,
            pressed: true,
            modifiers: 0,
            cancelled: false,
        };
        assert_eq!(handle_mouse_button_pre(&mut host, &mut lmb, &mut st), Flow::Cancel);
        assert!(st.is_enabled("kill_aura"));

        // Press Insert at t=1300ms (>= 200ms after open) -> queues lock-free mod_screen_close!
        host.now_ms = 1300;
        let mut ins = InputKeyEvent {
            key: "key.keyboard.insert",
            layout_key: None,
            raw_code: 110,
            action: KeyAction::Press,
            modifiers: 0,
        };
        handle_input_key(&mut host, &mut ins, &mut st);
        assert_eq!(st.gui.pending_screen_action.take(), Some(false));
        host.mod_screen_close(MOD_SCREEN_ID);
        assert!(!host.screen_open);
        assert!(!st.gui.open);
    }

    #[test]
    fn test_render_click_gui_all_resolutions_and_states() {
        let _ui_guard = lock_ui_test();
        let resolutions = [
            (320.0_f32, 200.0_f32),
            (455.0_f32, 234.0_f32),
            (683.0_f32, 352.0_f32),
            (1366.0_f32, 704.0_f32),
            (1920.0_f32, 1080.0_f32),
        ];

        for &(sw, sh) in &resolutions {
            let mut st = DytonState::new();
            st.gui.open = true;
            st.gui.open_anim_ms = 1;

            // Render every single one of the 10 Turkish categories
            for &cat in &ModuleCategory::ALL {
                st.gui.active_category = cat;
                st.gui.search_query.clear();
                st.gui.expanded_module = None;
                let mut draw = MockDraw::new(sw, sh);
                render_click_gui_frame(&mut draw, sw * 0.5, sh * 0.5, 2000, &mut st);
                assert_eq!(draw.clip_depth, 0, "clip imbalance on {sw}x{sh} cat={cat:?}");
                assert!(!draw.clip_underflow);
            }

            // Render with Turkish search query + Inspector open (Float/Int/Bool/Enum/Color) + keybind capture
            st.gui.search_focused = true;
            st.gui.search_query = "Kılıç Görsel Uçuş".to_string();
            for &insp_mod in &["kill_aura", "esp_overlay", "weather_control", "fly"] {
                st.gui.expanded_module = Some(insp_mod);
                st.gui.binding_module = Some(insp_mod);
                if let Ok(mut rt) = ui_runtime().lock() {
                    rt.inspector_open_t = 1.0;
                }
                let mut draw = MockDraw::new(sw, sh);
                render_click_gui_frame(&mut draw, sw * 0.75, sh * 0.6, 2500, &mut st);
                assert_eq!(
                    draw.clip_depth, 0,
                    "inspector clip imbalance on {sw}x{sh} mod={insp_mod}"
                );
                assert!(!draw.clip_underflow);
            }

            // Also test empty search with Turkish query matching many modules + scrolled state
            st.gui.search_query = "a".to_string();
            st.gui.binding_module = None;
            st.gui.expanded_module = Some("kill_aura");
            if let Ok(mut rt) = ui_runtime().lock() {
                rt.target_scroll = 150.0;
                rt.smooth_scroll = 150.0;
                rt.inspector_target_scroll = 40.0;
                rt.inspector_smooth_scroll = 40.0;
            }
            let mut draw = MockDraw::new(sw, sh);
            render_click_gui_frame(&mut draw, sw * 0.4, sh * 0.5, 2600, &mut st);
            assert_eq!(draw.clip_depth, 0);
            assert!(!draw.clip_underflow);
        }
    }

    #[test]
    fn test_vanilla_screen_blocks_rshift_and_hotkeys_and_anti_spam() {
        let mut st = DytonState::new();
        st.set_enabled("anti_spam", true, 100);
        if let Some(m) = st.get_module_mut("fly") {
            m.keybind = 70; // GLFW F
        }

        let mut host = MockHost {
            now_ms: 1000,
            vanilla_screen: Some("Chat".to_string()),
            ..Default::default()
        };

        let mut rshift = InputKeyEvent {
            key: "RightShift",
            layout_key: None,
            raw_code: 344,
            action: KeyAction::Press,
            modifiers: 0,
        };
        handle_input_key(&mut host, &mut rshift, &mut st);
        assert!(!st.gui.open, "vanilla screen must block RShift ClickGUI toggle");

        let mut f_key = InputKeyEvent {
            key: "f",
            layout_key: Some("f"),
            raw_code: 70,
            action: KeyAction::Press,
            modifiers: 0,
        };
        handle_input_key(&mut host, &mut f_key, &mut st);
        assert!(!st.is_enabled("fly"), "vanilla screen must block module hotkeys");

        // Anti-spam suppresses rapid duplicate chat lines
        let mut msg1 = "selam".to_string();
        let mut chat1 = ClientChatEvent {
            player_id: 1,
            player_uuid: 1,
            original_message: "selam",
            message: &mut msg1,
            cancelled: false,
        };
        assert_eq!(handle_client_chat(&mut host, &mut chat1, &mut st), Flow::Continue);

        host.now_ms = 1400;
        let mut msg2 = "selam".to_string();
        let mut chat2 = ClientChatEvent {
            player_id: 1,
            player_uuid: 1,
            original_message: "selam",
            message: &mut msg2,
            cancelled: false,
        };
        assert_eq!(handle_client_chat(&mut host, &mut chat2, &mut st), Flow::Cancel);
        assert!(chat2.cancelled);

        // /dy from chat schedules delayed ClickGUI open
        let mut cmd = CommandEvent {
            command: "dy",
            cancelled: false,
        };
        assert_eq!(handle_command(&mut host, &mut cmd, &mut st), Flow::Cancel);
        assert_eq!(st.gui.open_gui_delay_ticks, 2);

        // Narrow screen header search/theme rects must not overlap
        let narrow = compute_layout(320.0, 200.0, 1.0, 0.0);
        assert!(
            narrow.search_rect.right() <= narrow.theme_rect.x + 0.5,
            "search rect ({}) overlapped theme rect ({})",
            narrow.search_rect.right(),
            narrow.theme_rect.x
        );
    }

    #[test]
    fn test_command_palette_search_execute_and_hud_reset() {
        let _guard = lock_ui_test();
        let mut st = DytonState::new();
        st.hud_offsets.insert("watermark".to_string(), [32.0, 16.0]);

        // Ctrl+K opens Spotlight palette
        let mut host = MockHost {
            now_ms: 2000,
            ..Default::default()
        };
        let mut ctrl_k = InputKeyEvent {
            key: "key.keyboard.k",
            layout_key: Some("k"),
            raw_code: 75,
            action: KeyAction::Press,
            modifiers: 2, // Ctrl
        };
        handle_input_key(&mut host, &mut ctrl_k, &mut st);
        assert!(st.gui.palette_open, "Ctrl+K must open Spotlight Command Palette");
        assert!(!st.gui.open, "Ctrl+K must not open full ClickGUI simultaneously");

        // Searching "saturn" yields the GPU Saturn sky and executes it cleanly
        st.gui.palette_query = "saturn".to_string();
        let items = palette_results(&st);
        assert!(
            items.iter().any(|i| i.action == PaletteAction::SetSky("saturn")),
            "palette must find GPU Saturn sky"
        );
        let opened_gui = execute_palette_action(&PaletteAction::SetSky("saturn"), [0.0; 3], 2100, &mut st);
        assert!(!opened_gui);
        assert!(st.is_enabled("custom_sky"));
        assert_eq!(st.get_str("custom_sky", "style", ""), "saturn");

        // Rendering Spotlight palette into MockDraw produces balanced clips & quads
        let mut draw = MockDraw::new(854.0, 480.0);
        render_command_palette_frame(&mut draw, 420.0, 200.0, 2200, &mut st);
        assert_eq!(draw.clip_depth, 0);
        assert!(draw.quads > 10);

        // /dy hud reset clears saved HUD offsets
        let out = execute_dy_command("/dy hud reset", [0.0; 3], 2300, &mut st).unwrap();
        assert!(out.save_disk);
        assert!(st.hud_offsets.is_empty());
    }

    #[test]
    fn test_schematic_studio_renders_and_clicks_across_all_resolutions() {
        let _guard = lock_ui_test();
        let mut st = DytonState::new();
        let out = execute_dy_command("/dy build gui", [12.0, 64.0, 12.0], 3000, &mut st).unwrap();
        assert!(out.open_gui);
        assert!(st.gui.schematic_browser_open);
        st.gui.open = true;
        st.gui.open_anim_ms = 1;

        for &(sw, sh) in &[
            (320.0_f32, 200.0_f32),
            (683.0_f32, 352.0_f32),
            (1280.0_f32, 720.0_f32),
            (1920.0_f32, 1080.0_f32),
        ] {
            let mut draw = MockDraw::new(sw, sh);
            render_click_gui_frame(&mut draw, sw * 0.5, sh * 0.5, 3500, &mut st);
            assert_eq!(draw.clip_depth, 0, "schematic studio clip leak on {sw}x{sh}");
            assert!(!draw.clip_underflow);
        }

        // Click first built-in farm row in catalog -> selects & previews it!
        st.gui.last_screen_size = [1280.0, 720.0];
        let layout = compute_layout(1280.0, 720.0, 1.0, 0.0);
        let sr = compute_studio_rects(schematic_studio_area(&layout));
        let mut host = MockHost {
            now_ms: 3600,
            screen_open: true,
            cursor_pos: [sr.list_vp.x + 24.0, sr.list_vp.y + 12.0],
            ..Default::default()
        };
        let mut lmb = MouseButtonPreEvent {
            button: 0,
            pressed: true,
            modifiers: 0,
            cancelled: false,
        };
        assert_eq!(handle_mouse_button_pre(&mut host, &mut lmb, &mut st), Flow::Cancel);
        assert!(!crate::features::builder::gui_snapshot().materials.is_empty());
    }
}
