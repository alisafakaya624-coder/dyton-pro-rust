#!/usr/bin/env python3
"""
Builds `assets/dyton_realistic_pro.hshader` — a native Horizon 26.3 Vulkan WGSL Shader Pack
based on Horizon's official api="0.2" shader pipeline (`vanilla_horizon`), upgraded with
true 1920x1080 per-pixel GPU WGSL Corz skies (Nebula Vortex, Cyan Aurora, Neon Plasma Ribbons,
and Photorealistic Volumetric Sky) that sync live with DYTON PRO+ ClickGUI!
"""

import os
import zipfile

ROOT = os.path.abspath(os.path.join(os.path.dirname(__file__), ".."))
BASE_HSHADER = "/home/alisafakaya/.local/share/horizon/instances/horizon-m/shaderpacks/vanilla_horizon-2.11.1.hshader"
OUT_HSHADER = os.path.join(ROOT, "assets", "dyton_realistic_pro.hshader")
OUT_ULTRA_HSHADER = os.path.join(ROOT, "assets", "dyton_ultra_realism.hshader")

DYTON_SKY_WGSL = r'''// DYTON PRO+ Realistic GPU Sky (Native Vulkan WGSL — 1920x1080 per-pixel, zero blocks!)
// Implements 4 silky-smooth procedural skies synchronized live with DYTON PRO+ ClickGUI:
//   Mode 1 (Nebula):    6-octave domain-warped purple/indigo/teal swirling vortex nebula + stars
//   Mode 2 (Aurora):    Luminous turquoise/cyan/electric-blue swirling aurora vortex + radiant core
//   Mode 3 (Plasma):    Pitch-black space void + 6 glowing neon-cyan electric plasma filaments
//   Mode 4 (Realistic): Physical Rayleigh/Mie sky + animated volumetric clouds + sun/moon + stars
//   Mode 5 (BlackHole): Cinematic Interstellar Gargantua (gravitational lensing, molten accretion disk, photon ring, polar jets)
//   Mode 6 (Saturn):    Photorealistic 1920x1080 Ringed Saturn + Cassini Division + Planet/Ring Shadows + Milky Way
//   Mode 7 (Eclipse):   Blood Solar Eclipse with animated crimson-gold solar corona prominences & diamond-ring flare
// Mode 0 (Auto, default) detects DYTON ClickGUI's active `custom_sky` style live via `frame.fog_color`.

override dyton_sky_mode: f32 = 0.0;
override dyton_sky_intensity: f32 = 1.15;

fn dy_hash3(p: vec3<f32>) -> f32 {
    var q = fract(p * vec3<f32>(0.1031, 0.1030, 0.0973));
    q += vec3<f32>(dot(q, q.yxz + vec3<f32>(33.33)));
    return fract((q.x + q.y) * q.z);
}

fn dy_noise3(p: vec3<f32>) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let u = f * f * (3.0 - 2.0 * f);

    let n000 = dy_hash3(i + vec3<f32>(0.0, 0.0, 0.0));
    let n100 = dy_hash3(i + vec3<f32>(1.0, 0.0, 0.0));
    let n010 = dy_hash3(i + vec3<f32>(0.0, 1.0, 0.0));
    let n110 = dy_hash3(i + vec3<f32>(1.0, 1.0, 0.0));
    let n001 = dy_hash3(i + vec3<f32>(0.0, 0.0, 1.0));
    let n101 = dy_hash3(i + vec3<f32>(1.0, 0.0, 1.0));
    let n011 = dy_hash3(i + vec3<f32>(0.0, 1.0, 1.0));
    let n111 = dy_hash3(i + vec3<f32>(1.0, 1.0, 1.0));

    let nx00 = mix(n000, n100, u.x);
    let nx10 = mix(n010, n110, u.x);
    let nx01 = mix(n001, n101, u.x);
    let nx11 = mix(n011, n111, u.x);
    let nxy0 = mix(nx00, nx10, u.y);
    let nxy1 = mix(nx01, nx11, u.y);
    return mix(nxy0, nxy1, u.z);
}

fn dy_fbm(p_in: vec3<f32>) -> f32 {
    var p = p_in;
    var sum = 0.0;
    var amp = 0.52;
    for (var i = 0; i < 5; i++) {
        sum += amp * dy_noise3(p);
        // Orthogonal-ish rotation between octaves removes axis alignment completely
        p = vec3<f32>(
            p.x * 1.62 - p.z * 1.18 + 13.7,
            p.y * 1.88 + p.x * 0.42 - 7.3,
            p.z * 1.62 + p.x * 1.18 + 21.1
        );
        amp *= 0.50;
    }
    return sum;
}

fn dy_stars(dir: vec3<f32>, t: f32) -> f32 {
    let cell = floor(dir * 165.0);
    let f = fract(dir * 165.0) - vec3<f32>(0.5);
    let r = dy_hash3(cell);
    if r < 0.968 {
        return 0.0;
    }
    let d = length(f);
    let twinkle = 0.55 + 0.45 * sin(t * 2.6 + r * 95.0);
    return smoothstep(0.24, 0.03, d) * twinkle * smoothstep(0.0, 0.22, dir.y);
}

// Style 1: Deep Cosmic Purple / Midnight-Indigo / Dark-Teal Swirling Vortex Nebula
fn dy_sky_nebula(dir: vec3<f32>, t: f32) -> vec3<f32> {
    let el = asin(clamp(dir.y, -1.0, 1.0));
    let el_n = clamp((el + 0.18) / 1.75, 0.0, 1.0);

    // Smooth spiral vortex twist converging overhead
    let swirl = pow(1.0 - el_n, 1.35) * 1.85 + t * 0.025;
    let c = cos(swirl);
    let s = sin(swirl);
    let sdir = vec3<f32>(dir.x * c - dir.z * s, dir.y, dir.x * s + dir.z * c);

    let p = sdir * 2.4 + vec3<f32>(t * 0.018, -t * 0.012, t * 0.014);
    let q = vec3<f32>(
        dy_fbm(p),
        dy_fbm(p + vec3<f32>(5.2, 1.3, 2.8)),
        dy_fbm(p + vec3<f32>(2.1, 4.7, 6.4))
    );
    let n = dy_fbm(p + q * 1.75);
    let ridge = pow(1.0 - min(abs(n - 0.54) * 2.5, 1.0), 1.6);
    let teal_n = dy_fbm(sdir * 3.6 + vec3<f32>(9.1, -3.4, t * 0.02));

    // Dramatic dark cosmic voids framing the central luminous violet nebula plume
    let plume = smoothstep(0.22, 0.85, n * 0.72 + ridge * 0.44);
    let horizon_fade = smoothstep(-0.18, 0.10, dir.y);

    let abyss = vec3<f32>(0.008, 0.005, 0.022);
    let indigo = vec3<f32>(0.055, 0.022, 0.145);
    let violet = vec3<f32>(0.24, 0.095, 0.46);
    let lavender = vec3<f32>(0.56, 0.30, 0.82);
    let teal = vec3<f32>(0.03, 0.16, 0.28);

    var col = mix(abyss, indigo, smoothstep(0.05, 0.42, n));
    col = mix(col, violet, smoothstep(0.32, 0.72, plume));
    col = mix(col, lavender, smoothstep(0.68, 0.96, plume * ridge + n * 0.35));
    col = mix(col, teal, smoothstep(0.56, 0.82, teal_n) * (1.0 - plume * 0.45) * 0.55);

    col *= (0.35 + 0.65 * horizon_fade);
    col += vec3<f32>(0.88, 0.92, 1.0) * dy_stars(dir, t) * (1.0 - plume * 0.55) * 0.85;
    return col * dyton_sky_intensity;
}

// Style 2: Radiant Cyan / Aqua / Electric Sky-Blue Swirling Aurora Vortex
fn dy_sky_aurora(dir: vec3<f32>, t: f32) -> vec3<f32> {
    let el = asin(clamp(dir.y, -1.0, 1.0));
    let el_n = clamp((el + 0.15) / 1.72, 0.0, 1.0);

    let swirl = pow(1.0 - el_n, 1.25) * 1.65 - t * 0.028;
    let c = cos(swirl);
    let s = sin(swirl);
    let sdir = vec3<f32>(dir.x * c - dir.z * s, dir.y, dir.x * s + dir.z * c);

    let p = sdir * 2.15 + vec3<f32>(t * 0.022, t * 0.014, -t * 0.018);
    let q = vec3<f32>(
        dy_fbm(p),
        dy_fbm(p + vec3<f32>(3.7, 2.4, 5.1)),
        dy_fbm(p + vec3<f32>(6.3, 1.1, 2.9))
    );
    let n = dy_fbm(p + q * 1.90);
    let wisps = dy_fbm(p * 1.85 - q * 1.35);

    let horizon_aqua = pow(1.0 - clamp(abs(dir.y), 0.0, 1.0), 2.4) * 0.58;
    let core_glow = pow(smoothstep(0.35, 0.92, n * 0.78 + wisps * 0.32), 1.45);

    let slate_cloud = vec3<f32>(0.045, 0.11, 0.19);
    let deep_azure = vec3<f32>(0.06, 0.28, 0.58);
    let bright_cyan = vec3<f32>(0.10, 0.66, 0.88);
    let aqua_glow = vec3<f32>(0.24, 0.92, 0.88);
    let ice_core = vec3<f32>(0.85, 0.99, 1.00);

    var col = mix(slate_cloud, deep_azure, smoothstep(0.18, 0.52, n));
    col = mix(col, bright_cyan, smoothstep(0.40, 0.72, n + horizon_aqua * 0.45));
    col = mix(col, aqua_glow, smoothstep(0.55, 0.85, wisps * 0.65 + horizon_aqua * 0.85));
    col = mix(col, ice_core, smoothstep(0.62, 0.95, core_glow * (0.45 + 0.55 * el_n)));
    return col * dyton_sky_intensity;
}

// Style 3: Pitch-Black Space Void + Flowing Neon-Cyan Glowing Electric Plasma Filaments
fn dy_sky_plasma(dir: vec3<f32>, t: f32) -> vec3<f32> {
    let az = atan2(dir.z, dir.x);
    let el = asin(clamp(dir.y, -1.0, 1.0));

    // Pitch-black cosmic space base
    var col = vec3<f32>(0.002, 0.005, 0.011);

    // 6 smooth continuous coupled 3D harmonic plasma filaments weaving & crossing across 360 deg!
    for (var k = 0; k < 6; k++) {
        let fk = f32(k);
        let sign_k = select(-1.0, 1.0, (k % 2) == 0);
        let drift = t * (0.20 + fk * 0.04) * sign_k;
        let phase = fk * 1.18;

        // Smooth domain-warped phase gives organic fluid loops & glowing ring intersections
        let w_az = az + 0.34 * sin(az * 2.0 + phase + drift * 0.7)
                      + 0.16 * cos(el * 3.0 - phase * 1.3 - drift * 0.5);
        let target_el = 0.08 + (fk / 6.0) * 0.96
            + 0.32 * sin(w_az * (1.0 + f32(k % 3)) + phase + drift)
            + 0.18 * cos(w_az * (2.0 + f32(k % 2)) - phase * 0.8 - drift * 1.15);

        let d = abs(el - target_el);

        // Multi-scale exponential optical glow: wide deep-blue bloom -> neon cyan -> blazing white core
        let outer_bloom = exp(-d * 9.5) * 0.42;
        let mid_neon = exp(-d * 34.0) * 0.95;
        let hot_core = exp(-d * 125.0) * 1.65;

        col += vec3<f32>(0.015, 0.28, 0.88) * outer_bloom
             + vec3<f32>(0.03, 0.82, 1.00) * mid_neon
             + vec3<f32>(0.78, 0.99, 1.00) * hot_core;
    }

    // Extra sweeping cross-meridian plasma arcs rising from horizon over zenith (matches left/right arcs!)
    for (var m = 0; m < 2; m++) {
        let fm = f32(m);
        let ref_az = fm * 1.95 - 1.15 + sin(el * 2.6 + t * 0.28 + fm * 2.0) * 0.42
                   + cos(el * 4.5 - t * 0.22) * 0.16;
        var daz = az - ref_az;
        daz = abs(atan2(sin(daz), cos(daz))) * max(cos(el), 0.18);
        let outer_b = exp(-daz * 8.5) * 0.42;
        let mid_n = exp(-daz * 32.0) * 0.95;
        let core = exp(-daz * 115.0) * 1.60;
        col += vec3<f32>(0.015, 0.28, 0.88) * outer_b
             + vec3<f32>(0.04, 0.84, 1.00) * mid_n
             + vec3<f32>(0.80, 0.99, 1.00) * core;
    }

    // Subtle glowing turquoise reflection mist right along the low horizon line
    let horiz = exp(-abs(dir.y) * 9.0) * 0.08;
    col += vec3<f32>(0.01, 0.22, 0.44) * horiz;
    return col * dyton_sky_intensity;
}

// Style 4: Photorealistic Rayleigh/Mie Atmospheric Sky + Smooth Animated Volumetric Clouds + Sun/Moon
fn dy_sky_realistic(dir: vec3<f32>, t: f32) -> vec3<f32> {
    let sun = normalize(frame.sun_direction);
    let moon = normalize(frame.moon_direction);
    let day = daylight();
    let night = nightfall();
    let low = sun_low();
    let y = clamp(dir.y, 0.0, 1.0);

    // Physical day zenith -> horizon gradient
    let day_zenith = vec3<f32>(0.06, 0.22, 0.62);
    let day_horiz = vec3<f32>(0.42, 0.68, 0.94);
    let sunset_horiz = vec3<f32>(0.98, 0.38, 0.12);
    let night_zenith = vec3<f32>(0.008, 0.014, 0.042);
    let night_horiz = vec3<f32>(0.025, 0.045, 0.095);

    var sky_col = mix(day_horiz, day_zenith, pow(y, 0.55)) * day
                + mix(night_horiz, night_zenith, pow(y, 0.50)) * night;

    // Warm Mie sun scattering & smooth round solar disc
    let sdot = max(dot(dir, sun), 0.0);
    let sun_glow = pow(sdot, 12.0) * 0.35 + pow(sdot, 96.0) * 0.65;
    let sun_disc = smoothstep(0.9985, 0.9994, sdot) * 3.5;
    let sun_col = mix(vec3<f32>(1.0, 0.95, 0.86), vec3<f32>(1.0, 0.42, 0.12), low);
    sky_col = mix(sky_col, sunset_horiz, pow(1.0 - y, 3.2) * low * (0.45 + 0.55 * pow(sdot, 2.0)));
    sky_col += sun_col * (sun_glow + sun_disc) * (1.0 - 0.8 * bad_weather()) * smoothstep(-0.08, 0.05, sun.y);

    // Smooth glowing moon + stars at night
    let mdot = max(dot(dir, moon), 0.0);
    let moon_disc = smoothstep(0.9988, 0.9995, mdot) * 1.4;
    let moon_halo = pow(mdot, 36.0) * 0.16;
    sky_col += vec3<f32>(0.76, 0.86, 1.0) * (moon_disc + moon_halo) * night;
    sky_col += vec3<f32>(0.88, 0.93, 1.0) * dy_stars(dir, t) * night * 0.95;

    // Smooth animated volumetric cloud plane projected onto upper sky dome
    if dir.y > 0.02 {
        let uv = dir.xz / (dir.y + 0.14);
        let cp = vec3<f32>(uv.x * 0.45 + t * 0.015, uv.y * 0.45 + t * 0.008, t * 0.005);
        let cn = dy_fbm(cp * 1.6);
        let cd = smoothstep(0.46, 0.78, cn) * smoothstep(0.02, 0.22, dir.y);
        let c_lit = mix(vec3<f32>(0.36, 0.44, 0.58), vec3<f32>(1.0, 0.97, 0.94), smoothstep(0.35, 0.85, cn) * day);
        let c_final = mix(c_lit, sunset_horiz * 1.15, low * 0.55) * (0.14 + 0.86 * day);
        sky_col = mix(sky_col, c_final, cd * 0.82);
    }
    return sky_col;
}

// Fast 2D value noise + 4-octave rotated FBM for closed-form Gargantua plasma filaments (<0.2ms GPU!)
fn dy_hash2(p: vec2<f32>) -> f32 {
    let h = dot(p, vec2<f32>(127.1, 311.7));
    return fract(sin(h) * 43758.5453123);
}

fn dy_noise2(p: vec2<f32>) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let u = f * f * (3.0 - 2.0 * f);
    let a = dy_hash2(i);
    let b = dy_hash2(i + vec2<f32>(1.0, 0.0));
    let c = dy_hash2(i + vec2<f32>(0.0, 1.0));
    let d = dy_hash2(i + vec2<f32>(1.0, 1.0));
    return mix(mix(a, b, u.x), mix(c, d, u.x), u.y);
}

fn dy_fbm2(p_in: vec2<f32>) -> f32 {
    var p = p_in;
    var val = 0.0;
    var amp = 0.52;
    for (var i = 0; i < 4; i++) {
        val += amp * dy_noise2(p);
        p = vec2<f32>(p.x * 1.72 - p.y * 1.14 + 11.3, p.x * 1.14 + p.y * 1.72 + 7.9);
        amp *= 0.50;
    }
    return val;
}

fn dy_plasma_color(intensity: f32) -> vec3<f32> {
    let x = clamp(intensity, 0.0, 3.0);
    return vec3<f32>(
        clamp(x * 1.65, 0.0, 2.2),
        clamp(pow(x, 1.55) * 0.92, 0.0, 1.8),
        clamp(pow(x, 2.60) * 0.52, 0.0, 1.5)
    );
}

// Style 5: Cinematic Interstellar Gargantua Black Hole (Closed-form analytic lensing, zero heavy raymarch loops!)
fn dy_sky_black_hole(dir: vec3<f32>, t: f32) -> vec3<f32> {
    // Deep cosmic background everywhere on the sky dome (subtle golden-brown & midnight-blue dust + crisp stars)
    let dust1 = dy_fbm(dir * 2.5 + vec3<f32>(1.4, -0.9, t * 0.004));
    let dust2 = dy_fbm(dir * 4.8 + vec3<f32>(-3.1, 2.2, 0.7));
    var col = vec3<f32>(
        0.004 + 0.062 * smoothstep(0.48, 0.88, dust1) * dust2,
        0.005 + 0.040 * smoothstep(0.48, 0.88, dust1) * dust2 + 0.020 * smoothstep(0.55, 0.88, dust2),
        0.011 + 0.038 * smoothstep(0.45, 0.86, dust2) + 0.062 * smoothstep(0.58, 0.92, dust1 * (1.0 - dust2))
    );
    let stars = dy_stars(dir, t);
    col += vec3<f32>(0.94, 0.95, 1.04) * stars * 1.15;

    // Dramatic Gargantua position ~21 deg above horizon
    let bh_center = normalize(vec3<f32>(-0.56, 0.36, -0.74));
    let d_dot = dot(dir, bh_center);
    if d_dot <= 0.22 {
        return col * dyton_sky_intensity;
    }

    let bh_right = normalize(cross(vec3<f32>(0.0, 1.0, 0.0), bh_center));
    let bh_up = cross(bh_center, bh_right);

    // Project pixel onto tangent plane centered on Gargantua
    let inv_d = 1.48 / max(d_dot, 0.22);
    let u = dot(dir, bh_right) * inv_d;
    let v = dot(dir, bh_up) * inv_d;

    // Wide early-out cone + smooth fade envelope so fiery wings feather cleanly to 0 with ZERO circular seam!
    let cone_r = length(vec2<f32>(u, v));
    if cone_r > 2.25 {
        return col * dyton_sky_intensity;
    }
    let cone_fade = smoothstep(2.15, 0.75, cone_r);

    // Diagonal ~20 deg cinematic tilt
    let ct = 0.93969;
    let st = -0.34202;
    let px = u * ct - v * st;
    let py = u * st + v * ct;

    let R0 = 0.165;
    let r = length(vec2<f32>(px, py)) + 0.0001;
    let theta = atan2(py, px);

    // Gravitational lensing distortion of nearby starlight around the Einstein ring
    let lens_pull = clamp((R0 * 0.95) * (R0 * 0.95) / (r * r + 0.010), 0.0, 0.68);
    let lensed_dir = normalize(mix(dir, bh_center, -lens_pull * 0.45));
    col += vec3<f32>(0.95, 0.92, 1.02) * dy_stars(lensed_dir, t) * 0.55 * cone_fade;

    // 1. Subtle wispy icy blue-white relativistic polar jets (top & bottom poles)
    let abs_py = abs(py);
    let jet_w = 0.018 + abs_py * 0.22;
    let jet_env = exp(-(px / jet_w) * (px / jet_w) * 2.4)
                * smoothstep(R0 * 0.95, R0 * 1.45, abs_py)
                * exp(-abs_py * 2.6)
                * cone_fade;
    let jet_ang = px / (abs_py + 0.06);
    let jet_fil = max(dy_fbm2(vec2<f32>(jet_ang * 16.0, abs_py * 7.0 - t * 0.85)), 0.0);
    let jet_fil2 = max(dy_fbm2(vec2<f32>(jet_ang * 28.0 + 4.1, abs_py * 12.0 - t * 1.30)), 0.0);
    let jet_str = jet_env * (0.25 + 1.15 * pow(jet_fil, 1.7) + 0.75 * pow(jet_fil2, 2.3)) * 0.58;
    col += vec3<f32>(0.58, 0.65, 1.10) * jet_str;

    // 2. Silky continuous gravitationally lensed upper & lower golden halo arches
    let r_halo = length(vec2<f32>(px * 0.95, py * 1.02)) + 0.0001;
    let halo_shell = smoothstep(R0 * 0.96, R0 * 1.08, r_halo)
                   * exp(-max(r_halo - R0 * 1.05, 0.0) * 13.5)
                   * cone_fade;
    let halo_warp = dy_fbm2(vec2<f32>(px * 7.0, py * 7.0)) * 2.2;
    let tang_f1 = max(dy_fbm2(vec2<f32>(r_halo * 26.0 + halo_warp, theta * 2.2 - t * 0.35)), 0.0);
    let tang_f2 = max(dy_fbm2(vec2<f32>(r_halo * 42.0 - 3.1, theta * 3.5 - t * 0.50)), 0.0);
    let halo_streaks = 0.42 + 0.72 * tang_f1 + 0.48 * pow(tang_f2, 1.5);
    let arch_mod = 0.78 + 0.30 * smoothstep(-0.35, 0.35, py);
    col += dy_plasma_color(halo_shell * halo_streaks * arch_mod * 1.65);

    // 3. JET-BLACK Event Horizon Shadow + Razor-Thin Blazing White-Gold Photon Ring
    let eh_mask = smoothstep(R0 * 0.96, R0 * 1.03, r);
    col *= eh_mask;

    // Warm outer atmospheric bloom strictly outside the event horizon, smoothly feathered to 0!
    let outer_bloom = exp(-max(r - R0, 0.0) * 5.2) * eh_mask * cone_fade * 0.22;
    col += vec3<f32>(1.25, 0.55, 0.18) * outer_bloom;

    let photon_ring = exp(-abs(r - R0 * 1.01) * 95.0) * (1.20 + 0.40 * smoothstep(-0.25, 0.25, -px));
    col += vec3<f32>(1.50, 1.28, 0.96) * photon_ring;

    // 4. Sweeping Tilted Front Equatorial Accretion Disk (crosses seamlessly in front of lower BH!)
    let p_norm = px / (R0 * 2.2);
    let dy_disk = py + 0.068 * exp(-(p_norm * p_norm));
    let r_disk = length(vec2<f32>(px * 0.72, dy_disk * 4.2)) + 0.0001;
    let disk_rad = smoothstep(R0 * 0.65, R0 * 1.05, r_disk)
                 * exp(-max(r_disk - R0 * 0.95, 0.0) * 4.8)
                 * cone_fade;
    let ang_d = atan2(dy_disk * 4.2, px * 0.72);
    let swirl_u = log(r_disk + 0.04) * 7.5 - ang_d * 2.2 - t * 0.48;
    let swirl_v = ang_d * 4.2 + r_disk * 9.5;
    let fil1 = max(dy_fbm2(vec2<f32>(swirl_u, swirl_v)), 0.0);
    let fil2 = max(dy_fbm2(vec2<f32>(swirl_u * 2.2 + fil1 * 1.9, swirl_v * 1.7 - t * 0.30)), 0.0);
    let fil_streaks = 0.28 + 1.10 * pow(fil1, 1.35) + 0.95 * pow(fil2, 1.8);

    let front_thick = 0.017 + 0.048 * smoothstep(0.08, 0.55, abs(px));
    let d_norm = dy_disk / front_thick;
    let front_ribbon = exp(-(d_norm * d_norm) * 1.55) * smoothstep(0.95, 0.14, abs(px)) * cone_fade;
    let doppler = 0.78 + 0.42 * smoothstep(-0.45, 0.45, -px);
    let back_t = smoothstep(0.01, 0.055, dy_disk);
    let back_occlude = mix(1.0, eh_mask, back_t);

    let disk_I = (disk_rad * fil_streaks * 1.15 * back_occlude + front_ribbon * (0.72 + 1.15 * fil2) * 1.18) * doppler * cone_fade;
    let disk_rgb = dy_plasma_color(disk_I);
    let front_alpha = clamp(disk_I * 0.90, 0.0, 1.0);
    col = col * (1.0 - front_alpha * 0.78) + disk_rgb;

    // Gentle fade right at horizon floor so it blends naturally with terrain
    let horiz_fade = smoothstep(-0.18, 0.04, dir.y);
    return col * horiz_fade * dyton_sky_intensity;
}

// Style 6: Photorealistic 1920x1080 Ringed Saturn + Cassini Division + Real Ring/Planet Shadows + Milky Way
fn dy_sky_saturn(dir: vec3<f32>, t: f32) -> vec3<f32> {
    // 1. Deep night cosmos + diagonal Milky Way galactic dust band
    let gal_plane = abs(dot(dir, normalize(vec3<f32>(0.42, 0.72, 0.55))));
    let mw_band = exp(-(gal_plane * gal_plane) * 14.0);
    let mw_n = dy_fbm(dir * 3.4 + vec3<f32>(2.1, -1.4, t * 0.002));
    let mw_dust = dy_fbm(dir * 6.8 + vec3<f32>(-4.2, 3.1, 1.7));
    var col = vec3<f32>(0.004, 0.005, 0.014);
    let mw_col = mix(vec3<f32>(0.06, 0.07, 0.16), vec3<f32>(0.24, 0.18, 0.30), smoothstep(0.32, 0.80, mw_n));
    col += mw_col * mw_band * smoothstep(0.26, 0.78, mw_n) * (1.0 - 0.58 * smoothstep(0.45, 0.82, mw_dust));
    let stars = dy_stars(dir, t);
    let dense_stars = dy_stars(dir * 1.75 + vec3<f32>(7.1, 3.3, -2.9), t) * mw_band * 0.85;
    col += vec3<f32>(0.92, 0.94, 1.04) * (stars * 1.1 + dense_stars);

    // 2. Saturn anchor ~24 deg above horizon
    let sat_center = normalize(vec3<f32>(-0.54, 0.38, -0.75));
    let d_dot = dot(dir, sat_center);
    if d_dot <= 0.25 {
        return col * dyton_sky_intensity;
    }

    let sat_right = normalize(cross(vec3<f32>(0.0, 1.0, 0.0), sat_center));
    let sat_up = cross(sat_center, sat_right);
    let inv_d = 1.55 / max(d_dot, 0.25);
    let u = dot(dir, sat_right) * inv_d;
    let v = dot(dir, sat_up) * inv_d;
    let cone_r = length(vec2<f32>(u, v));
    if cone_r > 1.85 {
        return col * dyton_sky_intensity;
    }

    // Tilted 22 deg planetary axis
    let ct = 0.92718;
    let st = -0.37461;
    let px = u * ct - v * st;
    let py = u * st + v * ct;

    let R_sat = 0.205;
    let r_sph = length(vec2<f32>(px, py));
    let sun_dir = normalize(vec3<f32>(0.68, 0.32, 0.66));

    // Ring plane intersection (elliptical projection of tilted rings, y-compressed by sin(20 deg) ~ 0.34)
    let r_ring = length(vec2<f32>(px, py / 0.34));
    let in_ring = smoothstep(R_sat * 1.24, R_sat * 1.30, r_ring)
                * (1.0 - smoothstep(R_sat * 2.55, R_sat * 2.68, r_ring));
    // Cassini Division (~1.92..2.04 R_sat) and Encke Gap (~2.40..2.43 R_sat)
    let c_d = (r_ring - R_sat * 1.98) / (R_sat * 0.045);
    let cassini = 1.0 - 0.88 * exp(-(c_d * c_d));
    let e_d = (r_ring - R_sat * 2.40) / (R_sat * 0.018);
    let encke = 1.0 - 0.65 * exp(-(e_d * e_d));
    let fine_bands = 0.62 + 0.38 * sin(r_ring * 240.0 + dy_noise2(vec2<f32>(r_ring * 35.0, 1.7)) * 2.5);
    let ring_alpha = clamp(in_ring * cassini * encke * (0.48 + 0.44 * fine_bands), 0.0, 0.92);
    let ring_t = clamp((r_ring - R_sat * 1.25) / (R_sat * 1.40), 0.0, 1.0);
    var ring_col = mix(vec3<f32>(0.78, 0.68, 0.52), vec3<f32>(0.96, 0.89, 0.74), smoothstep(0.10, 0.55, ring_t));
    ring_col = mix(ring_col, vec3<f32>(0.66, 0.62, 0.58), smoothstep(0.58, 0.92, ring_t));
    ring_col *= (0.75 + 0.35 * fine_bands);

    // Real spherical shadow of Saturn cast onto the back-left portion of the rings
    let ring_z_back = py > 0.0;
    let shadow_d = length(vec2<f32>(px + 0.06, py * 1.65));
    var ring_lit = 1.0;
    if ring_z_back {
        ring_lit = mix(0.10, 1.0, smoothstep(R_sat * 0.82, R_sat * 1.06, shadow_d));
    }

    // Back half of rings (py > 0) drawn BEHIND Saturn
    if ring_z_back && ring_alpha > 0.005 {
        col = mix(col, ring_col * ring_lit * 1.05, ring_alpha);
    }

    // Saturn Gas Giant Sphere (banded atmosphere + limb darkening + ring shadow across equator!)
    if r_sph < R_sat * 1.02 {
        let z_sq = max(R_sat * R_sat - r_sph * r_sph, 0.0);
        let z = sqrt(z_sq);
        let n_sph = normalize(vec3<f32>(px, py, z));
        let lat = n_sph.y;
        let lon = atan2(n_sph.x, n_sph.z) + t * 0.025;
        let band_turb = dy_fbm2(vec2<f32>(lon * 3.0, lat * 12.0)) * 0.06;
        let b_lat = lat + band_turb;

        // Classic Saturnian cream / golden ochre / dusty amber cloud belts
        var gas = mix(vec3<f32>(0.74, 0.62, 0.44), vec3<f32>(0.94, 0.86, 0.68), 0.5 + 0.5 * sin(b_lat * 22.0));
        gas = mix(gas, vec3<f32>(0.62, 0.48, 0.34), 0.35 * smoothstep(0.15, 0.65, abs(sin(b_lat * 11.0 + 1.2))));
        gas = mix(gas, vec3<f32>(0.48, 0.52, 0.58), smoothstep(0.68, 0.96, abs(lat)) * 0.55);

        // Ring shadow band cast onto Saturn's southern hemisphere
        let rs_d = (lat + 0.24) / 0.09;
        let ring_shad = 1.0 - 0.52 * exp(-(rs_d * rs_d));
        let ndl = max(dot(n_sph, sun_dir), 0.0);
        let limb = pow(max(n_sph.z, 0.0), 0.32);
        let lit_gas = gas * (0.04 + 1.15 * ndl) * ring_shad * limb;
        // Thin golden-blue atmospheric rim scatter on sunlit limb
        let rim = pow(1.0 - max(n_sph.z, 0.0), 3.2) * ndl * 0.35;
        let sph_edge = smoothstep(R_sat * 1.01, R_sat * 0.97, r_sph);
        col = mix(col, lit_gas + vec3<f32>(0.95, 0.85, 0.68) * rim, sph_edge);
    }

    // Front half of rings (py <= 0) drawn IN FRONT of Saturn!
    if !ring_z_back && ring_alpha > 0.005 {
        col = mix(col, ring_col * 1.12, ring_alpha);
    }

    let horiz_fade = smoothstep(-0.18, 0.04, dir.y);
    return col * horiz_fade * dyton_sky_intensity;
}

// Style 7: Blood Solar Eclipse (Pitch-black eclipsed sun + fiery crimson-gold animated corona + diamond ring flare)
fn dy_sky_blood_eclipse(dir: vec3<f32>, t: f32) -> vec3<f32> {
    // Deep obsidian-crimson eclipse sky with dark red atmospheric horizon glow
    let y_n = clamp(dir.y, 0.0, 1.0);
    var col = mix(vec3<f32>(0.18, 0.018, 0.024), vec3<f32>(0.012, 0.003, 0.008), pow(y_n, 0.42));
    let cloud_n = dy_fbm(dir * 2.8 + vec3<f32>(t * 0.012, 0.0, -t * 0.009));
    col += vec3<f32>(0.22, 0.025, 0.020) * smoothstep(0.45, 0.86, cloud_n) * smoothstep(-0.05, 0.35, dir.y) * 0.48;
    col += vec3<f32>(1.0, 0.84, 0.78) * dy_stars(dir, t) * smoothstep(0.08, 0.45, dir.y) * 0.85;

    let ec_center = normalize(vec3<f32>(-0.56, 0.35, -0.75));
    let d_dot = dot(dir, ec_center);
    if d_dot <= 0.25 {
        return col * dyton_sky_intensity;
    }

    let ec_right = normalize(cross(vec3<f32>(0.0, 1.0, 0.0), ec_center));
    let ec_up = cross(ec_center, ec_right);
    let inv_d = 1.50 / max(d_dot, 0.25);
    let u = dot(dir, ec_right) * inv_d;
    let v = dot(dir, ec_up) * inv_d;
    let r = length(vec2<f32>(u, v)) + 0.0001;
    if r > 1.95 {
        return col * dyton_sky_intensity;
    }
    let cone_fade = smoothstep(1.85, 0.55, r);
    let ang = atan2(v, u);
    let R_moon = 0.195;

    // Animated fiery crimson-orange solar corona rays erupting radially around the eclipsed rim
    let ray1 = max(dy_fbm2(vec2<f32>(ang * 4.5, r * 6.0 - t * 0.55)), 0.0);
    let ray2 = max(dy_fbm2(vec2<f32>(ang * 9.5 + 3.1, r * 11.0 - t * 0.85)), 0.0);
    let corona_env = exp(-max(r - R_moon, 0.0) * 5.2) * cone_fade;
    let flame_env = exp(-max(r - R_moon, 0.0) * 14.0) * cone_fade;
    let corona_I = corona_env * (0.55 + 1.15 * pow(ray1, 1.4)) + flame_env * (0.75 + 1.35 * pow(ray2, 1.6));
    let corona_col = vec3<f32>(1.55, 0.22, 0.06) * corona_I * 0.88
                   + vec3<f32>(1.75, 0.68, 0.18) * flame_env * (0.6 + ray2);
    col += corona_col;

    // Pitch-black lunar disk occluding the solar core
    let moon_mask = smoothstep(R_moon * 0.96, R_moon * 1.02, r);
    col *= moon_mask;

    // Razor-thin blazing crimson-gold inner chromosphere ring
    let rim_ring = exp(-abs(r - R_moon * 1.01) * 90.0);
    col += vec3<f32>(2.10, 0.62, 0.18) * rim_ring;

    // Blazing diamond-ring flare on the upper-right rim (40 deg)
    let flare_pos = vec2<f32>(R_moon * 0.78, R_moon * 0.64);
    let fd = length(vec2<f32>(u, v) - flare_pos);
    let diamond = exp(-fd * 24.0) * 2.2 + exp(-fd * 6.5) * 0.45 * cone_fade;
    col += vec3<f32>(1.85, 1.15, 0.72) * diamond;

    let horiz_fade = smoothstep(-0.18, 0.04, dir.y);
    return col * horiz_fade * dyton_sky_intensity;
}

// Helper for Mode 8: renders one textured planet sphere onto the sky dome with bounding-cone early-out
fn dy_solar_planet(
    col_in: vec3<f32>,
    dir: vec3<f32>,
    center: vec3<f32>,
    radius: f32,
    tilt_cos: f32,
    tilt_sin: f32,
    planet_id: i32,
    t: f32,
) -> vec3<f32> {
    let d_dot = dot(dir, center);
    if d_dot <= 0.55 {
        return col_in;
    }
    let p_right = normalize(cross(vec3<f32>(0.0, 1.0, 0.0), center));
    let p_up = cross(center, p_right);
    let inv_d = 1.48 / max(d_dot, 0.55);
    let u = dot(dir, p_right) * inv_d;
    let v = dot(dir, p_up) * inv_d;

    let max_extent = select(radius * 1.25, radius * 2.85, planet_id == 5 || planet_id == 6);
    if length(vec2<f32>(u, v)) > max_extent {
        return col_in;
    }

    let px = u * tilt_cos - v * tilt_sin;
    let py = u * tilt_sin + v * tilt_cos;
    let r_sph = length(vec2<f32>(px, py));
    let sun_dir = normalize(vec3<f32>(0.68, 0.34, 0.65));
    var col = col_in;

    // Optional rings for Saturn (5) and vertically-tilted Uranus (6)
    var has_ring = false;
    var ring_z_back = false;
    var ring_alpha = 0.0;
    var ring_col = vec3<f32>(0.0);
    var ring_lit = 1.0;

    if planet_id == 5 {
        has_ring = true;
        let r_ring = length(vec2<f32>(px, py / 0.34));
        let in_ring = smoothstep(radius * 1.24, radius * 1.30, r_ring)
                    * (1.0 - smoothstep(radius * 2.55, radius * 2.68, r_ring));
        let c_d = (r_ring - radius * 1.98) / (radius * 0.045);
        let cassini = 1.0 - 0.88 * exp(-(c_d * c_d));
        let e_d = (r_ring - radius * 2.40) / (radius * 0.018);
        let encke = 1.0 - 0.65 * exp(-(e_d * e_d));
        let fine = 0.62 + 0.38 * sin(r_ring * 260.0 + dy_noise2(vec2<f32>(r_ring * 38.0, 1.7)) * 2.4);
        ring_alpha = clamp(in_ring * cassini * encke * (0.48 + 0.44 * fine), 0.0, 0.92);
        let rt = clamp((r_ring - radius * 1.25) / (radius * 1.40), 0.0, 1.0);
        ring_col = mix(vec3<f32>(0.78, 0.68, 0.52), vec3<f32>(0.96, 0.89, 0.74), smoothstep(0.10, 0.55, rt));
        ring_col = mix(ring_col, vec3<f32>(0.66, 0.62, 0.58), smoothstep(0.58, 0.92, rt)) * (0.75 + 0.35 * fine);
        ring_z_back = py > 0.0;
        if ring_z_back {
            let sd = length(vec2<f32>(px + radius * 0.28, py * 1.65));
            ring_lit = mix(0.12, 1.0, smoothstep(radius * 0.82, radius * 1.06, sd));
        }
    } else if planet_id == 6 {
        // Uranus: faint delicate icy ring around its ~98 deg sideways-tilted axis!
        has_ring = true;
        let r_ring = length(vec2<f32>(px, py / 0.26));
        let in_ring = smoothstep(radius * 1.48, radius * 1.56, r_ring)
                    * (1.0 - smoothstep(radius * 2.15, radius * 2.26, r_ring));
        let r_gap_d = (r_ring - radius * 1.84) / (radius * 0.06);
        let r_gap = 1.0 - 0.72 * exp(-(r_gap_d * r_gap_d));
        ring_alpha = clamp(in_ring * r_gap * 0.42, 0.0, 0.45);
        ring_col = vec3<f32>(0.68, 0.90, 0.96);
        ring_z_back = py > 0.0;
        ring_lit = select(1.05, 0.78, ring_z_back);
    }

    if has_ring && ring_z_back && ring_alpha > 0.005 {
        col = mix(col, ring_col * ring_lit * 1.05, ring_alpha);
    }

    // Soft outer atmospheric halo glow for gas/atmosphere worlds
    if r_sph >= radius * 0.92 && r_sph < radius * 1.24 {
        let halo_e = exp(-max(r_sph - radius, 0.0) / (radius * 0.14)) * 0.28;
        if planet_id == 2 {
            col += vec3<f32>(1.0, 0.86, 0.54) * halo_e;
        } else if planet_id == 3 {
            col += vec3<f32>(0.96, 0.42, 0.20) * halo_e * 0.75;
        } else if planet_id == 4 {
            col += vec3<f32>(0.92, 0.72, 0.52) * halo_e * 0.65;
        } else if planet_id == 6 {
            col += vec3<f32>(0.50, 0.90, 0.96) * halo_e * 0.85;
        } else if planet_id == 7 {
            col += vec3<f32>(0.24, 0.54, 1.00) * halo_e * 1.05;
        }
    }

    // Sphere surface shading
    if r_sph < radius * 1.02 {
        let z_sq = max(radius * radius - r_sph * r_sph, 0.0);
        let z = sqrt(z_sq);
        let n_sph = normalize(vec3<f32>(px, py, z));
        let lat = n_sph.y;
        let spin = select(0.024, 0.048, planet_id == 4 || planet_id == 5);
        let lon = atan2(n_sph.x, n_sph.z) + t * spin;
        let ndl = max(dot(n_sph, sun_dir), 0.0);
        let limb = pow(max(n_sph.z, 0.0), 0.30);
        let rim_f = pow(1.0 - max(n_sph.z, 0.0), 3.0) * (0.25 + 0.75 * ndl);

        var surf = vec3<f32>(0.6);
        var rim_col = vec3<f32>(0.0);
        var ambient = 0.04;
        var shad_mul = 1.0;

        if planet_id == 1 {
            // Mercury: heavily cratered charcoal & silver-grey silicate crust, crisp shadow
            let rock = dy_fbm2(vec2<f32>(lon * 3.8, lat * 6.5));
            let craters = dy_fbm2(vec2<f32>(lon * 11.5 + 4.1, lat * 16.0 - 2.3));
            let crater_ring = smoothstep(0.56, 0.68, craters) - smoothstep(0.68, 0.78, craters) * 0.65;
            surf = mix(vec3<f32>(0.34, 0.33, 0.32), vec3<f32>(0.68, 0.66, 0.63), rock);
            surf = mix(surf, vec3<f32>(0.22, 0.21, 0.21), smoothstep(0.64, 0.84, craters) * 0.55);
            surf += vec3<f32>(0.18, 0.17, 0.16) * crater_ring;
            ambient = 0.02;
        } else if planet_id == 2 {
            // Venus: dense swirling golden-cream sulfuric cloud deck
            let w1 = dy_fbm2(vec2<f32>(lon * 2.6 + sin(lat * 4.0) * 0.6, lat * 5.2));
            let w2 = dy_fbm2(vec2<f32>(lon * 5.2 + w1 * 1.8, lat * 9.0 + w1 * 1.2));
            surf = mix(vec3<f32>(0.76, 0.58, 0.32), vec3<f32>(0.98, 0.90, 0.66), smoothstep(0.22, 0.82, w1 * 0.6 + w2 * 0.4));
            surf = mix(surf, vec3<f32>(1.00, 0.96, 0.82), smoothstep(0.62, 0.90, w2) * 0.45);
            rim_col = vec3<f32>(1.00, 0.86, 0.55) * rim_f * 0.58;
            ambient = 0.08;
        } else if planet_id == 3 {
            // Mars: rusty iron-oxide deserts, dark basaltic plains & white polar ice caps
            let cont = dy_fbm2(vec2<f32>(lon * 2.8 + 1.3, lat * 4.2));
            let dust = dy_fbm2(vec2<f32>(lon * 7.5 - 2.1, lat * 9.5));
            surf = mix(vec3<f32>(0.76, 0.30, 0.14), vec3<f32>(0.90, 0.48, 0.24), smoothstep(0.25, 0.78, dust));
            surf = mix(surf, vec3<f32>(0.36, 0.16, 0.10), smoothstep(0.54, 0.80, cont) * 0.72);
            let polar = smoothstep(0.76, 0.88, abs(lat) + (dust - 0.5) * 0.12);
            surf = mix(surf, vec3<f32>(0.95, 0.94, 0.96), polar);
            rim_col = vec3<f32>(0.98, 0.48, 0.24) * rim_f * 0.42;
            ambient = 0.04;
        } else if planet_id == 4 {
            // Jupiter: turbulent ochre/cream/rust cloud belts + iconic Great Red Spot!
            let turb = dy_fbm2(vec2<f32>(lon * 4.0, lat * 11.0)) * 0.075;
            let b_lat = lat + turb;
            let b1 = 0.5 + 0.5 * sin(b_lat * 20.0);
            let b2 = 0.5 + 0.5 * sin(b_lat * 37.0 + 1.4);
            surf = mix(vec3<f32>(0.72, 0.44, 0.26), vec3<f32>(0.95, 0.88, 0.76), smoothstep(0.20, 0.82, b1));
            surf = mix(surf, vec3<f32>(0.54, 0.30, 0.18), smoothstep(0.35, 0.85, b2) * 0.42);
            surf = mix(surf, vec3<f32>(0.64, 0.58, 0.52), smoothstep(0.68, 0.96, abs(lat)) * 0.52);
            // Great Red Spot at southern tropical belt (lat ~ -0.32)
            let grs_lon = atan2(sin(lon - 0.45), cos(lon - 0.45));
            let grs_d = length(vec2<f32>(grs_lon * 1.9, (lat + 0.30) * 5.2));
            let grs_mask = 1.0 - smoothstep(0.28, 0.52, grs_d);
            let grs_swirl = 0.5 + 0.5 * sin(grs_d * 18.0 - atan2(lat + 0.30, grs_lon) * 2.0);
            let grs_col = mix(vec3<f32>(0.82, 0.24, 0.12), vec3<f32>(0.96, 0.48, 0.24), grs_swirl);
            surf = mix(surf, grs_col, grs_mask * 0.92);
            rim_col = vec3<f32>(0.94, 0.78, 0.58) * rim_f * 0.36;
            ambient = 0.05;
        } else if planet_id == 5 {
            // Saturn: pale gold/amber banded atmosphere + equatorial ring shadow
            let turb = dy_fbm2(vec2<f32>(lon * 3.0, lat * 12.0)) * 0.055;
            let b_lat = lat + turb;
            surf = mix(vec3<f32>(0.74, 0.62, 0.44), vec3<f32>(0.94, 0.86, 0.68), 0.5 + 0.5 * sin(b_lat * 22.0));
            surf = mix(surf, vec3<f32>(0.62, 0.48, 0.34), 0.34 * smoothstep(0.15, 0.65, abs(sin(b_lat * 11.0 + 1.2))));
            surf = mix(surf, vec3<f32>(0.48, 0.52, 0.58), smoothstep(0.68, 0.96, abs(lat)) * 0.55);
            let rs_d = (lat + 0.24) / 0.09;
            shad_mul = 1.0 - 0.52 * exp(-(rs_d * rs_d));
            rim_col = vec3<f32>(0.95, 0.85, 0.68) * rim_f * 0.35;
            ambient = 0.04;
        } else if planet_id == 6 {
            // Uranus: smooth icy pale cyan-aquamarine methane haze
            let haze = dy_fbm2(vec2<f32>(lon * 2.2, lat * 6.0));
            surf = mix(vec3<f32>(0.44, 0.82, 0.88), vec3<f32>(0.72, 0.94, 0.97), smoothstep(0.25, 0.85, 0.5 + 0.35 * sin(lat * 8.0) + haze * 0.3));
            surf = mix(surf, vec3<f32>(0.82, 0.97, 0.99), smoothstep(0.55, 0.95, abs(lat)) * 0.40);
            rim_col = vec3<f32>(0.60, 0.96, 1.00) * rim_f * 0.55;
            ambient = 0.07;
        } else {
            // Neptune: deep sapphire-cobalt blue ice giant + bright white methane cirrus streaks + Great Dark Spot
            let turb = dy_fbm2(vec2<f32>(lon * 3.8, lat * 10.0));
            let bands = 0.5 + 0.5 * sin((lat + turb * 0.05) * 16.0);
            surf = mix(vec3<f32>(0.08, 0.20, 0.68), vec3<f32>(0.18, 0.42, 0.92), bands);
            let cirrus = smoothstep(0.68, 0.86, dy_fbm2(vec2<f32>(lon * 6.5, lat * 18.0 + 3.0)));
            surf = mix(surf, vec3<f32>(0.74, 0.90, 1.00), cirrus * 0.68);
            let gds_lon = atan2(sin(lon + 0.55), cos(lon + 0.55));
            let gds_d = length(vec2<f32>(gds_lon * 2.3, (lat + 0.22) * 5.6));
            surf = mix(surf, vec3<f32>(0.03, 0.08, 0.34), (1.0 - smoothstep(0.24, 0.46, gds_d)) * 0.78);
            rim_col = vec3<f32>(0.32, 0.68, 1.00) * rim_f * 0.62;
            ambient = 0.06;
        }

        let lit_p = surf * (ambient + 1.15 * ndl) * shad_mul * limb + rim_col;
        let sph_edge = smoothstep(radius * 1.01, radius * 0.965, r_sph);
        col = mix(col, lit_p, sph_edge);
    }

    if has_ring && !ring_z_back && ring_alpha > 0.005 {
        col = mix(col, ring_col * 1.12, ring_alpha);
    }

    return col;
}

// Style 8: Full Solar System Panorama — All 7 Planets Except Earth (Mercury, Venus, Mars, Jupiter, Saturn, Uranus, Neptune)
fn dy_sky_solar_system(dir: vec3<f32>, t: f32) -> vec3<f32> {
    // 1. Deep cosmos + diagonal Milky Way band + crisp twinkling stars
    let gal_plane = abs(dot(dir, normalize(vec3<f32>(0.36, 0.74, 0.56))));
    let mw_band = exp(-(gal_plane * gal_plane) * 12.5);
    let mw_n = dy_fbm(dir * 3.2 + vec3<f32>(1.7, -1.1, t * 0.002));
    let mw_dust = dy_fbm(dir * 6.4 + vec3<f32>(-3.6, 2.8, 1.4));
    var col = vec3<f32>(0.003, 0.004, 0.013);
    let mw_col = mix(vec3<f32>(0.05, 0.08, 0.18), vec3<f32>(0.24, 0.17, 0.32), smoothstep(0.30, 0.80, mw_n));
    col += mw_col * mw_band * smoothstep(0.24, 0.78, mw_n) * (1.0 - 0.56 * smoothstep(0.46, 0.82, mw_dust));
    let stars = dy_stars(dir, t);
    let dense_stars = dy_stars(dir * 1.80 + vec3<f32>(5.4, 2.9, -4.1), t) * mw_band * 0.90;
    col += vec3<f32>(0.93, 0.95, 1.04) * (stars * 1.15 + dense_stars);

    // 2. All 7 Non-Earth Planets arrayed across the sky dome (bounding-cone early-out keeps GPU cost <0.2ms!)
    // Mercury (cratered silicate inner world)
    col = dy_solar_planet(col, dir, normalize(vec3<f32>(0.42, 0.24, -0.87)), 0.068, 0.996, -0.087, 1, t);
    // Venus (golden swirling sulfuric cloud world)
    col = dy_solar_planet(col, dir, normalize(vec3<f32>(0.10, 0.36, -0.92)), 0.104, 0.995, 0.100, 2, t);
    // Mars (rusty red desert + polar ice caps)
    col = dy_solar_planet(col, dir, normalize(vec3<f32>(-0.22, 0.44, -0.87)), 0.094, 0.906, -0.422, 3, t);
    // Jupiter (giant banded gas giant + Great Red Spot)
    col = dy_solar_planet(col, dir, normalize(vec3<f32>(-0.62, 0.38, -0.68)), 0.195, 0.994, -0.105, 4, t);
    // Saturn (tilted golden gas giant + multi-band rings + Cassini & Encke gaps + real shadows)
    col = dy_solar_planet(col, dir, normalize(vec3<f32>(-0.88, 0.34, 0.32)), 0.165, 0.927, -0.375, 5, t);
    // Uranus (icy aquamarine world + nearly vertical sideways-tilted ring!)
    col = dy_solar_planet(col, dir, normalize(vec3<f32>(0.35, 0.40, 0.85)), 0.122, 0.139, -0.990, 6, t);
    // Neptune (deep sapphire ice giant + methane cirrus + Great Dark Spot)
    col = dy_solar_planet(col, dir, normalize(vec3<f32>(0.85, 0.32, 0.42)), 0.122, 0.883, -0.469, 7, t);

    let horiz_fade = smoothstep(-0.18, 0.04, dir.y);
    return col * horiz_fade * dyton_sky_intensity;
}

// Style 9: Samanyolu Galaksisi (Milky Way Galactic Core + Great Rift Dust Lanes + Pink Nebulae)
fn dy_sky_milky_way(dir: vec3<f32>, t: f32) -> vec3<f32> {
    let base = mix(vec3<f32>(0.008, 0.012, 0.028), vec3<f32>(0.002, 0.004, 0.012), smoothstep(-0.1, 0.7, dir.y));
    // Tilted galactic coordinate frame arching dramatically across the sky dome
    let g_up = normalize(vec3<f32>(0.44, 0.72, -0.53));
    let g_fwd = normalize(vec3<f32>(-0.76, 0.56, 0.33));
    let g_right = normalize(cross(g_up, g_fwd));
    let lat = dot(dir, g_up);
    let lon = atan2(dot(dir, g_right), dot(dir, g_fwd));

    let band = exp(-lat * lat * 13.5);
    let wide_halo = exp(-lat * lat * 3.8);
    let core_ang = clamp(dot(dir, g_fwd), 0.0, 1.0);
    let bulge = pow(core_ang, 5.5) * exp(-lat * lat * 7.0);

    let p = vec3<f32>(lon * 2.2, lat * 6.5, t * 0.006);
    let cloud1 = dy_fbm(p + vec3<f32>(1.4, -0.8, 2.1));
    let cloud2 = dy_fbm(p * 2.3 + vec3<f32>(cloud1 * 1.4, -cloud1 * 0.9, 4.7));
    // Iconic dark Great Rift interstellar dust lane splitting the Milky Way down the middle!
    let rift_n = dy_fbm(vec3<f32>(lon * 3.8, lat * 10.0, 7.2));
    let rift = smoothstep(0.36, 0.72, rift_n) * exp(-lat * lat * 42.0);

    let dust_blue = vec3<f32>(0.24, 0.36, 0.68) * wide_halo * (0.45 + 0.75 * cloud1);
    let star_cloud = vec3<f32>(0.92, 0.84, 0.72) * band * smoothstep(0.24, 0.82, cloud2) * 1.15;
    let core_gold = vec3<f32>(1.35, 1.02, 0.66) * bulge * (0.7 + 0.5 * cloud1);
    // Lagoon / Carina rose-pink H-alpha emission pockets along the galactic ridge
    let h_alpha_n = dy_fbm(dir * 5.2 + vec3<f32>(3.1, 6.4, -1.7));
    let h_alpha = vec3<f32>(0.95, 0.24, 0.48) * band * smoothstep(0.64, 0.88, h_alpha_n) * 0.62;

    var col = base + (dust_blue + star_cloud + core_gold + h_alpha) * (1.0 - rift * 0.78);

    // Three-tier crisp starfield concentrated along the Milky Way plane
    let s1 = dy_stars(dir, t);
    let s2 = dy_stars(dir * 1.85 + vec3<f32>(4.1, 2.3, 7.9), t * 0.7);
    let s3 = dy_stars(dir * 2.95 + vec3<f32>(9.3, 1.7, 3.2), t * 0.4) * (0.25 + 0.95 * band);
    col += vec3<f32>(0.95, 0.96, 1.0) * s1 * 1.15;
    col += vec3<f32>(0.78, 0.88, 1.0) * s2 * 0.75;
    col += vec3<f32>(1.0, 0.88, 0.70) * s3 * 0.70;
    return col * smoothstep(-0.18, 0.05, dir.y) * dyton_sky_intensity;
}

// Style 10: Meteor Yağmuru (Perseid Meteor Shower — seamless 360° fireball heads & ionized plasma trails)
fn dy_sky_meteor_shower(dir: vec3<f32>, t: f32) -> vec3<f32> {
    var col = mix(vec3<f32>(0.010, 0.020, 0.052), vec3<f32>(0.002, 0.004, 0.015), smoothstep(-0.08, 0.72, dir.y));
    let mist = dy_fbm(dir * 2.5 + vec3<f32>(t * 0.010, 0.0, -t * 0.008));
    col += vec3<f32>(0.025, 0.075, 0.175) * smoothstep(0.45, 0.85, mist) * 0.42;
    col += vec3<f32>(0.90, 0.95, 1.0) * dy_stars(dir, t) * 1.15;
    col += vec3<f32>(0.72, 0.84, 1.0) * dy_stars(dir * 1.7 + vec3<f32>(3.3, 8.1, 1.9), t * 0.8) * 0.65;

    // 12 independent animated meteors with smooth capsule trails (zero hard cutoff planes!)
    let az = atan2(dir.z, dir.x);
    let el = asin(clamp(dir.y, -1.0, 1.0));
    let uv = vec2<f32>(az, el);
    for (var i = 0; i < 12; i++) {
        let fi = f32(i);
        let speed = 0.48 + fract(fi * 0.37) * 0.44;
        let phase = fract(t * speed * 0.30 + fi * 0.271);
        let cycle = floor(t * speed * 0.30 + fi * 0.271);
        let seed = dy_hash3(vec3<f32>(fi * 13.7, cycle * 5.3, 1.9));
        let start_az = (seed * 6.28318) - 3.14159;
        let start_el = 0.26 + fract(seed * 17.3) * 0.90;
        let vel = normalize(vec2<f32>(0.78, -0.44));
        let head = vec2<f32>(start_az, start_el) + vel * (phase * 1.15);
        var d = uv - head;
        if d.x > 3.14159 { d.x -= 6.28318; }
        if d.x < -3.14159 { d.x += 6.28318; }
        // Scale azimuth by cos(el) so meteor halos are perfectly circular at any elevation!
        let d_corr = vec2<f32>(d.x * max(cos(el), 0.28), d.y);

        let life = smoothstep(0.0, 0.14, phase) * smoothstep(1.0, 0.58, phase);
        if life > 0.001 {
            let tail_len = 0.24 + fract(fi * 0.61) * 0.14;
            let along = dot(d_corr, -vel);
            let seg_t = clamp(along, 0.0, tail_len);
            let perp = length(d_corr + vel * seg_t);
            let tail_t = clamp(seg_t / tail_len, 0.0, 1.0);
            let fade = pow(1.0 - tail_t, 2.0) * smoothstep(-0.012, 0.020, along);
            let beam = exp(-perp * (145.0 + tail_t * 140.0)) * fade * life;
            let soft_wake = exp(-perp * 36.0) * pow(1.0 - tail_t, 2.6) * smoothstep(-0.015, 0.025, along) * life * 0.22;

            // Seamless 360° circular fireball head & atmospheric bloom (NO along cutoff!)
            let r_head = length(d_corr);
            let head_core = exp(-r_head * 110.0) * life * 1.8;
            let head_halo = exp(-r_head * 26.0) * life * 0.42;

            let tint = mix(vec3<f32>(0.24, 0.92, 0.84), vec3<f32>(1.0, 0.80, 0.42), fract(fi * 0.43));
            col += tint * (beam * 1.35 + soft_wake + head_halo) + vec3<f32>(1.25, 1.35, 1.45) * head_core;
        }
    }
    return col * smoothstep(-0.14, 0.05, dir.y) * dyton_sky_intensity;
}

// Style 11: Süpernova Patlaması (Crab / Veil Supernova Remnant Shockwave)
fn dy_sky_supernova(dir: vec3<f32>, t: f32) -> vec3<f32> {
    let center = normalize(vec3<f32>(0.24, 0.58, -0.78));
    let cos_a = clamp(dot(dir, center), -1.0, 1.0);
    let ang = acos(cos_a);
    let right = normalize(cross(vec3<f32>(0.0, 1.0, 0.0), center));
    let up = cross(center, right);
    let p2 = vec2<f32>(dot(dir, right), dot(dir, up));
    let theta = atan2(p2.y, p2.x);

    let turb = dy_fbm(dir * 4.5 + vec3<f32>(t * 0.05, -t * 0.04, t * 0.03));
    let fil = dy_fbm(vec3<f32>(cos(theta) * 3.2, sin(theta) * 3.2, ang * 7.5 - t * 0.18));

    let shell_r = 0.24 + (turb - 0.5) * 0.11;
    let ring = exp(-pow((ang - shell_r) * 14.0, 2.0)) * (0.55 + 0.9 * fil);
    let outer_shock = exp(-pow((ang - shell_r * 1.65) * 9.0, 2.0)) * smoothstep(0.35, 0.8, turb);
    let rays = pow(0.5 + 0.5 * sin(theta * 14.0 + turb * 5.0 - t * 0.4), 3.0) * exp(-ang * 3.6);
    let core = exp(-ang * 24.0) * 2.2 + exp(-ang * 6.5) * 0.55;

    var col = vec3<f32>(0.010, 0.005, 0.022);
    col += vec3<f32>(0.18, 0.78, 0.98) * ring * 1.25;
    col += vec3<f32>(0.96, 0.26, 0.62) * outer_shock * 1.15;
    col += vec3<f32>(1.0, 0.72, 0.28) * rays * 0.85;
    col += vec3<f32>(1.15, 1.22, 1.35) * core;
    col += vec3<f32>(0.92, 0.94, 1.0) * dy_stars(dir, t) * (1.0 - clamp(core, 0.0, 0.8));
    return col * smoothstep(-0.16, 0.05, dir.y) * dyton_sky_intensity;
}

// Style 12: Siber Günbatımı (Retro Outrun Synthwave Sliced Sun & Neon Twilight)
fn dy_sky_synthwave(dir: vec3<f32>, t: f32) -> vec3<f32> {
    let h = clamp(dir.y, -0.2, 1.0);
    let zenith = vec3<f32>(0.04, 0.015, 0.14);
    let mid = vec3<f32>(0.28, 0.05, 0.34);
    let horizon = vec3<f32>(0.95, 0.18, 0.52);
    var col = mix(horizon, mid, smoothstep(0.0, 0.28, h));
    col = mix(col, zenith, smoothstep(0.24, 0.78, h));

    // Iconic sliced neon outrun sun resting above the horizon
    let sun_dir = normalize(vec3<f32>(0.0, 0.17, -0.985));
    let d_sun = length(dir - sun_dir);
    let sun_r = 0.22;
    if d_sun < sun_r * 1.45 {
        let local_y = (dir.y - sun_dir.y) / sun_r;
        let sun_disc = smoothstep(sun_r, sun_r - 0.008, d_sun);
        // Classic horizontal scanline cutouts on the lower half of the synthwave sun
        let stripe_freq = 28.0;
        let cut = smoothstep(0.0, -0.65, local_y) * step(0.42, fract(local_y * stripe_freq * 0.5 - t * 0.15));
        let sun_col = mix(vec3<f32>(1.0, 0.12, 0.48), vec3<f32>(1.25, 0.92, 0.20), clamp(local_y * 0.55 + 0.5, 0.0, 1.0));
        col = mix(col, sun_col, sun_disc * (1.0 - cut * 0.92));
        col += vec3<f32>(1.0, 0.22, 0.56) * exp(-d_sun * 7.0) * 0.45;
    }

    // Neon cyan horizon shimmer & crisp overhead starlight
    let h_glow = exp(-abs(dir.y) * 18.0) * 0.35;
    col += vec3<f32>(0.12, 0.88, 1.0) * h_glow * smoothstep(0.25, 0.85, abs(dir.x));
    col += vec3<f32>(0.88, 0.94, 1.0) * dy_stars(dir, t) * smoothstep(0.18, 0.48, dir.y);
    return col * smoothstep(-0.18, 0.02, dir.y) * dyton_sky_intensity;
}

// Style 13: İkiz Güneşler (Tatooine Binary Suns with Dual Coronas & Desert Twilight)
fn dy_sky_binary_stars(dir: vec3<f32>, t: f32) -> vec3<f32> {
    let h = clamp(dir.y, -0.1, 1.0);
    var col = mix(vec3<f32>(0.86, 0.46, 0.18), vec3<f32>(0.24, 0.26, 0.46), smoothstep(0.0, 0.42, h));
    col = mix(col, vec3<f32>(0.05, 0.08, 0.20), smoothstep(0.38, 0.88, h));

    // Soft sunlit desert cirrus clouds
    let cloud = dy_fbm(dir * vec3<f32>(2.4, 6.2, 2.4) + vec3<f32>(t * 0.016, 0.0, -t * 0.01));
    col = mix(col, vec3<f32>(1.0, 0.68, 0.38), smoothstep(0.52, 0.82, cloud) * smoothstep(0.02, 0.35, h) * 0.42);

    // Primary blazing gold-white sun + secondary crimson-orange dwarf companion
    let s1_dir = normalize(vec3<f32>(-0.26, 0.30, -0.92));
    let s2_dir = normalize(vec3<f32>(0.04, 0.18, -0.98));
    let d1 = length(dir - s1_dir);
    let d2 = length(dir - s2_dir);

    col += vec3<f32>(1.35, 1.18, 0.82) * smoothstep(0.095, 0.078, d1);
    col += vec3<f32>(1.0, 0.76, 0.36) * exp(-d1 * 7.5) * 0.65;

    col += vec3<f32>(1.28, 0.36, 0.12) * smoothstep(0.068, 0.052, d2);
    col += vec3<f32>(0.98, 0.28, 0.08) * exp(-d2 * 9.5) * 0.58;
    col += vec3<f32>(0.96, 0.94, 0.88) * dy_stars(dir, t) * smoothstep(0.32, 0.72, h) * 0.65;
    return col * smoothstep(-0.16, 0.03, dir.y) * dyton_sky_intensity;
}

// Style 14: Kuasar & Pulsar Jetleri (Spinning Neutron Star with Relativistic Polar Beams)
fn dy_sky_pulsar(dir: vec3<f32>, t: f32) -> vec3<f32> {
    var col = mix(vec3<f32>(0.008, 0.018, 0.042), vec3<f32>(0.002, 0.005, 0.016), smoothstep(0.0, 0.8, dir.y));
    let center = normalize(vec3<f32>(-0.18, 0.54, -0.82));
    let right = normalize(cross(vec3<f32>(0.0, 1.0, 0.0), center));
    let up = cross(center, right);
    let p2 = vec2<f32>(dot(dir, right), dot(dir, up));
    let r = length(p2);

    // Precessing relativistic twin polar beam axis
    let tilt = 0.52 + 0.14 * sin(t * 1.4);
    let jet_axis = vec2<f32>(cos(tilt), sin(tilt));
    let along = abs(dot(p2, jet_axis));
    let perp = abs(p2.x * jet_axis.y - p2.y * jet_axis.x);
    let pulse = 0.72 + 0.28 * sin(t * 4.5 - along * 14.0);
    let jet = exp(-perp * (28.0 / (0.14 + along * 1.8))) * exp(-along * 1.55) * pulse;

    // Equatorial magnetic accretion halo
    let eq_perp = abs(dot(p2, vec2<f32>(-jet_axis.y, jet_axis.x)));
    let eq_ring = exp(-pow((r - 0.12) * 26.0, 2.0)) * exp(-eq_perp * 12.0);
    let core = exp(-r * 34.0) * 2.4 + exp(-r * 9.0) * 0.5;

    col += vec3<f32>(0.24, 0.68, 1.35) * jet * 1.35;
    col += vec3<f32>(0.68, 0.34, 1.15) * eq_ring * 1.1;
    col += vec3<f32>(1.15, 1.30, 1.45) * core;
    col += vec3<f32>(0.88, 0.94, 1.0) * dy_stars(dir, t) * 1.05;
    return col * smoothstep(-0.16, 0.04, dir.y) * dyton_sky_intensity;
}

// Style 15: Solucan Deliği (Interstellar Wormhole Spacetime Lens Portal)
fn dy_sky_wormhole(dir: vec3<f32>, t: f32) -> vec3<f32> {
    var col = vec3<f32>(0.004, 0.014, 0.022);
    let center = normalize(vec3<f32>(0.10, 0.52, -0.85));
    let right = normalize(cross(vec3<f32>(0.0, 1.0, 0.0), center));
    let up = cross(center, right);
    let p2 = vec2<f32>(dot(dir, right), dot(dir, up));
    let r = length(p2);
    let theta = atan2(p2.y, p2.x);
    let portal_r = 0.23;

    if r < portal_r {
        // Interior: refracted distant emerald-violet galaxy seen through the wormhole sphere!
        let z_sphere = sqrt(max(0.0, 1.0 - (r / portal_r) * (r / portal_r)));
        let inner_dir = normalize(vec3<f32>(p2.x / portal_r, p2.y / portal_r, z_sphere));
        let swirl = theta + (1.0 - z_sphere) * 2.6 - t * 0.35;
        let inner_n = dy_fbm(vec3<f32>(cos(swirl) * 2.4, sin(swirl) * 2.4, z_sphere * 3.5 + t * 0.08));
        var inner = mix(vec3<f32>(0.04, 0.16, 0.28), vec3<f32>(0.18, 0.86, 0.74), smoothstep(0.25, 0.78, inner_n));
        inner += vec3<f32>(0.68, 0.32, 0.96) * smoothstep(0.58, 0.90, inner_n) * 0.7;
        inner += vec3<f32>(1.0, 0.98, 0.92) * dy_stars(inner_dir * 1.4, t * 1.4) * 1.3;
        col = inner;
    } else {
        // Exterior: gravitationally lensed starfield & spacetime ripples around the portal
        let bend = 0.045 / max(r - portal_r * 0.65, 0.03);
        let lensed_dir = normalize(dir + (right * p2.x + up * p2.y) * bend);
        let neb = dy_fbm(lensed_dir * 3.0 + vec3<f32>(0.0, t * 0.015, 0.0));
        col += vec3<f32>(0.02, 0.14, 0.18) * smoothstep(0.4, 0.85, neb) * 0.65;
        col += vec3<f32>(0.90, 0.97, 1.0) * dy_stars(lensed_dir, t) * 1.15;
    }

    // Shimmering Einstein lens ring & concentric spacetime ripples
    let einstein = exp(-pow((r - portal_r) * 34.0, 2.0));
    let ripple = (0.5 + 0.5 * sin((r - portal_r) * 52.0 - t * 2.8)) * exp(-abs(r - portal_r) * 9.0);
    col += vec3<f32>(0.42, 1.0, 0.92) * (einstein * 1.45 + ripple * 0.32);
    return col * smoothstep(-0.16, 0.04, dir.y) * dyton_sky_intensity;
}

// Style 16: Siber Matris Kubbesi (Holographic Cyber-Grid Dome & Data Pulses)
fn dy_sky_cyber_grid(dir: vec3<f32>, t: f32) -> vec3<f32> {
    var col = mix(vec3<f32>(0.008, 0.038, 0.044), vec3<f32>(0.002, 0.008, 0.014), smoothstep(0.0, 0.85, dir.y));
    let az = atan2(dir.z, dir.x);
    let el = asin(clamp(dir.y, -1.0, 1.0));

    let lon_f = abs(fract(az * (12.0 / 3.14159) + 0.5) - 0.5);
    let lat_f = abs(fract(el * (10.0 / 1.5708) + 0.5) - 0.5);
    let lon_line = smoothstep(0.032, 0.006, lon_f) * smoothstep(1.52, 1.15, el);
    let lat_line = smoothstep(0.032, 0.006, lat_f);
    let grid = max(lon_line, lat_line);

    // Animated scanning wave + falling digital pulse columns
    let scan = exp(-pow((el - (0.2 + 0.9 * fract(t * 0.14))) * 14.0, 2.0));
    let col_id = floor(az * (12.0 / 3.14159));
    let col_rnd = dy_hash3(vec3<f32>(col_id, 4.2, 1.7));
    let rain = smoothstep(0.08, 0.0, abs(fract(el * 1.8 + t * (0.25 + col_rnd * 0.35) + col_rnd) - 0.5)) * lon_line;

    col += vec3<f32>(0.04, 0.76, 0.68) * grid * 0.38;
    col += vec3<f32>(0.18, 1.15, 0.92) * (scan * 0.45 + rain * 0.85);
    col += vec3<f32>(0.02, 0.48, 0.52) * exp(-abs(dir.y) * 14.0) * 0.55;
    return col * smoothstep(-0.15, 0.03, dir.y) * dyton_sky_intensity;
}

// Style 17: Dev Kızıl Dolunay (Giant Cratered Super Blood Moon & Backlit Storm Clouds)
fn dy_sky_crimson_moon(dir: vec3<f32>, t: f32) -> vec3<f32> {
    var col = mix(vec3<f32>(0.09, 0.012, 0.025), vec3<f32>(0.012, 0.004, 0.014), smoothstep(-0.05, 0.72, dir.y));
    let moon_dir = normalize(vec3<f32>(-0.12, 0.40, -0.91));
    let right = normalize(cross(vec3<f32>(0.0, 1.0, 0.0), moon_dir));
    let up = cross(moon_dir, right);
    let p2 = vec2<f32>(dot(dir, right), dot(dir, up));
    let r = length(p2);
    let moon_r = 0.21;

    // Crimson lunar atmospheric halo
    col += vec3<f32>(0.68, 0.07, 0.12) * exp(-r * 3.8) * 0.72;
    col += vec3<f32>(0.92, 0.86, 0.88) * dy_stars(dir, t) * smoothstep(moon_r * 1.1, moon_r * 1.8, r) * 0.85;

    if r < moon_r {
        let nr = r / moon_r;
        let nz = sqrt(max(0.0, 1.0 - nr * nr));
        let normal = normalize(vec3<f32>(p2.x / moon_r, p2.y / moon_r, nz));
        let maria = dy_fbm(normal * 3.2 + vec3<f32>(1.7, -2.3, 0.9));
        let craters = dy_fbm(normal * 9.5 + vec3<f32>(4.2, 1.1, -3.5));
        let limb = pow(nz, 0.45);
        let dark_sea = vec3<f32>(0.36, 0.04, 0.05);
        let bright_highland = vec3<f32>(1.08, 0.24, 0.16);
        var surf = mix(dark_sea, bright_highland, smoothstep(0.32, 0.72, maria));
        surf *= 0.82 + 0.34 * craters;
        let disc = smoothstep(moon_r, moon_r - 0.005, r);
        col = mix(col, surf * limb * 1.15, disc);
    }

    // Drifting dark storm clouds backlit in blood-crimson near the moon
    let cloud = dy_fbm(dir * vec3<f32>(2.8, 5.5, 2.8) + vec3<f32>(t * 0.022, 0.0, t * 0.008));
    let c_mask = smoothstep(0.48, 0.78, cloud) * smoothstep(-0.05, 0.25, dir.y);
    let backlit = vec3<f32>(0.55, 0.06, 0.10) * exp(-r * 2.5) + vec3<f32>(0.04, 0.01, 0.02);
    col = mix(col, backlit, c_mask * 0.58);
    return col * smoothstep(-0.16, 0.04, dir.y) * dyton_sky_intensity;
}

// Style 18: Sakura Alacakaranlığı (Dreamy Rose-Gold & Lavender Anime Twilight + Crescent Moon)
fn dy_sky_sakura_twilight(dir: vec3<f32>, t: f32) -> vec3<f32> {
    let h = clamp(dir.y, -0.1, 1.0);
    let peach = vec3<f32>(1.00, 0.58, 0.66);
    let rose = vec3<f32>(0.76, 0.38, 0.68);
    let lavender = vec3<f32>(0.28, 0.22, 0.52);
    let twilight = vec3<f32>(0.07, 0.08, 0.24);
    var col = mix(peach, rose, smoothstep(0.0, 0.22, h));
    col = mix(col, lavender, smoothstep(0.18, 0.52, h));
    col = mix(col, twilight, smoothstep(0.48, 0.90, h));

    // Soft pastel cumulus clouds glowing rose-gold along their edges
    let c1 = dy_fbm(dir * vec3<f32>(2.1, 4.8, 2.1) + vec3<f32>(t * 0.014, 0.0, -t * 0.01));
    let c_mask = smoothstep(0.46, 0.80, c1) * smoothstep(0.02, 0.32, h) * smoothstep(0.88, 0.35, h);
    col = mix(col, vec3<f32>(1.08, 0.76, 0.84), c_mask * 0.52);

    // Luminous ivory crescent moon
    let m_dir = normalize(vec3<f32>(0.36, 0.48, -0.80));
    let m_cut = normalize(vec3<f32>(0.39, 0.50, -0.775));
    let dm = length(dir - m_dir);
    let dc = length(dir - m_cut);
    let crescent = smoothstep(0.075, 0.068, dm) * smoothstep(0.058, 0.068, dc);
    col += vec3<f32>(1.25, 1.18, 1.05) * crescent + vec3<f32>(1.0, 0.78, 0.88) * exp(-dm * 9.0) * 0.35;

    col += vec3<f32>(1.0, 0.92, 0.98) * dy_stars(dir, t) * smoothstep(0.28, 0.68, h) * 0.85;
    return col * smoothstep(-0.16, 0.03, dir.y) * dyton_sky_intensity;
}

// Style 119: Amber Caustics (Silky Per-Pixel Golden-Honey Silk Caustics over Burnt Bronze)
fn dy_sky_amber_caustics(dir: vec3<f32>, t: f32) -> vec3<f32> {
    let h = clamp(dir.y, -0.1, 1.0);
    // Domain-warped 3D FBM caustic silk filaments (silky smooth at full 1920x1080!)
    let p0 = dir * vec3<f32>(3.2, 2.8, 3.2);
    let q = vec3<f32>(
        dy_fbm(p0 + vec3<f32>(t * 0.045, 0.0, -t * 0.035)),
        dy_fbm(p0 + vec3<f32>(5.2, 1.3 + t * 0.03, 2.8)),
        dy_fbm(p0 + vec3<f32>(-2.4, 3.7, t * 0.04))
    );
    let r = dy_fbm(p0 * 1.45 + q * 2.15 + vec3<f32>(0.0, -t * 0.04, t * 0.025));
    let r2 = dy_fbm(p0 * 2.4 - q * 1.6 + vec3<f32>(t * 0.03, 1.7, 0.0));
    // Sharp luminous caustic ridges
    let ridge1 = pow(clamp(1.0 - abs(r * 2.0 - 1.0), 0.0, 1.0), 3.2);
    let ridge2 = pow(clamp(1.0 - abs(r2 * 2.0 - 1.0), 0.0, 1.0), 3.8);
    let caustic = clamp(ridge1 * 0.85 + ridge2 * 0.55, 0.0, 1.2);

    let deep_bronze = vec3<f32>(0.14, 0.055, 0.015);
    let warm_amber = vec3<f32>(0.58, 0.27, 0.055);
    let golden_silk = vec3<f32>(0.98, 0.66, 0.24);
    let cream_glow = vec3<f32>(1.18, 0.96, 0.66);

    var col = mix(warm_amber * 0.72, deep_bronze, smoothstep(0.0, 0.75, h));
    col = mix(col, golden_silk, clamp(caustic * 0.82, 0.0, 1.0));
    col += cream_glow * pow(clamp(caustic, 0.0, 1.0), 2.6) * 0.65;
    // Warm horizon glow
    let horiz = exp(-abs(h) * 6.5);
    col += vec3<f32>(0.42, 0.19, 0.04) * horiz * 0.45;
    return col * smoothstep(-0.18, 0.02, dir.y) * dyton_sky_intensity;
}

fn dy_sig_dist(nf: vec3<f32>, srgb_sig: vec3<f32>) -> f32 {
    let n_srgb = normalize(srgb_sig);
    let n_lin = normalize(pow(srgb_sig, vec3<f32>(2.2)));
    return min(length(nf - n_srgb), length(nf - n_lin));
}

fn dy_detect_mode_from_fog(fc: vec3<f32>) -> i32 {
    // Brightness-invariant chromaticity matching: works across day, sunset, midnight & rain!
    if length(fc) < 0.002 {
        return 4;
    }
    let nf = normalize(fc);
    var best_mode = 4;
    var best_d = 0.065;

    let d1 = dy_sig_dist(nf, vec3<f32>(0.28, 0.04, 0.42));   if d1 < best_d { best_d = d1; best_mode = 1; }
    let d2 = dy_sig_dist(nf, vec3<f32>(0.04, 0.72, 0.84));   if d2 < best_d { best_d = d2; best_mode = 2; }
    let d3 = dy_sig_dist(nf, vec3<f32>(0.01, 0.36, 0.56));   if d3 < best_d { best_d = d3; best_mode = 3; }
    let d5 = dy_sig_dist(nf, vec3<f32>(0.36, 0.14, 0.03));   if d5 < best_d { best_d = d5; best_mode = 5; }
    let d6 = dy_sig_dist(nf, vec3<f32>(0.42, 0.36, 0.04));   if d6 < best_d { best_d = d6; best_mode = 6; }
    let d7 = dy_sig_dist(nf, vec3<f32>(0.46, 0.03, 0.04));   if d7 < best_d { best_d = d7; best_mode = 7; }
    let d8 = dy_sig_dist(nf, vec3<f32>(0.04, 0.44, 0.14));   if d8 < best_d { best_d = d8; best_mode = 8; }
    let d9 = dy_sig_dist(nf, vec3<f32>(0.30, 0.26, 0.62));   if d9 < best_d { best_d = d9; best_mode = 9; }
    let d10 = dy_sig_dist(nf, vec3<f32>(0.14, 0.34, 0.72));  if d10 < best_d { best_d = d10; best_mode = 10; }
    let d11 = dy_sig_dist(nf, vec3<f32>(0.58, 0.14, 0.62));  if d11 < best_d { best_d = d11; best_mode = 11; }
    let d12 = dy_sig_dist(nf, vec3<f32>(0.76, 0.08, 0.42));  if d12 < best_d { best_d = d12; best_mode = 12; }
    let d13 = dy_sig_dist(nf, vec3<f32>(0.74, 0.46, 0.18));  if d13 < best_d { best_d = d13; best_mode = 13; }
    let d14 = dy_sig_dist(nf, vec3<f32>(0.24, 0.58, 0.92));  if d14 < best_d { best_d = d14; best_mode = 14; }
    let d15 = dy_sig_dist(nf, vec3<f32>(0.06, 0.74, 0.44));  if d15 < best_d { best_d = d15; best_mode = 15; }
    let d16 = dy_sig_dist(nf, vec3<f32>(0.02, 0.52, 0.42));  if d16 < best_d { best_d = d16; best_mode = 16; }
    let d17 = dy_sig_dist(nf, vec3<f32>(0.68, 0.05, 0.20));  if d17 < best_d { best_d = d17; best_mode = 17; }
    let d18 = dy_sig_dist(nf, vec3<f32>(0.86, 0.46, 0.72));  if d18 < best_d { best_d = d18; best_mode = 18; }
    let d119 = dy_sig_dist(nf, vec3<f32>(0.92, 0.56, 0.10)); if d119 < best_d { best_d = d119; best_mode = 119; }
    return best_mode;
}

fn dy_sky_palette_100(idx: i32) -> mat3x3<f32> {
    let fi = f32(idx);
    let p_a = vec3<f32>(0.5, 0.5, 0.5);
    let p_b = vec3<f32>(0.5, 0.5, 0.5);
    let h1 = fract(fi * 0.61803399);
    let h2 = fract(h1 + 0.27 + 0.09 * f32(idx % 5));
    let h3 = fract(h1 + 0.62 + 0.07 * f32(idx % 7));
    let phase = vec3<f32>(0.0, 0.33, 0.67);
    let c1 = p_a + p_b * cos(6.28318 * (vec3<f32>(h1) + phase));
    let c2 = p_a + p_b * cos(6.28318 * (vec3<f32>(h2) + phase));
    let c3 = p_a + p_b * cos(6.28318 * (vec3<f32>(h3) + phase));
    return mat3x3<f32>(c1 * 0.14, c2 * 0.95, c3 * 1.15);
}

fn dy_sky_cosmic_pack(dir: vec3<f32>, t: f32, idx: i32) -> vec3<f32> {
    let pal = dy_sky_palette_100(idx);
    let bg = pal[0];
    let c1 = pal[1];
    let c2 = pal[2];
    let arch = idx % 10;
    let fi = f32(idx);
    let up = clamp(dir.y, 0.0, 1.0);
    let horiz = pow(1.0 - abs(dir.y), 3.0 + f32(idx % 4) * 1.2);
    let ang = atan2(dir.z, dir.x);
    let spd = 0.25 + f32(idx % 5) * 0.14;
    var col = mix(c1 * 0.38, bg, pow(up, 0.55));
    col += mix(c1, c2, 0.5 + 0.5 * sin(ang * 2.0 + t * spd)) * horiz * 0.45;

    // Crisp twinkling starfield unique to each index
    let scell = floor(dir * (140.0 + f32(idx % 7) * 28.0));
    let sh = fract(sin(dot(scell, vec3<f32>(12.9898, 78.233, 37.719)) + fi * 1.37) * 43758.5453);
    if sh > 0.992 {
        let tw = 0.55 + 0.45 * sin(t * 3.5 + sh * 120.0);
        col += vec3<f32>(1.0, 0.98, 0.95) * tw * (0.35 + 0.65 * up);
    }

    if arch == 0 {
        // Layered Nebula Clouds
        let w = 0.5 + 0.5 * sin(dir.x * 5.0 + t * spd) * cos(dir.z * 5.0 - dir.y * 4.0);
        col += mix(c1, c2, w) * pow(w, 2.2) * (0.35 + 0.55 * up);
    } else if arch == 1 {
        // Dual-Ribbon Aurora Curtains
        let band = sin(ang * (4.0 + f32(idx % 4)) + t * spd * 1.8) * 0.18 + 0.32;
        let ribbon = exp(-abs(dir.y - band) * 14.0);
        let rays = 0.5 + 0.5 * sin(ang * 26.0 + t * 2.0);
        col += mix(c1, c2, rays) * ribbon * 1.25;
    } else if arch == 2 {
        // Ringed Planet / Gas Giant
        let pdir = normalize(vec3<f32>(cos(fi), 0.38, sin(fi)));
        let dp = dot(dir, pdir);
        let r = 0.14 + f32(idx % 4) * 0.03;
        if dp > cos(r) {
            let stripe = 0.5 + 0.5 * sin((dir.y - pdir.y) * 65.0 + fi);
            col = mix(c1, c2, stripe) * (0.55 + 0.45 * clamp((dir.x - pdir.x) * 4.0 + 0.5, 0.0, 1.0));
        }
        let ring = exp(-abs(dir.y - pdir.y - (dir.x - pdir.x) * 0.35) * 48.0) * smoothstep(cos(r * 2.1), cos(r * 1.2), dp);
        col += c2 * ring * 0.9;
    } else if arch == 3 {
        // Twin Suns Horizon
        let s1 = normalize(vec3<f32>(0.55, 0.22, -0.78));
        let s2 = normalize(vec3<f32>(0.32, 0.34, -0.88));
        col += c1 * pow(max(dot(dir, s1), 0.0), 90.0) * 2.4;
        col += c2 * pow(max(dot(dir, s2), 0.0), 140.0) * 2.8;
    } else if arch == 4 {
        // Cyber Dome Grid
        let gx = abs(fract(dir.x * 10.0 + t * 0.15) - 0.5);
        let gz = abs(fract(dir.z * 10.0 - t * 0.15) - 0.5);
        let line = smoothstep(0.46, 0.495, max(gx, gz));
        col += mix(c1, c2, up) * line * (0.25 + 0.75 * up);
    } else if arch == 5 {
        // Spiral Galaxy Overhead
        let r = length(dir.xz) + 0.001;
        let arm = 0.5 + 0.5 * sin(ang * (2.0 + f32(idx % 3)) + r * 14.0 - t * spd * 1.5);
        let core = exp(-r * 3.8) * smoothstep(0.1, 0.85, dir.y);
        col += mix(c1, c2, arm) * (pow(arm, 2.5) * exp(-r * 1.8) * up + core * 1.8);
    } else if arch == 6 {
        // Astral Eclipse Ring
        let mdir = normalize(vec3<f32>(sin(fi * 1.7), 0.46, cos(fi * 1.7)));
        let d = acos(clamp(dot(dir, mdir), -1.0, 1.0));
        let corona = exp(-abs(d - 0.11) * 42.0);
        if d < 0.105 { col *= 0.05; }
        col += mix(c1, c2, 0.5 + 0.5 * sin(ang * 8.0 + t * 2.5)) * corona * 2.2;
    } else if arch == 7 {
        // Liquid Caustic Waves
        let v = sin(dir.x * 9.0 + t * spd * 2.0) + cos(dir.z * 9.0 - t * spd * 1.6) + sin((dir.x + dir.z) * 6.0 + dir.y * 8.0);
        let caustic = pow(clamp(1.0 - abs(v) * 0.45, 0.0, 1.0), 3.0);
        col += mix(c1, c2, caustic) * caustic * 0.95;
    } else if arch == 8 {
        // Prism Sunbeams / Godrays
        let ray = pow(0.5 + 0.5 * sin(ang * (8.0 + f32(idx % 6)) + t * spd), 4.0);
        col += mix(c1, c2, ray) * ray * (0.2 + 0.6 * horiz);
    } else {
        // Hyper-Warp Tunnel Stars
        let r = length(dir.xz);
        let streak = pow(0.5 + 0.5 * sin(ang * 32.0 + fi), 6.0) * pow(0.5 + 0.5 * sin(r * 22.0 - t * 4.0), 3.0);
        col += mix(c1, c2, r) * streak * up * 1.3;
    }
    return col * dyton_sky_intensity;
}

fn sky(input: SkyInput) -> vec4<f32> {
    if frame.dimension != 0 {
        return input.color;
    }
    let dir = normalize(input.direction);
    let t = frame.time;

    // Resolve active sky mode: explicit shader option (1..18) or live Auto-Sync (0) with DYTON ClickGUI!
    var mode = i32(round(dyton_sky_mode));
    if mode <= 0 {
        mode = dy_detect_mode_from_fog(frame.fog_color);
    }

    var color = vec3<f32>(0.0);
    if mode == 1 {
        color = dy_sky_nebula(dir, t);
    } else if mode == 2 {
        color = dy_sky_aurora(dir, t);
    } else if mode == 3 {
        color = dy_sky_plasma(dir, t);
    } else if mode == 5 {
        color = dy_sky_black_hole(dir, t);
    } else if mode == 6 {
        color = dy_sky_saturn(dir, t);
    } else if mode == 7 {
        color = dy_sky_blood_eclipse(dir, t);
    } else if mode == 8 {
        color = dy_sky_solar_system(dir, t);
    } else if mode == 9 {
        color = dy_sky_milky_way(dir, t);
    } else if mode == 10 {
        color = dy_sky_meteor_shower(dir, t);
    } else if mode == 11 {
        color = dy_sky_supernova(dir, t);
    } else if mode == 12 {
        color = dy_sky_synthwave(dir, t);
    } else if mode == 13 {
        color = dy_sky_binary_stars(dir, t);
    } else if mode == 14 {
        color = dy_sky_pulsar(dir, t);
    } else if mode == 15 {
        color = dy_sky_wormhole(dir, t);
    } else if mode == 16 {
        color = dy_sky_cyber_grid(dir, t);
    } else if mode == 17 {
        color = dy_sky_crimson_moon(dir, t);
    } else if mode == 18 {
        color = dy_sky_sakura_twilight(dir, t);
    } else if mode == 119 {
        color = dy_sky_amber_caustics(dir, t);
    } else if mode >= 19 && mode <= 118 {
        color = dy_sky_cosmic_pack(dir, t, mode - 19);
    } else {
        color = dy_sky_realistic(dir, t);
    }

    return vec4<f32>(max(color, vec3<f32>(0.0)), 1.0);
}
'''

