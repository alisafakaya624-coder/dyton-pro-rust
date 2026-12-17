#!/usr/bin/env python3
"""Generates 20 architectural & functional JSON schematics for DYTON PRO+ Auto Builder."""
import json, math, os, shutil

OUT_DIRS = [
    os.path.expanduser("~/.local/share/horizon/schematics"),
    os.path.expanduser("~/.local/share/horizon/instances/horizon-m/schematics"),
    os.path.join(os.path.dirname(os.path.dirname(os.path.abspath(__file__))), "assets", "schematics"),
]

class Blueprint:
    def __init__(self, name, author="DYTON PRO+"):
        self.name = name
        self.author = author
        self.cells = {}

    def set(self, x, y, z, block):
        if block is None:
            self.cells.pop((int(x), int(y), int(z)), None)
        else:
            if ":" not in block:
                block = f"minecraft:{block}"
            self.cells[(int(x), int(y), int(z))] = block

    def fill(self, x0, y0, z0, x1, y1, z1, block):
        for x in range(min(x0, x1), max(x0, x1) + 1):
            for y in range(min(y0, y1), max(y0, y1) + 1):
                for z in range(min(z0, z1), max(z0, z1) + 1):
                    self.set(x, y, z, block)

    def box_hollow(self, x0, y0, z0, x1, y1, z1, block):
        self.fill(x0, y0, z0, x1, y1, z1, block)
        if x1 - x0 >= 2 and y1 - y0 >= 2 and z1 - z0 >= 2:
            self.fill(x0 + 1, y0 + 1, z0 + 1, x1 - 1, y1 - 1, z1 - 1, None)

    def walls(self, x0, y0, z0, x1, y1, z1, block):
        for y in range(y0, y1 + 1):
            for x in range(x0, x1 + 1):
                self.set(x, y, z0, block)
                self.set(x, y, z1, block)
            for z in range(z0, z1 + 1):
                self.set(x0, y, z, block)
                self.set(x1, y, z, block)

    def to_json(self):
        if not self.cells:
            return "{}"
        minx = min(k[0] for k in self.cells)
        miny = min(k[1] for k in self.cells)
        minz = min(k[2] for k in self.cells)
        maxx = max(k[0] for k in self.cells)
        maxy = max(k[1] for k in self.cells)
        maxz = max(k[2] for k in self.cells)
        blocks = sorted(
            [[x - minx, y - miny, z - minz, b] for (x, y, z), b in self.cells.items()],
            key=lambda r: (r[1], r[0], r[2]),
        )
        return json.dumps({
            "name": self.name,
            "author": self.author,
            "size": [maxx - minx + 1, maxy - miny + 1, maxz - minz + 1],
            "blocks": blocks,
        }, separators=(",", ":"))

def build_modern_villa():
    bp = Blueprint("Modern Villa (2 Katli)")
    bp.fill(0, 0, 0, 12, 0, 10, "gray_concrete")
    bp.fill(1, 0, 1, 7, 0, 6, "oak_planks")
    # Pool
    bp.fill(8, 0, 1, 11, 0, 5, "water")
    # 1st floor
    bp.walls(0, 1, 0, 7, 4, 7, "white_concrete")
    bp.fill(2, 1, 0, 5, 3, 0, "glass_pane")
    bp.fill(7, 1, 2, 7, 3, 5, "glass_pane")
    bp.fill(0, 2, 2, 0, 3, 5, "glass_pane")
    bp.set(1, 1, 0, None); bp.set(1, 2, 0, None)
    bp.fill(0, 4, 0, 10, 4, 8, "white_concrete")
    # 2nd floor
    bp.walls(2, 5, 1, 9, 8, 7, "white_concrete")
    bp.fill(3, 5, 1, 8, 7, 1, "light_blue_stained_glass")
    bp.fill(2, 8, 1, 9, 8, 7, "gray_concrete")
    # Balcony fence & lanterns
    for x in range(0, 3):
        bp.set(x, 5, 0, "glass_pane")
    bp.set(0, 5, 0, "sea_lantern"); bp.set(10, 5, 0, "sea_lantern")
    bp.set(4, 1, 6, "crafting_table"); bp.set(5, 1, 6, "furnace"); bp.set(6, 1, 6, "chest")
    return bp

