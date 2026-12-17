#!/usr/bin/env python3
"""DYTON PRO+ — Giant 3D Neon Text/Logo Statue Generator -> Minecraft Schematic.

Usage:
  python3 scripts/text_to_schematic.py "DYTON" [block=diamond_block] [back=obsidian]
"""
import json, os, sys

FONT = {
    "A":["01110","10001","10001","11111","10001","10001","10001"],
    "B":["11110","10001","10001","11110","10001","10001","11110"],
    "C":["01111","10000","10000","10000","10000","10000","01111"],
    "D":["11110","10001","10001","10001","10001","10001","11110"],
    "E":["11111","10000","10000","11110","10000","10000","11111"],
    "F":["11111","10000","10000","11110","10000","10000","10000"],
    "G":["01111","10000","10000","10111","10001","10001","01110"],
    "H":["10001","10001","10001","11111","10001","10001","10001"],
    "I":["01110","00100","00100","00100","00100","00100","01110"],
    "J":["00111","00010","00010","00010","10010","10010","01100"],
    "K":["10001","10010","10100","11000","10100","10010","10001"],
    "L":["10000","10000","10000","10000","10000","10000","11111"],
    "M":["10001","11011","10101","10101","10001","10001","10001"],
    "N":["10001","11001","10101","10011","10001","10001","10001"],
    "O":["01110","10001","10001","10001","10001","10001","01110"],
    "P":["11110","10001","10001","11110","10000","10000","10000"],
    "R":["11110","10001","10001","11110","10100","10010","10001"],
    "S":["01111","10000","10000","01110","00001","00001","11110"],
    "T":["11111","00100","00100","00100","00100","00100","00100"],
    "U":["10001","10001","10001","10001","10001","10001","01110"],
    "V":["10001","10001","10001","10001","10001","01010","00100"],
    "W":["10001","10001","10001","10101","10101","11011","10001"],
    "X":["10001","10001","01010","00100","01010","10001","10001"],
    "Y":["10001","10001","01010","00100","00100","00100","00100"],
    "Z":["11111","00001","00010","00100","01000","10000","11111"],
    "+":["00000","00100","00100","11111","00100","00100","00000"],
    " ":["000","000","000","000","000","000","000"],
}

def build_text(text, front="diamond_block", back="obsidian", glow="sea_lantern"):
    text = text.upper()
    blocks = []
    cx = 0
    for ch in text:
        glyph = FONT.get(ch, FONT[" "])
        gw = len(glyph[0])
        for row_i, row in enumerate(glyph):
            y = 6 - row_i
            for col_i, bit in enumerate(row):
                if bit == "1":
                    blocks.append([cx + col_i, y, 0, f"minecraft:{front}"])
                    blocks.append([cx + col_i, y, 1, f"minecraft:{glow}" if row_i == 3 else f"minecraft:{back}"])
        cx += gw + 1
    blocks.sort(key=lambda r: (r[1], r[0], r[2]))
    safe = "".join(c if c.isalnum() else "_" for c in text.lower()).strip("_") or "logo"
    out_name = f"text3d_{safe}.json"
    payload = json.dumps({"name": f"3B Yazi: {text}", "author": "DYTON Text2Build", "size": [max(1, cx), 7, 2], "blocks": blocks}, separators=(",", ":"))
    for d in (os.path.expanduser("~/.local/share/horizon/schematics"), os.path.expanduser("~/.local/share/horizon/instances/horizon-m/schematics")):
        os.makedirs(d, exist_ok=True)
        with open(os.path.join(d, out_name), "w") as f:
            f.write(payload)
    print(f"[OK] {out_name} -> {cx}x7x2, {len(blocks)} blocks")

if __name__ == "__main__":
    txt = sys.argv[1] if len(sys.argv) >= 2 else "DYTON+"
    fblk = sys.argv[2] if len(sys.argv) >= 3 else "diamond_block"
    bblk = sys.argv[3] if len(sys.argv) >= 4 else "obsidian"
    build_text(txt, fblk, bblk)
