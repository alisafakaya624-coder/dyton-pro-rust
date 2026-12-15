#!/usr/bin/env python3
"""
DYTON PRO+ v2.1 — Realistic Smooth High-Detail 3D Quad Mesh Generator (Blender 5.3.0)
Run via: /home/alisafakaya/.local/bin/blender --background --python scripts/build_blender_vfx.py

Drops blocky Minecraft cubes in favor of true smooth organic 3D curved quad meshes:
  - Curved concave woven bamboo/straw conical kasa hat with twine rings & turned finial
  - Anatomically arched feathered avian/demon/cyber wings with tapered curved feather blades
  - Smooth spherical ethereal spirit companion with glossy eyes, halo & swept gossamer wings
  - Smooth circular 3D golden torus halo & curved jeweled royal crown with velvet cap
  - Organic spiral-tapered ridged demon horns, sculpted contoured cat ears, curved wrap-around visor
  - Smooth banded UV-sphere Saturn with concentric Cassini-gap icy ring system

Exports:
  1. assets/dyton_vfx_models.blend  (Full realistic Blender scene with studio lighting)
  2. assets/vfx_preview.png         (Cycles rendered realism preview)
  3. src/features/vfx_models.rs     (Exact smooth MeshQuad arrays with outward normals & baked AO)
"""

import math
import os
import bpy
import bmesh
from mathutils import Vector

ROOT = os.path.abspath(os.path.join(os.path.dirname(__file__), ".."))
ASSETS_DIR = os.path.join(ROOT, "assets")
os.makedirs(ASSETS_DIR, exist_ok=True)
BLEND_OUT = os.path.join(ASSETS_DIR, "dyton_vfx_models.blend")
PREVIEW_OUT = os.path.join(ASSETS_DIR, "vfx_preview.png")
RUST_OUT = os.path.join(ROOT, "src", "features", "vfx_models.rs")

bpy.ops.wm.read_factory_settings(use_empty=True)
scene = bpy.context.scene
scene.unit_settings.system = 'METRIC'
scene.unit_settings.scale_length = 1.0

TAU = math.tau

# Material slot indices exported as `MeshQuad.mat`:
# 0 = Primary (woven bamboo straw, ivory feather, brushed gold, pearl spirit)
# 1 = Secondary (toasted reed weave, covert plume, shaded silk cloak, cream equator)
# 2 = Trim / Structural (dark walnut rim, wing bone/arm, crimson velvet, charcoal keratin)
# 3 = Accent (crimson lacquer finial, ruby gem, golden feather tip, soft pink inner ear, ember tip)
# 4 = Glossy Dark (wet obsidian eyes, horn base, dark plush fur, matte gunmetal frame)
# 5 = Emissive / Specular (white eye gleam, sapphire gem, cyan HUD arc, spirit lantern core)
# 6 = Translucent (iridescent gossamer spirit wings, smoked reflective visor glass, icy saturn rings)


def v_sub(a, b):
    return (a[0] - b[0], a[1] - b[1], a[2] - b[2])


def v_cross(a, b):
    return (
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    )


def v_dot(a, b):
    return a[0] * b[0] + a[1] * b[1] + a[2] * b[2]


def v_norm(v):
    l = math.sqrt(v[0] * v[0] + v[1] * v[1] + v[2] * v[2])
    if l < 1e-8:
        return (0.0, 1.0, 0.0)
    return (v[0] / l, v[1] / l, v[2] / l)


def make_quad(v0, v1, v2, v3, mat, ao=1.0, outward_hint=None):
    """Creates a verified CCW outward-facing MeshQuad tuple `(v0, v1, v2, v3, normal, mat, ao)`."""
    e1 = v_sub(v1, v0)
    e2 = v_sub(v3, v0)
    n = v_norm(v_cross(e1, e2))
    # Fallback diagonal if v0/v1 degenerate (e.g. near sphere pole)
    if v_dot(n, n) < 0.5:
        n = v_norm(v_cross(v_sub(v2, v1), v_sub(v3, v1)))
    if outward_hint is not None and v_dot(n, outward_hint) < 0.0:
        v0, v1, v2, v3 = v0, v3, v2, v1
        n = (-n[0], -n[1], -n[2])
    return (v0, v1, v2, v3, n, int(mat), float(ao))


def add_uv_sphere(out, center, rx, ry, rz, segs, rings, mat_fn, ao_fn=None):
    """Generates a smooth closed UV-sphere quad mesh centered at `center` (Y-up)."""
    cx, cy, cz = center
    eps = 0.045  # tiny polar cap avoids degenerate zero-area quads
    for j in range(rings):
        t0 = j / rings
        t1 = (j + 1) / rings
        phi0 = -math.pi * 0.5 + eps + (math.pi - 2 * eps) * t0
        phi1 = -math.pi * 0.5 + eps + (math.pi - 2 * eps) * t1
        phi_mid = 0.5 * (phi0 + phi1)
        y0, r0 = math.sin(phi0), math.cos(phi0)
        y1, r1 = math.sin(phi1), math.cos(phi1)
        for i in range(segs):
            a0 = (i / segs) * TAU
            a1 = ((i + 1) / segs) * TAU
            a_mid = 0.5 * (a0 + a1)
            p00 = (cx + rx * r0 * math.cos(a0), cy + ry * y0, cz + rz * r0 * math.sin(a0))
            p10 = (cx + rx * r0 * math.cos(a1), cy + ry * y0, cz + rz * r0 * math.sin(a1))
            p11 = (cx + rx * r1 * math.cos(a1), cy + ry * y1, cz + rz * r1 * math.sin(a1))
            p01 = (cx + rx * r1 * math.cos(a0), cy + ry * y1, cz + rz * r1 * math.sin(a0))
            hint = (math.cos(phi_mid) * math.cos(a_mid), math.sin(phi_mid), math.cos(phi_mid) * math.sin(a_mid))
            mat = mat_fn(j, i, t0, t1, a_mid)
            ao = ao_fn(phi_mid, a_mid) if ao_fn else (0.86 + 0.14 * (math.sin(phi_mid) * 0.5 + 0.5))
            out.append(make_quad(p00, p10, p11, p01, mat, ao, outward_hint=hint))