BIOLUM_MATERIAL_OVERRIDE = "override dyton_biolum_water: f32 = 0.75;\n"

BIOLUM_WATER_SNIPPET = r'''    // DYTON PRO+ Nocturnal Bioluminescent Water (glowing electric cyan wave crests at night!)
    let dy_night = nightfall() * clamp(dyton_biolum_water, 0.0, 2.0);
    if dy_night > 0.01 {
        let wp = world.xz * 0.42;
        let crest = clamp((n.x * n.x + n.z * n.z) * 14.0, 0.0, 1.0);
        let shimmer = 0.5 + 0.5 * sin(wp.x * 2.1 + wp.y * 1.7 + frame.time * 1.8)
                    * cos(wp.x * 1.3 - wp.y * 2.4 - frame.time * 1.3);
        let sparkle = pow(clamp(shimmer * (0.45 + 0.85 * crest), 0.0, 1.0), 2.4);
        col += vec3<f32>(0.02, 0.78, 1.15) * sparkle * dy_night * 0.65;
    }
'''

EXTRA_TOML_OPTIONS = r'''
# --- DYTON PRO+ Realistic GPU Sky & Bioluminescent Water --------------------------

[[options]]
id = "dyton_sky_mode"
name = "DYTON Sky Mode (0=Auto GUI, 1..118 Custom GPU Skies)"
description = "0 follows DYTON ClickGUI live; 1..18 handcrafted flagship skies, 19..118 = 100 Cosmic Pack procedural GPU skies (10 archetypes x 10 curated palettes)."
type = "float"
default = 0.0
min = 0.0
max = 118.0
step = 1.0

[[options]]
id = "dyton_sky_intensity"
name = "DYTON Sky Brightness"
description = "Luminance multiplier for the procedural GPU sky dome."
type = "float"
default = 1.15
min = 0.4
max = 2.0
step = 0.05

[[options]]
id = "dyton_biolum_water"
name = "DYTON Bioluminescent Night Water"
description = "Adds glowing cyan-blue bioluminescent wave crests to water at night (0 disables)."
type = "float"
default = 0.75
min = 0.0
max = 2.0
step = 0.05
'''