def build_medieval_house():
    bp = Blueprint("Ortacag Evi")
    bp.fill(0, 0, 0, 8, 0, 6, "cobblestone")
    bp.fill(1, 0, 1, 7, 0, 5, "spruce_planks")
    bp.walls(0, 1, 0, 8, 4, 6, "oak_planks")
    for cx in (0, 8):
        for cz in (0, 6):
            bp.fill(cx, 1, cz, cx, 4, cz, "oak_log")
    bp.fill(2, 2, 0, 3, 2, 0, "glass_pane")
    bp.fill(5, 2, 0, 6, 2, 0, "glass_pane")
    bp.fill(2, 2, 6, 6, 2, 6, "glass_pane")
    bp.set(4, 1, 0, None); bp.set(4, 2, 0, None)
    # Pitched roof
    for step in range(4):
        bp.fill(-1, 4 + step, step - 1, 9, 4 + step, step - 1, "spruce_planks")
        bp.fill(-1, 4 + step, 7 - step, 9, 4 + step, 7 - step, "spruce_planks")
    bp.fill(-1, 8, 3, 9, 8, 3, "spruce_slab")
    bp.fill(7, 1, 4, 7, 9, 4, "cobblestone")
    bp.set(4, 3, -1, "lantern")
    bp.set(1, 1, 5, "crafting_table"); bp.set(2, 1, 5, "furnace"); bp.set(3, 1, 5, "chest")
    return bp

def build_watchtower():
    bp = Blueprint("Gozetleme Kulesi")
    bp.walls(0, 0, 0, 4, 14, 4, "stone_bricks")
    for y in range(0, 15, 4):
        bp.fill(1, y, 1, 3, y, 3, "oak_planks")
        bp.set(2, y, 3, None)
    bp.fill(2, 1, 3, 2, 14, 3, "ladder[facing=north]")
    bp.set(2, 1, 0, None); bp.set(2, 2, 0, None)
    bp.fill(-1, 14, -1, 5, 14, 5, "stone_bricks")
    bp.set(2, 14, 3, None)
    for i in range(-1, 6, 2):
        bp.set(i, 15, -1, "stone_brick_wall"); bp.set(i, 15, 5, "stone_brick_wall")
        bp.set(-1, 15, i, "stone_brick_wall"); bp.set(5, 15, i, "stone_brick_wall")
    for cx in (-1, 5):
        for cz in (-1, 5):
            bp.set(cx, 16, cz, "lantern")
    return bp

def build_castle_keep():
    bp = Blueprint("Mini Kale ve Surlar")
    bp.fill(0, 0, 0, 10, 0, 10, "stone_bricks")
    bp.walls(0, 1, 0, 10, 6, 10, "stone_bricks")
    for x in range(0, 11, 2):
        bp.set(x, 7, 0, "stone_bricks"); bp.set(x, 7, 10, "stone_bricks")
    for z in range(0, 11, 2):
        bp.set(0, 7, z, "stone_bricks"); bp.set(10, 7, z, "stone_bricks")
    for cx in (0, 8):
        for cz in (0, 8):
            bp.walls(cx, 1, cz, cx + 2, 9, cz + 2, "cracked_stone_bricks")
            bp.set(cx + 1, 10, cz + 1, "lantern")
    bp.fill(4, 1, 0, 6, 3, 0, None)
    bp.set(3, 3, -1, "torch"); bp.set(7, 3, -1, "torch")
    bp.fill(3, 1, 3, 7, 4, 7, "oak_planks")
    bp.fill(4, 1, 4, 6, 3, 6, None)
    bp.set(5, 1, 3, None); bp.set(5, 2, 3, None)
    return bp

def build_pagoda():
    bp = Blueprint("Japon Pagodasi (3 Kat)")
    for tier in range(3):
        y0 = tier * 4
        r = 4 - tier
        bp.fill(4 - r, y0, 4 - r, 4 + r, y0, 4 + r, "dark_oak_planks")
        bp.walls(4 - r, y0 + 1, 4 - r, 4 + r, y0 + 3, 4 + r, "quartz_block")
        for cx in (4 - r, 4 + r):
            for cz in (4 - r, 4 + r):
                bp.fill(cx, y0 + 1, cz, cx, y0 + 3, cz, "dark_oak_log")
        bp.walls(3 - r, y0 + 3, 3 - r, 5 + r, y0 + 3, 5 + r, "red_nether_bricks")
        bp.set(3 - r, y0 + 2, 3 - r, "lantern")
        bp.set(5 + r, y0 + 2, 5 + r, "lantern")
    bp.fill(4, 12, 4, 4, 14, 4, "gold_block")
    bp.set(4, 1, 0, None); bp.set(4, 2, 0, None)
    return bp

