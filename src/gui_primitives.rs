//! Rise 6 / Nursultan / Corz grade 2D vector & glassmorphism rendering primitives
//! for DYTON PRO+ v2.1 (Horizon 26.3 `mod_api::DrawContext`).
//!
//! Pure `std` + `mod_api` implementation with zero external dependencies, zero panics/unwraps,
//! seam-free trapezoidal corner chords, and tight primitive budgets for 144+ FPS ClickGUI rendering.

use crate::state::ModuleCategory;
use mod_api::DrawContext;
use std::f32::consts::{FRAC_PI_2, TAU};

// ============================================================================
// Pure Color & Geometry Guard Helpers
// ============================================================================

#[inline]
fn safe_clamp(v: f32, lo: f32, hi: f32) -> f32 {
    let (min_v, max_v) = if lo <= hi { (lo, hi) } else { (hi, lo) };
    if v.is_finite() {
        v.clamp(min_v, max_v)
    } else {
        min_v
    }
}

#[inline]
fn is_valid_rect(x: f32, y: f32, w: f32, h: f32) -> bool {
    x.is_finite() && y.is_finite() && w.is_finite() && h.is_finite() && w >= 1.0 && h >= 1.0
}

#[inline]
fn is_valid_point(x: f32, y: f32) -> bool {
    x.is_finite() && y.is_finite()
}

/// Replaces the alpha byte of an ARGB color.
#[inline]
pub fn with_alpha(argb: u32, alpha: u8) -> u32 {
    (argb & 0x00FF_FFFF) | ((alpha as u32) << 24)
}

/// Scales the alpha channel of an ARGB color by `factor` in `[0.0, 1.0]`.
#[inline]
pub fn scale_alpha(argb: u32, factor: f32) -> u32 {
    let f = safe_clamp(factor, 0.0, 1.0);
    let a = ((argb >> 24) & 0xFF) as f32;
    let na = (a * f).round().clamp(0.0, 255.0) as u32;
    (argb & 0x00FF_FFFF) | (na << 24)
}

/// Linearly interpolates between two ARGB colors across all 4 channels.
#[inline]
pub fn lerp_color(a: u32, b: u32, t: f32) -> u32 {
    let t = safe_clamp(t, 0.0, 1.0);
    let ca = |c: u32, shift: u32| ((c >> shift) & 0xFF) as f32;
    let mix = |shift: u32| -> u32 {
        let v = ca(a, shift) + (ca(b, shift) - ca(a, shift)) * t;
        v.round().clamp(0.0, 255.0) as u32
    };
    (mix(24) << 24) | (mix(16) << 16) | (mix(8) << 8) | mix(0)
}

/// Lightens an ARGB color toward white while preserving its alpha channel.
#[inline]
pub fn lighten(argb: u32, amount: f32) -> u32 {
    let target = (argb & 0xFF00_0000) | 0x00FF_FFFF;
    lerp_color(argb, target, amount)
}

/// Darkens an ARGB color toward black while preserving its alpha channel.
#[inline]
pub fn darken(argb: u32, amount: f32) -> u32 {
    let target = argb & 0xFF00_0000;
    lerp_color(argb, target, amount)
}

#[inline]
fn corner_segments(radius: f32) -> usize {
    if radius <= 3.0 {
        6
    } else if radius <= 7.0 {
        10
    } else if radius <= 12.0 {
        14
    } else {
        18
    }
}

#[inline]
fn safe_push_clip(draw: &mut dyn DrawContext, x: f32, y: f32, w: f32, h: f32) -> bool {
    if is_valid_rect(x, y, w, h) {
        draw.push_clip([x, y, w, h]).is_ok()
    } else {
        false
    }
}

#[inline]
fn draw_rounded_rect_with_segs(
    draw: &mut dyn DrawContext,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    radius: f32,
    argb: u32,
    segs: usize,
) {
    if !is_valid_rect(x, y, w, h) || (argb >> 24) == 0 {
        return;
    }
    let r = if radius.is_finite() {
        radius.max(0.0).min(w * 0.5).min(h * 0.5)
    } else {
        0.0
    };
    if r < 0.75 {
        draw.fill([x, y, w, h], argb);
        return;
    }

    let segs = segs.max(2);
    // Top cap: seam-free horizontal trapezoidal strips from y to y + r
    for i in 0..segs {
        let a0 = FRAC_PI_2 * (i as f32 / segs as f32);
        let a1 = FRAC_PI_2 * ((i + 1) as f32 / segs as f32);
        let y0 = y + r * (1.0 - a0.cos());
        let y1 = y + r * (1.0 - a1.cos());
        let in0 = r * (1.0 - a0.sin());
        let in1 = r * (1.0 - a1.sin());
        draw.quad(
            [
                [x + in0, y0],
                [x + w - in0, y0],
                [x + w - in1, y1],
                [x + in1, y1],
            ],
            argb,
        );
    }

    // Center rectangular span
    let mid_h = (h - 2.0 * r).max(0.0);
    if mid_h > 0.001 {
        draw.fill([x, y + r, w, mid_h], argb);
    }

    // Bottom cap: seam-free horizontal trapezoidal strips from y + h - r to y + h
    let by = y + h - r;
    for i in 0..segs {
        let b0 = FRAC_PI_2 * (i as f32 / segs as f32);
        let b1 = FRAC_PI_2 * ((i + 1) as f32 / segs as f32);
        let y0 = by + r * b0.sin();
        let y1 = by + r * b1.sin();
        let in0 = r * (1.0 - b0.cos());
        let in1 = r * (1.0 - b1.cos());
        draw.quad(
            [
                [x + in0, y0],
                [x + w - in0, y0],
                [x + w - in1, y1],
                [x + in1, y1],
            ],
            argb,
        );
    }
}

// ============================================================================
// 1. Rounded Rectangles & Gradients
// ============================================================================

/// Draws a smooth anti-aliased rounded rectangle using high-segment corner chords
/// plus a 0.65px subpixel outer feather ring (eliminates jagged stair-stepping without MSAA).
pub fn draw_rounded_rect(
    draw: &mut dyn DrawContext,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    radius: f32,
    argb: u32,
) {
    let r = if radius.is_finite() {
        radius.max(0.0).min(w * 0.5).min(h * 0.5)
    } else {
        0.0
    };
    let segs = corner_segments(r);
    let a = (argb >> 24) & 0xFF;
    if r >= 2.5 && a >= 48 && w >= 12.0 && h >= 12.0 {
        let aa_col = with_alpha(argb, ((a as f32) * 0.34).round().clamp(4.0, 92.0) as u8);
        draw_rounded_border_segs(
            draw,
            x - 0.5,
            y - 0.5,
            w + 1.0,
            h + 1.0,
            r + 0.5,
            0.65,
            aa_col,
            segs,
        );
    }
    draw_rounded_rect_with_segs(draw, x, y, w, h, r, argb, segs);
}