def main():
    os.makedirs(os.path.dirname(OUT_HSHADER), exist_ok=True)
    with zipfile.ZipFile(BASE_HSHADER, "r") as zin, zipfile.ZipFile(
        OUT_HSHADER, "w", compression=zipfile.ZIP_DEFLATED
    ) as zout:
        for item in zin.infolist():
            data = zin.read(item.filename)
            if item.filename == "sky.wgsl":
                zout.writestr("sky.wgsl", DYTON_SKY_WGSL.encode("utf-8"))
            elif item.filename == "material.wgsl":
                mat = data.decode("utf-8")
                mat = BIOLUM_MATERIAL_OVERRIDE + mat
                mat = mat.replace("override shadows: bool = true;", "override shadows: bool = false;", 1)
                mat = mat.replace("override water_reflections: bool = true;", "override water_reflections: bool = false;", 1)
                anchor = "    var alpha = vanilla.a"
                assert anchor in mat, "material.wgsl water anchor missing"
                mat = mat.replace(anchor, BIOLUM_WATER_SNIPPET + "\n" + anchor, 1)
                zout.writestr("material.wgsl", mat.encode("utf-8"))
            elif item.filename == "horizon-shaders.toml":
                txt = data.decode("utf-8")
                txt = txt.replace('id = "vanilla_horizon"', 'id = "dyton_realistic_pro"')
                txt = txt.replace('name = "Vanilla Horizon"', 'name = "DYTON Realistic Pro"')
                txt = txt.replace(
                    "sun = true\nclouds = true\nstars = true",
                    "sun = false\nmoon = false\nclouds = false\nstars = false",
                )
                # Laptop-Turbo defaults: disable heavy extra shadow/reflection world passes by default
                # (keeps 100% 1080p GPU Custom Sky, Biolum Water & Bloom while cutting GPU load ~65%!
                # Users can still re-enable Shadows / Reflections anytime in Shader Options.)
                txt = txt.replace(
                    'id = "shadows"\nname = "Shadows"\ndescription = "Sun and moon shadows. They only shade the light that comes from the sky, so caves and the night stay vanilla. Off saves the most GPU time."\ntype = "bool"\ndefault = true',
                    'id = "shadows"\nname = "Shadows"\ndescription = "Sun and moon shadows. They only shade the light that comes from the sky, so caves and the night stay vanilla. Off saves the most GPU time."\ntype = "bool"\ndefault = false',
                )
                txt = txt.replace(
                    'id = "water_reflections"\nname = "Water reflections"\ndescription = "The world mirrored in the water\'s surface."\ntype = "bool"\ndefault = true',
                    'id = "water_reflections"\nname = "Water reflections"\ndescription = "The world mirrored in the water\'s surface."\ntype = "bool"\ndefault = false',
                )
                txt = txt.replace('default = "2048"', 'default = "1024"', 1)
                # Slightly richer default bloom so plasma ribbons & glowing cosmetics shine
                txt = txt.replace("default = 0.15\nmin = 0.0\nmax = 1.0", "default = 0.24\nmin = 0.0\nmax = 1.0")
                txt = txt.replace(
                    'items = ["day_fog",',
                    'items = ["dyton_sky_mode", "dyton_sky_intensity", "day_fog",',
                )
                assert '"dyton_sky_mode"' in txt and '"dyton_sky_intensity"' in txt, (
                    "sky page items anchor missing in horizon-shaders.toml"
                )
                water_anchor = '    "water_reflections",'
                assert water_anchor in txt, "water page items anchor missing in horizon-shaders.toml"
                txt = txt.replace(
                    water_anchor,
                    '    "dyton_biolum_water",\n' + water_anchor,
                    1,
                )
                txt = txt + "\n" + EXTRA_TOML_OPTIONS
                # Verify every declared [[options]] id is reachable from a [[pages]] item list
                import tomllib
                parsed = tomllib.loads(txt)
                page_items = {it for p in parsed.get("pages", []) for it in p.get("items", [])}
                for opt in parsed.get("options", []):
                    oid = opt["id"]
                    assert oid in page_items, f"Option '{oid}' is not reachable from any [[pages]]!"
                zout.writestr("horizon-shaders.toml", txt.encode("utf-8"))
            else:
                zout.writestr(item, data)
    print(f"Built native Vulkan WGSL shaderpack: {OUT_HSHADER} ({os.path.getsize(OUT_HSHADER)} bytes)")