def build_enchanting_room():
    bp = Blueprint("Buyu Odasi (Seviye 30)")
    bp.fill(0, 0, 0, 6, 0, 6, "deepslate_tiles")
    bp.fill(1, 0, 1, 5, 0, 5, "purple_carpet")
    for x in range(1, 6):
        bp.set(x, 1, 5, "bookshelf"); bp.set(x, 2, 5, "bookshelf")
    for z in range(1, 5):
        bp.set(1, 1, z, "bookshelf"); bp.set(1, 2, z, "bookshelf")
        bp.set(5, 1, z, "bookshelf"); bp.set(5, 2, z, "bookshelf")
    bp.set(3, 1, 3, "enchanting_table")
    bp.set(1, 1, 1, "amethyst_block"); bp.set(5, 1, 1, "amethyst_block")
    bp.set(1, 3, 1, "lantern"); bp.set(5, 3, 1, "lantern")
    bp.set(1, 3, 5, "lantern"); bp.set(5, 3, 5, "lantern")
    bp.set(3, 1, 0, None); bp.set(2, 1, 0, "grindstone"); bp.set(4, 1, 0, "anvil")
    return bp

def build_nether_shrine():
    bp = Blueprint("Nether Portal Tapinagi")
    bp.fill(0, 0, 0, 6, 0, 4, "polished_blackstone_bricks")
    bp.walls(1, 1, 2, 5, 5, 2, "obsidian")
    bp.set(1, 1, 2, "crying_obsidian"); bp.set(5, 1, 2, "crying_obsidian")
    bp.set(1, 5, 2, "crying_obsidian"); bp.set(5, 5, 2, "crying_obsidian")
    bp.fill(2, 2, 2, 4, 4, 2, None)
    bp.fill(0, 1, 0, 0, 4, 0, "polished_basalt")
    bp.fill(6, 1, 0, 6, 4, 0, "polished_basalt")
    bp.set(0, 5, 0, "soul_lantern"); bp.set(6, 5, 0, "soul_lantern")
    return bp

def build_storage_hall():
    bp = Blueprint("Dev Depo Salonu")
    bp.fill(0, 0, 0, 8, 0, 10, "stone_bricks")
    bp.walls(0, 1, 0, 8, 4, 10, "oak_planks")
    bp.fill(0, 4, 0, 8, 4, 10, "spruce_planks")
    for z in range(2, 9):
        for y in (1, 2, 3):
            bp.set(1, y, z, "chest"); bp.set(7, y, z, "chest")
    bp.set(4, 1, 9, "ender_chest"); bp.set(3, 1, 9, "anvil"); bp.set(5, 1, 9, "crafting_table")
    bp.set(4, 0, 5, "sea_lantern"); bp.set(4, 4, 5, "sea_lantern")
    bp.fill(3, 1, 0, 5, 2, 0, None)
    return bp

def build_greenhouse():
    bp = Blueprint("Cam Sera ve Tarla")
    bp.fill(0, 0, 0, 8, 0, 8, "farmland")
    bp.walls(0, 0, 0, 8, 0, 8, "stone_bricks")
    bp.fill(4, 0, 1, 4, 0, 7, "water")
    bp.walls(0, 1, 0, 8, 4, 8, "glass")
    for cx in (0, 8):
        for cz in (0, 8):
            bp.fill(cx, 1, cz, cx, 4, cz, "oak_log")
    bp.fill(1, 5, 1, 7, 5, 7, "glass")
    bp.set(4, 1, 0, None); bp.set(4, 2, 0, None)
    bp.set(4, 4, 4, "lantern")
    return bp

