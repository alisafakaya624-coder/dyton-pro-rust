//! GUI-scale-independent 1:1 physical pixel coordinate layer for DYTON PRO+.
//!
//! Decouples ClickGUI, HUD, typography, and icons from Minecraft's `guiScale` setting
//! (1 / 2 / 3 / 4 / Auto) by projecting every draw & pointer coordinate onto exact 1:1
//! physical Vulkan framebuffer pixels. Also exposes a cached zero-alloc detector for
//! whether a DYTON WGSL shaderpack is currently active in `horizon-graphics.txt`.

#![allow(dead_code)]
use mod_api::{DrawContext, GuiClipRefusal, Text, text::TextFormError};
use std::fs;
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

#[derive(Debug, Clone)]
struct InstanceEnvCache {
    last_refresh: Option<Instant>,
    options_gui_scale: Option<u32>,
    native_width: Option<f32>,
    dyton_shader_active: bool,
    vanilla_sky_enabled: bool,
}

impl Default for InstanceEnvCache {
    fn default() -> Self {
        Self {
            last_refresh: None,
            options_gui_scale: None,
            native_width: None,
            dyton_shader_active: false,
            vanilla_sky_enabled: true,
        }
    }
}

static ENV_CACHE: OnceLock<Mutex<InstanceEnvCache>> = OnceLock::new();

fn env_cache() -> &'static Mutex<InstanceEnvCache> {
    ENV_CACHE.get_or_init(|| Mutex::new(InstanceEnvCache::default()))
}

fn candidate_instance_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::with_capacity(4);
    if let Ok(cwd) = std::env::current_dir() {
        dirs.push(cwd);
    }
    if let Ok(hh) = std::env::var("HORIZON_HOME") {
        let trimmed = hh.trim();
        if !trimmed.is_empty() {
            dirs.push(PathBuf::from(trimmed));
        }
    }
    if let Ok(home) = std::env::var("HOME") {
        let base = PathBuf::from(home).join(".local").join("share").join("horizon");
        dirs.push(base.join("instances").join("horizon-m"));
        dirs.push(base);
    }
    dirs
}

/// Parses `guiScale:<n>` from a Minecraft/Horizon `options.txt` buffer.
pub fn parse_options_gui_scale(contents: &str) -> Option<u32> {
    for line in contents.lines() {
        let line = line.trim();
        if let Some(rest) = line.strip_prefix("guiScale:") {
            if let Ok(v) = rest.trim().parse::<u32>() {
                return Some(v);
            }
        }
    }
    None
}

/// Parses `(dyton_shader_active, sky_enabled)` from Horizon's `horizon-graphics.txt`.
pub fn parse_graphics_sky_state(contents: &str) -> (bool, bool) {
    let mut dyton_shader = false;
    let mut sky_enabled = true;
    for line in contents.lines() {
        let line = line.trim();
        if let Some(rest) = line.strip_prefix("pickedShaderPack:") {
            let pack = rest.trim().to_ascii_lowercase();
            dyton_shader = pack.contains("dyton_realistic_pro") || pack.contains("dyton_ultra_realism");
        } else if let Some(rest) = line.strip_prefix("sky:") {
            sky_enabled = !rest.trim().eq_ignore_ascii_case("false");
        }
    }
    (dyton_shader, sky_enabled)
}

fn probe_linux_native_width() -> Option<f32> {
    let drm = fs::read_dir("/sys/class/drm").ok()?;
    let mut best: Option<f32> = None;
    for entry in drm.flatten() {
        let path = entry.path();
        let status = fs::read_to_string(path.join("status")).unwrap_or_default();
        if status.trim() != "connected" {
            continue;
        }
        if let Ok(modes) = fs::read_to_string(path.join("modes")) {
            if let Some(first) = modes.lines().next() {
                if let Some((w_str, _)) = first.trim().split_once('x') {
                    if let Ok(w) = w_str.parse::<f32>() {
                        if (640.0..=7680.0).contains(&w) {
                            best = Some(best.map_or(w, |cur| cur.max(w)));
                        }
                    }
                }
            }
        }
    }
    best
}

fn refresh_env_cache_if_stale(cache: &mut InstanceEnvCache) {
    let now = Instant::now();
    if let Some(last) = cache.last_refresh {
        if now.duration_since(last) < Duration::from_millis(800) {
            return;
        }
    }
    cache.last_refresh = Some(now);

    if cache.native_width.is_none() {
        cache.native_width = probe_linux_native_width();
    }

    let dirs = candidate_instance_dirs();
    for dir in &dirs {
        let opt_path = dir.join("options.txt");
        if let Ok(txt) = fs::read_to_string(&opt_path) {
            if let Some(gs) = parse_options_gui_scale(&txt) {
                cache.options_gui_scale = Some(gs);
                break;
            }
        }
    }

    for dir in &dirs {
        let gfx_path = dir.join("horizon-graphics.txt");
        if let Ok(txt) = fs::read_to_string(&gfx_path) {
            let (dyton_shader, sky_on) = parse_graphics_sky_state(&txt);
            cache.dyton_shader_active = dyton_shader;
            cache.vanilla_sky_enabled = sky_on;
            break;
        }
    }
}

