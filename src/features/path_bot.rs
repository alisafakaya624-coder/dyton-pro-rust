//! DYTON PRO+ v4.0 — Baritone-Style 3D A* Pathfinder & Autonomous Ore Miner (`path_bot`).
//!
//! Zero external crates. Supports:
//! - `/dy goto X Y Z` (3D A* pathfinding with step-up, drop-down, obstacle mining, lava avoidance)
//! - `/dy mine <diamond|iron|gold|emerald|ancient_debris|coal|lapis|redstone>` (auto-vein loop)
//! - `/dy path stop|status`
//! - 3D glowing neon path spline + goal beacon + Smoked-Obsidian live HUD snapshot.

use crate::math::{lerp_angle, wrap_degrees, Vec3d};
use crate::state::DytonState;
use mod_api::{ClientHost, LevelRef, MovementInputEvent, WorldDepth, WorldLine, WorldQuad};
use std::cmp::Ordering;
use std::collections::{BinaryHeap, HashMap};
use std::sync::{Mutex, OnceLock};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CellKind {
    Passable,
    Solid,
    Hazard,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PathMode {
    Idle,
    Goto,
    MineOre,
}

#[derive(Debug, Clone)]
pub struct PathBotSnapshot {
    pub active: bool,
    pub mode: PathMode,
    pub goal: Option<[i32; 3]>,
    pub ore_filter: Option<String>,
    pub remaining_nodes: usize,
    pub mined_ores: u32,
    pub status_text: String,
    pub path_points: Vec<[i32; 3]>,
}

impl Default for PathBotSnapshot {
    fn default() -> Self {
        Self {
            active: false,
            mode: PathMode::Idle,
            goal: None,
            ore_filter: None,
            remaining_nodes: 0,
            mined_ores: 0,
            status_text: "Beklemede".to_string(),
            path_points: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Copy, Default)]
struct PathMoveCmd {
    active: bool,
    forward: f32,
    jump: bool,
    sprint: bool,
}

#[derive(Debug, Default)]
struct PathBotEngine {
    mode: PathMode,
    goal: Option<[i32; 3]>,
    ore_filter: Option<String>,
    path: Vec<[i32; 3]>,
    path_idx: usize,
    stuck_ticks: u32,
    last_block: Option<[i32; 3]>,
    replan_cooldown: u32,
    mined_ores: u32,
    move_cmd: PathMoveCmd,
    snapshot: PathBotSnapshot,
}

impl Default for PathMode {
    fn default() -> Self {
        PathMode::Idle
    }
}

static PATH_BOT: OnceLock<Mutex<PathBotEngine>> = OnceLock::new();

fn lock_bot() -> &'static Mutex<PathBotEngine> {
    PATH_BOT.get_or_init(|| Mutex::new(PathBotEngine::default()))
}

pub fn snapshot() -> PathBotSnapshot {
    lock_bot()
        .lock()
        .map(|g| g.snapshot.clone())
        .unwrap_or_default()
}

pub fn stop_bot(state: &mut DytonState, now_ms: u64) -> String {
    state.set_enabled("path_bot", false, now_ms);
    if let Ok(mut eng) = lock_bot().lock() {
        *eng = PathBotEngine::default();
    }
    "3B A* Yol Bulucu durduruldu.".to_string()
}

pub fn command_goto(args: &[&str], state: &mut DytonState, now_ms: u64) -> String {
    if args.len() < 3 {
        return "Kullanım: /dy goto <X> <Y> <Z>".to_string();
    }
    let (Ok(x), Ok(y), Ok(z)) = (
        args[0].parse::<i32>(),
        args[1].parse::<i32>(),
        args[2].parse::<i32>(),
    ) else {
        return "Geçersiz koordinat. Örnek: /dy goto 120 64 -45".to_string();
    };
    state.set_enabled("path_bot", true, now_ms);
    if let Ok(mut eng) = lock_bot().lock() {
        eng.mode = PathMode::Goto;
        eng.goal = Some([x, y, z]);
        eng.ore_filter = None;
        eng.path.clear();
        eng.path_idx = 0;
        eng.stuck_ticks = 0;
        eng.replan_cooldown = 0;
        eng.snapshot.active = true;
        eng.snapshot.mode = PathMode::Goto;
        eng.snapshot.goal = Some([x, y, z]);
        eng.snapshot.status_text = format!("Rota hesaplanıyor -> [{x}, {y}, {z}]");
    }
    format!("3B A* hedef ayarlandı: [{x}, {y}, {z}]")
}

pub fn command_mine(args: &[&str], state: &mut DytonState, now_ms: u64) -> String {
    let raw = args.first().copied().unwrap_or("diamond").to_ascii_lowercase();
    let ore = match raw.as_str() {
        "diamond" | "elmas" => "diamond_ore",
        "iron" | "demir" => "iron_ore",
        "gold" | "altin" | "altın" => "gold_ore",
        "emerald" | "zumrut" | "zümrüt" => "emerald_ore",
        "coal" | "komur" | "kömür" => "coal_ore",
        "redstone" | "kiziltas" => "redstone_ore",
        "lapis" => "lapis_ore",
        "debris" | "netherite" | "ancient_debris" => "ancient_debris",
        other => other,
    };
    state.set_enabled("path_bot", true, now_ms);
    if let Ok(mut eng) = lock_bot().lock() {
        eng.mode = PathMode::MineOre;
        eng.goal = None;
        eng.ore_filter = Some(ore.to_string());
        eng.path.clear();
        eng.path_idx = 0;
        eng.stuck_ticks = 0;
        eng.replan_cooldown = 0;
        eng.snapshot.active = true;
        eng.snapshot.mode = PathMode::MineOre;
        eng.snapshot.ore_filter = Some(ore.to_string());
        eng.snapshot.status_text = format!("Cevher taranıyor: {ore}");
    }
    format!("Otonom 3B Madenci başlatıldı: hedef '{ore}'")
}

pub fn command_path(args: &[&str], state: &mut DytonState, now_ms: u64) -> String {
    match args.first().copied().unwrap_or("status").to_ascii_lowercase().as_str() {
        "stop" | "off" | "cancel" => stop_bot(state, now_ms),
        _ => {
            let s = snapshot();
            if !s.active {
                "Yol Bulucu KAPALI. Kullanım: /dy goto X Y Z  veya  /dy mine diamond".to_string()
            } else {
                format!(
                    "Yol Bulucu: {} | Kalan düğüm: {} | Kazılan cevher: {}",
                    s.status_text, s.remaining_nodes, s.mined_ores
                )
            }
        }
    }
}

// ============================================================================
// Pure 3D A* Grid Solver (Unit-Testable & O(N log N))
// ============================================================================

#[derive(Clone, Copy, PartialEq, Eq)]
struct HeapNode {
    pos: [i32; 3],
    f_cost: i32,
    g_cost: i32,
}

impl Ord for HeapNode {
    fn cmp(&self, other: &Self) -> Ordering {
        // Min-heap by f_cost, then lower g_cost tie-break
        other
            .f_cost
            .cmp(&self.f_cost)
            .then_with(|| other.g_cost.cmp(&self.g_cost))
    }
}

impl PartialOrd for HeapNode {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

#[inline]
fn heuristic(a: [i32; 3], b: [i32; 3]) -> i32 {
    let dx = (a[0] - b[0]).abs();
    let dy = (a[1] - b[1]).abs();
    let dz = (a[2] - b[2]).abs();
    (dx + dz) * 10 + dy * 14
}

/// Computes a safe 3D path from `start` to `goal` (or closest reachable node within `max_nodes`).
pub fn find_path_3d<F>(
    start: [i32; 3],
    goal: [i32; 3],
    allow_mine: bool,
    avoid_lava: bool,
    max_nodes: usize,
    cell_fn: F,
) -> Vec<[i32; 3]>
where
    F: Fn([i32; 3]) -> CellKind,
{
    if start == goal {
        return vec![goal];
    }
    let mut open = BinaryHeap::new();
    let mut g_scores: HashMap<[i32; 3], i32> = HashMap::with_capacity(max_nodes.min(2048));
    let mut came_from: HashMap<[i32; 3], [i32; 3]> = HashMap::with_capacity(max_nodes.min(2048));

    g_scores.insert(start, 0);
    open.push(HeapNode {
        pos: start,
        f_cost: heuristic(start, goal),
        g_cost: 0,
    });

    let mut best_pos = start;
    let mut best_h = heuristic(start, goal);
    let mut expanded = 0usize;

    const DIRS: [[i32; 2]; 4] = [[1, 0], [-1, 0], [0, 1], [0, -1]];

    while let Some(cur) = open.pop() {
        if cur.pos == goal {
            best_pos = cur.pos;
            break;
        }
        if expanded >= max_nodes {
            break;
        }
        if let Some(&known) = g_scores.get(&cur.pos) {
            if cur.g_cost > known {
                continue;
            }
        }
        expanded += 1;

        let h_cur = heuristic(cur.pos, goal);
        if h_cur < best_h {
            best_h = h_cur;
            best_pos = cur.pos;
        }

        for [dx, dz] in DIRS {
            for dy in [-2, -1, 0, 1] {
                let np = [cur.pos[0] + dx, cur.pos[1] + dy, cur.pos[2] + dz];
                let feet = cell_fn(np);
                let head = cell_fn([np[0], np[1] + 1, np[2]]);
                let below = cell_fn([np[0], np[1] - 1, np[2]]);

                if avoid_lava && (feet == CellKind::Hazard || head == CellKind::Hazard || below == CellKind::Hazard) {
                    continue;
                }
                // Must have solid footing (unless dropping down onto solid)
                if below != CellKind::Solid {
                    continue;
                }
                // Step-up requires clear ceiling above current head
                if dy == 1 && cell_fn([cur.pos[0], cur.pos[1] + 2, cur.pos[2]]) == CellKind::Solid && !allow_mine {
                    continue;
                }

                let mut step_cost = if dy == 0 { 10 } else if dy == 1 { 16 } else { 14 };
                if feet == CellKind::Solid || head == CellKind::Solid {
                    if !allow_mine {
                        continue;
                    }
                    if feet == CellKind::Solid {
                        step_cost += 35;
                    }
                    if head == CellKind::Solid {
                        step_cost += 35;
                    }
                }

                let next_g = cur.g_cost + step_cost;
                if g_scores.get(&np).map(|&old| next_g < old).unwrap_or(true) {
                    g_scores.insert(np, next_g);
                    came_from.insert(np, cur.pos);
                    open.push(HeapNode {
                        pos: np,
                        f_cost: next_g + heuristic(np, goal),
                        g_cost: next_g,
                    });
                }
            }
        }
    }

    let mut path = Vec::new();
    let mut curr = best_pos;
    path.push(curr);
    while let Some(&prev) = came_from.get(&curr) {
        if prev == start {
            break;
        }
        path.push(prev);
        curr = prev;
        if path.len() > 256 {
            break;
        }
    }
    path.reverse();
    path
}

fn classify_world_cell(host: &dyn ClientHost, level: LevelRef, pos: [i32; 3]) -> CellKind {
    let Some(bk) = level.block(host, pos) else {
        return CellKind::Passable;
    };
    let id = bk.id(host);
    if id.is_empty()
        || id == "minecraft:air"
        || id == "minecraft:cave_air"
        || id == "minecraft:void_air"
        || id.contains("grass")
        || id.contains("flower")
        || id.contains("torch")
        || id.contains("snow")
        || id.contains("carpet")
        || id.contains("water")
    {
        CellKind::Passable
    } else if id.contains("lava") || id.contains("fire") || id.contains("cactus") || id.contains("magma") {
        CellKind::Hazard
    } else {
        CellKind::Solid
    }
}

fn scan_nearest_ore(
    host: &dyn ClientHost,
    level: LevelRef,
    center: [i32; 3],
    ore_sub: &str,
    avoid_lava: bool,
) -> Option<[i32; 3]> {
    let mut best: Option<([i32; 3], i32)> = None;
    let r = 18i32;
    let ry = 10i32;
    for dy in -ry..=ry {
        for dx in -r..=r {
            for dz in -r..=r {
                let p = [center[0] + dx, center[1] + dy, center[2] + dz];
                let d2 = dx * dx + dy * dy + dz * dz;
                if best.map(|(_, bd)| d2 >= bd).unwrap_or(false) {
                    continue;
                }
                let Some(bk) = level.block(host, p) else {
                    continue;
                };
                if !bk.id(host).to_ascii_lowercase().contains(ore_sub) {
                    continue;
                }
                if avoid_lava {
                    let near_lava = [
                        [p[0] + 1, p[1], p[2]],
                        [p[0] - 1, p[1], p[2]],
                        [p[0], p[1] + 1, p[2]],
                        [p[0], p[1] - 1, p[2]],
                        [p[0], p[1], p[2] + 1],
                        [p[0], p[1], p[2] - 1],
                    ]
                    .iter()
                    .any(|&n| classify_world_cell(host, level, n) == CellKind::Hazard);
                    if near_lava {
                        continue;
                    }
                }
                best = Some((p, d2));
            }
        }
    }
    best.map(|(p, _)| p)
}

/// Client tick driver for `path_bot`.
pub fn on_client_tick_pre(host: &mut dyn ClientHost, state: &mut DytonState) {
    if !state.is_enabled("path_bot") || state.gui.open {
        if let Ok(mut eng) = lock_bot().lock() {
            eng.move_cmd = PathMoveCmd::default();
            eng.snapshot.active = false;
        }
        return;
    }

    let Some(player) = host.local_player() else {
        return;
    };
    let self_ent = player.entity();
    let Some(level) = player.level(host) else {
        return;
    };
    let Some(pos) = self_ent.position(host) else {
        return;
    };
    let cur_block = [pos[0].floor() as i32, pos[1].floor() as i32, pos[2].floor() as i32];

    let allow_mine = state.get_bool("path_bot", "allow_mine", true);
    let avoid_lava = state.get_bool("path_bot", "avoid_lava", true);
    let max_nodes = state.get_int("path_bot", "max_nodes", 2400).clamp(400, 6000) as usize;

    let (mode, mut goal, ore_filter, mut path, mut path_idx, mut stuck, last_block, mut replan_cd, mut mined_ores) =
        lock_bot()
            .lock()
            .map(|e| {
                (
                    e.mode,
                    e.goal,
                    e.ore_filter.clone(),
                    e.path.clone(),
                    e.path_idx,
                    e.stuck_ticks,
                    e.last_block,
                    e.replan_cooldown,
                    e.mined_ores,
                )
            })
            .unwrap_or_default();

    if replan_cd > 0 {
        replan_cd -= 1;
    }

    // If MineOre mode has no active goal, scan for nearest vein!
    if mode == PathMode::MineOre && goal.is_none() && replan_cd == 0 {
        if let Some(ref ore) = ore_filter {
            goal = scan_nearest_ore(host, level, cur_block, ore, avoid_lava);
            replan_cd = 20;
        }
    }

    let Some(target_goal) = goal else {
        if let Ok(mut eng) = lock_bot().lock() {
            eng.replan_cooldown = replan_cd;
            eng.move_cmd = PathMoveCmd::default();
            eng.snapshot.active = true;
            eng.snapshot.status_text = if mode == PathMode::MineOre {
                "Yakında cevher bulunamadı (taranıyor...)".to_string()
            } else {
                "Hedef bekleniyor (/dy goto X Y Z)".to_string()
            };
        }
        return;
    };

    // Check arrival!
    let dist_goal_sq = (cur_block[0] - target_goal[0]).pow(2)
        + (cur_block[1] - target_goal[1]).pow(2)
        + (cur_block[2] - target_goal[2]).pow(2);
    if dist_goal_sq <= 3 {
        if mode == PathMode::MineOre {
            // Aim at the ore block and mine it!
            let eye = Vec3d::new(pos[0], pos[1] + 1.62, pos[2]);
            let center = Vec3d::new(
                target_goal[0] as f64 + 0.5,
                target_goal[1] as f64 + 0.5,
                target_goal[2] as f64 + 0.5,
            );
            let (wy, wp) = Vec3d::look_angles_to(eye, center);
            let _ = host.set_local_rotation(wrap_degrees(wy), wp.clamp(-89.0, 89.0));
            if classify_world_cell(host, level, target_goal) == CellKind::Solid {
                let _ = host.click_mapping("key.attack");
            } else {
                mined_ores = mined_ores.saturating_add(1);
                goal = None;
                path.clear();
                path_idx = 0;
            }
        } else {
            let now = host.millis();
            state.push_notification(
                format!("3B A* Hedefe ulaşıldı: [{}, {}, {}]", target_goal[0], target_goal[1], target_goal[2]),
                now,
            );
            let _ = stop_bot(state, now);
            return;
        }
    }

    // Replan if path empty or stuck
    if last_block == Some(cur_block) {
        stuck = stuck.saturating_add(1);
    } else {
        stuck = 0;
    }

    if (path.is_empty() || path_idx >= path.len() || stuck > 32) && replan_cd == 0 && goal.is_some() {
        path = find_path_3d(cur_block, target_goal, allow_mine, avoid_lava, max_nodes, |p| {
            classify_world_cell(host, level, p)
        });
        path_idx = 0;
        stuck = 0;
        replan_cd = 16;
    }

    let mut move_cmd = PathMoveCmd::default();
    if let Some(&wp) = path.get(path_idx) {
        let dx = (wp[0] as f64 + 0.5) - pos[0];
        let dz = (wp[2] as f64 + 0.5) - pos[2];
        let horiz_dist = (dx * dx + dz * dz).sqrt();
        if horiz_dist < 0.45 && (wp[1] - cur_block[1]).abs() <= 1 {
            path_idx += 1;
        } else {
            let eye = Vec3d::new(pos[0], pos[1] + 1.62, pos[2]);
            let aim = Vec3d::new(wp[0] as f64 + 0.5, wp[1] as f64 + 0.6, wp[2] as f64 + 0.5);
            let (wy, wp_pitch) = Vec3d::look_angles_to(eye, aim);
            let [cy, cp] = host
                .camera()
                .map(|c| [c.yaw, c.pitch])
                .or_else(|| self_ent.rotation(host))
                .unwrap_or([wy, wp_pitch]);
            let ny = wrap_degrees(lerp_angle(cy, wy, 0.45));
            let np = (cp + (wp_pitch - cp) * 0.45).clamp(-85.0, 85.0);
            let _ = host.set_local_rotation(ny, np);

            // Mine blocking cells on path if allow_mine
            let blocked_feet = classify_world_cell(host, level, wp) == CellKind::Solid;
            let blocked_head = classify_world_cell(host, level, [wp[0], wp[1] + 1, wp[2]]) == CellKind::Solid;
            if allow_mine && (blocked_feet || blocked_head) {
                let _ = host.click_mapping("key.attack");
                move_cmd = PathMoveCmd {
                    active: true,
                    forward: 0.25,
                    jump: false,
                    sprint: false,
                };
            } else {
                move_cmd = PathMoveCmd {
                    active: true,
                    forward: 1.0,
                    jump: wp[1] > cur_block[1],
                    sprint: wp[1] <= cur_block[1] && horiz_dist > 1.2,
                };
            }
        }
    }

    if let Ok(mut eng) = lock_bot().lock() {
        eng.goal = goal;
        eng.path = path.clone();
        eng.path_idx = path_idx;
        eng.stuck_ticks = stuck;
        eng.last_block = Some(cur_block);
        eng.replan_cooldown = replan_cd;
        eng.mined_ores = mined_ores;
        eng.move_cmd = move_cmd;
        let rem = path.len().saturating_sub(path_idx);
        eng.snapshot = PathBotSnapshot {
            active: true,
            mode,
            goal,
            ore_filter,
            remaining_nodes: rem,
            mined_ores,
            status_text: format!(
                "{} -> [{}, {}, {}] ({rem} adım)",
                if mode == PathMode::MineOre { "MADEN" } else { "ROTA" },
                target_goal[0],
                target_goal[1],
                target_goal[2]
            ),
            path_points: path[path_idx.min(path.len())..].to_vec(),
        };
    }
}

pub fn on_movement_input(event: &mut MovementInputEvent, state: &DytonState) {
    if !state.is_enabled("path_bot") || state.gui.open {
        return;
    }
    let cmd = lock_bot().lock().map(|g| g.move_cmd).unwrap_or_default();
    if !cmd.active {
        return;
    }
    event.forward = cmd.forward;
    event.forward_key = cmd.forward > 0.1;
    if cmd.jump {
        event.jump = true;
    }
    if cmd.sprint {
        event.sprint = true;
    }
}

pub fn render_path_bot_3d(
    state: &DytonState,
    lines: &mut Vec<WorldLine>,
    quads: &mut Vec<WorldQuad>,
    max_lines: usize,
    max_quads: usize,
) {
    if !state.is_enabled("path_bot") || !state.get_bool("path_bot", "draw_path_3d", true) {
        return;
    }
    let snap = snapshot();
    if snap.path_points.len() >= 2 {
        for win in snap.path_points.windows(2) {
            if lines.len() >= max_lines {
                break;
            }
            let a = [win[0][0] as f64 + 0.5, win[0][1] as f64 + 0.15, win[0][2] as f64 + 0.5];
            let b = [win[1][0] as f64 + 0.5, win[1][1] as f64 + 0.15, win[1][2] as f64 + 0.5];
            lines.push(WorldLine::new(a, b, 0xEE00_F5D4, 2.4, WorldDepth::ThroughWalls));
        }
    }
    if let Some(g) = snap.goal {
        let gx = g[0] as f64 + 0.5;
        let gy = g[1] as f64 + 0.05;
        let gz = g[2] as f64 + 0.5;
        if lines.len() < max_lines {
            lines.push(WorldLine::new([gx, gy, gz], [gx, gy + 12.0, gz], 0xEE38_BDF8, 2.0, WorldDepth::ThroughWalls));
        }
        if quads.len() < max_quads {
            quads.push(WorldQuad::new(
                [
                    [g[0] as f64, gy, g[2] as f64],
                    [g[0] as f64 + 1.0, gy, g[2] as f64],
                    [g[0] as f64 + 1.0, gy, g[2] as f64 + 1.0],
                    [g[0] as f64, gy, g[2] as f64 + 1.0],
                ],
                0x5500_F5D4,
                WorldDepth::ThroughWalls,
            ));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_astar_routes_around_lava_and_steps_up_stairs() {
        // Flat floor at y=0, lava moat at x=2,z=0, and 1-block step at x=4
        let path = find_path_3d([0, 1, 0], [5, 2, 0], false, true, 1200, |p| {
            if p[0] == 2 && p[1] == 0 && p[2] == 0 {
                return CellKind::Hazard;
            }
            if p[0] >= 4 && p[1] == 1 {
                return CellKind::Solid;
            }
            if p[1] <= 0 {
                CellKind::Solid
            } else {
                CellKind::Passable
            }
        });
        assert!(!path.is_empty(), "Path must be found around lava and up step");
        assert_eq!(*path.last().unwrap(), [5, 2, 0]);
        assert!(
            !path.iter().any(|&p| p == [2, 1, 0]),
            "Path must never step onto lava cell"
        );
    }

    #[test]
    fn test_astar_mines_through_wall_when_allowed() {
        let path = find_path_3d([0, 1, 0], [3, 1, 0], true, true, 800, |p| {
            if p[1] <= 0 {
                CellKind::Solid
            } else if p[0] == 1 && (p[1] == 1 || p[1] == 2) {
                CellKind::Solid
            } else {
                CellKind::Passable
            }
        });
        assert!(!path.is_empty());
        assert_eq!(*path.last().unwrap(), [3, 1, 0]);
    }
}