def add_torus(out, center, major_r, minor_r, maj_segs, min_segs, mat_fn):
    """Generates a smooth closed circular 3D torus (Y-up)."""
    cx, cy, cz = center
    for i in range(maj_segs):
        u0 = (i / maj_segs) * TAU
        u1 = ((i + 1) / maj_segs) * TAU
        u_mid = 0.5 * (u0 + u1)
        for j in range(min_segs):
            v0_a = (j / min_segs) * TAU
            v1_a = ((j + 1) / min_segs) * TAU
            v_mid = 0.5 * (v0_a + v1_a)

            def pt(u, va):
                rr = major_r + minor_r * math.cos(va)
                return (cx + rr * math.cos(u), cy + minor_r * math.sin(va), cz + rr * math.sin(u))

            p00 = pt(u0, v0_a)
            p10 = pt(u1, v0_a)
            p11 = pt(u1, v1_a)
            p01 = pt(u0, v1_a)
            hint = (math.cos(v_mid) * math.cos(u_mid), math.sin(v_mid), math.cos(v_mid) * math.sin(u_mid))
            mat = mat_fn(i, j, v_mid)
            ao = 0.88 + 0.12 * (math.sin(v_mid) * 0.5 + 0.5)
            out.append(make_quad(p00, p10, p11, p01, mat, ao, outward_hint=hint))


def gen_realistic_china_hat():
    """
    Smooth concave woven bamboo/straw Japanese/Chinese Kasa hat!
    28 radial segments, 6 curved profile rings + subtle underside brim + dark walnut edge binding
    + dark woven head-crown band + smoothly turned crimson silk/lacquer finial.
    """
    quads = []
    segs = 28
    # Curved concave kasa profile: (radius, y, mat_above, ao)
    profile = [
        (0.500, 0.000, 2, 0.90),  # outer walnut-bound rim edge
        (0.478, 0.018, 0, 0.94),  # woven golden bamboo outer brim
        (0.395, 0.072, 1, 0.96),  # toasted woven reed band
        (0.305, 0.135, 0, 0.98),  # bamboo mid cone
        (0.220, 0.200, 2, 0.97),  # dark silk/lacquer decorative collar ring
        (0.195, 0.220, 1, 0.99),  # upper reed weave
        (0.105, 0.282, 0, 1.00),  # upper bamboo crown
        (0.032, 0.322, 3, 1.00),  # crimson lacquer finial base
    ]
    # Top smooth curved dome surface
    for k in range(len(profile) - 1):
        r0, y0, mat_k, ao0 = profile[k]
        r1, y1, _, ao1 = profile[k + 1]
        ao = 0.5 * (ao0 + ao1)
        for i in range(segs):
            a0 = (i / segs) * TAU
            a1 = ((i + 1) / segs) * TAU
            a_mid = 0.5 * (a0 + a1)
            p00 = (r0 * math.cos(a0), y0, r0 * math.sin(a0))
            p10 = (r0 * math.cos(a1), y0, r0 * math.sin(a1))
            p11 = (r1 * math.cos(a1), y1, r1 * math.sin(a1))
            p01 = (r1 * math.cos(a0), y1, r1 * math.sin(a0))
            # Subtle radial bamboo rib weave alternation on straw tiers
            mat = mat_k
            if mat_k in (0, 1) and (i % 4 == 0):
                mat = 1 if mat_k == 0 else 0
            hint = (math.cos(a_mid) * 0.55, 0.85, math.sin(a_mid) * 0.55)
            quads.append(make_quad(p00, p10, p11, p01, mat, ao, outward_hint=hint))

    # Underside curved brim (shaded darker AO so looking up under the hat looks real!)
    under_profile = [
        (0.500, 0.000),
        (0.470, -0.008),
        (0.350, 0.045),
        (0.245, 0.095),
    ]
    for k in range(len(under_profile) - 1):
        r0, y0 = under_profile[k]
        r1, y1 = under_profile[k + 1]
        for i in range(segs):
            a0 = (i / segs) * TAU
            a1 = ((i + 1) / segs) * TAU
            a_mid = 0.5 * (a0 + a1)
            p00 = (r0 * math.cos(a0), y0, r0 * math.sin(a0))
            p10 = (r0 * math.cos(a1), y0, r0 * math.sin(a1))
            p11 = (r1 * math.cos(a1), y1, r1 * math.sin(a1))
            p01 = (r1 * math.cos(a0), y1, r1 * math.sin(a0))
            mat = 2 if k == 0 else 1
            hint = (math.cos(a_mid) * 0.25, -0.95, math.sin(a_mid) * 0.25)
            quads.append(make_quad(p00, p10, p11, p01, mat, 0.72 + k * 0.04, outward_hint=hint))

    # Inner dark walnut head-fitting ring (sits cleanly on top of head with zero floating gap)
    for i in range(16):
        a0 = (i / 16) * TAU
        a1 = ((i + 1) / 16) * TAU
        a_mid = 0.5 * (a0 + a1)
        rc = 0.248
        p00 = (rc * math.cos(a0), -0.040, rc * math.sin(a0))
        p10 = (rc * math.cos(a1), -0.040, rc * math.sin(a1))
        p11 = (rc * math.cos(a1), 0.095, rc * math.sin(a1))
        p01 = (rc * math.cos(a0), 0.095, rc * math.sin(a0))
        hint = (math.cos(a_mid), 0.0, math.sin(a_mid))
        quads.append(make_quad(p00, p10, p11, p01, 2, 0.76, outward_hint=hint))

    # Turned smooth crimson silk/lacquer top finial bead
    add_uv_sphere(quads, (0.0, 0.342, 0.0), 0.042, 0.036, 0.042, 10, 4, lambda *_: 3)
    return quads