/// Returns `true` when Horizon currently has `dyton_realistic_pro.hshader` or
/// `dyton_ultra_realism.hshader` selected AND sky rendering enabled.
pub fn is_dyton_wgsl_sky_active() -> bool {
    #[cfg(test)]
    {
        false
    }
    #[cfg(not(test))]
    {
        if let Ok(mut cache) = env_cache().lock() {
            refresh_env_cache_if_stale(&mut cache);
            cache.dyton_shader_active && cache.vanilla_sky_enabled
        } else {
            false
        }
    }
}

/// Detects the active Minecraft/Horizon GUI scale factor (`1.0`, `2.0`, `3.0`, `4.0`)
/// so DYTON's ClickGUI and HUD can render at constant 1:1 physical pixel size regardless
/// of Minecraft's GUI Scale setting.
///
/// For 4K+ displays (`phys_w >= 2400`), keeps a clean `2x` HiDPI logical factor (`scale / 2`)
/// so panels stay comfortable and never shrink to microscopic size.
pub fn detect_ui_scale(gui_size: [f32; 2]) -> f32 {
    let gw = if gui_size[0].is_finite() && gui_size[0] >= 160.0 {
        gui_size[0]
    } else {
        1280.0
    };
    let gh = if gui_size[1].is_finite() && gui_size[1] >= 120.0 {
        gui_size[1]
    } else {
        720.0
    };

    #[cfg(test)]
    {
        let _ = (gw, gh);
        return 1.0;
    }

    #[cfg(not(test))]
    {
        let (opt_gs, native_w) = if let Ok(mut cache) = env_cache().lock() {
            refresh_env_cache_if_stale(&mut cache);
            (cache.options_gui_scale, cache.native_width)
        } else {
            (None, None)
        };

        let raw_scale: f32 = match opt_gs {
            Some(n) if (1..=6).contains(&n) => {
                // Verify Minecraft didn't clamp guiScale down due to small window
                let candidate = n as f32;
                let max_valid_w = native_w.unwrap_or(2560.0) + 64.0;
                if gw * candidate <= max_valid_w {
                    candidate
                } else {
                    infer_scale_from_width(gw, gh, native_w)
                }
            }
            _ => infer_scale_from_width(gw, gh, native_w),
        };

        // On 4K+ physical monitors (>= 2400px wide), halve physical density so UI stays crisp & readable
        let phys_w = gw * raw_scale;
        if phys_w >= 2400.0 && raw_scale >= 2.0 {
            (raw_scale * 0.5).max(1.0)
        } else {
            raw_scale.clamp(1.0, 4.0)
        }
    }
}

#[allow(dead_code)]
fn infer_scale_from_width(gw: f32, gh: f32, native_w: Option<f32>) -> f32 {
    if let Some(nw) = native_w {
        let est = (nw / gw).round().clamp(1.0, 4.0);
        if (gw * est - nw).abs() <= 24.0 {
            return est;
        }
    }
    if gw >= 1000.0 || gh >= 600.0 {
        1.0
    } else if gw >= 540.0 {
        2.0
    } else if gw >= 370.0 {
        3.0
    } else {
        4.0
    }
}

/// Converts a Minecraft GUI-space cursor coordinate into DYTON's 1:1 physical UI space.
#[inline]
pub fn cursor_to_physical(cursor: [f32; 2], scale: f32) -> [f32; 2] {
    let s = if scale.is_finite() && scale >= 0.5 { scale } else { 1.0 };
    [cursor[0] * s, cursor[1] * s]
}

/// `DrawContext` adapter mapping exact 1:1 physical pixels into Horizon's GUI-scaled canvas.
///
/// When `scale == 2.0` (Minecraft GUI Scale 2 on `1366x768`), Horizon exposes `[683, 384]`;
/// `PhysicalDrawContext` presents `[1366, 768]` to ClickGUI & HUD and divides every draw
/// rectangle/quad/clip by `2.0`, so every `1.0px` unit lands on an EXACT physical screen pixel!
pub struct PhysicalDrawContext<'a> {
    inner: &'a mut dyn DrawContext,
    scale: f32,
    inv: f32,
    phys_size: [f32; 2],
}

