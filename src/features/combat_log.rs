//! DYTON PRO+ v4.0 — Live PvP Duel Telemetry & Match Summary Reporter (`combat_log`).
//!
//! Tracks real-time duel stats (hits dealt/taken, crits, live/peak CPS, damage taken,
//! totems popped, opponent, duration) and saves timestamped reports to
//! `~/.local/share/horizon/dyton_reports/` via `/dy stats save`.

use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};

#[derive(Debug, Clone)]
pub struct CombatLogSnapshot {
    pub active: bool,
    pub opponent: String,
    pub hits_dealt: u32,
    pub crits_dealt: u32,
    pub hits_taken: u32,
    pub damage_taken: f32,
    pub totems_popped: u32,
    pub live_cps: u32,
    pub peak_cps: u32,
    pub duration_sec: u64,
}

impl Default for CombatLogSnapshot {
    fn default() -> Self {
        Self {
            active: false,
            opponent: String::new(),
            hits_dealt: 0,
            crits_dealt: 0,
            hits_taken: 0,
            damage_taken: 0.0,
            totems_popped: 0,
            live_cps: 0,
            peak_cps: 0,
            duration_sec: 0,
        }
    }
}

#[derive(Debug, Default)]
struct CombatSession {
    opponent: String,
    session_start_ms: u64,
    last_event_ms: u64,
    hits_dealt: u32,
    crits_dealt: u32,
    hits_taken: u32,
    damage_taken: f32,
    totems_popped: u32,
    peak_cps: u32,
    click_window_ms: VecDeque<u64>,
    last_totem_seen: Option<u32>,
}

static SESSION: OnceLock<Mutex<CombatSession>> = OnceLock::new();

fn lock_session() -> &'static Mutex<CombatSession> {
    SESSION.get_or_init(|| Mutex::new(CombatSession::default()))
}

pub fn record_hit_dealt(now_ms: u64, opponent: &str, is_crit: bool, auto_reset_sec: u64) {
    if let Ok(mut s) = lock_session().lock() {
        maybe_rollover(&mut s, now_ms, auto_reset_sec);
        if s.session_start_ms == 0 {
            s.session_start_ms = now_ms;
        }
        s.last_event_ms = now_ms;
        if !opponent.is_empty() {
            s.opponent = opponent.to_string();
        }
        s.hits_dealt = s.hits_dealt.saturating_add(1);
        if is_crit {
            s.crits_dealt = s.crits_dealt.saturating_add(1);
        }
        s.click_window_ms.push_back(now_ms);
        prune_cps(&mut s, now_ms);
    }
}

pub fn record_damage_taken(now_ms: u64, delta_hp: f32, auto_reset_sec: u64) {
    if delta_hp <= 0.05 || !delta_hp.is_finite() {
        return;
    }
    if let Ok(mut s) = lock_session().lock() {
        maybe_rollover(&mut s, now_ms, auto_reset_sec);
        if s.session_start_ms == 0 {
            s.session_start_ms = now_ms;
        }
        s.last_event_ms = now_ms;
        s.hits_taken = s.hits_taken.saturating_add(1);
        s.damage_taken += delta_hp;
    }
}

pub fn observe_totem_count(now_ms: u64, count: u32) {
    if let Ok(mut s) = lock_session().lock() {
        if let Some(prev) = s.last_totem_seen {
            if count < prev && s.last_event_ms > 0 && now_ms.saturating_sub(s.last_event_ms) < 5000 {
                s.totems_popped = s.totems_popped.saturating_add(prev - count);
            }
        }
        s.last_totem_seen = Some(count);
    }
}

pub fn reset() {
    if let Ok(mut s) = lock_session().lock() {
        let last_totem = s.last_totem_seen;
        *s = CombatSession {
            last_totem_seen: last_totem,
            ..Default::default()
        };
    }
}

pub fn snapshot(now_ms: u64, auto_reset_sec: u64) -> CombatLogSnapshot {
    let Ok(mut s) = lock_session().lock() else {
        return CombatLogSnapshot::default();
    };
    prune_cps(&mut s, now_ms);
    let active = s.last_event_ms > 0
        && now_ms.saturating_sub(s.last_event_ms) <= auto_reset_sec.saturating_mul(1000);
    let duration_sec = if active && s.session_start_ms > 0 {
        now_ms.saturating_sub(s.session_start_ms) / 1000
    } else {
        0
    };
    CombatLogSnapshot {
        active,
        opponent: s.opponent.clone(),
        hits_dealt: s.hits_dealt,
        crits_dealt: s.crits_dealt,
        hits_taken: s.hits_taken,
        damage_taken: s.damage_taken,
        totems_popped: s.totems_popped,
        live_cps: s.click_window_ms.len() as u32,
        peak_cps: s.peak_cps,
        duration_sec,
    }
}

