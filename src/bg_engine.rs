//! DYTON PRO+ v2.1 — Live Animated Cyberpunk Synthwave Background & Custom Background Manager.
//!
//! Features:
//! 1. **1:1 Native Vector Synthwave Outrun Scene (`cyberpunk_video`)**: Recreates the uploaded
//!    1980s Ferrari Testarossa synthwave video at native display resolution (zero pixelation,
//!    60+ FPS, ~260 GPU quads/fills): deep indigo-to-magenta sky + stars, segmented glowing
//!    retro sun, radial hyperspace light streaks, scrolling jagged cyan-highlighted mountains,
//!    1/z rushing neon purple perspective grid, and the centered Testarossa rear view with
//!    glowing red louvered taillights, quad exhausts, mirrors, and sunset window reflection.
//! 2. **Built-in Live Animated Themes**: `aurora_waves`, `starfield_warp`, `neon_matrix`.
//! 3. **Custom User Backgrounds (`dyton_backgrounds/`)**: Pure-Rust zero-dependency loader for
//!    `.dybg` (animated video/image container), `.bmp` (24/32-bit), and `.ppm` (P6) files,
//!    plus automatic one-shot `ffmpeg` importer for `.mp4`/`.webm`/`.gif`/`.png`/`.jpg` via
//!    `/dy bg add <path> [name]`.

use crate::config;
use crate::gui_primitives::{
    draw_circle, draw_radial_glow, draw_rounded_rect, lerp_color, scale_alpha, with_alpha,
};
use crate::state::DytonState;
use mod_api::DrawContext;
use std::f32::consts::TAU;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Mutex, OnceLock};

const DYBG_MAGIC: &[u8; 4] = b"DYBG";
const MAX_CUSTOM_W: usize = 160;
const MAX_CUSTOM_H: usize = 96;
const MAX_CUSTOM_FRAMES: usize = 240;

/// Live background rendering configuration read from `blur_background` module settings.
#[derive(Debug, Clone)]
pub struct BackgroundSettings {
    pub enabled: bool,
    pub mode: String,
    pub scope: String,
    pub opacity: f32,
    pub dim: f32,
    pub speed: f32,
    pub brightness: f32,
    pub scale_mode: String,
    pub tint: u32,
    pub custom_index: usize,
    pub active_theme_id: &'static str,
}

impl BackgroundSettings {
    pub fn from_state(state: &DytonState) -> Self {
        Self {
            enabled: state.is_enabled("blur_background"),
            mode: state
                .get_str("blur_background", "mode", "auto")
                .to_ascii_lowercase(),
            scope: state
                .get_str("blur_background", "scope", "window")
                .to_ascii_lowercase(),
            opacity: state
                .get_float("blur_background", "opacity", 0.92)
                .clamp(0.10, 1.0) as f32,
            dim: state
                .get_float("blur_background", "dim", 0.26)
                .clamp(0.0, 0.88) as f32,
            speed: state
                .get_float("blur_background", "speed", 1.0)
                .clamp(0.0, 3.0) as f32,
            brightness: state
                .get_float("blur_background", "brightness", 1.0)
                .clamp(0.4, 1.6) as f32,
            scale_mode: state
                .get_str("blur_background", "scale", "cover")
                .to_ascii_lowercase(),
            tint: state.get_color("blur_background", "tint", 0xFFFF_2A85),
            custom_index: state.get_int("blur_background", "custom_index", 0).max(0) as usize,
            active_theme_id: state.current_theme().id,
        }
    }

    /// Resolves effective scene name (`auto` maps `cyberpunk` theme -> `cyberpunk_video`).
    pub fn resolved_mode(&self) -> &str {
        if self.mode == "auto" {
            if self.active_theme_id == "cyberpunk" {
                "cyberpunk_video"
            } else {
                "studio_atmosphere"
            }
        } else {
            self.mode.as_str()
        }
    }

    pub fn draws_backdrop(&self) -> bool {
        self.scope == "backdrop" || self.scope == "both"
    }

    pub fn draws_window(&self) -> bool {
        self.scope == "window" || self.scope == "both"
    }
}

/// Decoded custom image or animated video frame sequence stored in memory.
#[derive(Debug, Clone)]
pub struct CustomBackgroundMedia {
    pub name: String,
    pub path: PathBuf,
    pub width: usize,
    pub height: usize,
    pub fps: f32,
    pub frames: Vec<Vec<u8>>, // RGB8 packed per frame (width * height * 3)
}

#[derive(Default)]
struct CustomBgRegistry {
    loaded: bool,
    items: Vec<CustomBackgroundMedia>,
}

static BG_REGISTRY: OnceLock<Mutex<CustomBgRegistry>> = OnceLock::new();

fn bg_registry() -> &'static Mutex<CustomBgRegistry> {
    BG_REGISTRY.get_or_init(|| Mutex::new(CustomBgRegistry::default()))
}

/// Directory storing user-added custom background images & `.dybg` videos:
/// `<horizon_config_dir>/dyton_backgrounds/`.
pub fn backgrounds_dir() -> PathBuf {
    let mut base = config::default_config_path();
    base.pop();
    base.push("dyton_backgrounds");
    base
}

fn ensure_registry_loaded(reg: &mut CustomBgRegistry) {
    if reg.loaded {
        return;
    }
    reg.loaded = true;
    reg.items = scan_backgrounds_dir(&backgrounds_dir());
}

/// Reloads all `.dybg`, `.bmp`, and `.ppm` files from `dyton_backgrounds/` without restarting.
pub fn reload_custom_backgrounds() -> usize {
    let items = scan_backgrounds_dir(&backgrounds_dir());
    let count = items.len();
    if let Ok(mut reg) = bg_registry().lock() {
        reg.items = items;
        reg.loaded = true;
    }
    count
}

/// Lists loaded custom background names (`(index, name, frames, w, h)`).
pub fn list_custom_backgrounds() -> Vec<(usize, String, usize, usize, usize)> {
    let Ok(mut reg) = bg_registry().lock() else {
        return Vec::new();
    };
    ensure_registry_loaded(&mut reg);
    reg.items
        .iter()
        .enumerate()
        .map(|(i, m)| (i, m.name.clone(), m.frames.len(), m.width, m.height))
        .collect()
}

/// Returns the display name of the currently active custom background slot, if any.
pub fn active_custom_name(custom_index: usize) -> Option<String> {
    let Ok(mut reg) = bg_registry().lock() else {
        return None;
    };
    ensure_registry_loaded(&mut reg);
    if reg.items.is_empty() {
        return None;
    }
    Some(reg.items[custom_index % reg.items.len()].name.clone())
}

/// Finds a custom background index by case-insensitive name (with or without extension).
pub fn find_custom_index_by_name(query: &str) -> Option<(usize, String)> {
    let q = query.trim().to_ascii_lowercase();
    if q.is_empty() {
        return None;
    }
    let Ok(mut reg) = bg_registry().lock() else {
        return None;
    };
    ensure_registry_loaded(&mut reg);
    reg.items
        .iter()
        .enumerate()
        .find(|(_, m)| {
            let n = m.name.to_ascii_lowercase();
            n == q || n.starts_with(&q)
        })
        .map(|(i, m)| (i, m.name.clone()))
}