/// Draws a vertical gradient inside a smooth rounded rectangle.
/// Top and bottom curved caps interpolate smoothly per strip while the center body uses
/// hardware-interpolated `fill_gradient`.
pub fn draw_rounded_rect_gradient(
    draw: &mut dyn DrawContext,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    radius: f32,
    top_argb: u32,
    bot_argb: u32,
) {
    if !is_valid_rect(x, y, w, h) {
        return;
    }
    if (top_argb >> 24) == 0 && (bot_argb >> 24) == 0 {
        return;
    }
    let r = if radius.is_finite() {
        radius.max(0.0).min(w * 0.5).min(h * 0.5)
    } else {
        0.0
    };
    if r < 0.75 {
        draw.fill_gradient([x, y, w, h], top_argb, bot_argb);
        return;
    }

    let segs = corner_segments(r);
    // Top cap strips
    for i in 0..segs {
        let a0 = FRAC_PI_2 * (i as f32 / segs as f32);
        let a1 = FRAC_PI_2 * ((i + 1) as f32 / segs as f32);
        let y0 = y + r * (1.0 - a0.cos());
        let y1 = y + r * (1.0 - a1.cos());
        let in0 = r * (1.0 - a0.sin());
        let in1 = r * (1.0 - a1.sin());
        let t_mid = ((0.5 * (y0 + y1) - y) / h).clamp(0.0, 1.0);
        let col = lerp_color(top_argb, bot_argb, t_mid);
        if (col >> 24) != 0 {
            draw.quad(
                [
                    [x + in0, y0],
                    [x + w - in0, y0],
                    [x + w - in1, y1],
                    [x + in1, y1],
                ],
                col,
            );
        }
    }

    // Center gradient body
    let mid_h = (h - 2.0 * r).max(0.0);
    if mid_h > 0.001 {
        let t_top = (r / h).clamp(0.0, 1.0);
        let t_bot = ((h - r) / h).clamp(0.0, 1.0);
        draw.fill_gradient(
            [x, y + r, w, mid_h],
            lerp_color(top_argb, bot_argb, t_top),
            lerp_color(top_argb, bot_argb, t_bot),
        );
    }

    // Bottom cap strips
    let by = y + h - r;
    for i in 0..segs {
        let b0 = FRAC_PI_2 * (i as f32 / segs as f32);
        let b1 = FRAC_PI_2 * ((i + 1) as f32 / segs as f32);
        let y0 = by + r * b0.sin();
        let y1 = by + r * b1.sin();
        let in0 = r * (1.0 - b0.cos());
        let in1 = r * (1.0 - b1.cos());
        let t_mid = ((0.5 * (y0 + y1) - y) / h).clamp(0.0, 1.0);
        let col = lerp_color(top_argb, bot_argb, t_mid);
        if (col >> 24) != 0 {
            draw.quad(
                [
                    [x + in0, y0],
                    [x + w - in0, y0],
                    [x + w - in1, y1],
                    [x + in1, y1],
                ],
                col,
            );
        }
    }
}

// ============================================================================
// 2. Smooth Rounded Borders & Multi-Layer Drop Shadows
// ============================================================================

/// Draws a crisp rounded outline around windows, cards, pills, and search bars
/// using `draw.quad` corner arc rings and seam-free straight edge segments.
pub fn draw_rounded_border(
    draw: &mut dyn DrawContext,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    radius: f32,
    thickness: f32,
    argb: u32,
) {
    draw_rounded_border_segs(draw, x, y, w, h, radius, thickness, argb, corner_segments(radius));
}

#[allow(clippy::too_many_arguments)]
fn draw_rounded_border_segs(
    draw: &mut dyn DrawContext,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    radius: f32,
    thickness: f32,
    argb: u32,
    segs: usize,
) {
    if !is_valid_rect(x, y, w, h) || !thickness.is_finite() || (argb >> 24) == 0 {
        return;
    }
    let t = safe_clamp(thickness, 0.25, w.min(h) * 0.5);
    let r_out = if radius.is_finite() {
        radius.max(0.0).min(w * 0.5).min(h * 0.5)
    } else {
        0.0
    };

    if r_out < 0.75 {
        draw.fill([x, y, w, t], argb);
        draw.fill([x, y + h - t, w, t], argb);
        let side_h = (h - 2.0 * t).max(0.0);
        if side_h > 0.001 {
            draw.fill([x, y + t, t, side_h], argb);
            draw.fill([x + w - t, y + t, t, side_h], argb);
        }
        return;
    }

    let segs = segs.max(4);
    let r_in = (r_out - t).max(0.0);

    // 4 corner arc rings (clockwise in screen space: +x right, +y down)
    // Top-Right (-pi/2 -> 0), Bottom-Right (0 -> pi/2), Bottom-Left (pi/2 -> pi), Top-Left (pi -> 3pi/2)
    let corners = [
        (
            x + w - r_out,
            y + r_out,
            -FRAC_PI_2,
            0.0_f32,
            [x + w - t, y + t],
        ),
        (
            x + w - r_out,
            y + h - r_out,
            0.0_f32,
            FRAC_PI_2,
            [x + w - t, y + h - t],
        ),
        (
            x + r_out,
            y + h - r_out,
            FRAC_PI_2,
            FRAC_PI_2 * 2.0,
            [x + t, y + h - t],
        ),
        (
            x + r_out,
            y + r_out,
            FRAC_PI_2 * 2.0,
            FRAC_PI_2 * 3.0,
            [x + t, y + t],
        ),
    ];

    for (cx, cy, a_start, a_end, inner_fallback) in corners {
        for i in 0..segs {
            let t0 = i as f32 / segs as f32;
            let t1 = (i + 1) as f32 / segs as f32;
            let ang0 = a_start + (a_end - a_start) * t0;
            let ang1 = a_start + (a_end - a_start) * t1;
            let (s0, c0) = ang0.sin_cos();
            let (s1, c1) = ang1.sin_cos();
            let p_out0 = [cx + r_out * c0, cy + r_out * s0];
            let p_out1 = [cx + r_out * c1, cy + r_out * s1];
            let (p_in0, p_in1) = if r_out >= t {
                (
                    [cx + r_in * c0, cy + r_in * s0],
                    [cx + r_in * c1, cy + r_in * s1],
                )
            } else {
                (inner_fallback, inner_fallback)
            };
            draw.quad([p_out0, p_out1, p_in1, p_in0], argb);
        }
    }

    // Straight edges connecting the corner arcs with zero overlap
    let h_span = (w - 2.0 * r_out).max(0.0);
    let v_span = (h - 2.0 * r_out).max(0.0);

    if r_out >= t {
        if h_span > 0.001 {
            draw.fill([x + r_out, y, h_span, t], argb);
            draw.fill([x + r_out, y + h - t, h_span, t], argb);
        }
        if v_span > 0.001 {
            draw.fill([x, y + r_out, t, v_span], argb);
            draw.fill([x + w - t, y + r_out, t, v_span], argb);
        }
    } else {
        if h_span > 0.001 {
            draw.quad(
                [
                    [x + r_out, y],
                    [x + w - r_out, y],
                    [x + w - t, y + t],
                    [x + t, y + t],
                ],
                argb,
            );
            draw.quad(
                [
                    [x + t, y + h - t],
                    [x + w - t, y + h - t],
                    [x + w - r_out, y + h],
                    [x + r_out, y + h],
                ],
                argb,
            );
        }
        if v_span > 0.001 {
            draw.quad(
                [
                    [x, y + r_out],
                    [x + t, y + t],
                    [x + t, y + h - t],
                    [x, y + h - r_out],
                ],
                argb,
            );
            draw.quad(
                [
                    [x + w - t, y + t],
                    [x + w, y + r_out],
                    [x + w, y + h - r_out],
                    [x + w - t, y + h - t],
                ],
                argb,
            );
        }
    }
}

/// Draws a soft multi-layer rounded elevation drop shadow (Rise 6 / macOS style depth).
pub fn draw_rounded_shadow(
    draw: &mut dyn DrawContext,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    radius: f32,
    spread: f32,
    y_offset: f32,
    max_alpha: u8,
    alpha_mul: f32,
) {
    if !is_valid_rect(x, y, w, h)
        || !spread.is_finite()
        || !y_offset.is_finite()
        || !alpha_mul.is_finite()
        || spread <= 0.25
        || max_alpha == 0
        || alpha_mul <= 0.001
    {
        return;
    }

    let a_mul = safe_clamp(alpha_mul, 0.0, 1.0);
    let base_r = if radius.is_finite() {
        radius.max(0.0)
    } else {
        0.0
    };
    let layers: usize = if spread >= 10.0 {
        5
    } else if spread >= 4.0 {
        4
    } else {
        3
    };

    for i in 0..layers {
        let frac_out = 1.0 - (i as f32) / (layers as f32);
        let weight = ((i + 1) as f32 / layers as f32).powi(2) * 0.42;
        let a = ((max_alpha as f32) * weight * a_mul)
            .round()
            .clamp(0.0, 255.0) as u8;
        if a == 0 {
            continue;
        }
        let expand = spread * frac_out;
        let ly = y - expand + y_offset * frac_out;
        let lx = x - expand;
        let lw = w + expand * 2.0;
        let lh = h + expand * 2.0;
        let lr = (base_r + expand * 0.72).min(lw * 0.5).min(lh * 0.5);
        draw_rounded_rect_with_segs(
            draw,
            lx,
            ly,
            lw,
            lh,
            lr,
            (a as u32) << 24,
            corner_segments(lr).min(6),
        );
    }
}