def gen_realistic_wing_right():
    """
    Anatomically sculpted curved realistic avian/angel/demon/cyber right wing (+X)!
    Includes:
      - Smooth arched leading-edge wing bone/arm (mat=2)
      - 9 curved, pointed, cambered primary flight feathers fanning gracefully outward & down (mat=0 + mat=3 tips)
      - 6 layered soft upper covert feathers overlapping the shoulder arch (mat=1)
    Every feather is a smooth tapered 3D curved blade with upper & lower faces!
    """
    quads = []

    def add_feather_blade(root, tip, width_root, width_mid, droop_z, thickness, mat_base, mat_tip, ao_base):
        # 3-segment smooth curved tapered feather: root -> mid1 -> mid2 -> sharp tip
        dx = tip[0] - root[0]
        dy = tip[1] - root[1]
        dz = tip[2] - root[2]
        # Perpendicular width direction roughly in XY plane (rotated 90 deg from feather axis)
        ax_len = math.sqrt(dx * dx + dy * dy + dz * dz) + 1e-6
        ux, uy, uz = dx / ax_len, dy / ax_len, dz / ax_len
        # Cross with Z to get feather blade width vector
        wx, wy, wz = v_norm(v_cross((ux, uy, uz), (0.0, 0.0, 1.0)))
        # Blade surface normal (roughly +Z/-Z cambered)
        nx, ny, nz = v_norm(v_cross((ux, uy, uz), (wx, wy, wz)))
        if nz < 0.0:
            nx, ny, nz = -nx, -ny, -nz

        ts = [0.0, 0.35, 0.72, 1.0]
        ws = [width_root, width_mid, width_mid * 0.62, 0.008]
        # Camber curve along feather length (graceful arch)
        pts_l_top, pts_r_top, pts_l_bot, pts_r_bot = [], [], [], []
        for t, w in zip(ts, ws):
            arch_z = -math.sin(t * math.pi) * droop_z - (t * t) * (droop_z * 0.55)
            arch_y = -t * t * 0.055
            cx = root[0] + dx * t
            cy = root[1] + dy * t + arch_y
            cz = root[2] + dz * t + arch_z
            th = thickness * (1.0 - t * 0.72)
            pts_l_top.append((cx - wx * w + nx * th, cy - wy * w + ny * th, cz - wz * w + nz * th))
            pts_r_top.append((cx + wx * w + nx * th, cy + wy * w + ny * th, cz + wz * w + nz * th))
            pts_l_bot.append((cx - wx * w - nx * th, cy - wy * w - ny * th, cz - wz * w - nz * th))
            pts_r_bot.append((cx + wx * w - nx * th, cy + wy * w - ny * th, cz + wz * w - nz * th))

        for s in range(3):
            mat = mat_tip if s == 2 else mat_base
            ao = min(1.0, ao_base + s * 0.04)
            # Front/outer face (+n)
            quads.append(make_quad(pts_l_top[s], pts_r_top[s], pts_r_top[s + 1], pts_l_top[s + 1], mat, ao, outward_hint=(nx, ny, nz)))
            # Back/inner face (-n)
            quads.append(make_quad(pts_r_bot[s], pts_l_bot[s], pts_l_bot[s + 1], pts_r_bot[s + 1], mat, ao * 0.88, outward_hint=(-nx, -ny, -nz)))

    # 1. Sculpted Arched Wing Leading-Edge Arm (shoulder -> wrist -> wingtip bow)
    arm_pts = [
        (0.05,  0.04, -0.02, 0.042),
        (0.24,  0.22, -0.07, 0.048),
        (0.52,  0.34, -0.13, 0.042),
        (0.84,  0.32, -0.19, 0.032),
        (1.12,  0.20, -0.26, 0.018),
    ]
    arm_sides = 6
    for k in range(len(arm_pts) - 1):
        x0, y0, z0, r0 = arm_pts[k]
        x1, y1, z1, r1 = arm_pts[k + 1]
        for s in range(arm_sides):
            a0 = (s / arm_sides) * TAU
            a1 = ((s + 1) / arm_sides) * TAU
            am = 0.5 * (a0 + a1)
            p00 = (x0, y0 + r0 * math.cos(a0), z0 + r0 * math.sin(a0))
            p10 = (x1, y1 + r1 * math.cos(a0), z1 + r1 * math.sin(a0))
            p11 = (x1, y1 + r1 * math.cos(a1), z1 + r1 * math.sin(a1))
            p01 = (x0, y0 + r0 * math.cos(a1), z0 + r0 * math.sin(a1))
            hint = (0.0, math.cos(am), math.sin(am))
            quads.append(make_quad(p00, p10, p11, p01, 2, 0.90, outward_hint=hint))

    # 2. Primary Long Flight Feathers (fanning gracefully from wing arch down & out!)
    primaries = [
        # (root, tip, w_root, w_mid, droop_z)
        ((0.78, 0.30, -0.18), (1.34,  0.26, -0.30), 0.046, 0.058, 0.055),
        ((0.68, 0.31, -0.16), (1.28,  0.10, -0.28), 0.048, 0.062, 0.060),
        ((0.58, 0.30, -0.14), (1.16, -0.06, -0.26), 0.048, 0.062, 0.062),
        ((0.48, 0.27, -0.12), (1.02, -0.22, -0.24), 0.046, 0.060, 0.060),
        ((0.39, 0.22, -0.10), (0.87, -0.36, -0.22), 0.045, 0.058, 0.055),
        ((0.30, 0.17, -0.08), (0.72, -0.49, -0.19), 0.044, 0.055, 0.050),
        ((0.22, 0.12, -0.06), (0.58, -0.59, -0.16), 0.042, 0.052, 0.045),
        ((0.15, 0.07, -0.04), (0.44, -0.66, -0.13), 0.038, 0.048, 0.040),
        ((0.10, 0.03, -0.03), (0.31, -0.69, -0.10), 0.034, 0.042, 0.035),
    ]
    for idx, (root, tip, wr, wm, dz) in enumerate(primaries):
        ao = 0.86 + (1.0 - idx / len(primaries)) * 0.10
        add_feather_blade(root, tip, wr, wm, dz, 0.016, 0, 3, ao)

    # 3. Secondary Upper Covert Feathers (layered slightly proud on front & back for lush 3D plumage!)
    coverts = [
        ((0.62, 0.32, -0.14), (0.98,  0.14, -0.21), 0.044, 0.054, 0.035),
        ((0.50, 0.30, -0.11), (0.84,  0.00, -0.18), 0.044, 0.054, 0.035),
        ((0.38, 0.25, -0.08), (0.68, -0.12, -0.15), 0.042, 0.052, 0.032),
        ((0.27, 0.19, -0.06), (0.54, -0.24, -0.12), 0.040, 0.048, 0.030),
        ((0.18, 0.13, -0.04), (0.40, -0.34, -0.09), 0.038, 0.045, 0.028),
        ((0.11, 0.07, -0.03), (0.28, -0.40, -0.07), 0.034, 0.040, 0.025),
    ]
    for idx, (root, tip, wr, wm, dz) in enumerate(coverts):
        ao = 0.88 + (1.0 - idx / len(coverts)) * 0.08
        add_feather_blade(root, tip, wr, wm, dz, 0.020, 1, 0, ao)

    return quads


def gen_realistic_halo():
    """Smooth circular 3D brushed-gold torus halo (24 major x 6 minor = 144 quads)."""
    quads = []
    add_torus(
        quads,
        center=(0.0, 0.0, 0.0),
        major_r=0.31,
        minor_r=0.026,
        maj_segs=24,
        min_segs=6,
        mat_fn=lambda _i, j, _vm: 5 if j in (1, 2) else 0,
    )
    return quads