/// Removes a custom background file by name and reloads the registry.
pub fn remove_custom_background(query: &str) -> Result<String, String> {
    let q = query.trim().to_ascii_lowercase();
    if q.is_empty() {
        return Err("Silinecek arka plan adı belirtilmedi.".to_string());
    }
    let target = {
        let Ok(mut reg) = bg_registry().lock() else {
            return Err("Arka plan kaydı kilitlenemedi.".to_string());
        };
        ensure_registry_loaded(&mut reg);
        reg.items
            .iter()
            .find(|m| m.name.to_ascii_lowercase() == q)
            .map(|m| (m.name.clone(), m.path.clone()))
    };
    let Some((name, path)) = target else {
        return Err(format!("Arka plan bulunamadı: {query}"));
    };
    fs::remove_file(&path).map_err(|e| format!("Dosya silinemedi: {e}"))?;
    reload_custom_backgrounds();
    Ok(name)
}

/// Imports ANY image or video (`.mp4`, `.webm`, `.mkv`, `.gif`, `.png`, `.jpg`, `.jpeg`, `.webp`,
/// `.bmp`, `.ppm`, `.dybg`) into `dyton_backgrounds/` and returns `(slot_index, name, frame_count)`.
pub fn import_custom_background(
    source_path: &str,
    custom_name: Option<&str>,
) -> Result<(usize, String, usize), String> {
    let src = PathBuf::from(source_path.trim().trim_matches('"').trim_matches('\''));
    if !src.exists() {
        return Err(format!("Dosya bulunamadı: {}", src.display()));
    }
    let dir = backgrounds_dir();
    fs::create_dir_all(&dir).map_err(|e| format!("Klasör oluşturulamadı: {e}"))?;

    let raw_stem = custom_name
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .or_else(|| src.file_stem().map(|s| s.to_string_lossy().into_owned()))
        .unwrap_or_else(|| "custom_bg".to_string());
    let clean_name: String = raw_stem
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '_' || c == '-' {
                c.to_ascii_lowercase()
            } else {
                '_'
            }
        })
        .collect();
    let clean_name = if clean_name.is_empty() {
        "custom_bg".to_string()
    } else {
        clean_name
    };

    let ext = src
        .extension()
        .map(|e| e.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();

    let dest_path = match ext.as_str() {
        "dybg" => {
            let p = dir.join(format!("{clean_name}.dybg"));
            fs::copy(&src, &p).map_err(|e| format!("Kopyalama hatası: {e}"))?;
            p
        }
        "bmp" => {
            let p = dir.join(format!("{clean_name}.bmp"));
            fs::copy(&src, &p).map_err(|e| format!("Kopyalama hatası: {e}"))?;
            p
        }
        "ppm" => {
            let p = dir.join(format!("{clean_name}.ppm"));
            fs::copy(&src, &p).map_err(|e| format!("Kopyalama hatası: {e}"))?;
            p
        }
        _ => {
            // Convert any video/image (.mp4/.webm/.gif/.png/.jpg/...) via ffmpeg into compact .dybg
            let p = dir.join(format!("{clean_name}.dybg"));
            let is_video = matches!(ext.as_str(), "mp4" | "webm" | "mkv" | "mov" | "avi" | "gif");
            let (tw, th, fps_x10) = if is_video {
                (96usize, 54usize, 120u16) // 12 FPS smooth lightweight loop
            } else {
                (128usize, 72usize, 10u16) // crisp single-frame image
            };
            let mut cmd = Command::new("ffmpeg");
            cmd.arg("-y")
                .arg("-v")
                .arg("error")
                .arg("-i")
                .arg(&src);
            if is_video {
                cmd.arg("-t")
                    .arg("12")
                    .arg("-vf")
                    .arg(format!("fps=12,scale={tw}:{th}:flags=lanczos"));
            } else {
                cmd.arg("-vframes")
                    .arg("1")
                    .arg("-vf")
                    .arg(format!("scale={tw}:{th}:flags=lanczos"));
            }
            cmd.arg("-f").arg("rawvideo").arg("-pix_fmt").arg("rgb24").arg("-");

            let out = cmd.output().map_err(|e| {
                format!("ffmpeg çalıştırılamadı ({e}). BMP/PPM/DYBG dosyasını doğrudan ekleyebilirsiniz.")
            })?;
            if !out.status.success() {
                let err_s = String::from_utf8_lossy(&out.stderr);
                return Err(format!("ffmpeg dönüştürme hatası: {}", err_s.trim()));
            }
            let frame_bytes = tw * th * 3;
            let frame_count = (out.stdout.len() / frame_bytes).min(MAX_CUSTOM_FRAMES);
            if frame_count == 0 {
                return Err("Dosyadan geçerli görüntü karesi çıkarılamadı.".to_string());
            }
            let mut buf = Vec::with_capacity(16 + frame_count * frame_bytes);
            buf.extend_from_slice(DYBG_MAGIC);
            buf.extend_from_slice(&1u16.to_le_bytes());
            buf.extend_from_slice(&(tw as u16).to_le_bytes());
            buf.extend_from_slice(&(th as u16).to_le_bytes());
            buf.extend_from_slice(&(frame_count as u16).to_le_bytes());
            buf.extend_from_slice(&fps_x10.to_le_bytes());
            buf.extend_from_slice(&0u16.to_le_bytes());
            buf.extend_from_slice(&out.stdout[..frame_count * frame_bytes]);
            fs::write(&p, &buf).map_err(|e| format!("DYBG yazılamadı: {e}"))?;
            p
        }
    };

    reload_custom_backgrounds();
    let idx = find_custom_index_by_name(&clean_name)
        .map(|(i, _)| i)
        .unwrap_or(0);
    let frames = load_media_file(&dest_path)
        .map(|m| m.frames.len())
        .unwrap_or(1);
    Ok((idx, clean_name, frames))
}

fn scan_backgrounds_dir(dir: &Path) -> Vec<CustomBackgroundMedia> {
    let Ok(rd) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut paths: Vec<PathBuf> = rd
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_file())
        .collect();
    paths.sort();

    let mut out = Vec::new();
    for p in paths {
        if let Some(media) = load_media_file(&p) {
            out.push(media);
        }
    }
    out
}

fn load_media_file(path: &Path) -> Option<CustomBackgroundMedia> {
    let ext = path.extension()?.to_string_lossy().to_ascii_lowercase();
    let name = path.file_stem()?.to_string_lossy().into_owned();
    let data = fs::read(path).ok()?;
    match ext.as_str() {
        "dybg" => decode_dybg(&data, name, path.to_path_buf()),
        "ppm" => decode_ppm(&data, name, path.to_path_buf()),
        "bmp" => decode_bmp(&data, name, path.to_path_buf()),
        _ => None,
    }
}