impl<'a> PhysicalDrawContext<'a> {
    pub fn new(inner: &'a mut dyn DrawContext, scale: f32) -> Self {
        let s = if scale.is_finite() && scale >= 0.5 {
            scale
        } else {
            1.0
        };
        let raw = inner.size();
        Self {
            inner,
            scale: s,
            inv: 1.0 / s,
            phys_size: [raw[0] * s, raw[1] * s],
        }
    }

    #[inline]
    pub fn scale(&self) -> f32 {
        self.scale
    }
}

impl DrawContext for PhysicalDrawContext<'_> {
    #[inline]
    fn fill(&mut self, rect: [f32; 4], argb: u32) {
        let k = self.inv;
        self.inner
            .fill([rect[0] * k, rect[1] * k, rect[2] * k, rect[3] * k], argb);
    }

    #[inline]
    fn fill_gradient(&mut self, rect: [f32; 4], top: u32, bottom: u32) {
        let k = self.inv;
        self.inner.fill_gradient(
            [rect[0] * k, rect[1] * k, rect[2] * k, rect[3] * k],
            top,
            bottom,
        );
    }

    #[inline]
    fn quad(&mut self, corners: [[f32; 2]; 4], argb: u32) {
        let k = self.inv;
        self.inner.quad(
            [
                [corners[0][0] * k, corners[0][1] * k],
                [corners[1][0] * k, corners[1][1] * k],
                [corners[2][0] * k, corners[2][1] * k],
                [corners[3][0] * k, corners[3][1] * k],
            ],
            argb,
        );
    }

    #[inline]
    fn text(&mut self, text: &str, at: [f32; 2], argb: u32, shadow: bool) {
        let k = self.inv;
        self.inner.text(text, [at[0] * k, at[1] * k], argb, shadow);
    }

    #[inline]
    fn text_width(&self, text: &str) -> f32 {
        self.inner.text_width(text) * self.scale
    }

    #[inline]
    fn size(&self) -> [f32; 2] {
        self.phys_size
    }

    #[inline]
    fn push_clip(&mut self, rect: [f32; 4]) -> Result<(), GuiClipRefusal> {
        let k = self.inv;
        self.inner
            .push_clip([rect[0] * k, rect[1] * k, rect[2] * k, rect[3] * k])
    }

    #[inline]
    fn pop_clip(&mut self) -> Result<(), GuiClipRefusal> {
        self.inner.pop_clip()
    }

    #[inline]
    fn gui_tooltip(&mut self, lines: &[Text], at: [f32; 2]) -> Result<(), TextFormError> {
        let k = self.inv;
        self.inner.gui_tooltip(lines, [at[0] * k, at[1] * k])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct CaptureDraw {
        sz: [f32; 2],
        fills: Vec<[f32; 4]>,
        clips: Vec<[f32; 4]>,
    }

    impl DrawContext for CaptureDraw {
        fn fill(&mut self, rect: [f32; 4], _argb: u32) {
            self.fills.push(rect);
        }
        fn size(&self) -> [f32; 2] {
            self.sz
        }
        fn push_clip(&mut self, rect: [f32; 4]) -> Result<(), GuiClipRefusal> {
            self.clips.push(rect);
            Ok(())
        }
    }

    #[test]
    fn test_physical_draw_context_scales_gui_2x_to_exact_physical_pixels() {
        let mut raw = CaptureDraw {
            sz: [683.0, 384.0],
            fills: Vec::new(),
            clips: Vec::new(),
        };
        {
            let mut phys = PhysicalDrawContext::new(&mut raw, 2.0);
            assert_eq!(phys.size(), [1366.0, 768.0]);
            phys.fill([100.0, 50.0, 200.0, 24.0], 0xFFFF_FFFF);
            let _ = phys.push_clip([10.0, 20.0, 300.0, 400.0]);
        }
        assert_eq!(raw.fills[0], [50.0, 25.0, 100.0, 12.0]);
        assert_eq!(raw.clips[0], [5.0, 10.0, 150.0, 200.0]);
        assert_eq!(cursor_to_physical([341.5, 192.0], 2.0), [683.0, 384.0]);
    }

    #[test]
    fn test_parse_options_and_graphics() {
        assert_eq!(parse_options_gui_scale("gamma:1.0\nguiScale:2\nfov:0.0\n"), Some(2));
        assert_eq!(parse_options_gui_scale("guiScale:0\n"), Some(0));
        assert_eq!(
            parse_graphics_sky_state("sky:true\npickedShaderPack:dyton_realistic_pro.hshader\n"),
            (true, true)
        );
        assert_eq!(
            parse_graphics_sky_state("sky:false\npickedShaderPack:\n"),
            (false, false)
        );
    }
}