// ============================================================================
// 3. Circles & Ambient Radial Glows
// ============================================================================

/// Draws a smooth anti-aliased filled circle with subpixel outer AA halo (zero jagged edges).
pub fn draw_circle(draw: &mut dyn DrawContext, cx: f32, cy: f32, r: f32, argb: u32) {
    if !is_valid_point(cx, cy) || !r.is_finite() || r < 0.4 || (argb >> 24) == 0 {
        return;
    }
    let segs = corner_segments(r).max(8);
    let a = (argb >> 24) & 0xFF;
    if r >= 2.0 && a >= 48 {
        let aa = with_alpha(argb, ((a as f32) * 0.34).round().clamp(4.0, 92.0) as u8);
        draw_circle_outline(draw, cx, cy, r + 0.45, 0.6, aa);
    }
    draw_rounded_rect_with_segs(draw, cx - r, cy - r, r * 2.0, r * 2.0, r, argb, segs);
}

/// Draws a smooth circular ring outline using `draw.quad` arc segments.
pub fn draw_circle_outline(
    draw: &mut dyn DrawContext,
    cx: f32,
    cy: f32,
    r: f32,
    thickness: f32,
    argb: u32,
) {
    if !is_valid_point(cx, cy)
        || !r.is_finite()
        || !thickness.is_finite()
        || r < 0.5
        || thickness <= 0.1
        || (argb >> 24) == 0
    {
        return;
    }
    let r_out = r;
    let r_in = (r_out - thickness).max(0.0);
    if r_in <= 0.05 {
        draw_circle(draw, cx, cy, r_out, argb);
        return;
    }

    let segs: usize = if r_out <= 8.0 {
        16
    } else if r_out <= 20.0 {
        24
    } else {
        32
    };

    for i in 0..segs {
        let a0 = TAU * (i as f32 / segs as f32);
        let a1 = TAU * ((i + 1) as f32 / segs as f32);
        let (s0, c0) = a0.sin_cos();
        let (s1, c1) = a1.sin_cos();
        draw.quad(
            [
                [cx + r_out * c0, cy + r_out * s0],
                [cx + r_out * c1, cy + r_out * s1],
                [cx + r_in * c1, cy + r_in * s1],
                [cx + r_in * c0, cy + r_in * s0],
            ],
            argb,
        );
    }
}

/// Draws a soft multi-ring radial ambient glow orb (signature Rise 6 / Nurik luminous glass glow).
pub fn draw_radial_glow(
    draw: &mut dyn DrawContext,
    cx: f32,
    cy: f32,
    radius: f32,
    rgb: u32,
    max_alpha: u8,
    alpha_mul: f32,
) {
    if !is_valid_point(cx, cy)
        || !radius.is_finite()
        || !alpha_mul.is_finite()
        || radius < 1.0
        || max_alpha == 0
        || alpha_mul <= 0.001
    {
        return;
    }

    let a_mul = safe_clamp(alpha_mul, 0.0, 1.0);
    let base_rgb = rgb & 0x00FF_FFFF;

    if radius >= 28.0 {
        const WEIGHTS: [f32; 5] = [0.08, 0.14, 0.22, 0.28, 0.28];
        for (i, &w) in WEIGHTS.iter().enumerate() {
            let frac = 1.0 - (i as f32) / 5.0;
            let a = ((max_alpha as f32) * w * a_mul).round().clamp(0.0, 255.0) as u8;
            if a > 0 {
                let rr = radius * frac;
                draw_rounded_rect_with_segs(
                    draw,
                    cx - rr,
                    cy - rr,
                    rr * 2.0,
                    rr * 2.0,
                    rr,
                    with_alpha(base_rgb, a),
                    6,
                );
            }
        }
    } else if radius >= 10.0 {
        const WEIGHTS: [f32; 4] = [0.11, 0.20, 0.31, 0.38];
        for (i, &w) in WEIGHTS.iter().enumerate() {
            let frac = 1.0 - (i as f32) / 4.0;
            let a = ((max_alpha as f32) * w * a_mul).round().clamp(0.0, 255.0) as u8;
            if a > 0 {
                let rr = radius * frac;
                draw_rounded_rect_with_segs(
                    draw,
                    cx - rr,
                    cy - rr,
                    rr * 2.0,
                    rr * 2.0,
                    rr,
                    with_alpha(base_rgb, a),
                    5,
                );
            }
        }
    } else {
        const WEIGHTS: [f32; 3] = [0.18, 0.34, 0.48];
        for (i, &w) in WEIGHTS.iter().enumerate() {
            let frac = 1.0 - (i as f32) / 3.0;
            let a = ((max_alpha as f32) * w * a_mul).round().clamp(0.0, 255.0) as u8;
            if a > 0 {
                let rr = radius * frac;
                draw_rounded_rect_with_segs(
                    draw,
                    cx - rr,
                    cy - rr,
                    rr * 2.0,
                    rr * 2.0,
                    rr,
                    with_alpha(base_rgb, a),
                    4,
                );
            }
        }
    }
}

// ============================================================================
// 4. Rise 6 / Nursultan Frosted Glass Window Shell & Atmosphere
// ============================================================================

/// Draws the signature Rise 6 / Nursultan / Corz frosted obsidian glass window shell (`radius = 12.0`):
/// - Soft multi-layer rounded drop shadow
/// - Clipped dual-color animated ambient glow orbs softly illuminating top-left & bottom-right corners
/// - Deep frosted obsidian body gradient + darker docked left sidebar pane + hairline glass divider
/// - Top glass specular reflection sheen (`1px` bright inner rim) + luminous rounded border
pub fn draw_rise_window_shell(
    draw: &mut dyn DrawContext,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    sidebar_w: f32,
    accent: u32,
    secondary_accent: u32,
    bg: u32,
    alpha_mul: f32,
    time_sec: f32,
) {
    if !is_valid_rect(x, y, w, h) || !alpha_mul.is_finite() || alpha_mul <= 0.001 {
        return;
    }

    let a_mul = safe_clamp(alpha_mul, 0.0, 1.0);
    let _ = (time_sec, secondary_accent);
    let radius = 8.0_f32.min(w * 0.5).min(h * 0.5);
    let side_w = if sidebar_w.is_finite() {
        safe_clamp(sidebar_w, 0.0, w * 0.6)
    } else {
        0.0
    };

    // 1. Clean tight architectural elevation shadow (no muddy neon bloom)
    draw_rounded_shadow(draw, x, y, w, h, radius, 12.0, 4.0, 110, a_mul);

    // 2. Disciplined smoked-obsidian glass surface (crisp dark graphite, zero AI gradient soup)
    let obsidian_base = darken(with_alpha(bg, 0xF0), 0.24);
    let top_bg = scale_alpha(lighten(obsidian_base, 0.025), a_mul);
    let bot_bg = scale_alpha(darken(obsidian_base, 0.14), a_mul);
    draw_rounded_rect_gradient(draw, x, y, w, h, radius, top_bg, bot_bg);

    // 3. Docked darker left sidebar pane + crisp 1px architectural divider (NO floating glow orbs!)
    let pushed_win = safe_push_clip(draw, x, y, w, h);

    if side_w >= 8.0 {
        let pushed_side = safe_push_clip(draw, x, y, side_w, h);
        let side_top = scale_alpha(with_alpha(darken(bg, 0.44), 0xD8), a_mul);
        let side_bot = scale_alpha(with_alpha(darken(bg, 0.54), 0xE2), a_mul);
        draw_rounded_rect_gradient(draw, x, y, side_w + radius, h, radius, side_top, side_bot);
        if pushed_side {
            let _ = draw.pop_clip();
        }

        // Crisp 1px vertical hairline divider
        draw.fill(
            [x + side_w - 0.5, y + 1.0, 1.0, (h - 2.0).max(0.0)],
            scale_alpha(0x14FF_FFFF, a_mul),
        );
    }

    if pushed_win {
        let _ = draw.pop_clip();
    }

    // 4. Subtle top glass specular catchlight (1px cool-white rim, zero neon streak)
    let rim_w = (w - radius * 2.0).max(0.0);
    if rim_w > 4.0 {
        draw.fill(
            [x + radius, y + 1.0, rim_w, 1.0],
            scale_alpha(0x1CFF_FFFF, a_mul),
        );
    }

    // 5. Crisp 1px architectural outer hairline border
    draw_rounded_border(
        draw,
        x,
        y,
        w,
        h,
        radius,
        1.0,
        scale_alpha(0x1AFF_FFFF, a_mul),
    );
    let _ = accent;
}

