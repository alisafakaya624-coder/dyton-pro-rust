#!/usr/bin/env python3
"""Generates DPI-aware 1x Native (guiScale=1, pitch=1.0 exact) + 2x Retina (guiScale>=2, pitch=0.5 exact)
Adwaita Sans (Inter) + Mono font tables for DYTON PRO+ v2.1 (`src/font.rs`) with 16-level FreeType AA
and exact per-glyph pixel-phase snapping.

Fixes:
1. Matches Horizon's real GUI scale automatically via `draw.size()[0]`:
   - `>= 1000` (guiScale 1): 11px Inter Medium / 10px Inter Regular / 10px Mono at EXACT `1.0` px/texel.
   - `< 1000` (guiScale >= 2): 16px Inter Medium / 13px Inter Regular / 15px Mono at EXACT `0.5` px/texel.
2. Uses 16-level linear FreeType anti-aliasing (0..15 -> 0..255) for silky-smooth curves without
   losing horizontal span compression.
3. Tracks true sub-pixel FreeType advance (`adv_x10`) while snapping each glyph's draw origin
   to the exact pixel grid (`round()` at 1x, `0.5` grid at 2x) — combining natural proportional
   spacing with 100% crisp, uniform vertical stems!
4. ClickGUI disables clunky bitmap drop-shadows (`sync_click_gui_font` sets `allow_shadow = false`)
   for authentic Rise 6 / Nurik / Figma dark-glass legibility.
"""

from pathlib import Path
from PIL import Image, ImageDraw, ImageFont

ROOT = Path("/home/alisafakaya/dyton-pro-rust")
OUT_RS = ROOT / "src" / "font.rs"
PREVIEW_1X_PNG = ROOT / "assets" / "font_preview_1x.png"

ADWAITA_TTF = "/usr/share/fonts/truetype/adwaita/AdwaitaSans-Regular.ttf"
MONO_TTF = "/usr/share/fonts/truetype/dejavu/DejaVuSansMono.ttf"

EXTRA_CPS = [
    0x00C7, 0x011E, 0x0130, 0x00D6, 0x015E, 0x00DC,  # Ç Ğ İ Ö Ş Ü
    0x00E7, 0x011F, 0x0131, 0x00F6, 0x015F, 0x00FC,  # ç ğ ı ö ş ü
    0x00E2, 0x00C2, 0x00EE, 0x00CE, 0x00FB, 0x00DB,  # â Â î Î û Û
    0x2022, 0x2605, 0x25B8, 0x25BE, 0x00D7,          # • ★ ▸ ▾ ×
    0x2192, 0x2190, 0x2191, 0x2193, 0x00B0, 0x00B1,  # → ← ↑ ↓ ° ±
    0x2013, 0x2014,                                  # – —
]
CODEPOINTS = list(range(0x20, 0x7F)) + EXTRA_CPS

ALPHA_LEVELS = [i * 17 for i in range(16)]  # 0, 17, 34, ..., 255


