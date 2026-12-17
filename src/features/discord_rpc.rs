//! DYTON PRO+ v4.0 — Zero-Dependency Linux Discord IPC Rich Presence (`discord_rpc`).
//!
//! Connects to `$XDG_RUNTIME_DIR/discord-ipc-{0..9}` (or `/tmp/discord-ipc-{0..9}`) on a
//! background thread ONLY when enabled, broadcasting active module count & Horizon 26.3 status.

use std::io::Write;
use std::os::unix::net::UnixStream;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::time::Duration;

const CLIENT_ID: &str = "1317984210948104212";

static WANT_RUN: AtomicBool = AtomicBool::new(false);
static THREAD_ACTIVE: AtomicBool = AtomicBool::new(false);
static ENABLED_COUNT: AtomicU32 = AtomicU32::new(0);
static TOTAL_COUNT: AtomicU32 = AtomicU32::new(155);

pub fn sync_state(enabled: bool, active_modules: u32, total_modules: u32) {
    ENABLED_COUNT.store(active_modules, Ordering::Relaxed);
    TOTAL_COUNT.store(total_modules, Ordering::Relaxed);
    WANT_RUN.store(enabled, Ordering::Relaxed);
    if !enabled {
        return;
    }
    if !THREAD_ACTIVE.swap(true, Ordering::AcqRel) {
        std::thread::spawn(move || {
            run_rpc_loop();
            THREAD_ACTIVE.store(false, Ordering::Release);
        });
    }
}

fn find_discord_socket() -> Option<UnixStream> {
    let mut dirs = Vec::new();
    if let Ok(rt) = std::env::var("XDG_RUNTIME_DIR") {
        dirs.push(rt.clone());
        dirs.push(format!("{rt}/app/com.discordapp.Discord"));
        dirs.push(format!("{rt}/snap.discord"));
    }
    dirs.push("/tmp".to_string());
    for dir in dirs {
        for i in 0..=4 {
            let path = format!("{dir}/discord-ipc-{i}");
            if let Ok(stream) = UnixStream::connect(&path) {
                let _ = stream.set_write_timeout(Some(Duration::from_secs(2)));
                let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
                return Some(stream);
            }
        }
    }
    None
}

fn send_ipc_frame(stream: &mut UnixStream, opcode: u32, json: &str) -> std::io::Result<()> {
    let bytes = json.as_bytes();
    let mut header = [0u8; 8];
    header[0..4].copy_from_slice(&opcode.to_le_bytes());
    header[4..8].copy_from_slice(&(bytes.len() as u32).to_le_bytes());
    stream.write_all(&header)?;
    stream.write_all(bytes)?;
    stream.flush()
}

fn run_rpc_loop() {
    let pid = std::process::id();
    let mut nonce = 1u64;
    let mut stream_opt: Option<UnixStream> = None;

    while WANT_RUN.load(Ordering::Relaxed) {
        if stream_opt.is_none() {
            if let Some(mut s) = find_discord_socket() {
                let hs = format!(r#"{{"v":1,"client_id":"{CLIENT_ID}"}}"#);
                if send_ipc_frame(&mut s, 0, &hs).is_ok() {
                    stream_opt = Some(s);
                }
            }
        }
        if let Some(ref mut s) = stream_opt {
            let act = ENABLED_COUNT.load(Ordering::Relaxed);
            let tot = TOTAL_COUNT.load(Ordering::Relaxed);
            let payload = format!(
                r#"{{"cmd":"SET_ACTIVITY","args":{{"pid":{pid},"activity":{{"details":"DYTON PRO+ v4.0 APEX","state":"{act}/{tot} modül aktif • Horizon 26.3"}}}},"nonce":"dyton-{nonce}"}}"#
            );
            nonce = nonce.wrapping_add(1);
            if send_ipc_frame(s, 1, &payload).is_err() {
                stream_opt = None;
            }
        }
        for _ in 0..30 {
            if !WANT_RUN.load(Ordering::Relaxed) {
                break;
            }
            std::thread::sleep(Duration::from_millis(500));
        }
    }
}