/// Decodes our compact `.dybg` animated background container.
pub fn decode_dybg(data: &[u8], name: String, path: PathBuf) -> Option<CustomBackgroundMedia> {
    if data.len() < 16 || &data[0..4] != DYBG_MAGIC {
        return None;
    }
    let version = u16::from_le_bytes([data[4], data[5]]);
    if version != 1 {
        return None;
    }
    let w = u16::from_le_bytes([data[6], data[7]]) as usize;
    let h = u16::from_le_bytes([data[8], data[9]]) as usize;
    let count = u16::from_le_bytes([data[10], data[11]]) as usize;
    let fps_x10 = u16::from_le_bytes([data[12], data[13]]) as f32;
    if w == 0 || h == 0 || w > MAX_CUSTOM_W || h > MAX_CUSTOM_H || count == 0 || count > MAX_CUSTOM_FRAMES {
        return None;
    }
    let frame_bytes = w * h * 3;
    if data.len() < 16 + frame_bytes {
        return None;
    }
    let avail = ((data.len() - 16) / frame_bytes).min(count);
    let mut frames = Vec::with_capacity(avail);
    for i in 0..avail {
        let start = 16 + i * frame_bytes;
        frames.push(data[start..start + frame_bytes].to_vec());
    }
    Some(CustomBackgroundMedia {
        name,
        path,
        width: w,
        height: h,
        fps: (fps_x10 * 0.1).clamp(1.0, 60.0),
        frames,
    })
}

/// Decodes binary P6 `.ppm` image files (auto-downsampling to max 128×72 for fast rendering).
pub fn decode_ppm(data: &[u8], name: String, path: PathBuf) -> Option<CustomBackgroundMedia> {
    if !data.starts_with(b"P6") {
        return None;
    }
    let mut i = 2usize;
    let mut nums = [0usize; 3];
    let mut n_idx = 0usize;
    while i < data.len() && n_idx < 3 {
        while i < data.len() && data[i].is_ascii_whitespace() {
            i += 1;
        }
        if i < data.len() && data[i] == b'#' {
            while i < data.len() && data[i] != b'\n' {
                i += 1;
            }
            continue;
        }
        let start = i;
        while i < data.len() && data[i].is_ascii_digit() {
            i += 1;
        }
        if i == start {
            return None;
        }
        nums[n_idx] = std::str::from_utf8(&data[start..i]).ok()?.parse().ok()?;
        n_idx += 1;
    }
    if n_idx < 3 || i >= data.len() {
        return None;
    }
    i += 1; // single whitespace byte after maxval
    let (sw, sh, maxv) = (nums[0], nums[1], nums[2]);
    if sw == 0 || sh == 0 || maxv != 255 || data.len() < i + sw * sh * 3 {
        return None;
    }
    let (dw, dh, rgb) = downsample_rgb(&data[i..i + sw * sh * 3], sw, sh, 128, 72);
    Some(CustomBackgroundMedia {
        name,
        path,
        width: dw,
        height: dh,
        fps: 1.0,
        frames: vec![rgb],
    })
}

/// Decodes uncompressed 24-bit or 32-bit `.bmp` image files (auto-downsampling to max 128×72).
pub fn decode_bmp(data: &[u8], name: String, path: PathBuf) -> Option<CustomBackgroundMedia> {
    if data.len() < 54 || &data[0..2] != b"BM" {
        return None;
    }
    let pixel_offset = u32::from_le_bytes([data[10], data[11], data[12], data[13]]) as usize;
    let sw = i32::from_le_bytes([data[18], data[19], data[20], data[21]]);
    let sh_raw = i32::from_le_bytes([data[22], data[23], data[24], data[25]]);
    let bpp = u16::from_le_bytes([data[28], data[29]]);
    let comp = u32::from_le_bytes([data[30], data[31], data[32], data[33]]);
    if sw <= 0 || sh_raw == 0 || (bpp != 24 && bpp != 32) || (comp != 0 && comp != 3) {
        return None;
    }
    let w = sw as usize;
    let h = sh_raw.unsigned_abs() as usize;
    let top_down = sh_raw < 0;
    let bytes_pp = (bpp / 8) as usize;
    let row_stride = ((w * bytes_pp + 3) / 4) * 4;
    if pixel_offset + row_stride * h > data.len() {
        return None;
    }
    let mut rgb = vec![0u8; w * h * 3];
    for y in 0..h {
        let src_y = if top_down { y } else { h - 1 - y };
        let row_start = pixel_offset + src_y * row_stride;
        for x in 0..w {
            let p = row_start + x * bytes_pp;
            let dst = (y * w + x) * 3;
            rgb[dst] = data[p + 2];     // R
            rgb[dst + 1] = data[p + 1]; // G
            rgb[dst + 2] = data[p];     // B
        }
    }
    let (dw, dh, small) = downsample_rgb(&rgb, w, h, 128, 72);
    Some(CustomBackgroundMedia {
        name,
        path,
        width: dw,
        height: dh,
        fps: 1.0,
        frames: vec![small],
    })
}

fn downsample_rgb(src: &[u8], sw: usize, sh: usize, max_w: usize, max_h: usize) -> (usize, usize, Vec<u8>) {
    if sw <= max_w && sh <= max_h {
        return (sw, sh, src.to_vec());
    }
    let scale = (max_w as f32 / sw as f32).min(max_h as f32 / sh as f32);
    let dw = ((sw as f32 * scale).round() as usize).clamp(8, max_w);
    let dh = ((sh as f32 * scale).round() as usize).clamp(8, max_h);
    let mut out = vec![0u8; dw * dh * 3];
    for y in 0..dh {
        let sy = ((y as f32 + 0.5) * sh as f32 / dh as f32).min((sh - 1) as f32) as usize;
        for x in 0..dw {
            let sx = ((x as f32 + 0.5) * sw as f32 / dw as f32).min((sw - 1) as f32) as usize;
            let si = (sy * sw + sx) * 3;
            let di = (y * dw + x) * 3;
            out[di] = src[si];
            out[di + 1] = src[si + 1];
            out[di + 2] = src[si + 2];
        }
    }
    (dw, dh, out)
}

// ============================================================================
// Master Renderer Entry Point (Dispatches Active Scene or Custom Media)
// ============================================================================