def gen_realistic_crown():
    """Smooth circular royal gold crown with curved spires, domed crimson velvet cap & faceted gems."""
    quads = []
    segs = 24
    r_base = 0.268
    r_top = 0.292
    # 1. Smooth flared gold circlet band (outer + inner surface)
    for i in range(segs):
        a0 = (i / segs) * TAU
        a1 = ((i + 1) / segs) * TAU
        am = 0.5 * (a0 + a1)
        # Crown rim undulates gracefully with 8 gothic points!
        h0 = 0.095 + 0.068 * max(0.0, math.cos(a0 * 4.0)) ** 1.6
        h1 = 0.095 + 0.068 * max(0.0, math.cos(a1 * 4.0)) ** 1.6
        p00 = (r_base * math.cos(a0), 0.0, r_base * math.sin(a0))
        p10 = (r_base * math.cos(a1), 0.0, r_base * math.sin(a1))
        p11 = (r_top * math.cos(a1), h1, r_top * math.sin(a1))
        p01 = (r_top * math.cos(a0), h0, r_top * math.sin(a0))
        hint = (math.cos(am), 0.12, math.sin(am))
        quads.append(make_quad(p00, p10, p11, p01, 0, 0.96, outward_hint=hint))
        # Inner band wall
        r_in0 = r_base - 0.022
        r_in1 = r_top - 0.024
        q00 = (r_in0 * math.cos(a0), 0.0, r_in0 * math.sin(a0))
        q10 = (r_in0 * math.cos(a1), 0.0, r_in0 * math.sin(a1))
        q11 = (r_in1 * math.cos(a1), h1, r_in1 * math.sin(a1))
        q01 = (r_in1 * math.cos(a0), h0, r_in1 * math.sin(a0))
        quads.append(make_quad(q10, q00, q01, q11, 0, 0.80, outward_hint=(-math.cos(am), 0.0, -math.sin(am))))

    # 2. Domed crimson velvet royal cap nestled inside the gold circlet
    for k in range(3):
        t0, t1 = k / 3.0, (k + 1) / 3.0
        r0 = 0.246 * math.cos(t0 * math.pi * 0.48)
        r1 = 0.246 * math.cos(t1 * math.pi * 0.48)
        y0 = 0.035 + 0.115 * math.sin(t0 * math.pi * 0.48)
        y1 = 0.035 + 0.115 * math.sin(t1 * math.pi * 0.48)
        for i in range(16):
            a0 = (i / 16) * TAU
            a1 = ((i + 1) / 16) * TAU
            am = 0.5 * (a0 + a1)
            p00 = (r0 * math.cos(a0), y0, r0 * math.sin(a0))
            p10 = (r0 * math.cos(a1), y0, r0 * math.sin(a1))
            p11 = (r1 * math.cos(a1), y1, r1 * math.sin(a1))
            p01 = (r1 * math.cos(a0), y1, r1 * math.sin(a0))
            quads.append(make_quad(p00, p10, p11, p01, 2, 0.86 + t0 * 0.12, outward_hint=(math.cos(am) * 0.4, 0.9, math.sin(am) * 0.4)))

    # 3. 8 Faceted Ruby & Sapphire Gemstones mounted around the circlet
    for g in range(8):
        ang = (g / 8.0) * TAU
        gx = (r_base + 0.018) * math.cos(ang)
        gz = (r_base + 0.018) * math.sin(ang)
        mat = 3 if g % 2 == 0 else 5
        add_uv_sphere(quads, (gx, 0.048, gz), 0.024, 0.030, 0.024, 6, 3, lambda *_, m=mat: m)

    return quads


def gen_realistic_devil_horns():
    """Smooth organic spiral-curved tapered ridged obsidian-to-ember horns (left & right)."""
    quads = []
    ring_steps = 11
    sides = 7
    for sx in (-1.0, 1.0):
        rings = []
        for k in range(ring_steps):
            t = k / (ring_steps - 1)
            # Natural sweeping ram/demon horn curve: starts on forehead sides, curves out, up, and slightly forward!
            cx = sx * (0.155 + 0.165 * math.sin(t * 2.15) - 0.035 * t * t)
            cy = -0.01 + 0.295 * (t ** 1.15) + 0.04 * math.sin(t * math.pi)
            cz = 0.075 + 0.115 * (t ** 1.4) - 0.065 * math.sin(t * math.pi)
            # Organic keratin ridges along radius
            ridge = 1.0 + 0.08 * math.sin(t * TAU * 4.5)
            rad = (0.048 * ((1.0 - t) ** 0.78) + 0.005) * ridge
            rings.append((cx, cy, cz, rad, t))

        for k in range(ring_steps - 1):
            c0 = rings[k]
            c1 = rings[k + 1]
            tx, ty, tz = v_norm((c1[0] - c0[0], c1[1] - c0[1], c1[2] - c0[2]))
            # Construct stable orthonormal frame around tangent
            up = (0.0, 0.0, 1.0) if abs(tz) < 0.85 else (1.0, 0.0, 0.0)
            b1 = v_norm(v_cross((tx, ty, tz), up))
            b2 = v_norm(v_cross((tx, ty, tz), b1))
            t_mid = 0.5 * (c0[4] + c1[4])
            mat = 4 if t_mid < 0.45 else (2 if t_mid < 0.78 else 3)
            for s in range(sides):
                a0 = (s / sides) * TAU
                a1 = ((s + 1) / sides) * TAU
                am = 0.5 * (a0 + a1)

                def ring_pt(c, ang):
                    ca, sa = math.cos(ang), math.sin(ang)
                    return (
                        c[0] + c[3] * (b1[0] * ca + b2[0] * sa),
                        c[1] + c[3] * (b1[1] * ca + b2[1] * sa),
                        c[2] + c[3] * (b1[2] * ca + b2[2] * sa),
                    )

                p00 = ring_pt(c0, a0)
                p10 = ring_pt(c0, a1)
                p11 = ring_pt(c1, a1)
                p01 = ring_pt(c1, a0)
                hint = (b1[0] * math.cos(am) + b2[0] * math.sin(am),
                        b1[1] * math.cos(am) + b2[1] * math.sin(am),
                        b1[2] * math.cos(am) + b2[2] * math.sin(am))
                quads.append(make_quad(p00, p10, p11, p01, mat, 0.88 + 0.12 * t_mid, outward_hint=hint))
    return quads


