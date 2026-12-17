#!/usr/bin/env python3
"""DYTON PRO+ — Image-to-Minecraft-Schematic Converter (Pixel Art & Map Art).

Converts any PNG/JPG/WEBP/BMP image into a DYTON `.json` blueprint installed directly into
`~/.local/share/horizon/schematics/` and `horizon-m/schematics/` — ready for `/dy build gui`!

Usage:
  python3 scripts/image_to_schematic.py <image_path> [width=48] [wall|floor] [--dither]
"""
import collections, json, math, os, shutil, subprocess, sys

PALETTE = [
    ("minecraft:white_concrete", (207, 213, 214)),
    ("minecraft:orange_concrete", (224, 97, 1)),
    ("minecraft:magenta_concrete", (169, 48, 159)),
    ("minecraft:light_blue_concrete", (36, 137, 199)),
    ("minecraft:yellow_concrete", (241, 175, 21)),
    ("minecraft:lime_concrete", (94, 169, 25)),
    ("minecraft:pink_concrete", (214, 101, 143)),
    ("minecraft:gray_concrete", (55, 58, 62)),
    ("minecraft:light_gray_concrete", (125, 125, 115)),
    ("minecraft:cyan_concrete", (21, 119, 136)),
    ("minecraft:purple_concrete", (100, 32, 156)),
    ("minecraft:blue_concrete", (45, 47, 143)),
    ("minecraft:brown_concrete", (96, 60, 32)),
    ("minecraft:green_concrete", (73, 91, 36)),
    ("minecraft:red_concrete", (142, 33, 33)),
    ("minecraft:black_concrete", (8, 10, 15)),
    ("minecraft:white_wool", (234, 236, 237)),
    ("minecraft:orange_wool", (241, 118, 20)),
    ("minecraft:magenta_wool", (189, 68, 179)),
    ("minecraft:light_blue_wool", (58, 175, 217)),
    ("minecraft:yellow_wool", (249, 198, 40)),
    ("minecraft:lime_wool", (112, 185, 26)),
    ("minecraft:pink_wool", (238, 141, 172)),
    ("minecraft:gray_wool", (63, 68, 72)),
    ("minecraft:light_gray_wool", (142, 142, 135)),
    ("minecraft:cyan_wool", (21, 138, 145)),
    ("minecraft:purple_wool", (122, 42, 173)),
    ("minecraft:blue_wool", (53, 57, 157)),
    ("minecraft:brown_wool", (114, 72, 41)),
    ("minecraft:green_wool", (85, 110, 27)),
    ("minecraft:red_wool", (161, 39, 35)),
    ("minecraft:black_wool", (21, 21, 26)),
    ("minecraft:white_terracotta", (210, 178, 161)),
    ("minecraft:orange_terracotta", (162, 84, 38)),
    ("minecraft:yellow_terracotta", (186, 133, 35)),
    ("minecraft:pink_terracotta", (162, 78, 79)),
    ("minecraft:red_terracotta", (143, 61, 47)),
    ("minecraft:brown_terracotta", (77, 51, 36)),
    ("minecraft:terracotta", (152, 94, 68)),
    ("minecraft:quartz_block", (236, 230, 223)),
    ("minecraft:snow_block", (249, 254, 254)),
    ("minecraft:obsidian", (15, 11, 25)),
    ("minecraft:gold_block", (246, 208, 62)),
    ("minecraft:diamond_block", (98, 237, 228)),
    ("minecraft:emerald_block", (42, 203, 88)),
    ("minecraft:oak_planks", (162, 131, 79)),
    ("minecraft:spruce_planks", (115, 85, 49)),
    ("minecraft:stone", (126, 126, 126)),
]

def nearest_block(r, g, b):
    best_id = PALETTE[0][0]
    best_rgb = PALETTE[0][1]
    best_d = 1e18
    for bid, (pr, pg, pb) in PALETTE:
        dr = r - pr
        dg = g - pg
        db = b - pb
        # Perceptual weighted RGB distance (redmean approximation)
        rm = (r + pr) * 0.5
        d = (2.0 + rm / 256.0) * dr * dr + 4.0 * dg * dg + (2.0 + (255.0 - rm) / 256.0) * db * db
        if d < best_d:
            best_d = d
            best_id = bid
            best_rgb = (pr, pg, pb)
    return best_id, best_rgb