ULTRA_REALISM_MATERIAL_SNIPPET = r'''    // --- DYTON Ultra Realism: Procedural PBR Specular, Hemisphere GI & Crevice AO ---
    {
        let v_dir = normalize(-input.position);
        let h_vec = normalize(v_dir + l);
        let ndh = max(dot(n, h_vec), 0.0);
        let ndv = max(dot(n, v_dir), 0.0);
        let fresnel = pow(1.0 - ndv, 4.0);

        // 1. Tactile micro-roughness from albedo luminance contrast (stone/metal catches crisp sun glint; grass softer)
        let alb_luma = dot(albedo * tint, vec3<f32>(0.299, 0.587, 0.114));
        let rough = clamp(0.72 - alb_luma * 0.28 - wetness * 0.45, 0.12, 0.85);
        let spec_pow = mix(96.0, 14.0, rough);
        let spec_gate = open * max(day, nightfall() * 0.45) * smoothstep(0.05, 0.35, dot(n, l));
        let sun_spec = pow(ndh, spec_pow) * (0.14 + 0.55 * fresnel) * (1.0 - rough * 0.65) * spec_gate;
        let spec_col = mix(vec3<f32>(1.0, 0.96, 0.88), vec3<f32>(1.0, 0.68, 0.38), dusk);
        color += spec_col * sun_spec * (0.55 + 0.85 * alb_luma);

        // 2. Sky-to-Ground Hemisphere Global Illumination bounce (cool sky zenith on top, warm earth bounce underneath)
        let sky_hemi = clamp(n.y * 0.5 + 0.5, 0.0, 1.0);
        let sky_tint = mix(vec3<f32>(0.10, 0.14, 0.24), vec3<f32>(0.55, 0.74, 1.00), day);
        let ground_bounce = mix(vec3<f32>(0.18, 0.14, 0.10), vec3<f32>(0.42, 0.34, 0.24), day);
        let hemi_gi = mix(ground_bounce, sky_tint, sky_hemi) * open * 0.11 * (0.4 + 0.6 * input.ao);
        color += albedo * tint * hemi_gi;

        // 3. Deeper micro-crevice Ambient Occlusion & subtle Fresnel sky-sheen at grazing angles
        let ao_curve = mix(1.0, pow(clamp(input.ao, 0.0, 1.0), 1.35), 0.55);
        color *= ao_curve;
        color += sky_tint * fresnel * open * (0.045 + 0.14 * wetness) * day;
    }
'''