def gen_realistic_cat_ears():
    """Smoothly sculpted plush organic feline ears with curved outer fur shell & soft concave pink inner ear."""
    quads = []
    for sx in (-1.0, 1.0):
        # 4 height tiers sculpting a curved organic ear cone
        tiers = [
            # (t, x_in, x_out, y, z_front, z_back)
            (0.00, 0.085, 0.245, 0.000, 0.045, -0.025),
            (0.35, 0.105, 0.248, 0.075, 0.052, -0.020),
            (0.72, 0.138, 0.228, 0.155, 0.046, -0.010),
            (1.00, 0.172, 0.194, 0.222, 0.032,  0.005),
        ]
        for k in range(len(tiers) - 1):
            t0, xi0, xo0, y0, zf0, zb0 = tiers[k]
            t1, xi1, xo1, y1, zf1, zb1 = tiers[k + 1]
            xm0, xm1 = 0.5 * (xi0 + xo0), 0.5 * (xi1 + xo1)
            # Outer dark fur back curve (left half + right half for rounded dome!)
            mat_fur = 4 if k < 2 else 2
            p_in0 = (sx * xi0, y0, zf0)
            p_out0 = (sx * xo0, y0, zf0)
            p_bk0 = (sx * xm0, y0, zb0 - 0.032 * (1.0 - t0))
            p_in1 = (sx * xi1, y1, zf1)
            p_out1 = (sx * xo1, y1, zf1)
            p_bk1 = (sx * xm1, y1, zb1 - 0.026 * (1.0 - t1))

            quads.append(make_quad(p_in0, p_bk0, p_bk1, p_in1, mat_fur, 0.90, outward_hint=(-sx * 0.4, 0.2, -0.8)))
            quads.append(make_quad(p_bk0, p_out0, p_out1, p_bk1, mat_fur, 0.92, outward_hint=(sx * 0.5, 0.2, -0.8)))
            # Soft concave pink inner ear cushion (+Z facing)
            p_mid0 = (sx * xm0, y0, zf0 - 0.024 * (1.0 - t0 * 0.5))
            p_mid1 = (sx * xm1, y1, zf1 - 0.020 * (1.0 - t1 * 0.5))
            mat_in = 3 if k < 2 else 2
            quads.append(make_quad(p_in0, p_mid0, p_mid1, p_in1, mat_in, 0.94, outward_hint=(0.0, 0.1, 1.0)))
            quads.append(make_quad(p_mid0, p_out0, p_out1, p_mid1, mat_in, 0.96, outward_hint=(0.0, 0.1, 1.0)))
    return quads


def gen_realistic_cyber_visor():
    """Smoothly curved cylindrical wrap-around smoked reflective glass visor + matte titanium frame + HUD arc."""
    quads = []
    segs = 14
    r_glass = 0.292
    r_frame = 0.298
    y_bot = -0.228
    y_top = -0.118
    # Sweep from -72 deg to +72 deg around front (+Z = angle pi/2 in XZ, where x=r*sin(a), z=r*cos(a))
    a_min = math.radians(-72.0)
    a_max = math.radians(72.0)

    for i in range(segs):
        a0 = a_min + (a_max - a_min) * (i / segs)
        a1 = a_min + (a_max - a_min) * ((i + 1) / segs)
        am = 0.5 * (a0 + a1)
        hint = (math.sin(am), 0.0, math.cos(am))

        # Curved smoked glass lens (mat=6)
        p00 = (r_glass * math.sin(a0), y_bot, r_glass * math.cos(a0))
        p10 = (r_glass * math.sin(a1), y_bot, r_glass * math.cos(a1))
        p11 = (r_glass * math.sin(a1), y_top, r_glass * math.cos(a1))
        p01 = (r_glass * math.sin(a0), y_top, r_glass * math.cos(a0))
        quads.append(make_quad(p00, p10, p11, p01, 6, 1.0, outward_hint=hint))

        # Sleek matte titanium top & bottom beveled rim bars (mat=4)
        for yb, yt in ((y_top - 0.004, y_top + 0.018), (y_bot - 0.016, y_bot + 0.004)):
            f00 = (r_frame * math.sin(a0), yb, r_frame * math.cos(a0))
            f10 = (r_frame * math.sin(a1), yb, r_frame * math.cos(a1))
            f11 = (r_frame * math.sin(a1), yt, r_frame * math.cos(a1))
            f01 = (r_frame * math.sin(a0), yt, r_frame * math.cos(a0))
            quads.append(make_quad(f00, f10, f11, f01, 4, 0.94, outward_hint=hint))

        # Razor-sharp luminous cyan optical HUD arc on right eye quadrant (mat=5)
        if 8 <= i <= 11:
            r_hud = r_glass + 0.005
            h00 = (r_hud * math.sin(a0), -0.180, r_hud * math.cos(a0))
            h10 = (r_hud * math.sin(a1), -0.180, r_hud * math.cos(a1))
            h11 = (r_hud * math.sin(a1), -0.164, r_hud * math.cos(a1))
            h01 = (r_hud * math.sin(a0), -0.164, r_hud * math.cos(a0))
            quads.append(make_quad(h00, h10, h11, h01, 5, 1.0, outward_hint=hint))
    return quads