def build_bridge():
    bp = Blueprint("Kemerli Tas Kopru")
    for x in range(17):
        h = int(round(math.sin(x / 16.0 * math.pi) * 3.0))
        bp.fill(x, h, 0, x, h, 4, "oak_planks")
        bp.set(x, h, 0, "stone_bricks"); bp.set(x, h, 4, "stone_bricks")
        bp.set(x, h + 1, 0, "stone_brick_wall"); bp.set(x, h + 1, 4, "stone_brick_wall")
        if x % 4 == 0:
            bp.set(x, h + 2, 0, "lantern"); bp.set(x, h + 2, 4, "lantern")
    return bp

def build_pvp_arena():
    bp = Blueprint("PvP Duello Arenasi")
    r = 7
    for x in range(-r, r + 1):
        for z in range(-r, r + 1):
            d = math.hypot(x, z)
            if d <= r:
                bp.set(x, 0, z, "polished_deepslate" if (x + z) % 2 == 0 else "deepslate_tiles")
            if r - 0.8 <= d <= r + 0.4:
                bp.set(x, 1, z, "quartz_block")
                bp.set(x, 2, z, "quartz_pillar")
    for a in range(4):
        ang = a * math.pi / 2
        px, pz = int(round(math.cos(ang) * r)), int(round(math.sin(ang) * r))
        bp.set(px, 3, pz, "sea_lantern")
    return bp

def build_windmill():
    bp = Blueprint("Yel Degirmeni")
    bp.walls(0, 0, 0, 4, 10, 4, "white_wool")
    bp.walls(0, 0, 0, 4, 3, 4, "cobblestone")
    bp.fill(0, 11, 0, 4, 11, 4, "spruce_planks")
    bp.set(2, 12, 2, "spruce_planks")
    bp.set(2, 8, -1, "oak_log")
    for i in range(1, 6):
        bp.set(2 + i, 8, -1, "oak_fence"); bp.set(2 + i, 7, -1, "white_wool")
        bp.set(2 - i, 8, -1, "oak_fence"); bp.set(2 - i, 9, -1, "white_wool")
        bp.set(2, 8 + i, -1, "oak_fence"); bp.set(3, 8 + i, -1, "white_wool")
        bp.set(2, 8 - i, -1, "oak_fence"); bp.set(1, 8 - i, -1, "white_wool")
    return bp