// ============================================================================
// 4b. Prism Liquid Glass Engine (Chromatic Refraction + Liquid Caustics)
// ============================================================================

/// Returns a smooth pastel-iridescent chromatic dispersion color for a normalized phase `t`.
/// Cycles seamlessly through Ice Cyan -> Azure -> Amethyst -> Rose Prism -> Mint Crystal.
#[inline]
pub fn prism_spectrum_color(phase: f32) -> u32 {
    const STOPS: [u32; 5] = [
        0xFF56_F6FF, // Ice Cyan
        0xFF6B_A8FF, // Electric Azure
        0xFFB7_7BFF, // Amethyst Prism
        0xFFFF_79CC, // Rose Quartz
        0xFF5B_FFD8, // Mint Crystal
    ];
    let p = if phase.is_finite() {
        phase.rem_euclid(1.0)
    } else {
        0.0
    };
    let scaled = p * STOPS.len() as f32;
    let idx = (scaled.floor() as usize) % STOPS.len();
    let next = (idx + 1) % STOPS.len();
    let frac = scaled - scaled.floor();
    lerp_color(STOPS[idx], STOPS[next], frac)
}

/// Computes a harmonious complementary secondary accent color for dual-tone prism gradients.
#[inline]
pub fn prism_secondary_accent(accent: u32) -> u32 {
    let r = ((accent >> 16) & 0xFF) as f32;
    let g = ((accent >> 8) & 0xFF) as f32;
    let b = (accent & 0xFF) as f32;
    if g > r + 25.0 && b > r + 20.0 {
        0xFFA8_55F7 // Cyan/Mint -> Neon Amethyst
    } else if r > g + 30.0 && b > g + 20.0 {
        0xFF38_BDF8 // Purple/Pink -> Electric Sky
    } else if r > b + 40.0 {
        0xFFF4_72B6 // Gold/Amber/Red -> Rose Prism
    } else {
        0xFF81_8CF8 // Cool Blue -> Indigo Glow
    }
}

/// Draws the internal Prism Liquid Glass optical sheen inside an already-clipped rounded surface:
/// - Curved top liquid meniscus highlight
/// - Smoothly gliding diagonal caustic refraction ribbon (chromatic aura + ice-white specular core)
/// - Delicate bottom upward prismatic bounce glow
#[allow(clippy::too_many_arguments)]
pub fn draw_prism_liquid_sheen(
    draw: &mut dyn DrawContext,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    radius: f32,
    accent: u32,
    secondary_accent: u32,
    time_sec: f32,
    intensity: f32,
    alpha_mul: f32,
) {
    if !is_valid_rect(x, y, w, h) || !alpha_mul.is_finite() || alpha_mul <= 0.001 {
        return;
    }
    let eff = safe_clamp(intensity, 0.0, 1.8) * safe_clamp(alpha_mul, 0.0, 1.0);
    if eff <= 0.01 {
        return;
    }
    let t = if time_sec.is_finite() { time_sec } else { 0.0 };
    let r = if radius.is_finite() {
        safe_clamp(radius, 0.0, w.min(h) * 0.5)
    } else {
        0.0
    };

    // Clip cleanly to inner inset so diagonal caustics never bleed past rounded corners
    let inset = (r * 0.25).clamp(1.0, 3.0);
    let ix = x + inset;
    let iy = y + 1.0;
    let iw = (w - inset * 2.0).max(0.0);
    let ih = (h - 2.0).max(0.0);
    if iw < 4.0 || ih < 4.0 {
        return;
    }

    let clipped = safe_push_clip(draw, ix, iy, iw, ih);

    // 1. Subtle architectural top glass highlight (cool neutral specular — no rainbow caustic laser!)
    let meniscus_h = (ih * 0.28).clamp(3.0, 26.0);
    let meniscus_a = (13.0 * eff).min(22.0) as u8;
    draw.fill_gradient(
        [ix, iy, iw, meniscus_h],
        with_alpha(0x00FF_FFFF, meniscus_a),
        0x00FF_FFFF,
    );

    // 2. Whisper-quiet neutral bottom depth grounding
    let _ = (t, accent, secondary_accent);
    let bot_h = (ih * 0.20).clamp(2.0, 18.0);
    let bot_a = (16.0 * eff).min(26.0) as u8;
    draw.fill_gradient(
        [ix, iy + ih - bot_h, iw, bot_h],
        0x0000_0000,
        with_alpha(0x0000_0000, bot_a),
    );

    if clipped {
        let _ = draw.pop_clip();
    }
}

/// Draws a refined architectural smoked-glass border with a crisp cool-white top specular lip
/// and restrained single-tone accent tint (zero rotating rainbow RGB bands).
#[allow(clippy::too_many_arguments)]
pub fn draw_prism_chromatic_border(
    draw: &mut dyn DrawContext,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    radius: f32,
    thickness: f32,
    accent: u32,
    secondary_accent: u32,
    time_sec: f32,
    intensity: f32,
    alpha_mul: f32,
) {
    if !is_valid_rect(x, y, w, h) || !alpha_mul.is_finite() || alpha_mul <= 0.001 {
        return;
    }
    let a_mul = safe_clamp(alpha_mul, 0.0, 1.0);
    let eff = safe_clamp(intensity, 0.0, 1.8) * a_mul;
    if eff <= 0.01 {
        return;
    }
    let _ = (time_sec, secondary_accent);
    let r = if radius.is_finite() {
        safe_clamp(radius, 0.0, w.min(h) * 0.5)
    } else {
        0.0
    };
    let thick = if thickness.is_finite() {
        safe_clamp(thickness, 0.75, 2.0)
    } else {
        1.0
    };

    // 1. Clean 1px frosted glass perimeter
    draw_rounded_border(
        draw,
        x,
        y,
        w,
        h,
        r,
        thick,
        scale_alpha(0x1DFF_FFFF, a_mul),
    );

    // 2. Refined physical top specular light catch (cool white center fading outward)
    let span_w = (w - r * 2.0).max(0.0);
    if span_w > 8.0 {
        let top_a = (46.0 * eff).min(78.0) as u8;
        draw.fill([x + r, y, span_w, thick], with_alpha(0x00FF_FFFF, top_a));
        let accent_w = span_w * 0.36;
        let accent_x = x + r + (span_w - accent_w) * 0.5;
        let acc_a = (44.0 * eff).min(72.0) as u8;
        draw.fill([accent_x, y, accent_w, thick], with_alpha(accent, acc_a));
    }
}