def gen_realistic_spirit_pet():
    """
    Smooth Ethereal Fairy / Wisp Spirit Companion!
    - Smooth sculpted 14x8 spherical head/body orb (mat=0)
    - Flowing tapered silky spirit cloak/tail sweeping gracefully underneath (mat=1)
    - Glossy dark sapphire-obsidian rounded eyes (mat=4) + crisp white specular catchlights (mat=5)
    - Floating glowing miniature golden halo crown + luminous chest lantern orb (mat=5)
    """
    quads = []
    # Smooth spherical pearl-sky spirit head
    add_uv_sphere(quads, (0.0, 0.085, 0.0), 0.118, 0.112, 0.115, 14, 7, lambda *_: 0)

    # Flowing graceful tapered silk spirit cloak underneath
    cloak_rings = [
        (0.068, -0.015, 0.000, 2),  # collar
        (0.092, -0.085, -0.012, 1), # upper robe
        (0.070, -0.165, -0.032, 1), # mid robe trailing gently back
        (0.032, -0.240, -0.056, 0), # wispy spirit tail
    ]
    c_segs = 12
    for k in range(len(cloak_rings) - 1):
        r0, y0, z0, mat_k = cloak_rings[k]
        r1, y1, z1, _ = cloak_rings[k + 1]
        for i in range(c_segs):
            a0 = (i / c_segs) * TAU
            a1 = ((i + 1) / c_segs) * TAU
            am = 0.5 * (a0 + a1)
            p00 = (r0 * math.cos(a0), y0, z0 + r0 * math.sin(a0))
            p10 = (r0 * math.cos(a1), y0, z0 + r0 * math.sin(a1))
            p11 = (r1 * math.cos(a1), y1, z1 + r1 * math.sin(a1))
            p01 = (r1 * math.cos(a0), y1, z1 + r1 * math.sin(a0))
            hint = (math.cos(am), -0.15, math.sin(am))
            quads.append(make_quad(p00, p10, p11, p01, mat_k, 0.90 - k * 0.04, outward_hint=hint))

    # Glossy rounded dark eyes (+Z front) + bright white specular pupils
    for sx in (-1.0, 1.0):
        add_uv_sphere(quads, (sx * 0.044, 0.092, 0.102), 0.024, 0.030, 0.016, 8, 4, lambda *_: 4)
        add_uv_sphere(quads, (sx * 0.036, 0.104, 0.116), 0.009, 0.010, 0.008, 6, 3, lambda *_: 5)

    # Luminous spirit lantern core floating in front of chest
    add_uv_sphere(quads, (0.0, -0.068, 0.088), 0.028, 0.028, 0.028, 8, 4, lambda *_: 5)

    # Delicate miniature golden halo floating above spirit head
    add_torus(quads, (0.0, 0.235, 0.0), 0.082, 0.010, 14, 4, lambda *_: 5)
    return quads


def gen_realistic_spirit_pet_wing_right():
    """Curved translucent iridescent butterfly/fairy gossamer wing (right side, +X)."""
    quads = []
    # Upper sweeping wing lobe (2x2 smooth curved quads, double-sided for translucency)
    u_pts = [
        [(0.065,  0.020, -0.055), (0.175,  0.115, -0.095), (0.295,  0.145, -0.135)],
        [(0.072, -0.035, -0.060), (0.195,  0.010, -0.102), (0.265,  0.025, -0.140)],
        [(0.060, -0.085, -0.068), (0.145, -0.115, -0.105), (0.185, -0.135, -0.135)],
    ]
    for r in range(2):
        for c in range(2):
            p00 = u_pts[r][c]
            p10 = u_pts[r][c + 1]
            p11 = u_pts[r + 1][c + 1]
            p01 = u_pts[r + 1][c]
            quads.append(make_quad(p00, p10, p11, p01, 6, 1.0, outward_hint=(0.0, 0.15, 1.0)))
            quads.append(make_quad(p10, p00, p01, p11, 6, 0.94, outward_hint=(0.0, -0.15, -1.0)))
    return quads


def gen_realistic_saturn():
    """Smooth 20x10 banded UV-sphere gas giant Saturn + smooth concentric Cassini-gap icy rings!"""
    quads = []
    # Atmospheric banded gas giant sphere
    def saturn_band(_j, _i, t0, _t1, _am):
        if 0.42 <= t0 <= 0.58:
            return 1  # bright cream equatorial belt
        if t0 < 0.18 or t0 > 0.82:
            return 2  # darker amber polar hoods
        return 0      # warm ochre temperate bands

    add_uv_sphere(quads, (0.0, 0.0, 0.0), 1.0, 0.91, 1.0, 20, 10, saturn_band)

    # Smooth concentric icy ring bands with a crisp Cassini Division gap!
    ring_segs = 32
    for (r_in, r_out, mat, ao) in [
        (1.32, 1.88, 6, 0.98),  # bright dense B-ring
        (1.98, 2.38, 6, 0.86),  # outer A-ring separated by visible Cassini Division gap!
    ]:
        for i in range(ring_segs):
            a0 = (i / ring_segs) * TAU
            a1 = ((i + 1) / ring_segs) * TAU
            p00 = (r_in * math.cos(a0), 0.0, r_in * math.sin(a0))
            p10 = (r_out * math.cos(a0), 0.0, r_out * math.sin(a0))
            p11 = (r_out * math.cos(a1), 0.0, r_out * math.sin(a1))
            p01 = (r_in * math.cos(a1), 0.0, r_in * math.sin(a1))
            quads.append(make_quad(p00, p10, p11, p01, mat, ao, outward_hint=(0.0, 1.0, 0.0)))
            quads.append(make_quad(p10, p00, p01, p11, mat, ao * 0.86, outward_hint=(0.0, -1.0, 0.0)))
    return quads


def mirror_mesh_x(quads):
    out = []
    for (v0, v1, v2, v3, n, mat, ao) in quads:
        mv0 = (-v0[0], v0[1], v0[2])
        mv1 = (-v1[0], v1[1], v1[2])
        mv2 = (-v2[0], v2[1], v2[2])
        mv3 = (-v3[0], v3[1], v3[2])
        mn = (-n[0], n[1], n[2])
        # Mirroring X reverses winding, so flip vertex order to preserve outward CCW normal!
        out.append((mv0, mv3, mv2, mv1, mn, mat, ao))
    return out


# Build all realistic smooth meshes
china_hat_mesh = gen_realistic_china_hat()
wing_right_mesh = gen_realistic_wing_right()
wing_left_mesh = mirror_mesh_x(wing_right_mesh)
halo_mesh = gen_realistic_halo()
crown_mesh = gen_realistic_crown()
devil_horns_mesh = gen_realistic_devil_horns()
cat_ears_mesh = gen_realistic_cat_ears()
cyber_visor_mesh = gen_realistic_cyber_visor()
spirit_pet_mesh = gen_realistic_spirit_pet()
spirit_pet_wing_right_mesh = gen_realistic_spirit_pet_wing_right()
spirit_pet_wing_left_mesh = mirror_mesh_x(spirit_pet_wing_right_mesh)
saturn_mesh = gen_realistic_saturn()


# Assemble Blender Showcase Scene with PBR Materials for Cycles Verification
def make_pbr_mat(name, rgba, roughness=0.45, metallic=0.0, emission=0.0, alpha=1.0):
    mat = bpy.data.materials.new(name=name)
    mat.use_nodes = True
    bsdf = next(n for n in mat.node_tree.nodes if n.type == 'BSDF_PRINCIPLED')
    bsdf.inputs['Base Color'].default_value = (rgba[0], rgba[1], rgba[2], 1.0)
    if 'Roughness' in bsdf.inputs:
        bsdf.inputs['Roughness'].default_value = roughness
    if 'Metallic' in bsdf.inputs:
        bsdf.inputs['Metallic'].default_value = metallic
    if 'Alpha' in bsdf.inputs:
        bsdf.inputs['Alpha'].default_value = alpha
    if emission > 0.0 and 'Emission Color' in bsdf.inputs:
        bsdf.inputs['Emission Color'].default_value = (rgba[0], rgba[1], rgba[2], 1.0)
        bsdf.inputs['Emission Strength'].default_value = emission
    return mat