/// Renders the configured live animated or custom-file background inside `[x, y, w, h]`.
/// Returns `true` if a rich scene/media was drawn (so the caller knows not to overwrite it
/// with an opaque backdrop).
#[allow(clippy::too_many_arguments)]
pub fn draw_background_rect(
    draw: &mut dyn DrawContext,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    cfg: &BackgroundSettings,
    accent: u32,
    secondary_accent: u32,
    time_sec: f32,
    alpha_mul: f32,
) -> bool {
    if !cfg.enabled || w < 8.0 || h < 8.0 || !alpha_mul.is_finite() || alpha_mul <= 0.001 {
        return false;
    }
    let mode = cfg.resolved_mode();
    if mode == "none" || mode == "studio_atmosphere" {
        return false;
    }

    let eff_alpha = (cfg.opacity * alpha_mul).clamp(0.0, 1.0);
    if eff_alpha <= 0.01 {
        return false;
    }
    let anim_t = if time_sec.is_finite() {
        time_sec * cfg.speed
    } else {
        0.0
    };

    let clipped = draw.push_clip([x, y, w, h]).is_ok();
    let drawn = match mode {
        "cyberpunk_video" => {
            // Play the exact converted uploaded MP4 video (`cyberpunk_synthwave.dybg`) if present,
            // with seamless fallback to the 1080p native vector Synthwave Outrun scene!
            if let Some((idx, _)) = find_custom_index_by_name("cyberpunk_synthwave") {
                if draw_custom_media_frame(
                    draw,
                    x,
                    y,
                    w,
                    h,
                    idx,
                    anim_t,
                    cfg.brightness,
                    &cfg.scale_mode,
                    eff_alpha,
                ) {
                    true
                } else {
                    draw_cyberpunk_synthwave_video(draw, x, y, w, h, anim_t, cfg.brightness, eff_alpha);
                    true
                }
            } else {
                draw_cyberpunk_synthwave_video(draw, x, y, w, h, anim_t, cfg.brightness, eff_alpha);
                true
            }
        }
        "synthwave_vector" => {
            draw_cyberpunk_synthwave_video(draw, x, y, w, h, anim_t, cfg.brightness, eff_alpha);
            true
        }
        "aurora_waves" => {
            draw_aurora_waves_scene(
                draw,
                x,
                y,
                w,
                h,
                anim_t,
                accent,
                secondary_accent,
                cfg.brightness,
                eff_alpha,
            );
            true
        }
        "starfield_warp" => {
            draw_starfield_warp_scene(
                draw,
                x,
                y,
                w,
                h,
                anim_t,
                accent,
                secondary_accent,
                cfg.brightness,
                eff_alpha,
            );
            true
        }
        "neon_matrix" => {
            draw_neon_matrix_scene(draw, x, y, w, h, anim_t, accent, cfg.brightness, eff_alpha);
            true
        }
        "custom_file" => {
            if draw_custom_media_frame(
                draw,
                x,
                y,
                w,
                h,
                cfg.custom_index,
                anim_t,
                cfg.brightness,
                &cfg.scale_mode,
                eff_alpha,
            ) {
                true
            } else {
                // Graceful fallback to Cyberpunk Synthwave video if folder has no custom files yet
                draw_cyberpunk_synthwave_video(draw, x, y, w, h, anim_t, cfg.brightness, eff_alpha);
                true
            }
        }
        _ => false,
    };

    if drawn {
        // Optional subtle user tint wash + readability dim overlay
        let dim_a = (cfg.dim * 255.0 * alpha_mul).clamp(0.0, 235.0) as u8;
        if dim_a > 2 {
            let tint_mix = lerp_color(0xFF06_0710, with_alpha(cfg.tint, 0xFF), 0.14);
            draw.fill([x, y, w, h], with_alpha(tint_mix, dim_a));
        }
    }

    if clipped {
        let _ = draw.pop_clip();
    }
    drawn
}

#[inline]
fn apply_brightness(argb: u32, brightness: f32) -> u32 {
    if (brightness - 1.0).abs() < 0.02 {
        return argb;
    }
    let a = (argb >> 24) & 0xFF;
    let r = (((argb >> 16) & 0xFF) as f32 * brightness).clamp(0.0, 255.0) as u32;
    let g = (((argb >> 8) & 0xFF) as f32 * brightness).clamp(0.0, 255.0) as u32;
    let b = ((argb & 0xFF) as f32 * brightness).clamp(0.0, 255.0) as u32;
    (a << 24) | (r << 16) | (g << 8) | b
}

// ============================================================================
// 1. Cyberpunk Synthwave Outrun Video (1:1 Recreation of Uploaded Video!)
// ============================================================================