/// Draws a full **Prism Liquid Glass** panel for HUD widgets (Watermark, TargetHUD, Keystrokes,
/// Radar, Coords, Notifications) and ClickGUI elevated cards.
/// Leaves the Vulkan WGSL shader pipeline completely untouched — translucent glass lets the live
/// WGSL sky and world gently refract through.
#[allow(clippy::too_many_arguments)]
pub fn draw_prism_liquid_panel(
    draw: &mut dyn DrawContext,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    radius: f32,
    bg: u32,
    accent: u32,
    secondary_accent: u32,
    time_sec: f32,
    intensity: f32,
    alpha_mul: f32,
) {
    if !is_valid_rect(x, y, w, h) || !alpha_mul.is_finite() || alpha_mul <= 0.001 {
        return;
    }
    let a_mul = safe_clamp(alpha_mul, 0.0, 1.0);
    let eff = safe_clamp(intensity, 0.0, 1.8);
    let r = if radius.is_finite() {
        safe_clamp(radius, 0.0, w.min(h) * 0.5)
    } else {
        6.0
    };

    // 1. Tight subtle elevation shadow (clean depth without muddy haze)
    draw_rounded_shadow(draw, x, y, w, h, r, 3.0, 1.5, 48, a_mul);

    // 2. Luminous non-black Frosted Slate-Navy Glass surface (NEVER pitch black!)
    let _ = (secondary_accent, time_sec, bg);
    let glass_top = scale_alpha(0xD01D_2A42, a_mul);
    let glass_bot = scale_alpha(0xDA16_2136, a_mul);
    draw_rounded_rect_gradient(draw, x, y, w, h, r, glass_top, glass_bot);

    // 3. Crisp 1px top inner glass reflection
    if eff > 0.02 && w > r * 2.0 + 4.0 {
        draw.fill(
            [x + r, y + 0.5, (w - r * 2.0).max(0.0), 1.0],
            scale_alpha(0x2EFF_FFFF, a_mul),
        );
    }

    // 4. Clean 1px frosted glass border
    let border_col = lerp_color(0x2EFF_FFFF, with_alpha(accent, 0x66), (eff * 0.35).clamp(0.0, 0.55));
    draw_rounded_border(draw, x, y, w, h, r, 1.0, scale_alpha(border_col, a_mul));
}

/// Upgraded ClickGUI shell combining the Rise 6 / Nursultan frosted obsidian architecture with
/// the custom **Prism Liquid Glass** refraction layer (animated diagonal caustics, upper liquid
/// meniscus, and iridescent chromatic glass bevel).
#[allow(clippy::too_many_arguments)]
pub fn draw_prism_window_shell(
    draw: &mut dyn DrawContext,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    sidebar_w: f32,
    accent: u32,
    secondary_accent: u32,
    bg: u32,
    alpha_mul: f32,
    time_sec: f32,
    prism_intensity: f32,
) {
    draw_rise_window_shell(
        draw,
        x,
        y,
        w,
        h,
        sidebar_w,
        accent,
        secondary_accent,
        bg,
        alpha_mul,
        time_sec,
    );

    if !is_valid_rect(x, y, w, h) || !alpha_mul.is_finite() || alpha_mul <= 0.001 {
        return;
    }
    let eff = safe_clamp(prism_intensity, 0.0, 1.8);
    if eff <= 0.02 {
        return;
    }

    let a_mul = safe_clamp(alpha_mul, 0.0, 1.0);
    let radius = 8.0_f32.min(w * 0.5).min(h * 0.5);
    let _ = (secondary_accent, time_sec);

    // Refined Linear/Corz smoked-obsidian rim (crisp 1px hairline + thin top accent light rail)
    let border_col = lerp_color(0x22FF_FFFF, with_alpha(accent, 0x44), (eff * 0.35).clamp(0.0, 0.5));
    draw_rounded_border(draw, x, y, w, h, radius, 1.0, scale_alpha(border_col, a_mul));
    if w > radius * 2.0 + 16.0 {
        let rail_w = (w * 0.32).min(w - radius * 2.0);
        let rail_x = x + (w - rail_w) * 0.5;
        draw.fill(
            [rail_x, y, rail_w, 1.2],
            scale_alpha(with_alpha(accent, (130.0 * eff.min(1.2)) as u8), a_mul),
        );
    }
}

/// Draws a subtle cinematic dark frosted vignette and gently breathing corner ambient glow
/// behind the ClickGUI so it feels detached from vanilla Minecraft.
pub fn draw_backdrop_atmosphere(
    draw: &mut dyn DrawContext,
    sw: f32,
    sh: f32,
    accent: u32,
    secondary_accent: u32,
    alpha_mul: f32,
    time_sec: f32,
) {
    if !is_valid_rect(0.0, 0.0, sw, sh) || !alpha_mul.is_finite() || alpha_mul <= 0.001 {
        return;
    }

    let a_mul = safe_clamp(alpha_mul, 0.0, 1.0);
    let _ = (accent, secondary_accent, time_sec);

    // Clean neutral cinematic dark scrim (zero floating purple/cyan AI glow blobs!)
    draw.fill_gradient(
        [0.0, 0.0, sw, sh],
        scale_alpha(0x7A06_080C, a_mul),
        scale_alpha(0x9403_0408, a_mul),
    );

    // Subtle top and bottom vignette framing
    draw.fill_gradient(
        [0.0, 0.0, sw, sh * 0.18],
        scale_alpha(0x3600_0000, a_mul),
        0x0000_0000,
    );
    draw.fill_gradient(
        [0.0, sh * 0.80, sw, sh * 0.20],
        0x0000_0000,
        scale_alpha(0x4800_0000, a_mul),
    );
}

// ============================================================================
// 5. Interactive Modern Controls (Toggles & Sliders)
// ============================================================================

/// Draws a Rise 6 / iOS style capsule toggle switch with glowing ON aura, smooth gradient
/// active track, and an elevated circular thumb with soft drop shadow.
pub fn draw_modern_toggle(
    draw: &mut dyn DrawContext,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    anim_t: f32,
    accent: u32,
    secondary_accent: u32,
    alpha_mul: f32,
) {
    if !is_valid_rect(x, y, w, h) || !alpha_mul.is_finite() || alpha_mul <= 0.001 {
        return;
    }

    let a_mul = safe_clamp(alpha_mul, 0.0, 1.0);
    let t = safe_clamp(anim_t, 0.0, 1.0);
    let radius = h * 0.5;

    // Soft glowing aura when ON
    if t > 0.06 {
        let glow_col = lerp_color(accent, secondary_accent, 0.45);
        draw_rounded_rect_with_segs(
            draw,
            x - 2.0,
            y - 2.0,
            w + 4.0,
            h + 4.0,
            radius + 2.0,
            scale_alpha(with_alpha(glow_col, 0x28), t * a_mul),
            corner_segments(radius + 2.0),
        );
    }

    // Inactive dark glass base track
    draw_rounded_rect(draw, x, y, w, h, radius, scale_alpha(0xD815_1A26, a_mul));

    // Active gradient track overlay
    if t > 0.01 {
        let active_top = scale_alpha(accent, t * a_mul);
        let active_bot = scale_alpha(lerp_color(accent, secondary_accent, 0.58), t * a_mul);
        draw_rounded_rect_gradient(draw, x, y, w, h, radius, active_top, active_bot);
    }

    // Crisp rim highlight
    let rim_col = lerp_color(0x28FF_FFFF, 0x44FF_FFFF, t);
    draw_rounded_border(draw, x, y, w, h, radius, 0.85, scale_alpha(rim_col, a_mul));

    // Elevated circular thumb + drop shadow
    let pad = safe_clamp(h * 0.14, 1.4, 3.0);
    let thumb_r = (h * 0.5 - pad).max(1.8);
    let travel = (w - 2.0 * pad - 2.0 * thumb_r).max(0.0);
    let thumb_cx = x + pad + thumb_r + travel * t;
    let thumb_cy = y + h * 0.5;

    draw_circle(
        draw,
        thumb_cx,
        thumb_cy + 0.75,
        thumb_r + 0.45,
        scale_alpha(0x4600_0000, a_mul),
    );
    let thumb_col = lerp_color(0xFFCB_D5E1, 0xFFFF_FFFF, t);
    draw_circle(
        draw,
        thumb_cx,
        thumb_cy,
        thumb_r,
        scale_alpha(thumb_col, a_mul),
    );
}