def build_blender_mesh(name, quads, mat_palette, location=(0.0, 0.0, 0.0)):
    mesh = bpy.data.meshes.new(name)
    obj = bpy.data.objects.new(name, mesh)
    bpy.context.collection.objects.link(obj)
    for m in mat_palette:
        obj.data.materials.append(m)

    bm = bmesh.new()
    for (v0, v1, v2, v3, _n, mat_idx, _ao) in quads:
        # Convert MC (X, Y-up, +Z fwd) -> Blender (X, -Z, Y-up)
        verts = [bm.verts.new((v[0], -v[2], v[1])) for v in (v0, v1, v2, v3)]
        try:
            f = bm.faces.new(verts)
            f.material_index = min(max(mat_idx, 0), len(mat_palette) - 1)
            f.smooth = True
        except ValueError:
            pass
    bmesh.ops.remove_doubles(bm, verts=bm.verts, dist=0.0005)
    bm.to_mesh(mesh)
    bm.free()
    obj.location = location
    return obj


# Studio PBR materials
hat_mats = [
    make_pbr_mat("Straw_Golden", (0.76, 0.62, 0.36), roughness=0.72),
    make_pbr_mat("Straw_Reed", (0.64, 0.49, 0.27), roughness=0.76),
    make_pbr_mat("Walnut_Lacquer", (0.24, 0.14, 0.09), roughness=0.38),
    make_pbr_mat("Crimson_Silk", (0.68, 0.12, 0.14), roughness=0.35),
]
wing_mats = [
    make_pbr_mat("Feather_Ivory", (0.93, 0.91, 0.87), roughness=0.52),
    make_pbr_mat("Feather_Covert", (0.82, 0.79, 0.73), roughness=0.58),
    make_pbr_mat("Wing_Bone", (0.66, 0.60, 0.52), roughness=0.45),
    make_pbr_mat("Feather_GoldTip", (0.88, 0.74, 0.40), roughness=0.30, metallic=0.45),
]
pet_mats = [
    make_pbr_mat("Spirit_Pearl", (0.76, 0.90, 0.98), roughness=0.28),
    make_pbr_mat("Spirit_Silk", (0.52, 0.74, 0.90), roughness=0.42),
    make_pbr_mat("Spirit_Collar", (0.24, 0.36, 0.54), roughness=0.40),
    make_pbr_mat("Spirit_Accent", (0.82, 0.48, 0.68), roughness=0.35),
    make_pbr_mat("Spirit_Eye", (0.02, 0.03, 0.06), roughness=0.06),
    make_pbr_mat("Spirit_Glow", (0.96, 0.98, 1.00), roughness=0.12, emission=2.0),
    make_pbr_mat("Spirit_Gossamer", (0.80, 0.95, 1.00), roughness=0.18, emission=0.45, alpha=0.62),
]
crown_mats = [
    make_pbr_mat("Gold_Brushed", (0.90, 0.72, 0.22), roughness=0.22, metallic=0.92),
    make_pbr_mat("Gold_Shade", (0.78, 0.60, 0.18), roughness=0.28, metallic=0.85),
    make_pbr_mat("Velvet_Crimson", (0.45, 0.05, 0.09), roughness=0.90),
    make_pbr_mat("Gem_Ruby", (0.86, 0.08, 0.16), roughness=0.08, emission=0.35),
    make_pbr_mat("Dark_Metal", (0.12, 0.12, 0.14), roughness=0.40),
    make_pbr_mat("Gem_Sapphire", (0.12, 0.42, 0.92), roughness=0.08, emission=0.35),
]
horn_mats = [
    make_pbr_mat("H0", (0.18, 0.14, 0.16), roughness=0.38),
    make_pbr_mat("H1", (0.24, 0.16, 0.18), roughness=0.38),
    make_pbr_mat("H_Mid", (0.36, 0.14, 0.14), roughness=0.32),
    make_pbr_mat("H_Ember", (0.85, 0.20, 0.10), roughness=0.25, emission=1.1),
    make_pbr_mat("H_Obsidian", (0.09, 0.08, 0.10), roughness=0.28),
]
saturn_mats = [
    make_pbr_mat("Sat_Ochre", (0.82, 0.68, 0.46), roughness=0.72),
    make_pbr_mat("Sat_Cream", (0.92, 0.84, 0.68), roughness=0.70),
    make_pbr_mat("Sat_Amber", (0.62, 0.46, 0.30), roughness=0.75),
    make_pbr_mat("Sat_3", (0.78, 0.62, 0.42), roughness=0.72),
    make_pbr_mat("Sat_4", (0.35, 0.30, 0.26), roughness=0.80),
    make_pbr_mat("Sat_5", (0.95, 0.90, 0.80), roughness=0.55),
    make_pbr_mat("Sat_Ring", (0.86, 0.80, 0.68), roughness=0.50, alpha=0.72),
]

# Smooth mannequin reference bust
bpy.ops.mesh.primitive_uv_sphere_add(radius=0.24, location=(0.0, 0.0, 1.78))
head_ref = bpy.context.active_object
head_ref.data.materials.append(make_pbr_mat("Mannequin", (0.18, 0.21, 0.27), roughness=0.65))

build_blender_mesh("Dyton_Smooth_ChinaHat", china_hat_mesh, hat_mats, location=(0.0, 0.0, 1.98))
build_blender_mesh("Dyton_Smooth_Wings", wing_right_mesh + wing_left_mesh, wing_mats, location=(0.0, 0.18, 1.24))
build_blender_mesh("Dyton_Smooth_SpiritPet", spirit_pet_mesh + spirit_pet_wing_right_mesh + spirit_pet_wing_left_mesh, pet_mats, location=(-0.82, -0.15, 1.72))
build_blender_mesh("Dyton_Smooth_Crown", crown_mesh, crown_mats, location=(-1.45, 0.0, 1.28))
build_blender_mesh("Dyton_Smooth_Halo", halo_mesh, crown_mats, location=(1.45, 0.0, 2.08))
build_blender_mesh("Dyton_Smooth_Horns", devil_horns_mesh, horn_mats, location=(1.45, 0.0, 1.68))
sat_obj = build_blender_mesh("Dyton_Smooth_Saturn", saturn_mesh, saturn_mats, location=(0.75, 1.2, 2.75))
sat_obj.scale = (0.34, 0.34, 0.34)
sat_obj.rotation_euler = (math.radians(26.7), math.radians(-14.0), math.radians(12.0))