pub fn handle_command(args: &[&str], now_ms: u64, auto_reset_sec: u64) -> String {
    match args.first().copied().unwrap_or("show").to_ascii_lowercase().as_str() {
        "reset" | "clear" => {
            reset();
            "PvP Maç Özeti sıfırlandı.".to_string()
        }
        "save" | "export" => {
            let snap = snapshot(now_ms, auto_reset_sec);
            match save_report_to_disk(&snap, now_ms) {
                Ok(p) => format!("Maç raporu kaydedildi: {}", p.display()),
                Err(e) => format!("Rapor kaydedilemedi: {e}"),
            }
        }
        _ => {
            let snap = snapshot(now_ms, auto_reset_sec);
            let crit_pct = if snap.hits_dealt > 0 {
                (snap.crits_dealt * 100) / snap.hits_dealt
            } else {
                0
            };
            format!(
                "PvP Özet [{}] | Vuruş: {} (Kritik %{}), Alınan: {} ({:.1} HP), CPS: {}/{}, Totem: {}, Süre: {}s",
                if snap.opponent.is_empty() { "Oturum" } else { &snap.opponent },
                snap.hits_dealt,
                crit_pct,
                snap.hits_taken,
                snap.damage_taken,
                snap.live_cps,
                snap.peak_cps,
                snap.totems_popped,
                snap.duration_sec
            )
        }
    }
}

fn save_report_to_disk(snap: &CombatLogSnapshot, now_ms: u64) -> std::io::Result<PathBuf> {
    let dir = std::env::var("HOME")
        .or_else(|_| std::env::var("USERPROFILE"))
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from("."))
        .join(".local/share/horizon/dyton_reports");
    std::fs::create_dir_all(&dir)?;
    let path = dir.join(format!("duel_{now_ms}.txt"));
    let crit_pct = if snap.hits_dealt > 0 {
        (snap.crits_dealt * 100) / snap.hits_dealt
    } else {
        0
    };
    let body = format!(
        "DYTON PRO+ v4.0 — PvP Maç Özeti\n\
         Rakip: {}\n\
         Süre: {}s\n\
         Verilen Vuruş: {} (Kritik: {} / %{} )\n\
         Alınan Vuruş: {} (Toplam Hasar: {:.1} HP)\n\
         CPS (Anlık / Zirve): {} / {}\n\
         Patlayan Totem: {}\n",
        if snap.opponent.is_empty() { "Bilinmiyor" } else { &snap.opponent },
        snap.duration_sec,
        snap.hits_dealt,
        snap.crits_dealt,
        crit_pct,
        snap.hits_taken,
        snap.damage_taken,
        snap.live_cps,
        snap.peak_cps,
        snap.totems_popped,
    );
    std::fs::write(&path, body)?;
    Ok(path)
}

fn maybe_rollover(s: &mut CombatSession, now_ms: u64, auto_reset_sec: u64) {
    if s.last_event_ms > 0
        && now_ms.saturating_sub(s.last_event_ms) > auto_reset_sec.saturating_mul(1000)
    {
        let last_totem = s.last_totem_seen;
        *s = CombatSession {
            last_totem_seen: last_totem,
            ..Default::default()
        };
    }
}

fn prune_cps(s: &mut CombatSession, now_ms: u64) {
    while let Some(&front) = s.click_window_ms.front() {
        if now_ms.saturating_sub(front) > 1000 {
            s.click_window_ms.pop_front();
        } else {
            break;
        }
    }
    let cur = s.click_window_ms.len() as u32;
    if cur > s.peak_cps {
        s.peak_cps = cur;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_combat_log_tracks_hits_crits_cps_and_damage() {
        reset();
        record_hit_dealt(1000, "ht2killa", true, 45);
        record_hit_dealt(1100, "ht2killa", false, 45);
        record_damage_taken(1200, 3.5, 45);
        let snap = snapshot(1300, 45);
        assert!(snap.active);
        assert_eq!(snap.opponent, "ht2killa");
        assert_eq!(snap.hits_dealt, 2);
        assert_eq!(snap.crits_dealt, 1);
        assert_eq!(snap.hits_taken, 1);
        assert!((snap.damage_taken - 3.5).abs() < 1e-4);
        assert_eq!(snap.peak_cps, 2);
    }
}