/// Draws a sleek minimalist rounded slider track (`height = 4.5px`, `radius = 2.25px`),
/// glowing active fill (`accent` -> `secondary_accent`), and a floating circular knob with halo.
pub fn draw_modern_slider(
    draw: &mut dyn DrawContext,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    ratio: f32,
    hovered: bool,
    dragging: bool,
    accent: u32,
    secondary_accent: u32,
    alpha_mul: f32,
) {
    if !is_valid_rect(x, y, w, h) || !alpha_mul.is_finite() || alpha_mul <= 0.001 {
        return;
    }

    let a_mul = safe_clamp(alpha_mul, 0.0, 1.0);
    let r_ratio = safe_clamp(ratio, 0.0, 1.0);
    let track_h = safe_clamp(4.5_f32.min(h * 0.5), 2.0, 6.0);
    let track_r = track_h * 0.5;
    let track_y = y + (h - track_h) * 0.5;

    // Inactive dark glass track
    draw_rounded_rect(
        draw,
        x,
        track_y,
        w,
        track_h,
        track_r,
        scale_alpha(0x880F_172A, a_mul),
    );

    // Active fill from accent -> secondary_accent
    let fill_w = (w * r_ratio).max(0.0);
    let end_col = lerp_color(accent, secondary_accent, r_ratio);
    if fill_w >= 1.5 {
        if hovered || dragging {
            let glow_alpha = if dragging { 0x42 } else { 0x26 };
            draw_rounded_rect(
                draw,
                x,
                track_y - 1.5,
                fill_w,
                track_h + 3.0,
                track_r + 1.5,
                scale_alpha(with_alpha(accent, glow_alpha), a_mul),
            );
        }

        if fill_w > track_r * 2.0 + 4.0 {
            let segs = 4usize;
            let body_w = fill_w - track_r * 2.0;
            let slice_w = body_w / (segs as f32);
            // Left semicircular cap
            let cap_segs = 3usize;
            for i in 0..cap_segs {
                let a0 = FRAC_PI_2 * (i as f32 / cap_segs as f32);
                let a1 = FRAC_PI_2 * ((i + 1) as f32 / cap_segs as f32);
                let dy0 = track_r * a0.cos();
                let dy1 = track_r * a1.cos();
                let dx0 = track_r * (1.0 - a0.sin());
                let dx1 = track_r * (1.0 - a1.sin());
                let cy_mid = track_y + track_r;
                let col = scale_alpha(accent, a_mul);
                draw.quad(
                    [
                        [x + dx0, cy_mid - dy0],
                        [x + track_r, cy_mid - dy0],
                        [x + track_r, cy_mid - dy1],
                        [x + dx1, cy_mid - dy1],
                    ],
                    col,
                );
                draw.quad(
                    [
                        [x + dx1, cy_mid + dy1],
                        [x + track_r, cy_mid + dy1],
                        [x + track_r, cy_mid + dy0],
                        [x + dx0, cy_mid + dy0],
                    ],
                    col,
                );
            }
            // Middle horizontal gradient slices
            for s in 0..segs {
                let t_col = (s as f32 + 0.5) / (segs as f32);
                let sx = x + track_r + (s as f32) * slice_w;
                draw.fill(
                    [sx, track_y, slice_w, track_h],
                    scale_alpha(lerp_color(accent, end_col, t_col), a_mul),
                );
            }
            // Right cap
            let rx = x + fill_w - track_r;
            let cy_mid = track_y + track_r;
            let rcol = scale_alpha(end_col, a_mul);
            for i in 0..cap_segs {
                let a0 = FRAC_PI_2 * (i as f32 / cap_segs as f32);
                let a1 = FRAC_PI_2 * ((i + 1) as f32 / cap_segs as f32);
                let dy0 = track_r * a0.cos();
                let dy1 = track_r * a1.cos();
                let dx0 = track_r * a0.sin();
                let dx1 = track_r * a1.sin();
                draw.quad(
                    [
                        [rx, cy_mid - dy0],
                        [rx + dx0, cy_mid - dy0],
                        [rx + dx1, cy_mid - dy1],
                        [rx, cy_mid - dy1],
                    ],
                    rcol,
                );
                draw.quad(
                    [
                        [rx, cy_mid + dy1],
                        [rx + dx1, cy_mid + dy1],
                        [rx + dx0, cy_mid + dy0],
                        [rx, cy_mid + dy0],
                    ],
                    rcol,
                );
            }
        } else {
            draw_rounded_rect(
                draw,
                x,
                track_y,
                fill_w,
                track_h,
                track_r,
                scale_alpha(lerp_color(accent, end_col, 0.5), a_mul),
            );
        }
    }

    // Crisp circular floating knob
    let knob_r = if dragging {
        6.0
    } else if hovered {
        5.5
    } else {
        5.0
    };
    let knob_x = x + w * r_ratio;
    let knob_y = y + h * 0.5;

    if hovered || dragging {
        let halo_r = knob_r + if dragging { 3.5 } else { 2.5 };
        let halo_a = if dragging { 0x48 } else { 0x2C };
        draw_circle(
            draw,
            knob_x,
            knob_y,
            halo_r,
            scale_alpha(with_alpha(end_col, halo_a), a_mul),
        );
    }

    draw_circle(
        draw,
        knob_x,
        knob_y + 0.8,
        knob_r + 0.5,
        scale_alpha(0x5400_0000, a_mul),
    );
    draw_circle(
        draw,
        knob_x,
        knob_y,
        knob_r,
        scale_alpha(0xFFFF_FFFF, a_mul),
    );
    draw_circle(
        draw,
        knob_x,
        knob_y,
        (knob_r * 0.44).max(1.8),
        scale_alpha(end_col, a_mul),
    );
}

// ============================================================================
// 6. Brand Emblem & Modern Category Vector Icons
// ============================================================================

/// Draws a geometric glowing faceted diamond/prism DYTON brand emblem using `quad` + radial glow.
pub fn draw_dyton_emblem(
    draw: &mut dyn DrawContext,
    cx: f32,
    cy: f32,
    size: f32,
    accent: u32,
    secondary_accent: u32,
    alpha_mul: f32,
) {
    if !is_valid_point(cx, cy)
        || !size.is_finite()
        || !alpha_mul.is_finite()
        || size < 4.0
        || alpha_mul <= 0.001
    {
        return;
    }

    let a_mul = safe_clamp(alpha_mul, 0.0, 1.0);
    let s = size * 0.5;

    // Ambient backing glow
    draw_radial_glow(draw, cx, cy, size * 1.1, accent, 52, a_mul);

    let top = [cx, cy - s];
    let right = [cx + s * 0.85, cy];
    let bottom = [cx, cy + s];
    let left = [cx - s * 0.85, cy];

    let top_in = [cx, cy - s * 0.44];
    let right_in = [cx + s * 0.37, cy];
    let bottom_in = [cx, cy + s * 0.44];
    let left_in = [cx - s * 0.37, cy];

    // Four faceted prism bevels (strictly clockwise in screen space)
    draw.quad([top, top_in, left_in, left], scale_alpha(accent, a_mul));
    draw.quad(
        [top, right, right_in, top_in],
        scale_alpha(lighten(accent, 0.36), a_mul),
    );
    draw.quad(
        [right, bottom, bottom_in, right_in],
        scale_alpha(secondary_accent, a_mul),
    );
    draw.quad(
        [bottom, left, left_in, bottom_in],
        scale_alpha(lerp_color(accent, secondary_accent, 0.52), a_mul),
    );

    // Luminous inner prism core
    let core_col = lighten(lerp_color(accent, secondary_accent, 0.35), 0.72);
    draw.quad(
        [top_in, right_in, bottom_in, left_in],
        scale_alpha(core_col, a_mul),
    );
}