def quantize_alpha(a: int) -> int:
    if a < 10:
        return 0
    return max(1, min(15, (a + 8) // 17))


def bake_face(ttf_path: str, size_px: int, variation: str | None, baseline_y: int):
    font = ImageFont.truetype(ttf_path, size_px)
    if variation is not None:
        font.set_variation_by_name(variation)

    pad_x = 3
    canvas_w = 40
    canvas_h = 32

    metas = []
    spans = []

    for cp in CODEPOINTS:
        ch = chr(cp)
        adv_x10 = max(20, int(round(font.getlength(ch) * 10.0)))

        img = Image.new("L", (canvas_w, canvas_h), 0)
        dr = ImageDraw.Draw(img)
        dr.text((pad_x, baseline_y), ch, font=font, fill=255, anchor="ls")

        px = img.load()
        start = len(spans)
        for y in range(canvas_h):
            x = 0
            while x < canvas_w:
                q = quantize_alpha(px[x, y])
                if q == 0:
                    x += 1
                    continue
                x0 = x
                while x < canvas_w and quantize_alpha(px[x, y]) == q:
                    x += 1
                w = x - x0
                spans.append((x0, y, w, q))
        count = len(spans) - start
        metas.append((cp, adv_x10, start, count))

    return metas, spans, pad_x, baseline_y


def format_meta_table(name: str, metas: list[tuple[int, int, int, int]]) -> str:
    lines = [f"static {name}: &[GlyphMeta] = &["]
    row = []
    for cp, adv_x10, start, count in metas:
        row.append(
            f"GlyphMeta {{ cp: 0x{cp:04X}, adv_x10: {adv_x10}, start: {start}, count: {count} }}"
        )
        if len(row) == 4:
            lines.append("    " + ", ".join(row) + ",")
            row = []
    if row:
        lines.append("    " + ", ".join(row) + ",")
    lines.append("];")
    return "\n".join(lines)


def format_spans_table(name: str, spans: list[tuple[int, int, int, int]]) -> str:
    lines = [f"static {name}: &[[u8; 4]] = &["]
    row = []
    for sx, sy, sw, sq in spans:
        row.append(f"[{sx}, {sy}, {sw}, {sq}]")
        if len(row) == 12:
            lines.append("    " + ", ".join(row) + ",")
            row = []
    if row:
        lines.append("    " + ", ".join(row) + ",")
    lines.append("];")
    return "\n".join(lines)


def render_preview_1x(title_1x, small_1x):
    """Exact 175x57 card simulation at guiScale = 1 with our baked spans (NO shadow!)."""
    t_metas, t_spans, t_pad, _ = title_1x
    s_metas, s_spans, s_pad, _ = small_1x
    t_map = {m[0]: m for m in t_metas}
    s_map = {m[0]: m for m in s_metas}

    W, H = 175, 57
    img = Image.new("RGBA", (W, H), (11, 16, 29, 255))
    dr = ImageDraw.Draw(img, "RGBA")
    dr.rounded_rectangle([2, 2, W - 3, H - 3], radius=8, fill=(14, 21, 36, 255), outline=(42, 56, 80, 255), width=1)
    dr.rounded_rectangle([W - 38, 8, W - 10, 21], radius=6, fill=(22, 29, 44, 255), outline=(65, 80, 108, 255), width=1)
    dr.ellipse([W - 36, 10, W - 26, 20], fill=(210, 220, 234, 255))
    dr.rounded_rectangle([W - 58, H - 19, W - 10, H - 6], radius=6, fill=(18, 25, 40, 255), outline=(55, 70, 95, 255), width=1)

    def blit_1x(text: str, x_gui: float, y_gui: float, rgb: tuple[int, int, int], face_map, face_spans, pad_x: int, top_off: int):
        pen_x = float(round(x_gui))
        origin_y = int(round(y_gui))
        for ch in text:
            m = face_map.get(ord(ch))
            if not m:
                pen_x += 6.0
                continue
            _, adv_x10, start, count = m
            gx = int(round(pen_x))
            for sx, sy, sw, sq in face_spans[start:start + count]:
                a = ALPHA_LEVELS[sq]
                rx = gx + (sx - pad_x)
                ry = origin_y + (sy - top_off)
                dr.rectangle([rx, ry, rx + sw - 1, ry], fill=(rgb[0], rgb[1], rgb[2], a))
            pen_x += adv_x10 * 0.1

    blit_1x("Filigran", 10.0, 9.0, (242, 246, 252), t_map, t_spans, t_pad, 7)
    blit_1x("DYTON PRO+ v2.1 Horizon ..", 10.0, 24.0, (148, 166, 192), s_map, s_spans, s_pad, 8)
    blit_1x("Ayar (2)", W - 51.0, H - 16.0, (168, 184, 208), s_map, s_spans, s_pad, 8)
    blit_1x("Kılıç • Şapka", 10.0, H - 16.0, (0, 245, 212), s_map, s_spans, s_pad, 8)

    zoom = img.resize((W * 3, H * 3), Image.Resampling.NEAREST)
    out = Image.new("RGBA", (W * 3, H + H * 3 + 12), (8, 10, 18, 255))
    out.paste(img, (W, 0))
    out.paste(zoom, (0, H + 12))
    PREVIEW_1X_PNG.parent.mkdir(parents=True, exist_ok=True)
    out.save(PREVIEW_1X_PNG)
    print(f"Saved crisp 1x preview: {PREVIEW_1X_PNG}")


def main():
    # === 1x NATIVE (guiScale == 1, pitch = 1.0 exact physical pixel!) ===
    t1_metas, t1_spans, t1_pad, _ = bake_face(ADWAITA_TTF, 11, "Medium", 15)
    s1_metas, s1_spans, s1_pad, _ = bake_face(ADWAITA_TTF, 10, "Regular", 15)
    m1_metas, m1_spans, m1_pad, _ = bake_face(MONO_TTF, 10, None, 15)

    # === 2x RETINA (guiScale >= 2, pitch = 0.5 exact half-GUI-pixel!) ===
    t2_metas, t2_spans, t2_pad, _ = bake_face(ADWAITA_TTF, 16, "Medium", 20)
    s2_metas, s2_spans, s2_pad, _ = bake_face(ADWAITA_TTF, 13, "Regular", 20)
    m2_metas, m2_spans, m2_pad, _ = bake_face(MONO_TTF, 15, None, 20)

    print(
        f"Baked {len(CODEPOINTS)} glyphs | "
        f"1x(t={len(t1_spans)}, s={len(s1_spans)}, m={len(m1_spans)}) | "
        f"2x(t={len(t2_spans)}, s={len(s2_spans)}, m={len(m2_spans)})"
    )

    render_preview_1x((t1_metas, t1_spans, t1_pad, 15), (s1_metas, s1_spans, s1_pad, 15))

    rust_src = f'''//! DPI-aware 1x Native / 2x Retina anti-aliased client typography engine for DYTON PRO+ v2.1.
//!
//! Automatically matches Horizon's active GUI scale via `DrawContext::size()`:
//! - **`guiScale == 1` (`width >= 1000` GUI px)**: Uses natively FreeType-hinted 1x glyphs
//!   (`11px` Inter Medium / `10px` Inter Regular / `10px` Mono) at **EXACT `1.0` px/texel**
//!   with 16-level smooth FreeType anti-aliasing and integer per-glyph origin snapping.
//! - **`guiScale >= 2` (`width < 1000` GUI px)**: Uses natively FreeType-hinted 2x Retina glyphs
//!   (`16px` Inter Medium / `13px` Inter Regular / `15px` Mono) at **EXACT `0.5` px/texel**
//!   with 16-level anti-aliasing and half-pixel origin snapping.

use crate::state::DytonState;
use mod_api::DrawContext;
use std::cell::Cell;

thread_local! {{
    static ACTIVE_FONT: Cell<(FontStyle, f32, bool)> = const {{ Cell::new((FontStyle::Inter, 1.0, true)) }};
}}

/// Synchronizes the thread-local active font settings from `DytonState` before a HUD frame.
pub fn sync_active_font(state: &DytonState) {{
    let style = active_font_style(state);
    let scale = active_font_scale(state);
    let shadow = active_font_shadow(state);
    ACTIVE_FONT.with(|c| c.set((style, scale, shadow)));
}}

/// Synchronizes ClickGUI typography: ALWAYS uses our crisp DPI-matched Inter (or Mono
/// if explicitly chosen) with clean shadowless dark-glass rendering (Rise 6 / Nurik style).
pub fn sync_click_gui_font(state: &DytonState) {{
    let style = match state.get_str("custom_font", "style", "inter") {{
        "mono" if state.is_enabled("custom_font") => FontStyle::Mono,
        _ => FontStyle::Inter,
    }};
    let scale = if state.is_enabled("custom_font") {{
        active_font_scale(state)
    }} else {{
        1.0
    }};
    ACTIVE_FONT.with(|c| c.set((style, scale, false)));
}}

/// Extension trait routing `DrawContext` text rendering & measurement through the active custom font.
pub trait StyledDrawExt {{
    fn styled_text(&mut self, text: &str, at: [f32; 2], argb: u32, shadow: bool);
    fn styled_text_scaled(&mut self, text: &str, at: [f32; 2], argb: u32, scale_mul: f32, shadow: bool);
    fn styled_text_width(&self, text: &str) -> f32;
    fn styled_text_width_scaled(&self, text: &str, scale_mul: f32) -> f32;
}}

#[inline]
fn is_native_1x(draw: &dyn DrawContext) -> bool {{
    draw.size()[0] >= 1000.0
}}

impl StyledDrawExt for dyn DrawContext + '_ {{
    fn styled_text(&mut self, text: &str, at: [f32; 2], argb: u32, shadow: bool) {{
        let (style, scale, allow_shadow) = ACTIVE_FONT.with(|c| c.get());
        draw_text(self, text, at, argb, shadow && allow_shadow, style, scale);
    }}

    fn styled_text_scaled(&mut self, text: &str, at: [f32; 2], argb: u32, scale_mul: f32, shadow: bool) {{
        let (style, scale, allow_shadow) = ACTIVE_FONT.with(|c| c.get());
        if style == FontStyle::Inter && scale_mul < 0.96 {{
            let adj_scale = if (scale - 1.0).abs() < 0.01 {{ 1.0 }} else {{ scale }};
            if is_native_1x(self) {{
                draw_text_table(self, text, at, argb, shadow && allow_shadow, INTER_SMALL_1X_META, INTER_SMALL_1X_SPANS, 1.0, 8.0, adj_scale);
            }} else {{
                draw_text_table(self, text, at, argb, shadow && allow_shadow, INTER_SMALL_2X_META, INTER_SMALL_2X_SPANS, 0.5, 10.0, adj_scale);
            }}
        }} else {{
            draw_text(self, text, at, argb, shadow && allow_shadow, style, scale * scale_mul);
        }}
    }}

    fn styled_text_width(&self, text: &str) -> f32 {{
        let (style, scale, _) = ACTIVE_FONT.with(|c| c.get());
        measure_text(self, text, style, scale)
    }}

    fn styled_text_width_scaled(&self, text: &str, scale_mul: f32) -> f32 {{
        let (style, scale, _) = ACTIVE_FONT.with(|c| c.get());
        if style == FontStyle::Inter && scale_mul < 0.96 {{
            let adj_scale = if (scale - 1.0).abs() < 0.01 {{ 1.0 }} else {{ scale }};
            if is_native_1x(self) {{
                measure_text_table(text, INTER_SMALL_1X_META, 1.0, adj_scale)
            }} else {{
                measure_text_table(text, INTER_SMALL_2X_META, 0.5, adj_scale)
            }}
        }} else {{
            measure_text(self, text, style, scale * scale_mul)
        }}
    }}
}}

/// Selectable custom client font style.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FontStyle {{
    /// Sleek modern geometric sans-serif (DPI-matched Adwaita Sans / Inter).
    Inter,
    /// Technical monospace (DPI-matched DejaVu Sans Mono).
    Mono,
    /// Vanilla Minecraft font via `DrawContext::text`.
    Vanilla,
}}

#[derive(Debug, Clone, Copy)]
struct GlyphMeta {{
    cp: u32,
    adv_x10: u16,
    start: u32,
    count: u16,
}}

const PAD_X: f32 = {t1_pad}.0;
const ALPHA_LEVELS: [u32; 16] = [
    0x00, 0x11, 0x22, 0x33, 0x44, 0x55, 0x66, 0x77,
    0x88, 0x99, 0xAA, 0xBB, 0xCC, 0xDD, 0xEE, 0xFF,
];

/// Resolves active `FontStyle` from `DytonState` (`custom_font` module).
pub fn active_font_style(state: &DytonState) -> FontStyle {{
    if !state.is_enabled("custom_font") {{
        return FontStyle::Vanilla;
    }}
    match state.get_str("custom_font", "style", "inter") {{
        "mono" => FontStyle::Mono,
        "vanilla" => FontStyle::Vanilla,
        _ => FontStyle::Inter,
    }}
}}

/// Resolves user font scale multiplier from `custom_font.scale` (clamped `0.75..=1.35`).
pub fn active_font_scale(state: &DytonState) -> f32 {{
    if !state.is_enabled("custom_font") {{
        return 1.0;
    }}
    state.get_float("custom_font", "scale", 1.0).clamp(0.75, 1.35) as f32
}}

/// Resolves whether custom font drop-shadow is enabled.
pub fn active_font_shadow(state: &DytonState) -> bool {{
    if !state.is_enabled("custom_font") {{
        return true;
    }}
    state.get_bool("custom_font", "shadow", true)
}}

#[inline]
fn snap_pitch(v: f32, base_pitch: f32) -> f32 {{
    if base_pitch >= 0.75 {{
        v.round()
    }} else {{
        (v * 2.0).round() * 0.5
    }}
}}

#[inline]
fn lookup_glyph(table: &'static [GlyphMeta], ch: char) -> Option<GlyphMeta> {{
    let cp = match ch {{
        '\\u{{2018}}' | '\\u{{2019}}' => '\\'' as u32,
        '\\u{{201C}}' | '\\u{{201D}}' => '"' as u32,
        _ => ch as u32,
    }};
    if (0x20..=0x7E).contains(&cp) {{
        return Some(table[(cp - 0x20) as usize]);
    }}
    for &g in &table[95..] {{
        if g.cp == cp {{
            return Some(g);
        }}
    }}
    None
}}

#[inline]
fn font_tables(draw: &dyn DrawContext, style: FontStyle) -> (&'static [GlyphMeta], &'static [[u8; 4]], f32, f32) {{
    if is_native_1x(draw) {{
        match style {{
            FontStyle::Inter => (INTER_1X_META, INTER_1X_SPANS, 1.0, 7.0),
            FontStyle::Mono => (MONO_1X_META, MONO_1X_SPANS, 1.0, 7.0),
            FontStyle::Vanilla => (INTER_1X_META, INTER_1X_SPANS, 1.0, 7.0),
        }}
    }} else {{
        match style {{
            FontStyle::Inter => (INTER_2X_META, INTER_2X_SPANS, 0.5, 8.0),
            FontStyle::Mono => (MONO_2X_META, MONO_2X_SPANS, 0.5, 8.0),
            FontStyle::Vanilla => (INTER_2X_META, INTER_2X_SPANS, 0.5, 8.0),
        }}
    }}
}}

fn measure_text_table(text: &str, meta: &'static [GlyphMeta], base_pitch: f32, scale: f32) -> f32 {{
    let px = base_pitch * scale.clamp(0.6, 2.0);
    let mut w = 0.0_f32;
    for ch in text.chars() {{
        if let Some(g) = lookup_glyph(meta, ch) {{
            w += (g.adv_x10 as f32 * 0.1) * px;
        }} else {{
            w += 6.0 * scale.clamp(0.6, 2.0);
        }}
    }}
    w
}}

/// Measures horizontal width in GUI pixels for `text` in the active font style & scale.
pub fn measure_text(draw: &dyn DrawContext, text: &str, style: FontStyle, scale: f32) -> f32 {{
    if style == FontStyle::Vanilla {{
        return draw.text_width(text);
    }}
    let (meta, _, base_pitch, _) = font_tables(draw, style);
    measure_text_table(text, meta, base_pitch, scale)
}}

/// Convenience wrapper reading font style & scale directly from `DytonState`.
pub fn measure_state_text(draw: &dyn DrawContext, text: &str, state: &DytonState) -> f32 {{
    measure_text(draw, text, active_font_style(state), active_font_scale(state))
}}

#[inline]
fn multiply_alpha(argb: u32, level_a: u32) -> u32 {{
    let base_a = (argb >> 24) & 0xFF;
    let out_a = (base_a * level_a + 127) / 255;
    (out_a << 24) | (argb & 0x00FF_FFFF)
}}

#[inline]
fn shadow_color(argb: u32) -> u32 {{
    let a = ((argb >> 24) & 0xFF) * 115 / 255;
    let r = ((argb >> 16) & 0xFF) / 6;
    let g = ((argb >> 8) & 0xFF) / 6;
    let b = (argb & 0xFF) / 6;
    (a << 24) | (r << 16) | (g << 8) | b
}}

#[allow(clippy::too_many_arguments)]
fn draw_text_table(
    draw: &mut dyn DrawContext,
    text: &str,
    at: [f32; 2],
    argb: u32,
    shadow: bool,
    meta: &'static [GlyphMeta],
    spans: &'static [[u8; 4]],
    base_pitch: f32,
    top_off: f32,
    scale: f32,
) {{
    let base_a = (argb >> 24) & 0xFF;
    if base_a == 0 || text.is_empty() || !at[0].is_finite() || !at[1].is_finite() {{
        return;
    }}

    let px = base_pitch * scale.clamp(0.6, 2.0);
    let mut pen_x = snap_pitch(at[0], base_pitch);
    let origin_y = snap_pitch(at[1], base_pitch);
    let shad_col = shadow_color(argb);
    let shad_off = base_pitch * scale.clamp(0.75, 1.5);

    for ch in text.chars() {{
        let Some(g) = lookup_glyph(meta, ch) else {{
            let mut buf = [0u8; 4];
            let s = ch.encode_utf8(&mut buf);
            draw.text(s, [snap_pitch(pen_x, base_pitch), origin_y], argb, shadow);
            pen_x += draw.text_width(s).max(5.0);
            continue;
        }};

        let gx = snap_pitch(pen_x, base_pitch);
        let start = g.start as usize;
        let end = start + g.count as usize;
        let glyph_spans = &spans[start..end];

        if shadow {{
            for &[sx, sy, sw, sq] in glyph_spans {{
                let q = (sq as usize).min(15);
                if q < 6 {{
                    continue;
                }}
                let rx = gx + (sx as f32 - PAD_X) * px + shad_off;
                let ry = origin_y + (sy as f32 - top_off) * px + shad_off;
                let rw = sw as f32 * px;
                let c = multiply_alpha(shad_col, ALPHA_LEVELS[q]);
                draw.fill([rx, ry, rw, px], c);
            }}
        }}

        for &[sx, sy, sw, sq] in glyph_spans {{
            let q = (sq as usize).min(15);
            if q == 0 {{
                continue;
            }}
            let rx = gx + (sx as f32 - PAD_X) * px;
            let ry = origin_y + (sy as f32 - top_off) * px;
            let rw = sw as f32 * px;
            let c = multiply_alpha(argb, ALPHA_LEVELS[q]);
            draw.fill([rx, ry, rw, px], c);
        }}

        pen_x += (g.adv_x10 as f32 * 0.1) * px;
    }}
}}

/// Draws `text` at `(x, y)` using the requested custom font style, scale, and shadow.
/// Falls back cleanly to vanilla `DrawContext::text` when `style == FontStyle::Vanilla`.
pub fn draw_text(
    draw: &mut dyn DrawContext,
    text: &str,
    at: [f32; 2],
    argb: u32,
    shadow: bool,
    style: FontStyle,
    scale: f32,
) {{
    let base_a = (argb >> 24) & 0xFF;
    if base_a == 0 || text.is_empty() || !at[0].is_finite() || !at[1].is_finite() {{
        return;
    }}
    if style == FontStyle::Vanilla {{
        draw.text(text, at, argb, shadow);
        return;
    }}

    let (meta, spans, base_pitch, top_off) = font_tables(draw, style);
    draw_text_table(draw, text, at, argb, shadow, meta, spans, base_pitch, top_off, scale);
}}

/// Convenience wrapper drawing `text` using the user's live `custom_font` settings in `DytonState`.
pub fn draw_state_text(
    draw: &mut dyn DrawContext,
    text: &str,
    at: [f32; 2],
    argb: u32,
    shadow: bool,
    state: &DytonState,
) {{
    let style = active_font_style(state);
    let scale = active_font_scale(state);
    let use_shadow = shadow && active_font_shadow(state);
    draw_text(draw, text, at, argb, use_shadow, style, scale);
}}

{format_meta_table("INTER_1X_META", t1_metas)}

{format_spans_table("INTER_1X_SPANS", t1_spans)}

{format_meta_table("INTER_SMALL_1X_META", s1_metas)}

{format_spans_table("INTER_SMALL_1X_SPANS", s1_spans)}

{format_meta_table("MONO_1X_META", m1_metas)}

{format_spans_table("MONO_1X_SPANS", m1_spans)}

{format_meta_table("INTER_2X_META", t2_metas)}

{format_spans_table("INTER_2X_SPANS", t2_spans)}

{format_meta_table("INTER_SMALL_2X_META", s2_metas)}

{format_spans_table("INTER_SMALL_2X_SPANS", s2_spans)}

{format_meta_table("MONO_2X_META", m2_metas)}

{format_spans_table("MONO_2X_SPANS", m2_spans)}

#[cfg(test)]
mod tests {{
    use super::*;
    use mod_api::GuiClipRefusal;

    struct CountingDraw {{
        width: f32,
        height: f32,
        fills: usize,
        vanilla_texts: usize,
    }}

    impl CountingDraw {{
        fn new(w: f32, h: f32) -> Self {{
            Self {{ width: w, height: h, fills: 0, vanilla_texts: 0 }}
        }}
    }}

    impl DrawContext for CountingDraw {{
        fn fill(&mut self, rect: [f32; 4], _argb: u32) {{
            assert!(rect.iter().all(|v| v.is_finite()));
            self.fills += 1;
        }}
        fn fill_gradient(&mut self, _rect: [f32; 4], _top: u32, _bottom: u32) {{}}
        fn quad(&mut self, _corners: [[f32; 2]; 4], _argb: u32) {{}}
        fn text(&mut self, _text: &str, _at: [f32; 2], _argb: u32, _shadow: bool) {{
            self.vanilla_texts += 1;
        }}
        fn text_width(&self, text: &str) -> f32 {{
            text.chars().count() as f32 * 5.5
        }}
        fn size(&self) -> [f32; 2] {{
            [self.width, self.height]
        }}
        fn push_clip(&mut self, _rect: [f32; 4]) -> Result<(), GuiClipRefusal> {{
            Ok(())
        }}
        fn pop_clip(&mut self) -> Result<(), GuiClipRefusal> {{
            Ok(())
        }}
    }}

    #[test]
    fn test_custom_font_renders_ascii_and_turkish_cleanly() {{
        let sample = "DYTON PRO+ Kılıç Aurası • Özel Gökyüzü — Nişangâh";
        for (w, h) in [(1920.0_f32, 1080.0_f32), (854.0_f32, 480.0_f32)] {{
            let mut draw = CountingDraw::new(w, h);
            draw_text(&mut draw, sample, [12.3, 18.7], 0xFFFF_FFFF, true, FontStyle::Inter, 1.0);
            assert!(draw.fills > 200, "Inter spans must render cleanly at {{w}}x{{h}}");
            assert_eq!(draw.vanilla_texts, 0, "ASCII + Turkish + symbols must not fall back");

            let w_inter = measure_text(&draw, sample, FontStyle::Inter, 1.0);
            let w_mono = measure_text(&draw, sample, FontStyle::Mono, 1.0);
            assert!(w_inter > 120.0 && w_mono > 120.0);

            draw_text(&mut draw, "Vanilla", [0.0, 0.0], 0xFFFF_FFFF, false, FontStyle::Vanilla, 1.0);
            assert_eq!(draw.vanilla_texts, 1);
        }}
    }}
}}
'''
    OUT_RS.write_text(rust_src, encoding="utf-8")
    print(f"Wrote {OUT_RS} ({len(rust_src)} bytes)")


if __name__ == "__main__":
    main()