def build_lighthouse():
    bp = Blueprint("Deniz Feneri")
    for y in range(18):
        col = "red_concrete" if (y // 3) % 2 == 0 else "white_concrete"
        bp.walls(0, y, 0, 4, y, 4, col)
    bp.walls(0, 18, 0, 4, 20, 4, "glass")
    bp.fill(1, 18, 1, 3, 20, 3, "sea_lantern")
    bp.fill(0, 21, 0, 4, 21, 4, "red_concrete")
    bp.set(2, 1, 0, None); bp.set(2, 2, 0, None)
    return bp

def build_pyramid():
    bp = Blueprint("Col Piramidi")
    for y in range(7):
        bp.walls(y, y, y, 12 - y, y, 12 - y, "sandstone")
    bp.fill(0, 0, 0, 12, 0, 12, "cut_sandstone")
    bp.set(6, 1, 0, None); bp.set(6, 2, 0, None)
    bp.set(6, 1, 6, "chest"); bp.set(5, 1, 6, "gold_block"); bp.set(7, 1, 6, "gold_block")
    return bp

def build_igloo():
    bp = Blueprint("Kuzey Iglosu")
    for x in range(-3, 4):
        for y in range(0, 4):
            for z in range(-3, 4):
                d = math.sqrt(x*x + y*y + z*z)
                if 2.2 <= d <= 3.3:
                    bp.set(x, y, z, "snow_block")
    bp.fill(-2, 0, -2, 2, 0, 2, "red_carpet")
    bp.set(0, 1, -3, None); bp.set(0, 2, -3, None)
    bp.set(0, 1, 2, "furnace"); bp.set(1, 1, 2, "crafting_table"); bp.set(-1, 1, 2, "torch")
    return bp

def build_mob_grinder():
    bp = Blueprint("Mob XP Kulesi")
    bp.walls(4, 0, 4, 6, 16, 6, "cobblestone")
    bp.fill(5, 0, 5, 5, 16, 5, None)
    bp.set(5, 1, 4, None)
    bp.box_hollow(0, 16, 0, 10, 20, 10, "cobblestone")
    bp.set(5, 16, 5, None)
    bp.fill(5, 17, 1, 5, 17, 4, "water")
    bp.fill(5, 17, 6, 5, 17, 9, "water")
    bp.fill(1, 17, 5, 4, 17, 5, "water")
    bp.fill(6, 17, 5, 9, 17, 5, "water")
    return bp

def build_trading_hall():
    bp = Blueprint("Koylu Ticaret Salonu")
    bp.fill(0, 0, 0, 12, 0, 6, "stone_bricks")
    bp.walls(0, 1, 0, 12, 3, 6, "oak_planks")
    bp.fill(0, 4, 0, 12, 4, 6, "spruce_planks")
    for x in range(1, 12, 2):
        bp.fill(x, 1, 1, x, 3, 1, "stone_bricks")
        bp.set(x + 1, 1, 2, "lectern")
        bp.set(x + 1, 3, 2, "glowstone")
    bp.set(0, 1, 3, None); bp.set(0, 2, 3, None)
    return bp

def build_smelter():
    bp = Blueprint("Super Firin Istasyonu")
    bp.fill(0, 0, 0, 8, 0, 4, "stone_bricks")
    for x in range(1, 8):
        bp.set(x, 1, 3, "chest")
        bp.set(x, 2, 3, "hopper[facing=down]")
        bp.set(x, 3, 3, "blast_furnace" if x % 2 == 0 else "furnace")
        bp.set(x, 4, 3, "hopper[facing=down]")
        bp.set(x, 5, 3, "chest")
    bp.set(0, 1, 3, "crafting_table"); bp.set(8, 1, 3, "barrel")
    return bp

def build_treehouse():
    bp = Blueprint("Agac Evi")
    bp.fill(3, 0, 3, 4, 6, 4, "oak_log")
    bp.fill(0, 6, 0, 7, 6, 7, "oak_planks")
    bp.walls(0, 7, 0, 7, 10, 7, "oak_planks")
    bp.fill(2, 8, 0, 5, 9, 0, "glass_pane")
    bp.fill(2, 8, 7, 5, 9, 7, "glass_pane")
    bp.fill(-1, 11, -1, 8, 12, 8, "oak_leaves")
    bp.fill(1, 13, 1, 6, 13, 6, "oak_leaves")
    bp.fill(3, 1, 2, 3, 6, 2, "ladder[facing=north]")
    return bp

def build_obsidian_vault():
    bp = Blueprint("Obsidyen Hazine Kasasi")
    bp.box_hollow(0, 0, 0, 6, 4, 6, "obsidian")
    bp.set(3, 1, 0, None); bp.set(3, 2, 0, None)
    bp.set(3, 1, 5, "ender_chest")
    bp.set(1, 1, 5, "chest"); bp.set(5, 1, 5, "chest")
    bp.set(3, 3, 3, "sea_lantern")
    return bp

GENERATORS = [
    ("modern_villa.json", build_modern_villa),
    ("medieval_house.json", build_medieval_house),
    ("watchtower.json", build_watchtower),
    ("castle_keep.json", build_castle_keep),
    ("japanese_pagoda.json", build_pagoda),
    ("enchanting_room.json", build_enchanting_room),
    ("nether_portal_shrine.json", build_nether_shrine),
    ("storage_hall.json", build_storage_hall),
    ("glass_greenhouse.json", build_greenhouse),
    ("bridge_arched.json", build_bridge),
    ("pvp_arena_ring.json", build_pvp_arena),
    ("windmill.json", build_windmill),
    ("lighthouse.json", build_lighthouse),
    ("desert_pyramid.json", build_pyramid),
    ("igloo_base.json", build_igloo),
    ("mob_grinder_tower.json", build_mob_grinder),
    ("trading_hall.json", build_trading_hall),
    ("smelter_station.json", build_smelter),
    ("treehouse_pod.json", build_treehouse),
    ("obsidian_vault.json", build_obsidian_vault),
]

for d in OUT_DIRS:
    os.makedirs(d, exist_ok=True)

for fname, fn in GENERATORS:
    bp = fn()
    data = bp.to_json()
    for d in OUT_DIRS:
        with open(os.path.join(d, fname), "w") as f:
            f.write(data)
    print(f"OK {fname}: {bp.name} ({len(bp.cells)} blocks)")