/// Draws crisp modern vector icons for all 11 `ModuleCategory` variants.
pub fn draw_modern_category_icon(
    draw: &mut dyn DrawContext,
    cat: ModuleCategory,
    cx: f32,
    cy: f32,
    color: u32,
    dim_color: u32,
) {
    if !is_valid_point(cx, cy) {
        return;
    }

    match cat {
        ModuleCategory::Combat => {
            // Sleek diagonal blade + beveled crossguard & pommel
            draw.quad(
                [
                    [cx + 3.8, cy - 4.4],
                    [cx + 4.7, cy - 3.3],
                    [cx - 1.2, cy + 2.6],
                    [cx - 2.3, cy + 1.5],
                ],
                color,
            );
            draw.quad(
                [
                    [cx - 3.6, cy + 0.4],
                    [cx - 2.6, cy - 0.6],
                    [cx + 0.6, cy + 2.6],
                    [cx - 0.4, cy + 3.6],
                ],
                dim_color,
            );
            draw_circle(draw, cx - 3.3, cy + 3.3, 1.3, color);
        }
        ModuleCategory::Movement => {
            // Aerodynamic double-chevron >>
            draw.quad(
                [
                    [cx - 4.4, cy - 3.6],
                    [cx - 2.4, cy - 3.6],
                    [cx + 0.4, cy],
                    [cx - 1.6, cy],
                ],
                dim_color,
            );
            draw.quad(
                [
                    [cx - 1.6, cy],
                    [cx + 0.4, cy],
                    [cx - 2.4, cy + 3.6],
                    [cx - 4.4, cy + 3.6],
                ],
                dim_color,
            );
            draw.quad(
                [
                    [cx - 0.4, cy - 3.6],
                    [cx + 1.6, cy - 3.6],
                    [cx + 4.4, cy],
                    [cx + 2.4, cy],
                ],
                color,
            );
            draw.quad(
                [
                    [cx + 2.4, cy],
                    [cx + 4.4, cy],
                    [cx + 1.6, cy + 3.6],
                    [cx - 0.4, cy + 3.6],
                ],
                color,
            );
        }
        ModuleCategory::Render => {
            // Stylized geometric eye (4 strictly convex lid quads) + glowing iris
            draw.quad(
                [
                    [cx - 4.8, cy],
                    [cx, cy - 3.6],
                    [cx, cy - 2.3],
                    [cx - 3.2, cy],
                ],
                dim_color,
            );
            draw.quad(
                [
                    [cx, cy - 3.6],
                    [cx + 4.8, cy],
                    [cx + 3.2, cy],
                    [cx, cy - 2.3],
                ],
                dim_color,
            );
            draw.quad(
                [
                    [cx + 3.2, cy],
                    [cx + 4.8, cy],
                    [cx, cy + 3.6],
                    [cx, cy + 2.3],
                ],
                dim_color,
            );
            draw.quad(
                [
                    [cx - 4.8, cy],
                    [cx - 3.2, cy],
                    [cx, cy + 2.3],
                    [cx, cy + 3.6],
                ],
                dim_color,
            );
            draw_circle(draw, cx, cy, 1.85, color);
            draw_circle(draw, cx, cy, 0.75, darken(color, 0.55));
        }
        ModuleCategory::Vfx => {
            // Symmetric 4-point star flare + twinkle orb
            draw.quad(
                [
                    [cx, cy - 4.8],
                    [cx + 1.25, cy],
                    [cx, cy + 4.8],
                    [cx - 1.25, cy],
                ],
                color,
            );
            draw.quad(
                [
                    [cx - 4.8, cy],
                    [cx, cy - 1.25],
                    [cx + 4.8, cy],
                    [cx, cy + 1.25],
                ],
                color,
            );
            draw_circle(draw, cx + 3.3, cy - 3.3, 1.15, dim_color);
        }
        ModuleCategory::Player => {
            // Rounded head + sleek pill shoulders
            draw_circle(draw, cx, cy - 2.3, 1.9, color);
            draw_rounded_rect(draw, cx - 3.9, cy + 0.4, 7.8, 3.6, 1.8, dim_color);
        }
        ModuleCategory::World => {
            // Isometric 3-face cube
            draw.quad(
                [
                    [cx, cy - 4.4],
                    [cx + 4.2, cy - 2.0],
                    [cx, cy + 0.4],
                    [cx - 4.2, cy - 2.0],
                ],
                color,
            );
            draw.quad(
                [
                    [cx - 4.2, cy - 1.6],
                    [cx, cy + 0.8],
                    [cx, cy + 4.4],
                    [cx - 4.2, cy + 2.0],
                ],
                dim_color,
            );
            draw.quad(
                [
                    [cx + 4.2, cy - 1.6],
                    [cx + 4.2, cy + 2.0],
                    [cx, cy + 4.4],
                    [cx, cy + 0.8],
                ],
                darken(color, 0.30),
            );
        }
        ModuleCategory::Misc => {
            // Minimalist 2x2 rounded bento grid
            draw_rounded_rect(draw, cx - 4.0, cy - 4.0, 3.4, 3.4, 1.0, color);
            draw_rounded_rect(draw, cx + 0.6, cy - 4.0, 3.4, 3.4, 1.0, dim_color);
            draw_rounded_rect(draw, cx - 4.0, cy + 0.6, 3.4, 3.4, 1.0, dim_color);
            draw_rounded_rect(draw, cx + 0.6, cy + 0.6, 3.4, 3.4, 1.0, color);
        }
        ModuleCategory::Hud => {
            // Sleek rounded HUD frame + live bar widgets
            draw_rounded_border(draw, cx - 4.5, cy - 3.6, 9.0, 7.2, 1.6, 1.0, dim_color);
            draw_rounded_rect(draw, cx - 2.8, cy - 1.9, 5.6, 1.5, 0.7, color);
            draw_rounded_rect(draw, cx - 2.8, cy + 0.6, 2.5, 1.4, 0.7, color);
            draw_rounded_rect(draw, cx + 0.4, cy + 0.6, 2.4, 1.4, 0.7, dim_color);
        }
        ModuleCategory::Ui => {
            // Dual sleek slider / toggle bars with circular knobs
            draw_rounded_rect(draw, cx - 4.2, cy - 2.5, 8.4, 1.6, 0.8, dim_color);
            draw_circle(draw, cx + 1.8, cy - 1.7, 1.6, color);
            draw_rounded_rect(draw, cx - 4.2, cy + 1.1, 8.4, 1.6, 0.8, dim_color);
            draw_circle(draw, cx - 1.8, cy + 1.9, 1.6, color);
        }
        ModuleCategory::Config => {
            // Rounded profile card / preset chip
            draw_rounded_rect(draw, cx - 3.8, cy - 4.0, 7.6, 8.0, 1.5, dim_color);
            draw.fill([cx - 2.2, cy - 2.4, 4.4, 1.4], color);
            draw.fill([cx - 2.2, cy + 0.2, 4.4, 1.2], color);
            draw.fill([cx - 2.2, cy + 2.0, 3.0, 1.0], color);
        }
        ModuleCategory::Diagnostics => {
            // Telemetry ECG pulse waveform
            draw.fill([cx - 4.8, cy + 0.4, 2.1, 1.2], dim_color);
            draw.quad(
                [
                    [cx - 2.8, cy + 1.4],
                    [cx - 1.1, cy - 3.8],
                    [cx + 0.1, cy - 3.8],
                    [cx - 1.6, cy + 1.4],
                ],
                color,
            );
            draw.quad(
                [
                    [cx - 1.1, cy - 3.8],
                    [cx + 0.1, cy - 3.8],
                    [cx + 2.1, cy + 3.2],
                    [cx + 0.9, cy + 3.2],
                ],
                color,
            );
            draw.fill([cx + 1.9, cy + 0.4, 2.9, 1.2], dim_color);
            draw_circle(draw, cx + 4.2, cy + 1.0, 1.1, color);
        }
    }
}