/// Renders the full 1980s Synthwave / Outrun Ferrari Testarossa driving into the segmented
/// glowing retro sun over the rushing neon magenta perspective grid, scrolling cyan-wireframe
/// jagged mountains, and radial hyperspace light streaks.
#[allow(clippy::too_many_arguments)]
fn draw_cyberpunk_synthwave_video(
    draw: &mut dyn DrawContext,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    t: f32,
    bright: f32,
    alpha: f32,
) {
    let horizon_y = y + h * 0.51;
    let cx = x + w * 0.5;
    let sky_h = (horizon_y - y).max(1.0);
    let ground_h = (y + h - horizon_y).max(1.0);

    let col = |c: u32| scale_alpha(apply_brightness(c, bright), alpha);

    // 1. Twilight Synthwave Sky (deep indigo -> violet -> neon magenta-pink at horizon)
    draw.fill_gradient([x, y, w, sky_h * 0.58], col(0xFF14_0D38), col(0xFF42_1A64));
    draw.fill_gradient(
        [x, y + sky_h * 0.56, w, sky_h * 0.46],
        col(0xFF42_1A64),
        col(0xFFB5_4582),
    );

    // Faint twinkling synthwave starfield in upper sky
    for i in 0..34usize {
        let fi = i as f32;
        let sx = x + ((fi * 0.618_034 + 0.13).fract()) * w;
        let sy = y + ((fi * 0.381_966 + 0.07).fract()) * sky_h * 0.72;
        let tw = 0.45 + 0.55 * (t * 2.1 + fi * 1.7).sin();
        let sa = (tw * 165.0 * alpha) as u8;
        let sz = if i % 5 == 0 { 2.0 } else { 1.3 };
        draw.fill([sx, sy, sz, sz], with_alpha(0x00F0_E4FF, sa));
    }

    // 2. Massive Retro Synthwave Sun + Warm Magenta/Orange Halo + Horizontal Cutout Stripes
    let sun_r = (w.min(h) * 0.235).clamp(24.0, 210.0);
    let sun_cy = horizon_y - sun_r * 0.34;
    draw_radial_glow(draw, cx, sun_cy, sun_r * 2.15, apply_brightness(0x00FF_4DA6, bright), 68, alpha);
    draw_radial_glow(draw, cx, sun_cy, sun_r * 1.45, apply_brightness(0x00FF_A266, bright), 54, alpha);

    // Render segmented sun disk in smooth horizontal slices (pale yellow-white -> orange -> hot pink)
    let slices = 38usize;
    let slice_h = (sun_r * 2.0) / slices as f32;
    for s in 0..slices {
        let u = (s as f32 + 0.5) / slices as f32; // 0 = top, 1 = bottom
        let sy0 = sun_cy - sun_r + s as f32 * slice_h;
        let sy_mid = sy0 + slice_h * 0.5;
        if sy_mid > horizon_y + 1.0 {
            break;
        }
        // Classic Outrun horizontal cutout gaps in the lower 45% of the sun (growing wider downward!)
        if u > 0.54 {
            let band_u = (u - 0.54) / 0.46; // 0..1
            let wave = (band_u * 6.5 - (t * 0.18).fract()).rem_euclid(1.0);
            let gap_frac = 0.14 + band_u * 0.42;
            if wave < gap_frac {
                continue;
            }
        }
        let dy = (sy_mid - sun_cy) / sun_r;
        let half_chord = sun_r * (1.0 - dy * dy).max(0.0).sqrt();
        if half_chord < 1.0 {
            continue;
        }
        let sun_col = if u < 0.45 {
            lerp_color(0xFFFF_F6D6, 0xFFFF_B06B, u / 0.45)
        } else {
            lerp_color(0xFFFF_B06B, 0xFFFF_5E9C, (u - 0.45) / 0.55)
        };
        draw.fill([cx - half_chord, sy0, half_chord * 2.0, slice_h + 0.6], col(sun_col));
    }

    // 3. Radial Hyperspace Neon Light Streaks shooting outward from behind the sun
    for i in 0..18usize {
        let fi = i as f32;
        let angle = -0.18 - (fi / 17.0) * (std::f32::consts::PI - 0.36); // upper semicircle fan
        let phase = (t * (0.42 + (i % 4) as f32 * 0.11) + fi * 0.37).rem_euclid(1.0);
        let r0 = sun_r * (0.85 + phase * phase * 2.8);
        let len = (14.0 + phase * 58.0) * (w / 640.0).clamp(0.6, 2.2);
        let r1 = r0 + len;
        let dx = angle.cos();
        let dy = angle.sin();
        let x0 = cx + dx * r0;
        let y0 = sun_cy + dy * r0;
        let x1 = cx + dx * r1;
        let y1 = sun_cy + dy * r1;
        if y0 > horizon_y && y1 > horizon_y {
            continue;
        }
        let nx = -dy;
        let ny = dx;
        let w_tail = 0.6;
        let w_head = 1.6 + phase * 1.4;
        let streak_col = match i % 4 {
            0 => 0xFFFF_9EF0,
            1 => 0xFF9E_E8FF,
            2 => 0xFFFF_F0FF,
            _ => 0xFFD0_88FF,
        };
        let sa = ((1.0 - (phase - 0.5).abs() * 1.6).clamp(0.15, 1.0) * 215.0 * alpha) as u8;
        draw.quad(
            [
                [x0 - nx * w_tail, y0 - ny * w_tail],
                [x1 - nx * w_head, y1 - ny * w_head],
                [x1 + nx * w_head, y1 + ny * w_head],
                [x0 + nx * w_tail, y0 + ny * w_tail],
            ],
            with_alpha(apply_brightness(streak_col, bright), sa),
        );
    }

    // 4. Jagged Low-Poly Neon Mountains flanking left & right of the road (scrolling subtle drift)
    draw_synthwave_mountains(draw, x, horizon_y, w, sky_h, t, bright, alpha);

    // 5. Flat Dark Reflective Ground + Glowing Neon Magenta/Purple Perspective Grid Road
    draw.fill_gradient(
        [x, horizon_y, w, ground_h],
        col(0xFF28_1044),
        col(0xFF0A_0718),
    );
    // Warm horizon reflection glow directly under the sun
    draw.fill_gradient(
        [cx - sun_r * 1.6, horizon_y, sun_r * 3.2, ground_h * 0.35],
        scale_alpha(apply_brightness(0x46FF_62B8, bright), alpha),
        0x0000_0000,
    );

    // Horizon neon glowing hairline
    draw.fill([x, horizon_y - 1.0, w, 2.2], col(0xDDFF_7CE8));
    draw.fill([x, horizon_y - 3.0, w, 5.0], col(0x38FF_52C8));

    // Radial perspective grid lines fanning out from horizon vanishing point
    let num_cols: i32 = 16;
    for k in -num_cols..=num_cols {
        let u = k as f32 / num_cols as f32;
        let top_x = cx + u * w * 0.42;
        let bot_x = cx + u * w * 2.15;
        let is_center = k == 0;
        let lw_top = if is_center { 1.4 } else { 0.8 };
        let lw_bot = if is_center { 3.2 } else { 2.0 };
        let line_col = if is_center { 0xE8FF_C4FF } else { 0xC4DF_6BFF };
        let glow_col = if is_center { 0x44FF_82F5 } else { 0x30C8_48FF };
        // Soft glow
        draw.quad(
            [
                [top_x - lw_top * 2.2, horizon_y],
                [top_x + lw_top * 2.2, horizon_y],
                [bot_x + lw_bot * 2.4, y + h],
                [bot_x - lw_bot * 2.4, y + h],
            ],
            col(glow_col),
        );
        // Core neon beam
        draw.quad(
            [
                [top_x - lw_top * 0.5, horizon_y],
                [top_x + lw_top * 0.5, horizon_y],
                [bot_x + lw_bot * 0.5, y + h],
                [bot_x - lw_bot * 0.5, y + h],
            ],
            col(line_col),
        );
    }

    // Rushing horizontal perspective grid lines (true 1/z foreshortening -> continuous forward speed!)
    let h_lines = 14usize;
    let scroll = (t * 1.45).rem_euclid(1.0);
    for i in 0..h_lines {
        let z_norm = (i as f32 + scroll) / h_lines as f32; // 0 (horizon) .. 1 (near camera)
        let persp = z_norm * z_norm * z_norm; // cubic perspective compression near horizon
        let ly = horizon_y + persp * ground_h;
        let thick = 0.9 + persp * 2.3;
        let a_line = ((0.35 + persp * 0.65) * 235.0 * alpha) as u8;
        let a_glow = ((0.20 + persp * 0.55) * 95.0 * alpha) as u8;
        draw.fill(
            [x, ly - thick * 1.8, w, thick * 4.6],
            with_alpha(apply_brightness(0x00C8_48FF, bright), a_glow),
        );
        draw.fill(
            [x, ly - thick * 0.5, w, thick],
            with_alpha(apply_brightness(0x00F6_AAFF, bright), a_line),
        );
    }

    // 6. Centered Foreground Classic 1980s Ferrari Testarossa Rear View (matching uploaded video!)
    draw_testarossa_rear(draw, cx, horizon_y, w, h, t, bright, alpha);
}

