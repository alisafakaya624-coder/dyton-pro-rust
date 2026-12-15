//! DYTON PRO+ v4.0 — Real-Time Linux PipeWire/PulseAudio Music-Reactive VFX Engine (`audio_reactive`).
//!
//! Zero external crates. Captures desktop audio monitor via `parec` on a background thread
//! ONLY while `audio_reactive` is enabled, computes real-time RMS bass energy + 12-band
//! Goertzel spectrum, and publishes lock-free `AtomicU32` values for 3D VFX & HUD visualizers.

use std::io::Read;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

const BANDS: usize = 12;

static WANT_RUN: AtomicBool = AtomicBool::new(false);
static THREAD_ACTIVE: AtomicBool = AtomicBool::new(false);
static BASS_ENERGY: AtomicU32 = AtomicU32::new(0);
static BAND_LEVELS: [AtomicU32; BANDS] = [
    AtomicU32::new(0), AtomicU32::new(0), AtomicU32::new(0), AtomicU32::new(0),
    AtomicU32::new(0), AtomicU32::new(0), AtomicU32::new(0), AtomicU32::new(0),
    AtomicU32::new(0), AtomicU32::new(0), AtomicU32::new(0), AtomicU32::new(0),
];

/// Starts or stops the background Linux audio capture thread to match `enabled`.
pub fn sync_enabled(enabled: bool) {
    WANT_RUN.store(enabled, Ordering::Relaxed);
    if !enabled {
        BASS_ENERGY.store(0, Ordering::Relaxed);
        for b in &BAND_LEVELS {
            b.store(0, Ordering::Relaxed);
        }
        return;
    }
    if !THREAD_ACTIVE.swap(true, Ordering::AcqRel) {
        std::thread::spawn(move || {
            run_capture_loop();
            THREAD_ACTIVE.store(false, Ordering::Release);
        });
    }
}

/// Lock-free current bass pulse energy in `[0.0, 1.0]`, scaled by `sensitivity`.
#[inline]
pub fn bass_pulse(sensitivity: f32) -> f32 {
    if !WANT_RUN.load(Ordering::Relaxed) {
        return 0.0;
    }
    let raw = f32::from_bits(BASS_ENERGY.load(Ordering::Relaxed));
    (raw * sensitivity).clamp(0.0, 1.0)
}

/// Lock-free 12-band spectrum snapshot in `[0.0, 1.0]`.
pub fn spectrum_bands(sensitivity: f32) -> [f32; BANDS] {
    let mut out = [0.0_f32; BANDS];
    if !WANT_RUN.load(Ordering::Relaxed) {
        return out;
    }
    for (i, slot) in out.iter_mut().enumerate() {
        let raw = f32::from_bits(BAND_LEVELS[i].load(Ordering::Relaxed));
        *slot = (raw * sensitivity).clamp(0.0, 1.0);
    }
    out
}

fn default_monitor_source() -> Option<String> {
    let out = Command::new("pactl")
        .args(["get-default-sink"])
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let sink = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if sink.is_empty() {
        None
    } else {
        Some(format!("{sink}.monitor"))
    }
}

fn run_capture_loop() {
    let mut cmd = Command::new("parec");
    cmd.args(["--format=s16le", "--channels=1", "--rate=8000", "--latency-msec=30"]);
    if let Some(src) = default_monitor_source() {
        cmd.arg(format!("--device={src}"));
    }
    cmd.stdout(Stdio::piped()).stderr(Stdio::null());

    let Ok(mut child) = cmd.spawn() else {
        return;
    };
    let Some(mut stdout) = child.stdout.take() else {
        let _ = child.kill();
        return;
    };

    // 256 samples @ 8000 Hz = ~32ms window (~31 updates/sec)
    let mut buf = [0u8; 512];
    let mut samples = [0.0_f32; 256];
    let mut smooth_bass = 0.0_f32;
    let mut smooth_bands = [0.0_f32; BANDS];

    while WANT_RUN.load(Ordering::Relaxed) {
        if stdout.read_exact(&mut buf).is_err() {
            break;
        }
        for i in 0..256 {
            let s = i16::from_le_bytes([buf[i * 2], buf[i * 2 + 1]]);
            samples[i] = (s as f32) / 32768.0;
        }
        let (bass, bands) = analyze_pcm_frame(&samples);
        smooth_bass = smooth_bass * 0.55 + bass * 0.45;
        BASS_ENERGY.store(smooth_bass.to_bits(), Ordering::Relaxed);
        for i in 0..BANDS {
            smooth_bands[i] = smooth_bands[i] * 0.50 + bands[i] * 0.50;
            BAND_LEVELS[i].store(smooth_bands[i].to_bits(), Ordering::Relaxed);
        }
    }

    let _ = child.kill();
    let _ = child.wait();
}

/// Pure Goertzel + RMS bass analyzer on a 256-sample 8kHz mono frame.
pub fn analyze_pcm_frame(samples: &[f32; 256]) -> (f32, [f32; BANDS]) {
    // Target frequencies from 60Hz sub-bass up to 3400Hz treble
    const FREQS: [f32; BANDS] = [
        60.0, 95.0, 140.0, 210.0, 320.0, 480.0, 700.0, 1000.0, 1450.0, 2000.0, 2700.0, 3400.0,
    ];
    let sr = 8000.0_f32;
    let n = samples.len() as f32;
    let mut bands = [0.0_f32; BANDS];

    for (bi, &freq) in FREQS.iter().enumerate() {
        let omega = 2.0 * std::f32::consts::PI * freq / sr;
        let coeff = 2.0 * omega.cos();
        let mut s_prev = 0.0_f32;
        let mut s_prev2 = 0.0_f32;
        for &x in samples.iter() {
            let s = x + coeff * s_prev - s_prev2;
            s_prev2 = s_prev;
            s_prev = s;
        }
        let power = (s_prev * s_prev + s_prev2 * s_prev2 - coeff * s_prev * s_prev2).max(0.0);
        let mag = (power.sqrt() / (n * 0.35)).clamp(0.0, 1.0);
        bands[bi] = mag;
    }
    let bass = ((bands[0] + bands[1] + bands[2]) / 3.0).clamp(0.0, 1.0);
    (bass, bands)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_goertzel_detects_95hz_bass_tone() {
        let mut samples = [0.0_f32; 256];
        for (i, s) in samples.iter_mut().enumerate() {
            let t = i as f32 / 8000.0;
            *s = (2.0 * std::f32::consts::PI * 95.0 * t).sin() * 0.8;
        }
        let (bass, bands) = analyze_pcm_frame(&samples);
        assert!(bass > 0.25, "95Hz bass sine must trigger bass energy (got {bass})");
        assert!(bands[1] > bands[10], "95Hz band must dominate 2700Hz band");
    }

    #[test]
    fn test_silence_produces_zero_energy() {
        let samples = [0.0_f32; 256];
        let (bass, bands) = analyze_pcm_frame(&samples);
        assert_eq!(bass, 0.0);
        assert!(bands.iter().all(|&b| b == 0.0));
    }
}