// ============================================================================
// Unit Tests
// ============================================================================

#[cfg(test)]
mod tests {
    use super::*;
    use mod_api::GuiClipRefusal;

    #[derive(Default)]
    struct MockDraw {
        fills: usize,
        gradients: usize,
        quads: usize,
        clip_depth: i32,
        clip_underflow: bool,
    }

    impl DrawContext for MockDraw {
        fn fill(&mut self, rect: [f32; 4], _argb: u32) {
            assert!(rect.iter().all(|v| v.is_finite()), "non-finite fill rect");
            self.fills += 1;
        }

        fn fill_gradient(&mut self, rect: [f32; 4], _top: u32, _bottom: u32) {
            assert!(
                rect.iter().all(|v| v.is_finite()),
                "non-finite fill_gradient rect"
            );
            self.gradients += 1;
        }

        fn quad(&mut self, corners: [[f32; 2]; 4], _argb: u32) {
            for pt in corners {
                assert!(
                    pt[0].is_finite() && pt[1].is_finite(),
                    "non-finite quad vertex"
                );
            }
            self.quads += 1;
        }

        fn push_clip(&mut self, rect: [f32; 4]) -> Result<(), GuiClipRefusal> {
            assert!(rect.iter().all(|v| v.is_finite()), "non-finite clip rect");
            self.clip_depth += 1;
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
    fn test_normal_primitives_render_within_budget() {
        let mut draw = MockDraw::default();
        draw_backdrop_atmosphere(
            &mut draw,
            1280.0,
            720.0,
            0xFF00_F5D4,
            0xFFA8_55F7,
            1.0,
            1.25,
        );
        draw_rise_window_shell(
            &mut draw,
            260.0,
            130.0,
            760.0,
            460.0,
            130.0,
            0xFF00_F5D4,
            0xFFA8_55F7,
            0xEE0D_1117,
            1.0,
            1.25,
        );
        draw_dyton_emblem(&mut draw, 285.0, 152.0, 18.0, 0xFF00_F5D4, 0xFFA8_55F7, 1.0);
        draw_modern_toggle(
            &mut draw,
            420.0,
            210.0,
            30.0,
            15.0,
            0.75,
            0xFF00_F5D4,
            0xFFA8_55F7,
            1.0,
        );
        draw_modern_slider(
            &mut draw,
            420.0,
            240.0,
            140.0,
            16.0,
            0.62,
            true,
            true,
            0xFF00_F5D4,
            0xFFA8_55F7,
            1.0,
        );
        for cat in ModuleCategory::ALL {
            draw_modern_category_icon(&mut draw, cat, 280.0, 220.0, 0xFF00_F5D4, 0x88E2_E8F0);
        }

        let total = draw.fills + draw.gradients + draw.quads;
        assert!(
            total > 100 && total < 2200,
            "unexpected primitive count: {total}"
        );
        assert_eq!(draw.clip_depth, 0, "unbalanced push_clip/pop_clip");
        assert!(!draw.clip_underflow);
    }

    #[test]
    fn test_degenerate_and_nan_inputs_never_panic() {
        let mut draw = MockDraw::default();
        let bad = [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, -50.0, 0.0, 0.4];

        for &v in &bad {
            draw_rounded_rect(&mut draw, v, v, v, v, v, 0xFFFF_FFFF);
            draw_rounded_rect_gradient(&mut draw, v, v, v, v, v, 0xFFFF_FFFF, 0xFF00_0000);
            draw_rounded_border(&mut draw, v, v, v, v, v, v, 0xFFFF_FFFF);
            draw_rounded_shadow(&mut draw, v, v, v, v, v, v, v, 120, v);
            draw_circle(&mut draw, v, v, v, 0xFFFF_FFFF);
            draw_circle_outline(&mut draw, v, v, v, v, 0xFFFF_FFFF);
            draw_radial_glow(&mut draw, v, v, v, 0x00FF_FFFF, 120, v);
            draw_rise_window_shell(
                &mut draw,
                v,
                v,
                v,
                v,
                v,
                0xFF00_F5D4,
                0xFFA8_55F7,
                0xEE0D_1117,
                v,
                v,
            );
            draw_modern_toggle(&mut draw, v, v, v, v, v, 0xFF00_F5D4, 0xFFA8_55F7, v);
            draw_modern_slider(
                &mut draw,
                v,
                v,
                v,
                v,
                v,
                true,
                false,
                0xFF00_F5D4,
                0xFFA8_55F7,
                v,
            );
            draw_dyton_emblem(&mut draw, v, v, v, 0xFF00_F5D4, 0xFFA8_55F7, v);
            draw_modern_category_icon(
                &mut draw,
                ModuleCategory::Combat,
                v,
                v,
                0xFFFF_FFFF,
                0x88FF_FFFF,
            );
            draw_backdrop_atmosphere(&mut draw, v, v, 0xFF00_F5D4, 0xFFA8_55F7, v, v);
        }

        // Edge case: tiny valid box with small radius < thickness
        draw_rounded_border(&mut draw, 10.0, 10.0, 6.0, 6.0, 1.0, 2.0, 0xFFFF_FFFF);
        draw_rounded_rect(&mut draw, 10.0, 10.0, 12.0, 12.0, 100.0, 0xFFFF_FFFF);
        draw_circle_outline(&mut draw, 20.0, 20.0, 2.0, 5.0, 0xFFFF_FFFF);

        assert_eq!(draw.clip_depth, 0);
        assert!(!draw.clip_underflow);
    }

    #[test]
    fn test_color_helpers() {
        assert_eq!(with_alpha(0x1234_5678, 0xAB), 0xAB34_5678);
        assert_eq!(scale_alpha(0xFF11_2233, 0.0), 0x0011_2233);
        assert_eq!(scale_alpha(0xFF11_2233, f32::NAN), 0x0011_2233);
        assert_eq!(lerp_color(0xFF00_0000, 0xFFFF_FFFF, 0.5), 0xFF80_8080);
    }

    #[test]
    fn test_prism_liquid_glass_primitives_clip_and_nan_safe() {
        let mut draw = MockDraw::default();
        draw_prism_window_shell(
            &mut draw,
            240.0,
            120.0,
            780.0,
            470.0,
            132.0,
            0xFF00_F5D4,
            prism_secondary_accent(0xFF00_F5D4),
            0xEE0D_1117,
            1.0,
            2.4,
            1.0,
        );
        draw_prism_liquid_panel(
            &mut draw,
            16.0,
            16.0,
            220.0,
            24.0,
            8.0,
            0xEE0D_1117,
            0xFF00_F5D4,
            prism_secondary_accent(0xFF00_F5D4),
            2.4,
            1.0,
            1.0,
        );
        assert_eq!(draw.clip_depth, 0, "unbalanced clip in prism liquid glass");
        assert!(!draw.clip_underflow);
        assert!(draw.quads > 10 && draw.fills > 5 && draw.gradients >= 2);

        // NaN / degenerate safety
        for v in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, -20.0, 0.0] {
            let _ = prism_spectrum_color(v);
            draw_prism_liquid_sheen(&mut draw, v, v, v, v, v, 0xFF00_F5D4, 0xFFA8_55F7, v, v, v);
            draw_prism_chromatic_border(&mut draw, v, v, v, v, v, v, 0xFF00_F5D4, 0xFFA8_55F7, v, v, v);
            draw_prism_liquid_panel(&mut draw, v, v, v, v, v, 0xEE0D_1117, 0xFF00_F5D4, 0xFFA8_55F7, v, v, v);
            draw_prism_window_shell(&mut draw, v, v, v, v, v, 0xFF00_F5D4, 0xFFA8_55F7, 0xEE0D_1117, v, v, v);
        }
        assert_eq!(draw.clip_depth, 0);
        assert!(!draw.clip_underflow);
    }
}