# Studio Lighting + Camera
world = bpy.data.worlds.new("DytonRealisticStudio")
scene.world = world
world.use_nodes = True
bg = next(n for n in world.node_tree.nodes if n.type == 'BACKGROUND')
bg.inputs['Color'].default_value = (0.06, 0.09, 0.15, 1.0)
bg.inputs['Strength'].default_value = 0.85

sun_data = bpy.data.lights.new(name="SunKey", type='SUN')
sun_data.energy = 3.8
sun_data.color = (1.0, 0.94, 0.86)
sun_obj = bpy.data.objects.new(name="SunKey", object_data=sun_data)
bpy.context.collection.objects.link(sun_obj)
sun_obj.rotation_euler = (math.radians(40), math.radians(15), math.radians(32))

rim_data = bpy.data.lights.new(name="RimLight", type='AREA')
rim_data.energy = 140.0
rim_data.color = (0.55, 0.82, 1.0)
rim_obj = bpy.data.objects.new(name="RimLight", object_data=rim_data)
bpy.context.collection.objects.link(rim_obj)
rim_obj.location = (-2.2, 2.5, 3.2)
rim_obj.rotation_euler = (math.radians(-55), 0.0, math.radians(-140))

cam_data = bpy.data.cameras.new("PreviewCam")
cam_obj = bpy.data.objects.new("PreviewCam", cam_data)
bpy.context.collection.objects.link(cam_obj)
cam_obj.location = (0.0, -4.4, 2.05)
direction = Vector((0.0, 0.0, 1.62)) - cam_obj.location
cam_obj.rotation_euler = direction.to_track_quat('-Z', 'Y').to_euler()
scene.camera = cam_obj

bpy.ops.wm.save_as_mainfile(filepath=BLEND_OUT)
print(f"Saved Blender file: {BLEND_OUT}")

scene.render.resolution_x = 960
scene.render.resolution_y = 540
scene.render.filepath = PREVIEW_OUT
try:
    scene.render.engine = 'CYCLES'
    scene.cycles.device = 'CPU'
    scene.cycles.samples = 16
    if hasattr(scene.cycles, 'use_denoising'):
        scene.cycles.use_denoising = False
    bpy.ops.render.render(write_still=True)
    print(f"Rendered Blender preview: {PREVIEW_OUT}")
except Exception as e:
    print(f"Preview render skipped ({e})")


def fmt_mesh(name, quads):
    lines = [f"pub const {name}: &[MeshQuad] = &["]
    for (v0, v1, v2, v3, n, mat, ao) in quads:
        lines.append(
            "    MeshQuad { "
            f"v: [[{v0[0]:.4}, {v0[1]:.4}, {v0[2]:.4}], "
            f"[{v1[0]:.4}, {v1[1]:.4}, {v1[2]:.4}], "
            f"[{v2[0]:.4}, {v2[1]:.4}, {v2[2]:.4}], "
            f"[{v3[0]:.4}, {v3[1]:.4}, {v3[2]:.4}]], "
            f"n: [{n[0]:.4}, {n[1]:.4}, {n[2]:.4}], "
            f"mat: {mat}, ao: {ao:.3} }},"
        )
    lines.append("];")
    return "\n".join(lines)


rust_code = f'''//! Auto-generated realistic smooth 3D quad meshes exported from Blender 5.3.0
//! (`assets/dyton_vfx_models.blend` via `scripts/build_blender_vfx.py`).
//!
//! True curved organic geometry (NOT blocky cubes!) with precomputed outward unit normals
//! and baked ambient occlusion for real-time PBR specular + Fresnel + sunlight shading.
//!
//! Coordinates are in meters (Y-up, +Z forward).
//! Material slots (`mat`):
//! - `0`: Primary surface (woven straw, ivory feathers, brushed gold, pearl spirit)
//! - `1`: Secondary surface (toasted reed, covert plumes, silk cloak, cream equator)
//! - `2`: Trim / structural (walnut lacquer, wing bone arm, crimson velvet, charcoal horn)
//! - `3`: Accent (crimson silk finial, ruby gem, golden feather tips, pink inner ear, ember tip)
//! - `4`: Glossy dark (wet obsidian eyes, horn base, dark plush fur, matte gunmetal frame)
//! - `5`: Emissive / specular (eye gleam, sapphire gem, cyan HUD arc, lantern core)
//! - `6`: Translucent (iridescent gossamer spirit wings, smoked reflective visor, icy saturn rings)

/// Smooth 3D curved quad primitive exported from Blender with outward normal & baked AO.
#[derive(Debug, Clone, Copy)]
pub struct MeshQuad {{
    pub v: [[f32; 3]; 4],
    pub n: [f32; 3],
    pub mat: u8,
    pub ao: f32,
}}

{fmt_mesh("CHINA_HAT_MESH", china_hat_mesh)}

{fmt_mesh("WING_RIGHT_MESH", wing_right_mesh)}

{fmt_mesh("HALO_MESH", halo_mesh)}

{fmt_mesh("CROWN_MESH", crown_mesh)}

{fmt_mesh("DEVIL_HORNS_MESH", devil_horns_mesh)}

{fmt_mesh("CAT_EARS_MESH", cat_ears_mesh)}

{fmt_mesh("CYBER_VISOR_MESH", cyber_visor_mesh)}

{fmt_mesh("SPIRIT_PET_MESH", spirit_pet_mesh)}

{fmt_mesh("SPIRIT_PET_WING_RIGHT_MESH", spirit_pet_wing_right_mesh)}

{fmt_mesh("SATURN_MESH", saturn_mesh)}
'''

with open(RUST_OUT, "w", encoding="utf-8") as f:
    f.write(rust_code)
print(
    f"Exported 10 realistic smooth 3D meshes to {RUST_OUT}: "
    f"hat={len(china_hat_mesh)}, wing={len(wing_right_mesh)}, halo={len(halo_mesh)}, "
    f"crown={len(crown_mesh)}, horns={len(devil_horns_mesh)}, ears={len(cat_ears_mesh)}, "
    f"visor={len(cyber_visor_mesh)}, pet={len(spirit_pet_mesh)}, pet_wing={len(spirit_pet_wing_right_mesh)}, "
    f"saturn={len(saturn_mesh)}"
)