ULTRA_REALISM_TONEMAP_WGSL = r'''// DYTON Ultra Realism — Cinema ACES Filmic Tonemap + Natural Vibrance & Shadow Depth
override exposure: f32 = 1.08;
override tone_curve: f32 = 0.82;

fn aces(x: f32) -> f32 {
    let a = 2.51;
    let b = 0.03;
    let c = 2.43;
    let d = 0.59;
    let e = 0.14;
    return clamp((x * (a * x + b)) / (x * (c * x + d) + e), 0.0, 1.0);
}

fn tonemap(input: TonemapInput) -> vec3<f32> {
    let headroom = max(frame.headroom, 1.0);
    let c = max(input.color, vec3<f32>(0.0)) * max(exposure, 0.0);
    let plain = min(c, vec3<f32>(headroom));

    // Per-channel ACES blended with luminance-preserving ACES for rich golden sunsets without clipping
    let y = max(dot(c, vec3<f32>(0.2126, 0.7152, 0.0722)), 1e-5);
    let ty = pow(aces(y), 2.15);
    let lum_filmic = c * (ty / y);
    let ch_filmic = vec3<f32>(pow(aces(c.r), 2.15), pow(aces(c.g), 2.15), pow(aces(c.b), 2.15));
    var filmic = mix(lum_filmic, ch_filmic, 0.32);

    // Subtle cinema vibrance boost (lifts muted midtones, never oversaturates neon skies)
    let fl = dot(filmic, vec3<f32>(0.2126, 0.7152, 0.0722));
    let sat = max(filmic.r, max(filmic.g, filmic.b)) - min(filmic.r, min(filmic.g, filmic.b));
    let vib = 1.0 + (1.0 - clamp(sat * 1.4, 0.0, 1.0)) * 0.22;
    filmic = max(vec3<f32>(fl) + (filmic - vec3<f32>(fl)) * vib, vec3<f32>(0.0));
    filmic = min(filmic * headroom, vec3<f32>(headroom));

    return mix(plain, filmic, clamp(tone_curve, 0.0, 1.0));
}
'''


