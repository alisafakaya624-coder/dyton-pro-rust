#!/usr/bin/env python3
"""Generates 4x-supersampled (64x64 -> Lanczos 16x16) 16-level anti-aliased vector
UI icons for DYTON PRO+ (`src/icons.rs`). Zero pixelation at 1:1 physical pixels."""

import math
from pathlib import Path
from PIL import Image, ImageDraw

ROOT = Path("/home/alisafakaya/dyton-pro-rust")
OUT_RS = ROOT / "src" / "icons.rs"
SS = 4   # 4x supersampling
SZ = 16  # 16x16 crisp physical pixels
HI = SZ * SS  # 64x64


def new_hi():
    img = Image.new("L", (HI, HI), 0)
    return img, ImageDraw.Draw(img)


def downsample_spans(img: Image.Image) -> list[tuple[int, int, int, int]]:
    small = img.resize((SZ, SZ), Image.Resampling.LANCZOS)
    px = small.load()
    spans = []
    for y in range(SZ):
        x = 0
        while x < SZ:
            a = px[x, y]
            q = 0 if a < 10 else max(1, min(15, (a + 8) // 17))
            if q == 0:
                x += 1
                continue
            x0 = x
            while x < SZ:
                a2 = px[x, y]
                q2 = 0 if a2 < 10 else max(1, min(15, (a2 + 8) // 17))
                if q2 != q:
                    break
                x += 1
            spans.append((x0, y, x - x0, q))
    return spans


def icon_combat():
    # Sleek crossed swords
    img, dr = new_hi()
    # Blade 1 (bottom-left to top-right)
    dr.line([(13, 51), (51, 13)], fill=255, width=6)
    dr.polygon([(53, 11), (42, 13), (51, 22)], fill=255)
    dr.line([(16, 36), (28, 48)], fill=235, width=5)
    # Blade 2 (bottom-right to top-left)
    dr.line([(51, 51), (13, 13)], fill=230, width=6)
    dr.polygon([(11, 11), (22, 13), (13, 22)], fill=230)
    dr.line([(48, 36), (36, 48)], fill=220, width=5)
    return img


def icon_movement():
    # Crisp aerodynamic double chevrons >>
    img, dr = new_hi()
    dr.line([(10, 15), (27, 32), (10, 49)], fill=215, width=7, joint="curve")
    dr.line([(31, 15), (48, 32), (31, 49)], fill=255, width=7, joint="curve")
    return img


def icon_render():
    # Crisp geometric eye outline + iris
    img, dr = new_hi()
    pts_top = []
    pts_bot = []
    for i in range(25):
        t = i / 24.0
        x = 6.0 + t * 52.0
        arch = math.sin(t * math.pi) * 18.0
        pts_top.append((x, 32.0 - arch))
        pts_bot.append((x, 32.0 + arch))
    dr.line(pts_top, fill=245, width=6)
    dr.line(pts_bot, fill=245, width=6)
    dr.ellipse([21, 21, 43, 43], outline=255, width=5)
    dr.ellipse([27, 27, 37, 37], fill=255)
    return img


def icon_player():
    # Clean minimalist user silhouette
    img, dr = new_hi()
    dr.ellipse([20, 8, 44, 32], fill=255)
    dr.pieslice([8, 34, 56, 74], start=180, end=360, fill=245)
    return img


def icon_client():
    # Sleek modern horizontal sliders (settings/client icon)
    img, dr = new_hi()
    for y, kx in [(16, 42), (32, 22), (48, 40)]:
        dr.rounded_rectangle([8, y - 3, 56, y + 3], radius=3, fill=210)
        dr.ellipse([kx - 7, y - 7, kx + 7, y + 7], fill=255)
    return img


def icon_search():
    # Crisp magnifying glass
    img, dr = new_hi()
    dr.ellipse([9, 9, 43, 43], outline=255, width=6)
    dr.line([(38, 38), (54, 54)], fill=255, width=7)
    return img


def icon_potions():
    # Minimal 4-dot clover icon matching reference Potions card
    img, dr = new_hi()
    for cx, cy in [(21, 21), (43, 21), (21, 43), (43, 43)]:
        dr.ellipse([cx - 9, cy - 9, cx + 9, cy + 9], fill=255)
    return img


def icon_check():
    img, dr = new_hi()
    dr.line([(11, 33), (26, 48), (53, 17)], fill=255, width=7, joint="curve")
    return img


def icon_cross():
    img, dr = new_hi()
    dr.line([(14, 14), (50, 50)], fill=255, width=7)
    dr.line([(50, 14), (14, 50)], fill=255, width=7)
    return img


def main():
    icons = [
        ("ICON_COMBAT", icon_combat()),
        ("ICON_MOVEMENT", icon_movement()),
        ("ICON_RENDER", icon_render()),
        ("ICON_PLAYER", icon_player()),
        ("ICON_CLIENT", icon_client()),
        ("ICON_SEARCH", icon_search()),
        ("ICON_POTIONS", icon_potions()),
        ("ICON_CHECK", icon_check()),
        ("ICON_CROSS", icon_cross()),
    ]

    tables = []
    total_spans = 0
    for name, img in icons:
        sp = downsample_spans(img)
        total_spans += len(sp)
        rows = []
        row = []
        for x, y, w, q in sp:
            row.append(f"[{x}, {y}, {w}, {q}]")
            if len(row) == 12:
                rows.append("    " + ", ".join(row) + ",")
                row = []
        if row:
            rows.append("    " + ", ".join(row) + ",")
        tables.append(f"static {name}: &[[u8; 4]] = &[\n" + "\n".join(rows) + "\n];")

    rs = f'''//! 4x-supersampled (64x64 -> Lanczos 16x16) 16-level anti-aliased UI icons for DYTON PRO+.
//!
//! Draws at exact 1:1 physical pixels through `PhysicalDrawContext` with zero stair-stepping.

use mod_api::DrawContext;

/// Available anti-aliased 16x16 UI icons.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IconKind {{
    Combat,
    Movement,
    Render,
    Player,
    Client,
    Search,
    Potions,
    Check,
    Cross,
}}

const ALPHA_LEVELS: [u32; 16] = [
    0x00, 0x11, 0x22, 0x33, 0x44, 0x55, 0x66, 0x77,
    0x88, 0x99, 0xAA, 0xBB, 0xCC, 0xDD, 0xEE, 0xFF,
];

#[inline]
fn mul_alpha(argb: u32, level_a: u32) -> u32 {{
    let base_a = (argb >> 24) & 0xFF;
    let out_a = (base_a * level_a + 127) / 255;
    (out_a << 24) | (argb & 0x00FF_FFFF)
}}

/// Draws a crisp 16x16 anti-aliased icon centered at `(cx, cy)` in 1:1 physical pixels.
pub fn draw_icon_centered(draw: &mut dyn DrawContext, kind: IconKind, cx: f32, cy: f32, argb: u32) {{
    if (argb >> 24) == 0 || !cx.is_finite() || !cy.is_finite() {{
        return;
    }}
    let ox = (cx - 8.0).round();
    let oy = (cy - 8.0).round();
    let spans: &[[u8; 4]] = match kind {{
        IconKind::Combat => ICON_COMBAT,
        IconKind::Movement => ICON_MOVEMENT,
        IconKind::Render => ICON_RENDER,
        IconKind::Player => ICON_PLAYER,
        IconKind::Client => ICON_CLIENT,
        IconKind::Search => ICON_SEARCH,
        IconKind::Potions => ICON_POTIONS,
        IconKind::Check => ICON_CHECK,
        IconKind::Cross => ICON_CROSS,
    }};
    for &[dx, dy, w, q] in spans {{
        let c = mul_alpha(argb, ALPHA_LEVELS[(q as usize).min(15)]);
        draw.fill([ox + dx as f32, oy + dy as f32, w as f32, 1.0], c);
    }}
}}

''' + "\n\n".join(tables) + "\n"

    OUT_RS.write_text(rs, encoding="utf-8")
    print(f"Wrote {OUT_RS} ({len(icons)} icons, {total_spans} total spans)")


if __name__ == "__main__":
    main()
