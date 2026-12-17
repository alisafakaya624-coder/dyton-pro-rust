#!/usr/bin/env python3
"""DYTON PRO+ — 3D .OBJ Model Voxelizer (Blender/3D Model -> Minecraft Schematic).

Zero external dependencies! Converts any Wavefront `.obj` 3D mesh into a Minecraft `.json`
blueprint ready for `/dy build gui` (with optional `--hollow` shell to save blocks).

Usage:
  python3 scripts/obj_to_schematic.py model.obj [max_height=32] [block=quartz_block] [--hollow]
"""
import json, math, os, sys

def load_obj(path):
    verts, faces = [], []
    with open(path, "r", errors="ignore") as f:
        for line in f:
            if line.startswith("v "):
                p = line.split()
                if len(p) >= 4:
                    verts.append((float(p[1]), float(p[2]), float(p[3])))
            elif line.startswith("f "):
                idx = [int(tok.split("/")[0]) - 1 for tok in line.split()[1:] if tok]
                for i in range(1, len(idx) - 1):
                    if 0 <= idx[0] < len(verts) and 0 <= idx[i] < len(verts) and 0 <= idx[i+1] < len(verts):
                        faces.append((idx[0], idx[i], idx[i+1]))
    return verts, faces

def sample_triangle(a, b, c, voxels):
    ab = math.dist(a, b); bc = math.dist(b, c); ca = math.dist(c, a)
    steps = max(2, int(math.ceil(max(ab, bc, ca) * 2.0)))
    for i in range(steps + 1):
        u = i / steps
        for j in range(steps - i + 1):
            v = j / steps
            w = 1.0 - u - v
            x = int(round(a[0]*u + b[0]*v + c[0]*w))
            y = int(round(a[1]*u + b[1]*v + c[1]*w))
            z = int(round(a[2]*u + b[2]*v + c[2]*w))
            voxels.add((x, y, z))

def voxelize(path, max_h=32, block="quartz_block", hollow=True):
    if ":" not in block:
        block = f"minecraft:{block}"
    verts, faces = load_obj(path)
    if not verts or not faces:
        raise SystemExit("OBJ file has no vertices/faces.")
    xs, ys, zs = [v[0] for v in verts], [v[1] for v in verts], [v[2] for v in verts]
    span = max(max(xs)-min(xs), max(ys)-min(ys), max(zs)-min(zs), 1e-6)
    scale = (max_h - 1) / span
    mx, my, mz = min(xs), min(ys), min(zs)
    sverts = [((v[0]-mx)*scale, (v[1]-my)*scale, (v[2]-mz)*scale) for v in verts]
    voxels = set()
    for i0, i1, i2 in faces:
        sample_triangle(sverts[i0], sverts[i1], sverts[i2], voxels)
    if hollow and len(voxels) > 200:
        shell = set()
        for (x, y, z) in voxels:
            if any((x+dx, y+dy, z+dz) not in voxels for dx, dy, dz in ((1,0,0),(-1,0,0),(0,1,0),(0,-1,0),(0,0,1),(0,0,-1))):
                shell.add((x, y, z))
        voxels = shell
    blocks = sorted([[x, y, z, block] for (x, y, z) in voxels], key=lambda r: (r[1], r[0], r[2]))
    sx = max(b[0] for b in blocks) + 1
    sy = max(b[1] for b in blocks) + 1
    sz = max(b[2] for b in blocks) + 1
    stem = os.path.splitext(os.path.basename(path))[0]
    safe = "".join(c if (c.isalnum() or c in "_-") else "_" for c in stem).lower()
    out_name = f"3dmesh_{safe}.json"
    payload = json.dumps({"name": f"3D Model: {stem}", "author": "DYTON OBJ2Build", "size": [sx, sy, sz], "blocks": blocks}, separators=(",", ":"))
    for d in (os.path.expanduser("~/.local/share/horizon/schematics"), os.path.expanduser("~/.local/share/horizon/instances/horizon-m/schematics")):
        os.makedirs(d, exist_ok=True)
        with open(os.path.join(d, out_name), "w") as f:
            f.write(payload)
    print(f"[OK] {out_name} -> {sx}x{sy}x{sz}, {len(blocks)} blocks ({block})")

if __name__ == "__main__":
    if len(sys.argv) < 2:
        print(__doc__); sys.exit(1)
    p = sys.argv[1]
    h = int(sys.argv[2]) if len(sys.argv) >= 3 and sys.argv[2].isdigit() else 32
    blk = sys.argv[3] if len(sys.argv) >= 4 and not sys.argv[3].startswith("--") else "quartz_block"
    voxelize(p, h, blk, "--hollow" in sys.argv or True)