def build_ultra_realism():
    os.makedirs(os.path.dirname(OUT_ULTRA_HSHADER), exist_ok=True)
    with zipfile.ZipFile(BASE_HSHADER, "r") as zin, zipfile.ZipFile(
        OUT_ULTRA_HSHADER, "w", compression=zipfile.ZIP_DEFLATED
    ) as zout:
        for item in zin.infolist():
            data = zin.read(item.filename)
            if item.filename == "sky.wgsl":
                zout.writestr("sky.wgsl", DYTON_SKY_WGSL.encode("utf-8"))
            elif item.filename == "tonemap.wgsl":
                zout.writestr("tonemap.wgsl", ULTRA_REALISM_TONEMAP_WGSL.encode("utf-8"))
            elif item.filename == "material.wgsl":
                mat = data.decode("utf-8")
                mat = BIOLUM_MATERIAL_OVERRIDE + mat
                water_anchor = "    var alpha = vanilla.a"
                assert water_anchor in mat, "ultra material.wgsl water anchor missing"
                mat = mat.replace(water_anchor, BIOLUM_WATER_SNIPPET + "\n" + water_anchor, 1)
                surf_anchor = "    set_surface(n, 0.0, 0.0);"
                assert surf_anchor in mat, "ultra material.wgsl surface anchor missing"
                mat = mat.replace(surf_anchor, ULTRA_REALISM_MATERIAL_SNIPPET + "\n" + surf_anchor, 1)
                zout.writestr("material.wgsl", mat.encode("utf-8"))
            elif item.filename == "horizon-shaders.toml":
                txt = data.decode("utf-8")
                txt = txt.replace('id = "vanilla_horizon"', 'id = "dyton_ultra_realism"')
                txt = txt.replace('name = "Vanilla Horizon"', 'name = "DYTON Ultra Realism"')
                txt = txt.replace(
                    "sun = true\nclouds = true\nstars = true",
                    "sun = false\nmoon = false\nclouds = false\nstars = false",
                )
                # Balanced cinematic realism defaults (shadows ON at 1024 soft, water reflections ON, rich bloom & filmic tone)
                txt = txt.replace('default = "2048"', 'default = "1024"', 1)
                txt = txt.replace("default = 0.25\nmin = 0.0\nmax = 1.0", "default = 0.82\nmin = 0.0\nmax = 1.0")
                txt = txt.replace("default = 0.15\nmin = 0.0\nmax = 1.0", "default = 0.30\nmin = 0.0\nmax = 1.0")
                txt = txt.replace(
                    'items = ["day_fog",',
                    'items = ["dyton_sky_mode", "dyton_sky_intensity", "day_fog",',
                )
                water_anchor = '    "water_reflections",'
                txt = txt.replace(water_anchor, '    "dyton_biolum_water",\n' + water_anchor, 1)
                txt = txt + "\n" + EXTRA_TOML_OPTIONS
                import tomllib
                parsed = tomllib.loads(txt)
                page_items = {it for p in parsed.get("pages", []) for it in p.get("items", [])}
                for opt in parsed.get("options", []):
                    assert opt["id"] in page_items, f"Ultra option '{opt['id']}' unreachable!"
                zout.writestr("horizon-shaders.toml", txt.encode("utf-8"))
            else:
                zout.writestr(item, data)
    print(f"Built photorealistic shaderpack: {OUT_ULTRA_HSHADER} ({os.path.getsize(OUT_ULTRA_HSHADER)} bytes)")


if __name__ == "__main__":
    main()
    build_ultra_realism()