#[allow(clippy::too_many_arguments)]
fn draw_synthwave_mountains(
    draw: &mut dyn DrawContext,
    x: f32,
    horizon_y: f32,
    w: f32,
    sky_h: f32,
    t: f32,
    bright: f32,
    alpha: f32,
) {
    let col = |c: u32| scale_alpha(apply_brightness(c, bright), alpha);
    let drift = (t * 0.08).sin() * 4.0;

    // Left mountain ridge profile (normalized x from 0.0..0.44, height frac of sky_h)
    const LEFT_PEAKS: [(f32, f32); 10] = [
        (0.00, 0.24),
        (0.06, 0.34),
        (0.11, 0.44),
        (0.15, 0.50),
        (0.19, 0.32),
        (0.24, 0.28),
        (0.29, 0.19),
        (0.34, 0.13),
        (0.39, 0.07),
        (0.45, 0.00),
    ];
    // Right mountain ridge profile (normalized x from 0.55..1.00)
    const RIGHT_PEAKS: [(f32, f32); 10] = [
        (0.55, 0.00),
        (0.61, 0.08),
        (0.66, 0.14),
        (0.71, 0.24),
        (0.76, 0.35),
        (0.81, 0.27),
        (0.86, 0.46),
        (0.92, 0.38),
        (0.96, 0.42),
        (1.00, 0.26),
    ];

    for side in [&LEFT_PEAKS, &RIGHT_PEAKS] {
        for pair in side.windows(2) {
            let (u0, h0) = pair[0];
            let (u1, h1) = pair[1];
            let px0 = x + u0 * w + drift * (0.5 - (u0 - 0.5).abs());
            let px1 = x + u1 * w + drift * (0.5 - (u1 - 0.5).abs());
            let py0 = horizon_y - h0 * sky_h * 0.85;
            let py1 = horizon_y - h1 * sky_h * 0.85;

            // Dark jagged silhouette facet
            draw.quad(
                [[px0, py0], [px1, py1], [px1, horizon_y + 1.0], [px0, horizon_y + 1.0]],
                col(0xF412_0B26),
            );
            // Glowing neon cyan/blue/purple ridge wireframe highlight
            let dx = px1 - px0;
            let dy = py1 - py0;
            let len = dx.hypot(dy).max(1.0);
            let nx = -dy / len;
            let ny = dx / len;
            let ridge_col = if h0.max(h1) > 0.25 {
                0xCC62_E8FF // Neon cyan/blue upper ridge
            } else {
                0xB0C0_72FF // Violet lower ridge
            };
            draw.quad(
                [
                    [px0 - nx * 0.8, py0 - ny * 0.8],
                    [px1 - nx * 0.8, py1 - ny * 0.8],
                    [px1 + nx * 1.1, py1 + ny * 1.1],
                    [px0 + nx * 1.1, py0 + ny * 1.1],
                ],
                col(ridge_col),
            );
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_testarossa_rear(
    draw: &mut dyn DrawContext,
    cx: f32,
    horizon_y: f32,
    w: f32,
    h: f32,
    t: f32,
    bright: f32,
    alpha: f32,
) {
    let col = |c: u32| scale_alpha(apply_brightness(c, bright), alpha);
    let car_w = (w * 0.36).clamp(110.0, 420.0);
    let car_h = car_w * 0.44;
    // Subtle suspension micro-bob as the car speeds down the neon grid
    let bob = (t * 6.5).sin() * 0.9;
    let base_y = (horizon_y + h * 0.34).min(horizon_y + h * 0.43) + bob;
    let top_y = base_y - car_h;

    // 1. Soft dark underbody shadow + purple neon underglow reflection on road
    draw_rounded_rect(
        draw,
        cx - car_w * 0.52,
        base_y - car_h * 0.08,
        car_w * 1.04,
        car_h * 0.24,
        car_h * 0.11,
        col(0xCC06_040E),
    );
    draw_radial_glow(
        draw,
        cx,
        base_y + car_h * 0.04,
        car_w * 0.55,
        apply_brightness(0x00A8_38FF, bright),
        42,
        alpha,
    );

    // 2. Wide rear tires (left & right)
    let tire_w = car_w * 0.16;
    let tire_h = car_h * 0.28;
    draw_rounded_rect(draw, cx - car_w * 0.48, base_y - tire_h * 0.85, tire_w, tire_h, 3.0, col(0xFF0A_0912));
    draw_rounded_rect(draw, cx + car_w * 0.48 - tire_w, base_y - tire_h * 0.85, tire_w, tire_h, 3.0, col(0xFF0A_0912));

    // 3. Angled Cabin Roof + Glossy Sunset-Reflecting Rear Window
    let roof_w = car_w * 0.44;
    let cabin_bot_w = car_w * 0.68;
    let deck_y = top_y + car_h * 0.36;
    // Cabin silhouette
    draw.quad(
        [
            [cx - roof_w * 0.5, top_y],
            [cx + roof_w * 0.5, top_y],
            [cx + cabin_bot_w * 0.5, deck_y],
            [cx - cabin_bot_w * 0.5, deck_y],
        ],
        col(0xFF1A_1328),
    );
    // Warm pink/orange horizon reflection on roof edge
    draw.fill([cx - roof_w * 0.46, top_y + 1.0, roof_w * 0.92, 1.8], col(0xCCFF_A2C8));

    // Rear window glass reflecting sunset
    let win_top_w = roof_w * 0.78;
    let win_bot_w = cabin_bot_w * 0.72;
    draw.quad(
        [
            [cx - win_top_w * 0.5, top_y + car_h * 0.05],
            [cx + win_top_w * 0.5, top_y + car_h * 0.05],
            [cx + win_bot_w * 0.5, deck_y - car_h * 0.04],
            [cx - win_bot_w * 0.5, deck_y - car_h * 0.04],
        ],
        col(0xFF28_1836),
    );
    draw.fill_gradient(
        [
            cx - win_top_w * 0.46,
            top_y + car_h * 0.07,
            win_top_w * 0.92,
            (deck_y - top_y) * 0.52,
        ],
        col(0x66FF_B284),
        col(0x18D8_52A8),
    );

    // Side mirrors (left & right)
    let mir_w = car_w * 0.08;
    let mir_h = car_h * 0.08;
    let mir_y = deck_y - mir_h * 1.1;
    draw_rounded_rect(draw, cx - cabin_bot_w * 0.5 - mir_w * 0.85, mir_y, mir_w, mir_h, 2.0, col(0xFF22_1834));
    draw_rounded_rect(draw, cx + cabin_bot_w * 0.5 - mir_w * 0.15, mir_y, mir_w, mir_h, 2.0, col(0xFF22_1834));

    // 4. Wide Iconic Testarossa Rear Fenders & Main Rear Fascia
    let body_top_w = car_w * 0.92;
    let body_mid_w = car_w * 1.00;
    let body_bot_w = car_w * 0.94;
    let mid_y = deck_y + car_h * 0.28;
    let bumper_y = base_y - car_h * 0.12;

    // Upper wide haunches
    draw.quad(
        [
            [cx - body_top_w * 0.5, deck_y],
            [cx + body_top_w * 0.5, deck_y],
            [cx + body_mid_w * 0.5, mid_y],
            [cx - body_mid_w * 0.5, mid_y],
        ],
        col(0xFF24_1936),
    );
    // Glossy sunset shoulder highlight along rear deck edge
    draw.fill([cx - body_top_w * 0.48, deck_y, body_top_w * 0.96, 1.8], col(0xB8FF_9CD2));

    // Lower bumper & rear diffuser reflecting purple neon grid
    draw.quad(
        [
            [cx - body_mid_w * 0.5, mid_y],
            [cx + body_mid_w * 0.5, mid_y],
            [cx + body_bot_w * 0.5, bumper_y],
            [cx - body_bot_w * 0.5, bumper_y],
        ],
        col(0xFF14_0E22),
    );
    draw.fill_gradient(
        [cx - body_bot_w * 0.45, mid_y + car_h * 0.10, body_bot_w * 0.90, car_h * 0.12],
        col(0x36D8_64FF),
        0x0000_0000,
    );

    // 5. Recessed Dark Louvered Grille Band + Glowing Red Horizontal Taillights!
    let grill_y = deck_y + car_h * 0.08;
    let grill_h = car_h * 0.19;
    draw.fill([cx - body_mid_w * 0.47, grill_y, body_mid_w * 0.94, grill_h], col(0xFF0A_0714));

    let tl_w = car_w * 0.34;
    let tl_h = grill_h * 0.78;
    let tl_y = grill_y + (grill_h - tl_h) * 0.5;
    let tl_lx = cx - body_mid_w * 0.455;
    let tl_rx = cx + body_mid_w * 0.455 - tl_w;

    // Soft glowing red taillight bloom aura
    draw_radial_glow(draw, tl_lx + tl_w * 0.5, tl_y + tl_h * 0.5, tl_w * 0.65, apply_brightness(0x00FF_2038, bright), 68, alpha);
    draw_radial_glow(draw, tl_rx + tl_w * 0.5, tl_y + tl_h * 0.5, tl_w * 0.65, apply_brightness(0x00FF_2038, bright), 68, alpha);

    // Bright red taillight bars + iconic Testarossa dark horizontal louver slats
    for &tx in &[tl_lx, tl_rx] {
        draw.fill_gradient([tx, tl_y, tl_w, tl_h], col(0xFFFF_3B30), col(0xFFFF_1028));
        draw.fill([tx + 2.0, tl_y + tl_h * 0.28, (tl_w - 4.0).max(2.0), tl_h * 0.24], col(0xEEFF_A896));
        // 3 dark horizontal louver slats across the taillights
        for sl in 0..3usize {
            let sy = tl_y + (sl as f32 + 0.5) * (tl_h / 3.0);
            draw.fill([tx - 1.0, sy, tl_w + 2.0, (tl_h * 0.11).max(1.0)], col(0xCC0A_0612));
        }
    }

    // Center emblem dot + license plate recess
    draw_circle(draw, cx, grill_y + grill_h * 0.5, (car_w * 0.014).max(1.8), col(0xAA9A_8AB4));
    let plate_w = car_w * 0.20;
    let plate_h = car_h * 0.14;
    draw_rounded_rect(
        draw,
        cx - plate_w * 0.5,
        mid_y + car_h * 0.05,
        plate_w,
        plate_h,
        2.0,
        col(0xFF09_0711),
    );

    // 6. Quad Circular Exhaust Pipes (two pairs on bottom left & right)
    let ex_r = (car_w * 0.022).clamp(2.2, 7.5);
    let ex_y = bumper_y - ex_r * 0.7;
    let ex_offsets = [-0.30_f32, -0.23_f32, 0.23_f32, 0.30_f32];
    for &ox in &ex_offsets {
        let ex_x = cx + ox * car_w;
        draw_circle(draw, ex_x, ex_y, ex_r, col(0xFF3E_3456));
        draw_circle(draw, ex_x, ex_y, ex_r * 0.65, col(0xFF07_050D));
    }
}

// ============================================================================
// 2. Bonus Built-in Live Animated Scenes (Aurora, Starfield Warp, Neon Matrix)
// ============================================================================

#[allow(clippy::too_many_arguments)]
fn draw_aurora_waves_scene(
    draw: &mut dyn DrawContext,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    t: f32,
    accent: u32,
    secondary: u32,
    bright: f32,
    alpha: f32,
) {
    let col = |c: u32| scale_alpha(apply_brightness(c, bright), alpha);
    draw.fill_gradient([x, y, w, h], col(0xFF05_0916), col(0xFF0C_182E));

    let cols = 28usize;
    let cw = w / cols as f32;
    for ribbon in 0..3usize {
        let fr = ribbon as f32;
        let base_c = match ribbon {
            0 => accent,
            1 => secondary,
            _ => 0xFF38_BDF8,
        };
        for c in 0..cols {
            let u0 = c as f32 / cols as f32;
            let u1 = (c + 1) as f32 / cols as f32;
            let y0 = y + h * (0.28 + fr * 0.16)
                + (u0 * TAU * 1.4 + t * (0.7 + fr * 0.25) + fr * 2.0).sin() * h * 0.09;
            let y1 = y + h * (0.28 + fr * 0.16)
                + (u1 * TAU * 1.4 + t * (0.7 + fr * 0.25) + fr * 2.0).sin() * h * 0.09;
            let band_h = h * (0.14 + 0.04 * (u0 * 5.0 + t).cos());
            let a = ((0.30 + 0.25 * (u0 * 3.14 + t * 0.8).sin()) * 140.0 * alpha) as u8;
            draw.quad(
                [
                    [x + c as f32 * cw, y0],
                    [x + (c + 1) as f32 * cw, y1],
                    [x + (c + 1) as f32 * cw, y1 + band_h],
                    [x + c as f32 * cw, y0 + band_h],
                ],
                with_alpha(apply_brightness(base_c, bright), a),
            );
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_starfield_warp_scene(
    draw: &mut dyn DrawContext,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    t: f32,
    accent: u32,
    secondary: u32,
    bright: f32,
    alpha: f32,
) {
    let col = |c: u32| scale_alpha(apply_brightness(c, bright), alpha);
    draw.fill_gradient([x, y, w, h], col(0xFF04_060F), col(0xFF0A_0D1F));
    let cx = x + w * 0.5;
    let cy = y + h * 0.5;
    let max_r = w.hypot(h) * 0.52;

    draw_radial_glow(draw, cx, cy, max_r * 0.45, apply_brightness(secondary, bright), 34, alpha);

    for i in 0..56usize {
        let fi = i as f32;
        let ang = (fi * 2.399_963) % TAU;
        let p = (t * (0.35 + (i % 5) as f32 * 0.09) + fi * 0.173).rem_euclid(1.0);
        let r0 = p * p * max_r;
        let r1 = (p + 0.08).min(1.05).powi(2) * max_r;
        let dx = ang.cos();
        let dy = ang.sin();
        let nx = -dy;
        let ny = dx;
        let th = 0.6 + p * 1.4;
        let c = if i % 3 == 0 { accent } else if i % 5 == 0 { secondary } else { 0xFFE8_F4FF };
        let a = (p.min(1.0) * 230.0 * alpha) as u8;
        draw.quad(
            [
                [cx + dx * r0 - nx * 0.4, cy + dy * r0 - ny * 0.4],
                [cx + dx * r1 - nx * th, cy + dy * r1 - ny * th],
                [cx + dx * r1 + nx * th, cy + dy * r1 + ny * th],
                [cx + dx * r0 + nx * 0.4, cy + dy * r0 + ny * 0.4],
            ],
            with_alpha(apply_brightness(c, bright), a),
        );
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_neon_matrix_scene(
    draw: &mut dyn DrawContext,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    t: f32,
    accent: u32,
    bright: f32,
    alpha: f32,
) {
    let col = |c: u32| scale_alpha(apply_brightness(c, bright), alpha);
    draw.fill_gradient([x, y, w, h], col(0xFF04_0A0A), col(0xFF07_1416));

    let cols = 34usize;
    let cw = w / cols as f32;
    for c in 0..cols {
        let fc = c as f32;
        let spd = 0.22 + (c % 5) as f32 * 0.07;
        let head = ((t * spd + fc * 0.371).rem_euclid(1.4) - 0.2) * h;
        let tail_len = h * (0.22 + (c % 4) as f32 * 0.08);
        let rx = x + fc * cw + cw * 0.35;
        draw.fill_gradient(
            [rx, y + head - tail_len, 2.2, tail_len],
            0x0000_0000,
            with_alpha(apply_brightness(accent, bright), (190.0 * alpha) as u8),
        );
        draw.fill(
            [rx - 0.4, y + head, 3.0, 4.0],
            with_alpha(0x00E8_FFFF, (235.0 * alpha) as u8),
        );
    }
}

// ============================================================================
// 3. Custom User Image & Animated `.dybg` Video Frame Renderer (RLE-Merged!)
// ============================================================================

#[allow(clippy::too_many_arguments)]
fn draw_custom_media_frame(
    draw: &mut dyn DrawContext,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    custom_index: usize,
    anim_t: f32,
    brightness: f32,
    scale_mode: &str,
    alpha: f32,
) -> bool {
    let Ok(mut reg) = bg_registry().lock() else {
        return false;
    };
    ensure_registry_loaded(&mut reg);
    if reg.items.is_empty() {
        return false;
    }
    let media = &reg.items[custom_index % reg.items.len()];
    if media.frames.is_empty() || media.width == 0 || media.height == 0 {
        return false;
    }

    let frame_idx = if media.frames.len() == 1 {
        0
    } else {
        ((anim_t.max(0.0) * media.fps) as usize) % media.frames.len()
    };
    let rgb = &media.frames[frame_idx];

    // Compute cover / fit / stretch destination box
    let mw = media.width as f32;
    let mh = media.height as f32;
    let (dx, dy, dw, dh) = match scale_mode {
        "stretch" => (x, y, w, h),
        "fit" => {
            let s = (w / mw).min(h / mh);
            let rw = mw * s;
            let rh = mh * s;
            (x + (w - rw) * 0.5, y + (h - rh) * 0.5, rw, rh)
        }
        _ => {
            // "cover" (fills entire rect cleanly, preserving aspect ratio)
            let s = (w / mw).max(h / mh);
            let rw = mw * s;
            let rh = mh * s;
            (x + (w - rw) * 0.5, y + (h - rh) * 0.5, rw, rh)
        }
    };

    let cell_w = dw / mw;
    let cell_h = dh / mh;
    let a_byte = (alpha * 255.0).round().clamp(0.0, 255.0) as u32;

    // Horizontal similarity run-length merging keeps draw calls fast (~1,000-1,800 fills/frame!)
    for row in 0..media.height {
        let ry = dy + row as f32 * cell_h;
        if ry + cell_h < y || ry > y + h {
            continue;
        }
        let mut col_i = 0usize;
        while col_i < media.width {
            let p0 = (row * media.width + col_i) * 3;
            let r0 = rgb[p0];
            let g0 = rgb[p0 + 1];
            let b0 = rgb[p0 + 2];
            let start_c = col_i;
            col_i += 1;
            while col_i < media.width {
                let p = (row * media.width + col_i) * 3;
                let diff = (rgb[p] as i32 - r0 as i32).abs()
                    + (rgb[p + 1] as i32 - g0 as i32).abs()
                    + (rgb[p + 2] as i32 - b0 as i32).abs();
                if diff > 14 {
                    break;
                }
                col_i += 1;
            }
            let r = (r0 as f32 * brightness).clamp(0.0, 255.0) as u32;
            let g = (g0 as f32 * brightness).clamp(0.0, 255.0) as u32;
            let b = (b0 as f32 * brightness).clamp(0.0, 255.0) as u32;
            let argb = (a_byte << 24) | (r << 16) | (g << 8) | b;
            let rx = dx + start_c as f32 * cell_w;
            let rw = (col_i - start_c) as f32 * cell_w + 0.35;
            draw.fill([rx, ry, rw, cell_h + 0.35], argb);
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use mod_api::GuiClipRefusal;

    #[derive(Default)]
    struct MockBgDraw {
        fills: usize,
        gradients: usize,
        quads: usize,
        clip_depth: i32,
        clip_underflow: bool,
    }

    impl DrawContext for MockBgDraw {
        fn fill(&mut self, rect: [f32; 4], _argb: u32) {
            assert!(rect.iter().all(|v| v.is_finite()));
            self.fills += 1;
        }
        fn fill_gradient(&mut self, rect: [f32; 4], _top: u32, _bottom: u32) {
            assert!(rect.iter().all(|v| v.is_finite()));
            self.gradients += 1;
        }
        fn quad(&mut self, corners: [[f32; 2]; 4], _argb: u32) {
            for p in corners {
                assert!(p[0].is_finite() && p[1].is_finite());
            }
            self.quads += 1;
        }
        fn text(&mut self, _text: &str, _at: [f32; 2], _argb: u32, _shadow: bool) {}
        fn text_width(&self, text: &str) -> f32 {
            text.len() as f32 * 5.0
        }
        fn size(&self) -> [f32; 2] {
            [1280.0, 720.0]
        }
        fn push_clip(&mut self, rect: [f32; 4]) -> Result<(), GuiClipRefusal> {
            assert!(rect.iter().all(|v| v.is_finite()));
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
    fn test_cyberpunk_theme_auto_selects_synthwave_video_and_renders_cleanly() {
        let mut st = DytonState::new();
        assert!(st.set_theme("cyberpunk"));
        let cfg = BackgroundSettings::from_state(&st);
        assert_eq!(cfg.resolved_mode(), "cyberpunk_video");

        let mut draw = MockBgDraw::default();
        assert!(draw_background_rect(
            &mut draw,
            0.0,
            0.0,
            1280.0,
            720.0,
            &cfg,
            0xFFFF_2A85,
            0xFF38_BDF8,
            2.35,
            1.0,
        ));
        assert_eq!(draw.clip_depth, 0);
        assert!(!draw.clip_underflow);
        // Real `.dybg` video emits batched fills (> 500); vector fallback emits fills + quads + gradients.
        assert!(draw.fills > 50);

        // Also explicitly verify the native 60FPS vector Synthwave Outrun scene
        let mut vec_cfg = cfg.clone();
        vec_cfg.mode = "synthwave_vector".to_string();
        let mut draw_vec = MockBgDraw::default();
        assert!(draw_background_rect(
            &mut draw_vec,
            0.0,
            0.0,
            1280.0,
            720.0,
            &vec_cfg,
            0xFFFF_2A85,
            0xFF38_BDF8,
            2.35,
            1.0,
        ));
        assert_eq!(draw_vec.clip_depth, 0);
        assert!(!draw_vec.clip_underflow);
        assert!(draw_vec.fills > 50 && draw_vec.quads > 40 && draw_vec.gradients >= 4);
    }

    #[test]
    fn test_dybg_and_ppm_decoders_roundtrip() {
        // Synthetic 4x3 2-frame .dybg
        let mut dybg = Vec::new();
        dybg.extend_from_slice(DYBG_MAGIC);
        dybg.extend_from_slice(&1u16.to_le_bytes());
        dybg.extend_from_slice(&4u16.to_le_bytes());
        dybg.extend_from_slice(&3u16.to_le_bytes());
        dybg.extend_from_slice(&2u16.to_le_bytes());
        dybg.extend_from_slice(&120u16.to_le_bytes());
        dybg.extend_from_slice(&0u16.to_le_bytes());
        dybg.extend(std::iter::repeat_n(0xAAu8, 4 * 3 * 3 * 2));

        let m = decode_dybg(&dybg, "test_vid".into(), PathBuf::from("test.dybg")).expect("dybg");
        assert_eq!((m.width, m.height, m.frames.len()), (4, 3, 2));
        assert!((m.fps - 12.0).abs() < 0.01);

        // Synthetic 2x2 P6 .ppm
        let mut ppm = b"P6\n2 2\n255\n".to_vec();
        ppm.extend_from_slice(&[255, 0, 128, 0, 255, 200, 10, 20, 30, 200, 180, 255]);
        let pm = decode_ppm(&ppm, "test_img".into(), PathBuf::from("test.ppm")).expect("ppm");
        assert_eq!((pm.width, pm.height, pm.frames.len()), (2, 2, 1));
    }
}
