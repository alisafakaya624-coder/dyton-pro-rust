#!/usr/bin/env python3
"""Generates exact 1:1 physical-pixel FreeType-hinted Adwaita Sans (Inter) + Mono
typography tables for DYTON PRO+ (`src/font.rs`) with 16-level smooth anti-aliasing.

Because DYTON's ClickGUI and HUD now render through `PhysicalDrawContext` at exact
1:1 physical Vulkan framebuffer pixels (100% independent of Minecraft's guiScale),
every glyph renders at **EXACT `1.0` physical pixel per texel** with integer origin
snapping — ZERO fractional scaling distortion (`0.72` aliasing eliminated forever!).

Baked faces (all 1:1 physical pixels):
- `INTER_HEADER`: 15px Adwaita Sans SemiBold (column headers, card titles)
- `INTER_BODY`:   13px Adwaita Sans Medium   (module names, search, primary HUD)
- `INTER_SMALL`:  11px Adwaita Sans Regular  (settings, values, badges, sub-labels)
- `MONO_BODY`:    12px DejaVu Sans Mono      (optional monospace mode)
"""

from pathlib import Path
from PIL import Image, ImageDraw, ImageFont

ROOT = Path("/home/alisafakaya/dyton-pro-rust")
OUT_RS = ROOT / "src" / "font.rs"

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
    canvas_h = 28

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