def load_rgba_grid(path, target_w):
    try:
        from PIL import Image
        im = Image.open(path).convert("RGBA")
        w, h = im.size
        target_h = max(1, int(round(h * (target_w / float(w)))))
        im = im.resize((target_w, target_h), Image.Resampling.LANCZOS)
        px = list(im.getdata())
        return target_w, target_h, [list(px[y * target_w:(y + 1) * target_w]) for y in range(target_h)]
    except ImportError:
        pass
    # Fallback via ffmpeg raw RGBA pipe (zero Python packages needed!)
    probe = subprocess.check_output([
        "ffprobe", "-v", "error", "-select_streams", "v:0",
        "-show_entries", "stream=width,height", "-of", "csv=p=0:s=x", path
    ]).decode().strip()
    ow, oh = map(int, probe.split("x"))
    target_h = max(1, int(round(oh * (target_w / float(ow)))))
    raw = subprocess.check_output([
        "ffmpeg", "-v", "error", "-i", path,
        "-vf", f"scale={target_w}:{target_h}:flags=lanczos",
        "-f", "rawvideo", "-pix_fmt", "rgba", "pipe:1"
    ])
    grid = []
    idx = 0
    for _ in range(target_h):
        row = []
        for _ in range(target_w):
            row.append((raw[idx], raw[idx+1], raw[idx+2], raw[idx+3]))
            idx += 4
        grid.append(row)
    return target_w, target_h, grid

def convert(image_path, width=48, mode="wall", dither=False):
    w, h, grid = load_rgba_grid(image_path, width)
    buf = [[[float(c) for c in px] for px in row] for row in grid]
    blocks = []
    counts = collections.Counter()

    for y in range(h):
        for x in range(w):
            r, g, b, a = buf[y][x]
            if a < 128.0:
                continue
            rc, gc, bc = max(0, min(255, int(round(r)))), max(0, min(255, int(round(g)))), max(0, min(255, int(round(b))))
            bid, (pr, pg, pb) = nearest_block(rc, gc, bc)
            if dither:
                er, eg, eb = r - pr, g - pg, b - pb
                for dx, dy, wt in ((1, 0, 7/16), (-1, 1, 3/16), (0, 1, 5/16), (1, 1, 1/16)):
                    nx, ny = x + dx, y + dy
                    if 0 <= nx < w and 0 <= ny < h and buf[ny][nx][3] >= 128.0:
                        buf[ny][nx][0] += er * wt
                        buf[ny][nx][1] += eg * wt
                        buf[ny][nx][2] += eb * wt
            if mode == "floor":
                blocks.append([x, 0, y, bid])
            else:
                blocks.append([x, (h - 1) - y, 0, bid])
            counts[bid] += 1

    blocks.sort(key=lambda r: (r[1], r[0], r[2]))
    stem = os.path.splitext(os.path.basename(image_path))[0]
    safe_stem = "".join(c if (c.isalnum() or c in "_-") else "_" for c in stem).lower()
    out_name = f"pixelart_{safe_stem}_{mode}.json"
    size = [w, 1, h] if mode == "floor" else [w, h, 1]
    payload = json.dumps({
        "name": f"Resim: {stem} ({w}x{h})",
        "author": "DYTON Image2Build",
        "size": size,
        "blocks": blocks,
    }, separators=(",", ":"))

    dests = [
        os.path.expanduser("~/.local/share/horizon/schematics"),
        os.path.expanduser("~/.local/share/horizon/instances/horizon-m/schematics"),
    ]
    for d in dests:
        os.makedirs(d, exist_ok=True)
        with open(os.path.join(d, out_name), "w") as f:
            f.write(payload)

    print(f"[OK] {out_name} -> {w}x{h} ({mode}), {len(blocks)} blocks ({len(counts)} unique)")
    print("Top 5 blocks:", ", ".join(f"{k.replace('minecraft:','')} x{v}" for k, v in counts.most_common(5)))

if __name__ == "__main__":
    if len(sys.argv) < 2:
        print(__doc__)
        sys.exit(1)
    img = sys.argv[1]
    w = int(sys.argv[2]) if len(sys.argv) >= 3 and sys.argv[2].isdigit() else 48
    mode = "floor" if "floor" in sys.argv else "wall"
    dither = "--dither" in sys.argv
    convert(img, w, mode, dither)