def main():
    # Exact 1:1 physical pixel faces (baseline carefully calibrated for vertical centering!)
    hdr_metas, hdr_spans, pad_x, _ = bake_face(ADWAITA_TTF, 15, "SemiBold", 17)
    body_metas, body_spans, _, _ = bake_face(ADWAITA_TTF, 13, "Medium", 15)
    small_metas, small_spans, _, _ = bake_face(ADWAITA_TTF, 11, "Regular", 14)
    mono_metas, mono_spans, _, _ = bake_face(MONO_TTF, 12, None, 15)

    print(
        f"Baked {len(CODEPOINTS)} 1:1 physical glyphs | "
        f"hdr={len(hdr_spans)}, body={len(body_spans)}, small={len(small_spans)}, mono={len(mono_spans)}"
    )

    rust_src = f'''//! Exact 1:1 physical-pixel FreeType-hinted typography engine for DYTON PRO+.
//!
//! Renders natively hinted Adwaita Sans (Inter) & DejaVu Mono glyphs at **EXACT `1.0`
//! physical pixel per texel** (integer origin snapping, 16-level smooth FreeType AA)
//! through `PhysicalDrawContext`, eliminating fractional-pitch distortion across ALL
//! Minecraft GUI scales (`1`, `2`, `3`, `4`, `Auto`).

#![allow(dead_code)]
use crate::state::DytonState;
use mod_api::DrawContext;
use std::cell::Cell;

thread_local! {{
    static ACTIVE_FONT: Cell<(FontStyle, f32, bool)> = const {{ Cell::new((FontStyle::Inter, 1.0, false)) }};
}}

/// Synchronizes the thread-local active font settings from `DytonState` before a HUD frame.
pub fn sync_active_font(state: &DytonState) {{
    let style = active_font_style(state);
    let scale = active_font_scale(state);
    let shadow = active_font_shadow(state);
    ACTIVE_FONT.with(|c| c.set((style, scale, shadow)));
}}

/// Synchronizes ClickGUI typography: ALWAYS uses crisp 1:1 physical Inter (or Mono if selected)
/// with clean shadowless frosted-glass legibility.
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
fn select_face(style: FontStyle, eff_scale: f32) -> (&'static [GlyphMeta], &'static [[u8; 4]], f32) {{
    match style {{
        FontStyle::Mono => (MONO_BODY_META, MONO_BODY_SPANS, 6.0),
        FontStyle::Inter | FontStyle::Vanilla => {{
            if eff_scale >= 1.08 {{
                (INTER_HEADER_META, INTER_HEADER_SPANS, 6.0)
            }} else if eff_scale < 0.86 {{
                (INTER_SMALL_META, INTER_SMALL_SPANS, 6.0)
            }} else {{
                (INTER_BODY_META, INTER_BODY_SPANS, 5.0)
            }}
        }}
    }}
}}

impl StyledDrawExt for dyn DrawContext + '_ {{
    fn styled_text(&mut self, text: &str, at: [f32; 2], argb: u32, shadow: bool) {{
        let (style, scale, allow_shadow) = ACTIVE_FONT.with(|c| c.get());
        draw_text(self, text, at, argb, shadow && allow_shadow, style, scale);
    }}

    fn styled_text_scaled(&mut self, text: &str, at: [f32; 2], argb: u32, scale_mul: f32, shadow: bool) {{
        let (style, scale, allow_shadow) = ACTIVE_FONT.with(|c| c.get());
        draw_text(self, text, at, argb, shadow && allow_shadow, style, scale * scale_mul);
    }}

    fn styled_text_width(&self, text: &str) -> f32 {{
        let (style, scale, _) = ACTIVE_FONT.with(|c| c.get());
        measure_text(self, text, style, scale)
    }}

    fn styled_text_width_scaled(&self, text: &str, scale_mul: f32) -> f32 {{
        let (style, scale, _) = ACTIVE_FONT.with(|c| c.get());
        measure_text(self, text, style, scale * scale_mul)
    }}
}}

/// Selectable custom client font style.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FontStyle {{
    /// Crisp 1:1 physical geometric sans-serif (Adwaita Sans / Inter).
    Inter,
    /// Technical 1:1 physical monospace (DejaVu Sans Mono).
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

const PAD_X: f32 = {pad_x}.0;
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
        return false;
    }}
    state.get_bool("custom_font", "shadow", false)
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

fn measure_text_table(text: &str, meta: &'static [GlyphMeta]) -> f32 {{
    let mut w = 0.0_f32;
    for ch in text.chars() {{
        if let Some(g) = lookup_glyph(meta, ch) {{
            w += g.adv_x10 as f32 * 0.1;
        }} else {{
            w += 7.0;
        }}
    }}
    w
}}

/// Measures horizontal width in physical UI pixels for `text`.
pub fn measure_text(draw: &dyn DrawContext, text: &str, style: FontStyle, scale: f32) -> f32 {{
    if style == FontStyle::Vanilla {{
        return draw.text_width(text);
    }}
    let (meta, _, _) = select_face(style, scale);
    measure_text_table(text, meta)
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
    let a = ((argb >> 24) & 0xFF) * 105 / 255;
    let r = ((argb >> 16) & 0xFF) / 6;
    let g = ((argb >> 8) & 0xFF) / 6;
    let b = (argb & 0xFF) / 6;
    (a << 24) | (r << 16) | (g << 8) | b
}}

/// Draws `text` at exact 1:1 physical pixel coordinates with integer glyph snapping.
#[allow(clippy::too_many_arguments)]
fn draw_text_table_1to1(
    draw: &mut dyn DrawContext,
    text: &str,
    at: [f32; 2],
    argb: u32,
    shadow: bool,
    meta: &'static [GlyphMeta],
    spans: &'static [[u8; 4]],
    top_off: f32,
) {{
    let base_a = (argb >> 24) & 0xFF;
    if base_a == 0 || text.is_empty() || !at[0].is_finite() || !at[1].is_finite() {{
        return;
    }}

    let mut pen_x = at[0].round();
    let origin_y = at[1].round();
    let shad_col = shadow_color(argb);

    for ch in text.chars() {{
        let Some(g) = lookup_glyph(meta, ch) else {{
            let mut buf = [0u8; 4];
            let s = ch.encode_utf8(&mut buf);
            draw.text(s, [pen_x, origin_y], argb, shadow);
            pen_x += 7.0;
            continue;
        }};

        let gx = pen_x.round();
        let s_start = g.start as usize;
        let s_end = (s_start + g.count as usize).min(spans.len());

        if shadow {{
            for &[sx, sy, sw, sq] in &spans[s_start..s_end] {{
                let q = (sq as usize).min(15);
                if q <= 2 {{
                    continue;
                }}
                let rx = gx + (sx as f32 - PAD_X) + 1.0;
                let ry = origin_y + (sy as f32 - top_off) + 1.0;
                let c = multiply_alpha(shad_col, ALPHA_LEVELS[q]);
                draw.fill([rx, ry, sw as f32, 1.0], c);
            }}
        }}

        for &[sx, sy, sw, sq] in &spans[s_start..s_end] {{
            let q = (sq as usize).min(15);
            if q == 0 {{
                continue;
            }}
            let rx = gx + (sx as f32 - PAD_X);
            let ry = origin_y + (sy as f32 - top_off);
            let c = multiply_alpha(argb, ALPHA_LEVELS[q]);
            draw.fill([rx, ry, sw as f32, 1.0], c);
        }}

        pen_x += g.adv_x10 as f32 * 0.1;
    }}
}}

/// Draws `text` at `(x, y)` using the requested custom font style, snapped to exact 1:1 physical pixels.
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

    let (meta, spans, top_off) = select_face(style, scale);
    draw_text_table_1to1(draw, text, at, argb, shadow, meta, spans, top_off);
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

{format_meta_table("INTER_HEADER_META", hdr_metas)}

{format_spans_table("INTER_HEADER_SPANS", hdr_spans)}

{format_meta_table("INTER_BODY_META", body_metas)}

{format_spans_table("INTER_BODY_SPANS", body_spans)}

{format_meta_table("INTER_SMALL_META", small_metas)}

{format_spans_table("INTER_SMALL_SPANS", small_spans)}

{format_meta_table("MONO_BODY_META", mono_metas)}

{format_spans_table("MONO_BODY_SPANS", mono_spans)}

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
            assert_eq!(rect[3], 1.0, "1:1 physical glyph spans must always be exact 1.0px tall");
            self.fills += 1;
        }}
        fn fill_gradient(&mut self, _rect: [f32; 4], _top: u32, _bottom: u32) {{}}
        fn quad(&mut self, _corners: [[f32; 2]; 4], _argb: u32) {{}}
        fn text(&mut self, _text: &str, _at: [f32; 2], _argb: u32, _shadow: bool) {{
            self.vanilla_texts += 1;
        }}
        fn text_width(&self, text: &str) -> f32 {{
            text.chars().count() as f32 * 6.0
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
        let sample = "DYTON PRO+ KillAura • CustomSky — Türkçe";
        for (w, h) in [(1366.0_f32, 768.0_f32), (1920.0_f32, 1080.0_f32)] {{
            let mut draw = CountingDraw::new(w, h);
            draw_text(&mut draw, sample, [12.3, 18.7], 0xFFFF_FFFF, false, FontStyle::Inter, 1.0);
            assert!(draw.fills > 180, "1:1 Inter spans must render cleanly at {{w}}x{{h}}");
            assert_eq!(draw.vanilla_texts, 0, "ASCII + Turkish + symbols must not fall back");

            let w_inter = measure_text(&draw, sample, FontStyle::Inter, 1.0);
            let w_mono = measure_text(&draw, sample, FontStyle::Mono, 1.0);
            assert!(w_inter > 140.0 && w_mono > 140.0);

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
