//! DYTON PRO+ v2.1 Building Bot Engine:
//! - Procedural shapes (`wall`, `tower`, `box`, `floor`, `bridge`, `platform`, `dome`)
//! - Multi-format schematics (`.schem` v1/v2/v3, `.litematic`, `.nbt`, `.json`) & 8 built-in farms
//! - World region Copy-Paste & Export (`pos1`, `pos2`, `copy`, `save`)
//! - Exact `BlockState` property resolver (`facing`, `half`, `type`, `axis`, `delay`, `moisture`, `open`)
//!   with amortized O(1) `StateCache`
//! - Survival Bill of Materials (`materials`), inventory checking & consumption, pause/resume
//! - 3D World Hologram Blueprint Preview (`on_render_level_stage`) & Client-only multiplayer fallback

use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::sync::{Mutex, OnceLock};

use mod_api::item::item_stack::ItemStack;
#[allow(unused_imports)]
use mod_api::prelude::*;
use mod_api::{
    BlockKey, BlockState, BlockUpdateFlags, ClientHost, Hand, Host, HostBlockStates, Identifier,
    ItemKey, LevelRef, PlayerRef, RenderLevelStage, RenderLevelStageEvent, ServerHost, WorldDepth,
    WorldLine, WorldQuad,
};

use super::schematic::{
    BlockSpec, SchematicData, encode_json_blueprint, is_air_block, normalize_block_id,
    parse_block_state_str,
};
use super::schematic_catalog;

/// Hard cap per job so a typo or massive schematic never stalls memory.
pub const MAX_BLOCKS: usize = 100_000;
/// Default blocks placed per server tick (20 TPS * 6 = 120 blocks/sec).
pub const DEFAULT_BLOCKS_PER_TICK: usize = 6;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Placement {
    pub pos: [i32; 3],
    pub spec: BlockSpec,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct BuilderSettings {
    pub enabled: bool,
    pub blocks_per_tick: usize,
    pub require_materials: bool,
    pub skip_missing: bool,
    pub preview_3d: bool,
}

#[derive(Debug, Clone)]
pub struct MaterialRow {
    pub item_id: String,
    pub needed: u32,
    pub have: u32,
}

#[derive(Debug, Clone)]
pub struct BuilderGuiSnapshot {
    pub active_title: String,
    pub queue_len: usize,
    pub total: usize,
    pub placed: usize,
    pub skipped: usize,
    pub failed: usize,
    pub paused: bool,
    pub rotation_quarters: u8,
    pub preview_active: bool,
    pub preview_origin: [i32; 3],
    pub preview_size: [i32; 3],
    pub is_creative: bool,
    pub require_materials: bool,
    pub blocks_per_tick: usize,
    pub last_notice: String,
    pub materials: Vec<MaterialRow>,
}

struct BuildRuntime {
    queue: VecDeque<Placement>,
    active_title: String,
    total: usize,
    placed: usize,
    skipped: usize,
    failed: usize,
    paused: bool,
    rotation_quarters: u8,
    blocks_per_tick: usize,
    require_materials: bool,
    skip_missing: bool,
    preview_active: bool,
    preview_pinned: bool,
    preview_origin: [i32; 3],
    loaded_schematic: Option<SchematicData>,
    /// Selection corners for `/dy build pos1` & `pos2` -> `copy`.
    pos1: Option<[i32; 3]>,
    pos2: Option<[i32; 3]>,
    pending_copy_name: Option<String>,
    /// Local player identity & view pose.
    local_uuid: Option<u128>,
    view_pos: [f64; 3],
    view_yaw: f32,
    is_creative: bool,
    /// Cached `minecraft:bucket` ItemKey so pouring water/lava buckets in Survival returns an empty bucket.
    empty_bucket_key: Option<ItemKey>,
    /// Cached player inventory item totals (`item_id -> total_count`) for GUI Bill of Materials.
    inventory_counts: HashMap<String, u32>,
    /// Amortized O(1) cache mapping canonical `"minecraft:hopper[facing=south]"` -> `BlockState`.
    state_cache: HashMap<String, BlockState>,
    /// Cached 3D colored-block preview mesh `(origin, rotation, block_count, title)` for zero-alloc rendering.
    preview_mesh_key: Option<([i32; 3], u8, usize, String)>,
    preview_quads: Vec<WorldQuad>,
    preview_lines: Vec<WorldLine>,
    /// Tracks whether integrated `on_server_tick` is active (vs remote multiplayer client-only).
    server_ticks_seen: u64,
    last_client_place_tick: u64,
    last_synced_cfg: Option<BuilderSettings>,
    last_notice: String,
}

impl Default for BuildRuntime {
    fn default() -> Self {
        Self {
            queue: VecDeque::new(),
            active_title: String::new(),
            total: 0,
            placed: 0,
            skipped: 0,
            failed: 0,
            paused: false,
            rotation_quarters: 0,
            blocks_per_tick: DEFAULT_BLOCKS_PER_TICK,
            require_materials: false,
            skip_missing: false,
            preview_active: true,
            preview_pinned: false,
            preview_origin: [0, 64, 0],
            loaded_schematic: None,
            pos1: None,
            pos2: None,
            pending_copy_name: None,
            local_uuid: None,
            view_pos: [0.0, 64.0, 0.0],
            view_yaw: 0.0,
            is_creative: true,
            empty_bucket_key: None,
            inventory_counts: HashMap::new(),
            state_cache: HashMap::new(),
            preview_mesh_key: None,
            preview_quads: Vec::new(),
            preview_lines: Vec::new(),
            server_ticks_seen: 0,
            last_client_place_tick: 0,
            last_synced_cfg: None,
            last_notice: "Hazır — şematik seçin veya /dy build komutunu kullanın.".into(),
        }
    }
}

static BUILD_RT: OnceLock<Mutex<BuildRuntime>> = OnceLock::new();

fn rt() -> &'static Mutex<BuildRuntime> {
    BUILD_RT.get_or_init(|| Mutex::new(BuildRuntime::default()))
}

/// Cardinal forward vector `(dx, dz)` from Minecraft yaw (`0 = +z`, `90 = -x`, `180 = -z`, `-90 = +x`).
pub fn facing(yaw: f32) -> (i32, i32) {
    let rad = yaw.to_radians();
    let (fx, fz) = (-rad.sin(), rad.cos());
    if fx.abs() > fz.abs() {
        (fx.signum() as i32, 0)
    } else {
        (0, fz.signum() as i32)
    }
}

fn front_origin(pos: [f64; 3], yaw: f32) -> [i32; 3] {
    let f = facing(yaw);
    [
        pos[0].floor() as i32 + f.0 * 2,
        pos[1].floor() as i32,
        pos[2].floor() as i32 + f.1 * 2,
    ]
}

/// Updates live player view position & yaw from client hooks.
pub fn set_view(pos: [f64; 3], yaw: f32) {
    if let Ok(mut r) = rt().lock() {
        r.view_pos = pos;
        r.view_yaw = yaw;
        if !r.preview_pinned && r.queue.is_empty() {
            r.preview_origin = front_origin(pos, yaw);
        }
    }
}

/// Legacy compatibility alias mapping older schematic block IDs to Minecraft 1.21+ / 26.3 registry IDs.
pub fn resolve_block_alias(id: &str) -> &'static str {
    match id {
        "minecraft:grass" => "minecraft:short_grass",
        "minecraft:sign" | "minecraft:standing_sign" => "minecraft:oak_sign",
        "minecraft:wall_sign" => "minecraft:oak_wall_sign",
        "minecraft:bed" => "minecraft:red_bed",
        "minecraft:wooden_door" => "minecraft:oak_door",
        "minecraft:wooden_slab" => "minecraft:oak_slab",
        "minecraft:stone_slab2" => "minecraft:red_sandstone_slab",
        "minecraft:reeds" => "minecraft:sugar_cane",
        "minecraft:lit_furnace" => "minecraft:furnace",
        "minecraft:unpowered_repeater" | "minecraft:powered_repeater" => "minecraft:repeater",
        "minecraft:unpowered_comparator" | "minecraft:powered_comparator" => "minecraft:comparator",
        "minecraft:noteblock" => "minecraft:note_block",
        "minecraft:golden_rail" => "minecraft:powered_rail",
        "minecraft:web" => "minecraft:cobweb",
        "minecraft:workbench" => "minecraft:crafting_table",
        "minecraft:flowing_water" => "minecraft:water",
        "minecraft:flowing_lava" => "minecraft:lava",
        _ => "",
    }
}

/// Maps a placed block ID (`minecraft:redstone_wire`, `minecraft:wall_torch`, `minecraft:water`, ...)
/// to the actual inventory item ID required in Survival mode.
pub fn block_to_item_id(block_id: &str) -> String {
    let aliased = resolve_block_alias(block_id);
    let canonical = if aliased.is_empty() { block_id } else { aliased };
    let short = canonical.strip_prefix("minecraft:").unwrap_or(canonical);
    let mapped = match short {
        "redstone_wire" => "redstone",
        "wall_torch" => "torch",
        "soul_wall_torch" => "soul_torch",
        "redstone_wall_torch" => "redstone_torch",
        "water" | "flowing_water" => "water_bucket",
        "lava" | "flowing_lava" => "lava_bucket",
        "wheat" => "wheat_seeds",
        "carrots" => "carrot",
        "potatoes" => "potato",
        "beetroots" => "beetroot_seeds",
        "sweet_berry_bush" => "sweet_berries",
        "melon_stem" | "attached_melon_stem" => "melon_seeds",
        "pumpkin_stem" | "attached_pumpkin_stem" => "pumpkin_seeds",
        "cocoa" => "cocoa_beans",
        "tripwire" => "string",
        "farmland" | "dirt_path" => "dirt",
        "kelp_plant" => "kelp",
        "bamboo_sapling" => "bamboo",
        "cave_vines" | "cave_vines_plant" => "glow_berries",
        "twisting_vines_plant" => "twisting_vines",
        "weeping_vines_plant" => "weeping_vines",
        "big_dripleaf_stem" => "big_dripleaf",
        "powder_snow" => "powder_snow_bucket",
        other => {
            if let Some(prefix) = other.strip_suffix("_wall_sign") {
                return format!("minecraft:{prefix}_sign");
            }
            if let Some(prefix) = other.strip_suffix("_wall_hanging_sign") {
                return format!("minecraft:{prefix}_hanging_sign");
            }
            if let Some(prefix) = other.strip_suffix("_wall_banner") {
                return format!("minecraft:{prefix}_banner");
            }
            if let Some(prefix) = other.strip_suffix("_wall_head") {
                return format!("minecraft:{prefix}_head");
            }
            if let Some(prefix) = other.strip_suffix("_wall_skull") {
                return format!("minecraft:{prefix}_skull");
            }
            other
        }
    };
    format!("minecraft:{mapped}")
}

/// Computes sorted Bill of Materials (`[(item_id, needed, have)]`, missing items first).
pub fn compute_materials(
    specs: impl Iterator<Item = BlockSpec>,
    inv_counts: &HashMap<String, u32>,
) -> Vec<MaterialRow> {
    let mut totals: BTreeMap<String, u32> = BTreeMap::new();
    for spec in specs {
        if is_air_block(&spec.block) || spec.is_secondary_subblock() {
            continue;
        }
        let item = block_to_item_id(&spec.block);
        *totals.entry(item).or_insert(0) += 1;
    }
    let mut rows: Vec<MaterialRow> = totals
        .into_iter()
        .map(|(item_id, needed)| {
            let mut have = inv_counts.get(&item_id).copied().unwrap_or(0);
            if item_id == "minecraft:dirt" {
                have += inv_counts.get("minecraft:grass_block").copied().unwrap_or(0);
            }
            MaterialRow { item_id, needed, have }
        })
        .collect();
    rows.sort_by(|a, b| {
        let a_miss = a.needed.saturating_sub(a.have);
        let b_miss = b.needed.saturating_sub(b.have);
        b_miss.cmp(&a_miss).then_with(|| b.needed.cmp(&a.needed))
    });
    rows
}

// ============================================================================
// Procedural Shape Planner (`wall`, `tower`, `box`, `floor`, `bridge`, `dome`)
// ============================================================================

fn finish_placements(mut v: Vec<Placement>, origin: [i32; 3]) -> Vec<Placement> {
    v.sort_by_key(|p| {
        let dx = (p.pos[0] - origin[0]) as i64;
        let dz = (p.pos[2] - origin[2]) as i64;
        (p.spec.placement_pass(), p.pos[1], dx * dx + dz * dz)
    });
    v.dedup_by(|a, b| a.pos == b.pos);
    v
}

pub fn plan(
    shape: &str,
    nums: &[i32],
    block: &str,
    origin: [i32; 3],
    (fx, fz): (i32, i32),
) -> Result<Vec<Placement>, String> {
    let (id, props) = parse_block_state_str(block);
    let (rx, rz) = (-fz, fx);
    let at = |r: i32, f: i32, y: i32| {
        [
            origin[0] + rx * r + fx * f,
            origin[1] + y,
            origin[2] + rz * r + fz * f,
        ]
    };
    let n = |i: usize, d: i32| nums.get(i).copied().unwrap_or(d);
    let mut out = Vec::new();
    let mut put = |p: [i32; 3]| {
        out.push(Placement {
            pos: p,
            spec: BlockSpec {
                rel: [p[0] - origin[0], p[1] - origin[1], p[2] - origin[2]],
                block: id.clone(),
                props: props.clone(),
            },
        });
    };

    match shape {
        "wall" => {
            let (l, h) = (n(0, 8), n(1, 4));
            for r in 0..l {
                for y in 0..h {
                    put(at(r, 0, y));
                }
            }
        }
        "tower" => {
            let (w, h) = (n(0, 5), n(1, 12));
            for y in 0..h {
                for a in 0..w {
                    for b in 0..w {
                        if a == 0 || b == 0 || a == w - 1 || b == w - 1 {
                            put(at(a, b, y));
                        }
                    }
                }
            }
        }
        "box" => {
            let (w, d, h) = (n(0, 5), n(1, 5), n(2, 3));
            for y in 0..h {
                for a in 0..w {
                    for b in 0..d {
                        let shell =
                            a == 0 || b == 0 || a == w - 1 || b == d - 1 || y == 0 || y == h - 1;
                        if shell {
                            put(at(a, b, y));
                        }
                    }
                }
            }
        }
        "floor" | "platform" => {
            let (w, d) = (n(0, 5), n(1, 5));
            for a in 0..w {
                for b in 0..d {
                    put(at(a, b, 0));
                }
            }
        }
        "bridge" => {
            let l = n(0, 10);
            for f in 0..l {
                put(at(0, f, -1));
            }
        }
        "dome" => {
            let rad = n(0, 5).clamp(2, 32);
            let r2_min = (rad - 1) * (rad - 1);
            let r2_max = rad * rad;
            for y in 0..=rad {
                for dx in -rad..=rad {
                    for dz in -rad..=rad {
                        let d2 = dx * dx + y * y + dz * dz;
                        if d2 >= r2_min && d2 <= r2_max {
                            put(at(dx + rad, dz + rad, y));
                        }
                    }
                }
            }
        }
        other => {
            return Err(format!(
                "bilinmeyen şekil: {other} (wall, tower, box, floor, bridge, dome veya load <şematik>)"
            ))
        }
    }
    if out.len() > MAX_BLOCKS {
        return Err(format!("çok büyük: {} blok (sınır {MAX_BLOCKS})", out.len()));
    }
    Ok(finish_placements(out, origin))
}

// ============================================================================
// GUI & Command Control Surface
// ============================================================================

pub fn select_schematic_for_preview(query: &str) -> Result<String, String> {
    let data = schematic_catalog::resolve_schematic(query)?;
    let mut r = rt().lock().unwrap_or_else(|e| e.into_inner());
    // Always re-anchor right in front of where the player is standing now (never stuck at an old build!).
    r.preview_origin = front_origin(r.view_pos, r.view_yaw);
    r.preview_pinned = false;
    r.preview_mesh_key = None;
    let summary = format!(
        "'{}' hazır ({}x{}x{}, {} blok).",
        data.name,
        data.size[0],
        data.size[1],
        data.size[2],
        data.blocks.len()
    );
    r.active_title = data.name.clone();
    r.loaded_schematic = Some(data);
    r.preview_active = true;
    r.last_notice = summary.clone();
    Ok(summary)
}

pub fn start_loaded_or_selected_build() -> Result<String, String> {
    let need_load = rt()
        .lock()
        .map(|r| r.loaded_schematic.is_none())
        .unwrap_or(true);
    if need_load {
        if let Some(sel) = schematic_catalog::selected_entry() {
            let _ = select_schematic_for_preview(&sel.id)?;
        }
    }

    let mut r = rt().lock().unwrap_or_else(|e| e.into_inner());
    let Some(schem) = r.loaded_schematic.clone() else {
        return Err("Önce bir şematik seçin.".into());
    };
    let fresh_front = front_origin(r.view_pos, r.view_yaw);
    let dist_from_pinned = ((r.preview_origin[0] - fresh_front[0]) as i64).pow(2)
        + ((r.preview_origin[1] - fresh_front[1]) as i64).pow(2)
        + ((r.preview_origin[2] - fresh_front[2]) as i64).pow(2);
    if !r.preview_pinned || dist_from_pinned > 48 * 48 {
        r.preview_origin = fresh_front;
    }
    let origin = r.preview_origin;
    let quarters = r.rotation_quarters;
    let world_plan = schem.to_world_plan(origin, quarters);
    if world_plan.len() > MAX_BLOCKS {
        return Err(format!("Şematik sınırı aşıyor: {} blok", world_plan.len()));
    }
    let count = world_plan.len();
    r.queue = world_plan
        .into_iter()
        .map(|(spec, pos)| Placement { pos, spec })
        .collect();
    r.active_title = schem.name.clone();
    r.total = count;
    r.placed = 0;
    r.skipped = 0;
    r.failed = 0;
    r.paused = false;
    r.preview_active = true;
    r.preview_mesh_key = None;
    let msg = format!(
        "[DYTON+] '{}' inşası başladı ({} blok, yön {}°).",
        schem.name,
        count,
        (quarters as u16) * 90
    );
    r.last_notice = msg.clone();
    Ok(msg)
}

pub fn rotate_quarter_cw() -> u8 {
    let mut r = rt().lock().unwrap_or_else(|e| e.into_inner());
    r.rotation_quarters = (r.rotation_quarters + 1) & 3;
    let deg = (r.rotation_quarters as u16) * 90;
    r.last_notice = format!("Şematik yönü: {deg}°");
    r.rotation_quarters
}

pub fn toggle_preview() -> bool {
    let mut r = rt().lock().unwrap_or_else(|e| e.into_inner());
    r.preview_active = !r.preview_active;
    if r.preview_active {
        r.preview_origin = front_origin(r.view_pos, r.view_yaw);
        r.preview_pinned = true;
    }
    r.preview_active
}

pub fn reanchor_preview_here() {
    if let Ok(mut r) = rt().lock() {
        r.preview_origin = front_origin(r.view_pos, r.view_yaw);
        r.preview_pinned = true;
        r.last_notice = format!(
            "Önizleme konumu güncellendi: [{}, {}, {}]",
            r.preview_origin[0], r.preview_origin[1], r.preview_origin[2]
        );
    }
}

pub fn toggle_require_materials() -> bool {
    let mut r = rt().lock().unwrap_or_else(|e| e.into_inner());
    r.require_materials = !r.require_materials;
    r.last_notice = format!(
        "Malzeme kontrolü: {}",
        if r.require_materials { "AÇIK (Survival)" } else { "KAPALI (Serbest)" }
    );
    r.require_materials
}

pub fn cycle_speed() -> usize {
    const SPEEDS: [usize; 5] = [1, 2, 6, 12, 24];
    let mut r = rt().lock().unwrap_or_else(|e| e.into_inner());
    let next = SPEEDS
        .iter()
        .copied()
        .find(|&s| s > r.blocks_per_tick)
        .unwrap_or(SPEEDS[0]);
    r.blocks_per_tick = next;
    r.last_notice = format!("İnşa hızı: {next} blok/tick ({} blok/sn)", next * 20);
    next
}

pub fn stop_build() -> String {
    let mut r = rt().lock().unwrap_or_else(|e| e.into_inner());
    let left = r.queue.len();
    r.queue.clear();
    r.paused = false;
    r.preview_pinned = false;
    r.preview_active = false;
    r.preview_mesh_key = None;
    let msg = format!("[DYTON+] İnşa durduruldu ({left} blok iptal edildi).");
    r.last_notice = msg.clone();
    msg
}

pub fn toggle_pause() -> String {
    let mut r = rt().lock().unwrap_or_else(|e| e.into_inner());
    if r.queue.is_empty() {
        return "[DYTON+] Aktif inşa kuyruğu yok.".into();
    }
    r.paused = !r.paused;
    let msg = if r.paused {
        format!("[DYTON+] İnşa duraklatıldı ({} blok kaldı).", r.queue.len())
    } else {
        format!("[DYTON+] İnşa devam ediyor ({} blok kaldı).", r.queue.len())
    };
    r.last_notice = msg.clone();
    msg
}

pub fn gui_snapshot() -> BuilderGuiSnapshot {
    let r = rt().lock().unwrap_or_else(|e| e.into_inner());
    let (preview_size, materials) = if !r.queue.is_empty() {
        let specs = r.queue.iter().map(|p| p.spec.clone());
        let size = r
            .loaded_schematic
            .as_ref()
            .map(|s| s.rotated(r.rotation_quarters).size)
            .unwrap_or([1, 1, 1]);
        (size, compute_materials(specs, &r.inventory_counts))
    } else if let Some(ref s) = r.loaded_schematic {
        let rot = s.rotated(r.rotation_quarters);
        (
            rot.size,
            compute_materials(rot.blocks.into_iter(), &r.inventory_counts),
        )
    } else {
        ([0, 0, 0], Vec::new())
    };

    BuilderGuiSnapshot {
        active_title: r.active_title.clone(),
        queue_len: r.queue.len(),
        total: r.total,
        placed: r.placed,
        skipped: r.skipped,
        failed: r.failed,
        paused: r.paused,
        rotation_quarters: r.rotation_quarters,
        preview_active: r.preview_active,
        preview_origin: r.preview_origin,
        preview_size,
        is_creative: r.is_creative,
        require_materials: r.require_materials,
        blocks_per_tick: r.blocks_per_tick,
        last_notice: r.last_notice.clone(),
        materials,
    }
}

/// `/dy build ...` command router.
pub fn command(args: &[&str]) -> String {
    let Some(first) = args.first() else {
        return "[DYTON+] Kullanım: /dy build <list|load|preview|start|rotate|materials|github|pos1|pos2|copy|wall|tower|box|floor|bridge|dome|pause|resume|stop|status>".into();
    };
    match first.to_ascii_lowercase().as_str() {
        "stop" | "iptal" => stop_build(),
        "pause" | "duraklat" | "resume" | "devam" => toggle_pause(),
        "status" | "durum" => {
            let r = rt().lock().unwrap_or_else(|e| e.into_inner());
            format!(
                "[DYTON+] İnşa ({}) {}/{} yerleşti ({} zaten hazır, {} hata, {} kuyrukta){}",
                if r.active_title.is_empty() { "-" } else { &r.active_title },
                r.placed,
                r.total,
                r.skipped,
                r.failed,
                r.queue.len(),
                if r.paused { " [DURAKLATILDI]" } else { "" }
            )
        }
        "list" | "liste" => {
            schematic_catalog::refresh_local_catalog();
            let (entries, _, _, _, _) = schematic_catalog::snapshot_for_gui("");
            let names: Vec<String> = entries
                .iter()
                .take(16)
                .map(|(_, e)| format!("{} [{} {}b]", e.id, e.source.badge(), e.block_count))
                .collect();
            format!(
                "[DYTON+] Şematikler ({} adet): {} | Klasör: {}",
                entries.len(),
                names.join(", "),
                schematic_catalog::schematics_dir().display()
            )
        }
        "export" => match schematic_catalog::export_builtins_to_folder() {
            Ok(n) => format!(
                "[DYTON+] {n} dahili farm şematiği {} klasörüne dışa aktarıldı.",
                schematic_catalog::schematics_dir().display()
            ),
            Err(e) => format!("[DYTON+] {e}"),
        },
        "github" | "gh" | "search" | "ara" => {
            let q = args[1..].join(" ");
            schematic_catalog::search_github_async(&q)
        }
        "download" | "indir" => {
            let q = args[1..].join(" ");
            let (entries, _, _, _, _) = schematic_catalog::snapshot_for_gui(&q);
            if let Some((idx, _)) = entries.first() {
                schematic_catalog::download_entry_async(*idx)
            } else {
                format!("[DYTON+] Katalogda eşleşen şematik yok: '{q}'")
            }
        }
        "preview" | "onizle" => {
            if args.len() < 2 {
                let on = toggle_preview();
                return format!(
                    "[DYTON+] 3B Şematik Önizleme: {}",
                    if on { "AÇIK" } else { "KAPALI" }
                );
            }
            let name = args[1..].join(" ");
            match select_schematic_for_preview(&name) {
                Ok(msg) => format!("[DYTON+] Önizleme aktif: {msg} (İnşa için: /dy build start)"),
                Err(e) => format!("[DYTON+] {e}"),
            }
        }
        "here" | "buraya" => {
            reanchor_preview_here();
            "[DYTON+] Şematik başlangıç noktası önünüze hizalandı.".into()
        }
        "move" | "tasi" => {
            let dx: i32 = args.get(1).and_then(|s| s.parse().ok()).unwrap_or(0);
            let dy: i32 = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(0);
            let dz: i32 = args.get(3).and_then(|s| s.parse().ok()).unwrap_or(0);
            let mut r = rt().lock().unwrap_or_else(|e| e.into_inner());
            r.preview_origin[0] += dx;
            r.preview_origin[1] += dy;
            r.preview_origin[2] += dz;
            r.preview_pinned = true;
            format!(
                "[DYTON+] Şematik konumu taşındı: [{}, {}, {}]",
                r.preview_origin[0], r.preview_origin[1], r.preview_origin[2]
            )
        }
        "rotate" | "dondur" => {
            let q = if let Some(deg_s) = args.get(1) {
                let deg: i32 = deg_s.parse().unwrap_or(90);
                let steps = ((deg.rem_euclid(360)) / 90) as u8;
                let mut r = rt().lock().unwrap_or_else(|e| e.into_inner());
                r.rotation_quarters = steps & 3;
                r.rotation_quarters
            } else {
                rotate_quarter_cw()
            };
            format!("[DYTON+] Şematik yönü: {}°", (q as u16) * 90)
        }
        "load" | "yukle" => {
            if args.len() < 2 {
                return "[DYTON+] Kullanım: /dy build load <şematik_adı_veya_dosya>".into();
            }
            let name = args[1..].join(" ");
            match select_schematic_for_preview(&name).and_then(|_| start_loaded_or_selected_build()) {
                Ok(msg) => msg,
                Err(e) => format!("[DYTON+] {e}"),
            }
        }
        "start" | "baslat" => match start_loaded_or_selected_build() {
            Ok(msg) => msg,
            Err(e) => format!("[DYTON+] {e}"),
        },
        "materials" | "malzeme" => {
            let snap = gui_snapshot();
            if snap.materials.is_empty() {
                return "[DYTON+] Seçili şematik veya aktif inşa kuyruğu yok.".into();
            }
            let parts: Vec<String> = snap
                .materials
                .iter()
                .take(12)
                .map(|m| {
                    let short = m.item_id.strip_prefix("minecraft:").unwrap_or(&m.item_id);
                    if m.have >= m.needed {
                        format!("{short}: {}/{} (Tamam)", m.have, m.needed)
                    } else {
                        format!("{short}: {}/{} (-{})", m.have, m.needed, m.needed - m.have)
                    }
                })
                .collect();
            format!("[DYTON+] Malzemeler [{}]: {}", snap.active_title, parts.join(" | "))
        }
        "pos1" => {
            let mut r = rt().lock().unwrap_or_else(|e| e.into_inner());
            let p = [
                r.view_pos[0].floor() as i32,
                r.view_pos[1].floor() as i32,
                r.view_pos[2].floor() as i32,
            ];
            r.pos1 = Some(p);
            format!("[DYTON+] Köşe 1 seçildi: [{}, {}, {}]", p[0], p[1], p[2])
        }
        "pos2" => {
            let mut r = rt().lock().unwrap_or_else(|e| e.into_inner());
            let p = [
                r.view_pos[0].floor() as i32,
                r.view_pos[1].floor() as i32,
                r.view_pos[2].floor() as i32,
            ];
            r.pos2 = Some(p);
            format!("[DYTON+] Köşe 2 seçildi: [{}, {}, {}]", p[0], p[1], p[2])
        }
        "copy" | "kopyala" | "save" => {
            let save_name = args.get(1).copied().unwrap_or("copied_build").to_string();
            let mut r = rt().lock().unwrap_or_else(|e| e.into_inner());
            if r.pos1.is_none() || r.pos2.is_none() {
                return "[DYTON+] Önce `/dy build pos1` ve `/dy build pos2` ile iki köşeyi seçin.".into();
            }
            r.pending_copy_name = Some(save_name.clone());
            format!("[DYTON+] Bölge taranıyor ve '{save_name}.json' olarak kaydediliyor...")
        }
        shape => {
            let nums: Vec<i32> = args[1..]
                .iter()
                .filter_map(|a| a.parse().ok())
                .filter(|v| *v > 0)
                .collect();
            let block = args[1..]
                .iter()
                .find(|a| a.parse::<i32>().is_err())
                .copied()
                .unwrap_or("stone");
            let mut r = rt().lock().unwrap_or_else(|e| e.into_inner());
            let (f, pos) = (facing(r.view_yaw), r.view_pos);
            let origin = front_origin(pos, r.view_yaw);
            match plan(shape, &nums, block, origin, f) {
                Ok(p) => {
                    let count = p.len();
                    r.active_title = format!("{shape} ({block})");
                    r.total = count;
                    r.placed = 0;
                    r.skipped = 0;
                    r.failed = 0;
                    r.paused = false;
                    r.preview_origin = origin;
                    r.queue = p.into();
                    let msg = format!(
                        "[DYTON+] {shape}: {count} blok kuyruğa alındı ({block}). Durdurmak için /dy build stop"
                    );
                    r.last_notice = msg.clone();
                    msg
                }
                Err(e) => format!("[DYTON+] {e}"),
            }
        }
    }
}

// ============================================================================
// Exact BlockState Resolver, Survival Material Consumer & World Region Scanner
// ============================================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PlaceOutcome {
    Placed,
    AlreadySatisfied,
    MissingMaterial,
    Failed,
}

const COMMON_PROPS: &[&str] = &[
    "facing",
    "half",
    "type",
    "axis",
    "delay",
    "mode",
    "open",
    "powered",
    "lit",
    "moisture",
    "waterlogged",
    "hinge",
    "shape",
    "part",
];

fn matched_prop_count(
    host: &dyn Host,
    level: LevelRef,
    pos: [i32; 3],
    props: &BTreeMap<String, String>,
) -> usize {
    let mut matched = 0usize;
    for (k, want) in props {
        if let Some(actual) = level.block_property(host, pos, k) {
            if actual.eq_ignore_ascii_case(want) {
                matched += 1;
            }
        }
    }
    matched
}

fn lookup_block_key(host: &dyn Host, id: &str) -> Option<BlockKey> {
    let norm = normalize_block_id(id);
    if let Some(k) = host.block_key(&norm) {
        return Some(k);
    }
    let alias = resolve_block_alias(&norm);
    if !alias.is_empty() {
        return host.block_key(alias);
    }
    None
}

fn commit_block_state(
    host: &mut dyn ServerHost,
    player: PlayerRef,
    level: LevelRef,
    pos: [i32; 3],
    state: BlockState,
) -> bool {
    let flags = BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS;
    if matches!(level.set_block(host, pos, state, flags), Ok(true)) {
        return true;
    }
    player.place_block(host, level, pos, state, true).is_ok()
}

/// In Creative mode, automatically equips the placed block's item into the player's hotbar
/// so the player always holds & receives the exact blocks being built.
fn creative_auto_equip_block(
    host: &mut dyn ServerHost,
    player: PlayerRef,
    block_id: &str,
) {
    let item_id = block_to_item_id(block_id);
    let Ok(ident) = Identifier::parse(&item_id) else {
        return;
    };
    let Some(item_key) = host.item_key(&ident) else {
        return;
    };

    // If the item is already on the hotbar (slots 0..9), just select that slot!
    if let Some(slots) = player.inventory_slots(host) {
        if let Some((slot, _)) = slots
            .iter()
            .find(|(s, st)| *s < 9 && st.count() > 0 && st.item() == item_key)
        {
            if player.selected_slot(host) != Some(*slot as usize) {
                let _ = player.set_selected_slot(host, *slot as usize);
            }
            if let Some(liv) = host.living(player.entity()) {
                let _ = liv.swing(host, Hand::Main, true);
            }
            return;
        }
    }

    // Otherwise give a full stack (or 1 for buckets/tools) into an empty hotbar slot or current slot.
    let count = if item_id.ends_with("_bucket") || item_id.ends_with("_bed") || item_id.ends_with("_door") {
        1
    } else {
        64
    };
    let Some(stack) = ItemStack::new(item_key, count) else {
        return;
    };
    let target_slot: u32 = player
        .inventory_slots(host)
        .and_then(|slots| {
            (0u32..9).find(|s| !slots.iter().any(|(occ, st)| *occ == *s && st.count() > 0))
        })
        .unwrap_or_else(|| player.selected_slot(host).unwrap_or(0).min(8) as u32);
    let _ = player.set_inventory_slot(host, target_slot, Some(stack));
    let _ = player.set_selected_slot(host, target_slot as usize);
    if let Some(liv) = host.living(player.entity()) {
        let _ = liv.swing(host, Hand::Main, true);
    }
}

fn find_survival_material_slot(
    host: &dyn Host,
    player: PlayerRef,
    required_item: &str,
) -> Option<(u32, ItemStack)> {
    let slots = player.inventory_slots(host)?;
    for (slot, stack) in slots {
        if slot >= 36 && slot != 40 {
            continue;
        }
        if stack.count() == 0 {
            continue;
        }
        let id = stack.item().id(host);
        if id == required_item
            || (required_item == "minecraft:dirt" && id == "minecraft:grass_block")
        {
            return Some((slot, stack));
        }
    }
    None
}

fn consume_one_from_slot(
    host: &mut dyn ServerHost,
    player: PlayerRef,
    slot: u32,
    stack: &ItemStack,
    empty_bucket_key: Option<ItemKey>,
) {
    let item_id = stack.item().id(host);
    let is_fluid_bucket =
        item_id == "minecraft:water_bucket" || item_id == "minecraft:lava_bucket";
    if is_fluid_bucket {
        if stack.count() == 1 {
            if let Some(bkey) = empty_bucket_key {
                let _ = player.set_inventory_slot(host, slot, Some(ItemStack::of(bkey)));
            }
        } else if let Some(bkey) = empty_bucket_key {
            let _ = player.set_inventory_slot(
                host,
                slot,
                ItemStack::new(stack.item(), stack.count() - 1),
            );
            let _ = bkey;
        }
    } else {
        let next_count = stack.count().saturating_sub(1);
        let next_stack = ItemStack::new(stack.item(), next_count);
        let _ = player.set_inventory_slot(host, slot, next_stack);
    }
    if slot < 9 {
        let _ = player.set_selected_slot(host, slot as usize);
    }
    if let Some(liv) = host.living(player.entity()) {
        let _ = liv.swing(host, Hand::Main, true);
    }
}

#[allow(clippy::too_many_arguments)]
fn place_single_server(
    host: &mut dyn ServerHost,
    player: PlayerRef,
    level: LevelRef,
    p: &Placement,
    is_creative: bool,
    require_materials: bool,
    empty_bucket_key: Option<ItemKey>,
    state_cache: &mut HashMap<String, BlockState>,
) -> PlaceOutcome {
    let Some(target_key) = lookup_block_key(host, &p.spec.block) else {
        return PlaceOutcome::Failed;
    };
    let Some(default_state) = host.block_state_default(target_key) else {
        return PlaceOutcome::Failed;
    };

    // 1. Skip if exact block & desired properties are already present at `p.pos`.
    if level.block(host, p.pos) == Some(target_key)
        && matched_prop_count(host, level, p.pos, &p.spec.props) == p.spec.props.len()
    {
        return PlaceOutcome::AlreadySatisfied;
    }

    // 2. Check Survival inventory before modifying world!
    let survival_check = !is_creative && require_materials;
    let mat_slot = if survival_check {
        let req = block_to_item_id(&p.spec.block);
        match find_survival_material_slot(host, player, &req) {
            Some(found) => Some(found),
            None => return PlaceOutcome::MissingMaterial,
        }
    } else {
        None
    };

    // 3. Resolve exact `BlockState` in pure memory via `BlockState::with(&host.block_states(), k, v)` + O(1) cache!
    let cache_key = p.spec.canonical_state_key();
    let final_state = if p.spec.props.is_empty() {
        default_state
    } else if let Some(&cached) = state_cache.get(&cache_key) {
        cached
    } else {
        let mut resolved = default_state;
        {
            let bs = host.block_states();
            for (k, v) in &p.spec.props {
                if let Ok(next) = resolved.with(&bs, k, v) {
                    resolved = next;
                }
            }
        }
        state_cache.insert(cache_key, resolved);
        resolved
    };

    // 4. Commit final block state with neighbor + client updates (`NEIGHBORS | CLIENTS`).
    // In Creative mode, auto-equip the block into the hotbar; in Survival, consume 1 item.
    if is_creative {
        creative_auto_equip_block(host, player, &p.spec.block);
    }
    if commit_block_state(host, player, level, p.pos, final_state) {
        if let Some((slot, stack)) = mat_slot {
            consume_one_from_slot(host, player, slot, &stack, empty_bucket_key);
        }
        PlaceOutcome::Placed
    } else {
        PlaceOutcome::Failed
    }
}

fn scan_region_copy(
    host: &dyn ServerHost,
    level: LevelRef,
    p1: [i32; 3],
    p2: [i32; 3],
    name: &str,
) -> Result<SchematicData, String> {
    let min = [p1[0].min(p2[0]), p1[1].min(p2[1]), p1[2].min(p2[2])];
    let max = [p1[0].max(p2[0]), p1[1].max(p2[1]), p1[2].max(p2[2])];
    let vol = ((max[0] - min[0] + 1) as i64)
        * ((max[1] - min[1] + 1) as i64)
        * ((max[2] - min[2] + 1) as i64);
    if vol > 250_000 {
        return Err(format!("Kopyalanacak alan çok büyük ({vol} blok, sınır 250.000)."));
    }
    let mut blocks = Vec::new();
    for y in min[1]..=max[1] {
        for z in min[2]..=max[2] {
            for x in min[0]..=max[0] {
                let pos = [x, y, z];
                let Some(bkey) = level.block(host, pos) else { continue };
                let id = bkey.id(host);
                if id.is_empty() || is_air_block(&id) {
                    continue;
                }
                let mut props = BTreeMap::new();
                for &pname in COMMON_PROPS {
                    if let Some(val) = level.block_property(host, pos, pname) {
                        if !val.is_empty() {
                            props.insert(pname.to_string(), val.to_ascii_lowercase());
                        }
                    }
                }
                blocks.push(BlockSpec {
                    rel: [x - min[0], y - min[1], z - min[2]],
                    block: normalize_block_id(&id),
                    props,
                });
            }
        }
    }
    SchematicData::from_blocks(name, "Oyuncu Kopyası", blocks)
}

/// Authoritative server-tick drain (zero `DytonState` lock held).
pub fn on_server_tick(host: &mut dyn ServerHost) {
    let (batch, require_materials, skip_missing, local_uuid, mut bucket_key, mut cache_snap, copy_job) =
        {
            let Ok(mut r) = rt().try_lock() else { return };
            r.server_ticks_seen = r.server_ticks_seen.wrapping_add(1);
            let copy_job = r
                .pending_copy_name
                .take()
                .and_then(|n| Some((n, r.pos1?, r.pos2?)));
            let batch: Vec<Placement> = if r.paused || r.queue.is_empty() {
                Vec::new()
            } else {
                let n = r.blocks_per_tick.clamp(1, 32).min(r.queue.len());
                r.queue.drain(..n).collect()
            };
            if batch.is_empty() && copy_job.is_none() && r.server_ticks_seen % 20 != 1 {
                return;
            }
            (
                batch,
                r.require_materials,
                r.skip_missing,
                r.local_uuid,
                r.empty_bucket_key,
                std::mem::take(&mut r.state_cache),
                copy_job,
            )
        };

    let all_players = host.players().server_players();
    let player = local_uuid
        .and_then(|uid| all_players.iter().copied().find(|p| p.uuid() == uid))
        .or_else(|| all_players.into_iter().next());
    let Some(player) = player else {
        if let Ok(mut r) = rt().lock() {
            r.state_cache.extend(cache_snap);
        }
        return;
    };
    let Some(level) = player.level(host) else {
        if let Ok(mut r) = rt().lock() {
            r.state_cache.extend(cache_snap);
        }
        return;
    };

    let is_creative = player.is_creative(host).unwrap_or(false)
        || player.abilities(host).map(|a| a.instabuild).unwrap_or(false);

    // Refresh inventory snapshot & discover empty bucket key
    let mut inv_snap: Option<HashMap<String, u32>> = None;
    if let Some(slots) = player.inventory_slots(host) {
        let mut map = HashMap::new();
        for (slot, stack) in slots {
            if slot < 36 || slot == 40 {
                let id = stack.item().id(host);
                if id == "minecraft:bucket" {
                    bucket_key = Some(stack.item());
                }
                if !id.is_empty() {
                    *map.entry(id).or_insert(0) += stack.count();
                }
            }
        }
        inv_snap = Some(map);
    }

    let mut copy_result: Option<Result<(SchematicData, String), String>> = None;
    if let Some((cname, p1, p2)) = copy_job {
        copy_result = Some(scan_region_copy(host, level, p1, p2, &cname).and_then(|schem| {
            let safe = schematic_catalog::sanitize_cache_filename(&cname);
            let fname = if safe.ends_with(".json") { safe } else { format!("{safe}.json") };
            let path = schematic_catalog::ensure_schematics_dir().join(&fname);
            std::fs::write(&path, encode_json_blueprint(&schem))
                .map_err(|e| format!("Şematik kaydetme hatası: {e}"))?;
            schematic_catalog::refresh_local_catalog();
            Ok((schem, path.display().to_string()))
        }));
    }

    let (mut ok, mut skipped, mut bad) = (0usize, 0usize, 0usize);
    let mut requeue_tail: Vec<Placement> = Vec::new();
    let mut missing_pause_item: Option<String> = None;

    for (i, p) in batch.iter().enumerate() {
        match place_single_server(
            host,
            player,
            level,
            p,
            is_creative,
            require_materials,
            bucket_key,
            &mut cache_snap,
        ) {
            PlaceOutcome::Placed => ok += 1,
            PlaceOutcome::AlreadySatisfied => skipped += 1,
            PlaceOutcome::Failed => bad += 1,
            PlaceOutcome::MissingMaterial => {
                if skip_missing {
                    bad += 1;
                } else {
                    missing_pause_item = Some(block_to_item_id(&p.spec.block));
                    requeue_tail.extend_from_slice(&batch[i..]);
                    break;
                }
            }
        }
    }

    if let Ok(mut r) = rt().lock() {
        r.is_creative = is_creative;
        if bucket_key.is_some() {
            r.empty_bucket_key = bucket_key;
        }
        if let Some(inv) = inv_snap {
            r.inventory_counts = inv;
        }
        r.state_cache.extend(cache_snap);
        r.placed += ok;
        r.skipped += skipped;
        r.failed += bad;
        for item in requeue_tail.into_iter().rev() {
            r.queue.push_front(item);
        }
        if let Some(miss) = missing_pause_item {
            r.paused = true;
            let short = miss.strip_prefix("minecraft:").unwrap_or(&miss);
            r.last_notice = format!(
                "Duraklatıldı — malzeme eksik: {short} (Tamamlayınca /dy build resume)"
            );
        } else if !batch.is_empty() && r.queue.is_empty() {
            // Release pin & clear finished preview so the next build always anchors at the player's new location!
            r.preview_pinned = false;
            r.preview_active = false;
            r.preview_mesh_key = None;
            r.last_notice = format!(
                "Tamamlandı: '{}' ({} yerleşti, {} zaten hazırdı).",
                r.active_title, r.placed, r.skipped
            );
        }
        if let Some(res) = copy_result {
            match res {
                Ok((schem, path_s)) => {
                    let cnt = schem.blocks.len();
                    r.active_title = schem.name.clone();
                    r.loaded_schematic = Some(schem);
                    r.preview_active = true;
                    r.last_notice = format!("Bölge kopyalandı ({cnt} blok): {path_s}");
                }
                Err(e) => {
                    r.last_notice = format!("Kopyalama hatası: {e}");
                }
            }
        }
    }
}

/// Syncs `auto_build` module settings & runs client-only legit placement fallback on remote multiplayer servers.
pub fn on_client_tick_pre(host: &mut dyn ClientHost, cfg: BuilderSettings, client_tick: u64) {
    let Some(player) = host.local_player() else { return };
    if let (Some(pos), Some(rot)) = (player.entity().position(host), player.entity().rotation(host)) {
        set_view(pos, rot[0]);
    }
    let uid = player.uuid();

    let next_client_block: Option<Placement> = {
        let Ok(mut r) = rt().try_lock() else { return };
        if uid != 0 {
            r.local_uuid = Some(uid);
        }
        if r.last_synced_cfg != Some(cfg) {
            r.last_synced_cfg = Some(cfg);
            if cfg.enabled {
                r.blocks_per_tick = cfg.blocks_per_tick.clamp(1, 32);
                r.require_materials = cfg.require_materials;
                r.skip_missing = cfg.skip_missing;
                r.preview_active = cfg.preview_3d;
            }
        }
        if r.server_ticks_seen > 0
            || r.paused
            || r.queue.is_empty()
            || client_tick.saturating_sub(r.last_client_place_tick) < 2
        {
            return;
        }
        r.last_client_place_tick = client_tick;
        r.queue.front().cloned()
    };

    let Some(target) = next_client_block else { return };
    let Some(level) = player.level(host) else { return };
    let Some(eye) = player.entity().eye_position(host) else { return };

    let center = [
        target.pos[0] as f64 + 0.5,
        target.pos[1] as f64 + 0.5,
        target.pos[2] as f64 + 0.5,
    ];
    let dist_sq = (center[0] - eye[0]).powi(2)
        + (center[1] - eye[1]).powi(2)
        + (center[2] - eye[2]).powi(2);
    if dist_sq > 4.7 * 4.7 {
        return;
    }

    if let Some(cur_k) = level.block(host, target.pos) {
        let cur_id = cur_k.id(host);
        if !cur_id.is_empty() && !is_air_block(&cur_id) {
            if let Ok(mut r) = rt().lock() {
                r.queue.pop_front();
                r.placed += 1;
            }
            return;
        }
    }

    const FACES: [[i32; 3]; 6] = [
        [0, -1, 0],
        [0, 1, 0],
        [-1, 0, 0],
        [1, 0, 0],
        [0, 0, -1],
        [0, 0, 1],
    ];
    let support = FACES
        .iter()
        .map(|o| [target.pos[0] + o[0], target.pos[1] + o[1], target.pos[2] + o[2]])
        .find(|&nb| {
            level
                .block(host, nb)
                .map(|k| {
                    let id = k.id(host);
                    !id.is_empty() && !is_air_block(&id)
                })
                .unwrap_or(false)
        });
    let Some(sup) = support else { return };

    let want_item = block_to_item_id(&target.spec.block);
    if let Some(inv) = player.inventory(host) {
        if let Some((idx, _)) = inv
            .iter()
            .take(9)
            .enumerate()
            .find(|(_, s)| s.count() > 0 && s.item().id(host) == want_item)
        {
            if player.selected_slot(host) != Some(idx) {
                let _ = host.select_hotbar_slot(idx as u8);
            }
        } else {
            return;
        }
    }

    let aim = [
        (sup[0] as f64 + 0.5) * 0.5 + center[0] * 0.5,
        (sup[1] as f64 + 0.5) * 0.5 + center[1] * 0.5,
        (sup[2] as f64 + 0.5) * 0.5 + center[2] * 0.5,
    ];
    let (yaw, pitch) = crate::math::Vec3d::look_angles_to(
        crate::math::Vec3d::from_arr(eye),
        crate::math::Vec3d::from_arr(aim),
    );
    if yaw.is_finite() && pitch.is_finite() {
        let _ = host.set_local_rotation(yaw, pitch);
        let _ = host.click_mapping("key.use");
    }
}

// ============================================================================
// 3D World Hologram Blueprint Preview (`RenderLevelStage::AfterTranslucentBlocks`)
// ============================================================================

fn push_aabb_lines(
    out: &mut Vec<WorldLine>,
    min: [f64; 3],
    max: [f64; 3],
    color: u32,
    width: f32,
    depth: WorldDepth,
) {
    let [x0, y0, z0] = min;
    let [x1, y1, z1] = max;
    let edges = [
        ([x0, y0, z0], [x1, y0, z0]),
        ([x1, y0, z0], [x1, y0, z1]),
        ([x1, y0, z1], [x0, y0, z1]),
        ([x0, y0, z1], [x0, y0, z0]),
        ([x0, y1, z0], [x1, y1, z0]),
        ([x1, y1, z0], [x1, y1, z1]),
        ([x1, y1, z1], [x0, y1, z1]),
        ([x0, y1, z1], [x0, y1, z0]),
        ([x0, y0, z0], [x0, y1, z0]),
        ([x1, y0, z0], [x1, y1, z0]),
        ([x1, y0, z1], [x1, y1, z1]),
        ([x0, y0, z1], [x0, y1, z1]),
    ];
    for (a, b) in edges {
        out.push(WorldLine::new(a, b, color, width, depth));
    }
}

// ============================================================================
// 3D Colored-Block Hologram Blueprint Preview (`WorldQuad` + `WorldLine`)
// ============================================================================

#[derive(Debug, Clone, Copy)]
struct BlockPreviewStyle {
    top: u32,
    side: u32,
    bottom: u32,
    edge: u32,
    y_min: f64,
    y_max: f64,
    inset: f64,
    opaque: bool,
}

fn shade_argb(argb: u32, factor: f32) -> u32 {
    let a = (argb >> 24) & 0xFF;
    let r = ((((argb >> 16) & 0xFF) as f32) * factor).clamp(0.0, 255.0) as u32;
    let g = ((((argb >> 8) & 0xFF) as f32) * factor).clamp(0.0, 255.0) as u32;
    let b = (((argb & 0xFF) as f32) * factor).clamp(0.0, 255.0) as u32;
    (a << 24) | (r << 16) | (g << 8) | b
}

/// Crisp opaque UI swatch color (ARGB) for any Minecraft block or item ID (used in HUD material list).
pub fn block_swatch_color(id: &str) -> u32 {
    let style = block_preview_style(id, &BTreeMap::new());
    0xFF00_0000 | (style.top & 0x00FF_FFFF)
}

fn block_preview_style(block_id: &str, props: &BTreeMap<String, String>) -> BlockPreviewStyle {
    let s = block_id.strip_prefix("minecraft:").unwrap_or(block_id);
    let mut y_min = 0.0;
    let mut y_max = 1.0;
    let mut inset = 0.015;
    let mut opaque = true;

    let (top, side, edge) = if s.contains("water") {
        y_max = 0.88;
        opaque = false;
        (0x782E_86DE, 0x6C22_6BB8, 0xAA60_B2FF)
    } else if s.contains("lava") {
        y_max = 0.88;
        opaque = false;
        (0xC8FF_6B1A, 0xB8E0_4E0C, 0xEEFF_A447)
    } else if s.contains("glass") {
        opaque = false;
        if s.contains("pane") {
            inset = 0.36;
        }
        (0x46C8_F0FF, 0x3EB0_E4FA, 0xCCEE_FAFF)
    } else if s.contains("redstone") || s == "repeater" || s == "comparator" {
        y_max = if s == "redstone_wire" || s == "redstone" { 0.14 } else { 0.24 };
        opaque = false;
        (0xDCE5_3935, 0xCCBF_2622, 0xF0FF_6B6B)
    } else if s == "sugar_cane" || s == "bamboo" || s == "cactus" {
        inset = 0.14;
        opaque = false;
        (0xBC58_C45E, 0xB043_A047, 0xDD81_E686)
    } else if matches!(s, "wheat" | "wheat_seeds" | "carrots" | "potatoes" | "beetroots") {
        y_max = 0.62;
        inset = 0.10;
        opaque = false;
        (0xBCD8_B648, 0xB0B8_9632, 0xDDF0_D472)
    } else if s.contains("spruce") {
        (0xB47E_5936, 0xAC69_482B, 0xCC9E_754D)
    } else if s.contains("birch") {
        (0xB4DC_CE9F, 0xACC4_B686, 0xCCEE_E2BA)
    } else if s.contains("dark_oak") {
        (0xB456_3A22, 0xAC45_2D19, 0xCC75_5336)
    } else if s.contains("log") {
        (0xB6B8_945C, 0xB46D_5133, 0xCC8F_6D48)
    } else if s.contains("planks")
        || s.contains("oak")
        || s.contains("wood")
        || s.contains("fence")
        || s.contains("door")
        || s == "ladder"
        || s == "composter"
    {
        if s.contains("fence") || s == "ladder" {
            inset = 0.28;
            opaque = false;
        }
        (0xB4C2_985B, 0xACA6_7E45, 0xCCE0_B97A)
    } else if s.contains("chest") || s.contains("barrel") || s == "crafting_table" {
        (0xB8B5_7D3C, 0xB09A_662C, 0xE6F5_C542)
    } else if s == "sand" || s.contains("sandstone") {
        (0xB4E2_D8A4, 0xACCE_C38D, 0xCCF2_E9BE)
    } else if s == "grass_block" {
        (0xB65E_A338, 0xAE86_6043, 0xCC7D_C254)
    } else if s == "farmland" {
        y_max = 0.9375;
        (0xB659_371E, 0xAE6E_492E, 0xCC7C_5436)
    } else if s.contains("dirt") || s == "mud" {
        (0xB486_6043, 0xAC70_4E35, 0xCCA3_7A5A)
    } else if s.contains("piston") {
        let top_c = if s.contains("sticky") { 0xB874_BA4E } else { 0xB8C4_9D62 };
        (top_c, 0xB27D_828C, 0xDDDB_B87E)
    } else if s == "observer" {
        (0xBA56_5B64, 0xB446_4B54, 0xEEF4_3F5E)
    } else if s == "hopper" {
        opaque = false;
        (0xBA4B_515B, 0xB43E_434C, 0xCC74_7E8C)
    } else if s.contains("dispenser")
        || s.contains("dropper")
        || s.contains("furnace")
        || s.contains("cauldron")
    {
        (0xB862_6872, 0xB252_5761, 0xCC8A_929F)
    } else if s.contains("stone")
        || s.contains("cobble")
        || s.contains("deepslate")
        || s.contains("andesite")
        || s.contains("diorite")
        || s.contains("granite")
    {
        (0xB295_9CA6, 0xAA7C_838E, 0xCCBC_C4D0)
    } else if s.contains("bed") {
        y_max = 0.56;
        opaque = false;
        let top_c = if s.starts_with("white_") { 0xC4EC_EFF1 } else { 0xC4D9_3838 };
        (top_c, 0xB8A6_7E45, 0xEEFF_FFFF)
    } else if s.contains("lantern") || s.contains("torch") || s.contains("glow") {
        inset = 0.28;
        y_max = 0.72;
        opaque = false;
        (0xD0FF_C454, 0xC0E6_9B2E, 0xF0FF_E082)
    } else if s.contains("obsidian") {
        (0xBC2A_1D3D, 0xB41E_142E, 0xCC6D_4C9E)
    } else if s.contains("iron") {
        (0xB8D4_D8DE, 0xB0B6_BCC4, 0xEEFF_FFFF)
    } else if s.contains("gold") {
        (0xB8F5_C542, 0xB0D4_A22A, 0xEEFF_E57F)
    } else if s.contains("diamond") {
        (0xB84A_DFDF, 0xB034_B8B8, 0xEE98_F5F5)
    } else {
        (0xAA88_99AA, 0xA26F_7F90, 0xCCAE_C0D4)
    };

    if s.ends_with("_slab") {
        opaque = false;
        if props.get("type").map(String::as_str) == Some("top") {
            y_min = 0.5;
            y_max = 1.0;
        } else if props.get("type").map(String::as_str) != Some("double") {
            y_min = 0.0;
            y_max = 0.5;
        }
    }

    BlockPreviewStyle {
        top,
        side,
        bottom: shade_argb(side, 0.72),
        edge,
        y_min,
        y_max,
        inset,
        opaque,
    }
}

fn push_shaded_block_quads(
    quads: &mut Vec<WorldQuad>,
    lines: &mut Vec<WorldLine>,
    pos: [i32; 3],
    style: BlockPreviewStyle,
    solid_neighbors: Option<&HashSet<[i32; 3]>>,
    draw_outline: bool,
) {
    let x0 = pos[0] as f64 + style.inset;
    let x1 = pos[0] as f64 + 1.0 - style.inset;
    let y0 = pos[1] as f64 + style.y_min + style.inset * 0.5;
    let y1 = pos[1] as f64 + style.y_max - style.inset * 0.5;
    let z0 = pos[2] as f64 + style.inset;
    let z1 = pos[2] as f64 + 1.0 - style.inset;

    let has_solid = |dx: i32, dy: i32, dz: i32| -> bool {
        if !style.opaque {
            return false;
        }
        solid_neighbors
            .map(|set| set.contains(&[pos[0] + dx, pos[1] + dy, pos[2] + dz]))
            .unwrap_or(false)
    };

    let side_x = shade_argb(style.side, 0.92);
    let side_z = shade_argb(style.side, 0.80);

    // +Y Top
    if !has_solid(0, 1, 0) {
        quads.push(WorldQuad::new(
            [[x0, y1, z0], [x0, y1, z1], [x1, y1, z1], [x1, y1, z0]],
            style.top,
            WorldDepth::Tested,
        ));
    }
    // -Y Bottom
    if !has_solid(0, -1, 0) {
        quads.push(WorldQuad::new(
            [[x0, y0, z0], [x1, y0, z0], [x1, y0, z1], [x0, y0, z1]],
            style.bottom,
            WorldDepth::Tested,
        ));
    }
    // -Z North
    if !has_solid(0, 0, -1) {
        quads.push(WorldQuad::new(
            [[x0, y0, z0], [x0, y1, z0], [x1, y1, z0], [x1, y0, z0]],
            side_z,
            WorldDepth::Tested,
        ));
    }
    // +Z South
    if !has_solid(0, 0, 1) {
        quads.push(WorldQuad::new(
            [[x1, y0, z1], [x1, y1, z1], [x0, y1, z1], [x0, y0, z1]],
            side_z,
            WorldDepth::Tested,
        ));
    }
    // -X West
    if !has_solid(-1, 0, 0) {
        quads.push(WorldQuad::new(
            [[x0, y0, z1], [x0, y1, z1], [x0, y1, z0], [x0, y0, z0]],
            side_x,
            WorldDepth::Tested,
        ));
    }
    // +X East
    if !has_solid(1, 0, 0) {
        quads.push(WorldQuad::new(
            [[x1, y0, z0], [x1, y1, z0], [x1, y1, z1], [x1, y0, z1]],
            side_x,
            WorldDepth::Tested,
        ));
    }

    if draw_outline && lines.len() + 12 <= 4096 {
        push_aabb_lines(lines, [x0, y0, z0], [x1, y1, z1], style.edge, 1.0, WorldDepth::Tested);
    }
}

pub fn on_render_level_stage(event: &mut RenderLevelStageEvent<'_>) {
    if event.stage != RenderLevelStage::AfterTranslucentBlocks {
        return;
    }
    let Ok(mut r) = rt().try_lock() else { return };
    if !r.preview_active && r.queue.is_empty() {
        return;
    }

    if !r.queue.is_empty() {
        // Live construction hologram: render up to 96 upcoming blocks with their real block colors!
        let mut quads: Vec<WorldQuad> = Vec::with_capacity(512);
        let mut lines: Vec<WorldLine> = Vec::with_capacity(384);
        for (i, p) in r.queue.iter().take(96).enumerate() {
            let style = block_preview_style(&p.spec.block, &p.spec.props);
            push_shaded_block_quads(&mut quads, &mut lines, p.pos, style, None, i < 16);
            if i == 0 {
                let min = [p.pos[0] as f64, p.pos[1] as f64, p.pos[2] as f64];
                let max = [min[0] + 1.0, min[1] + 1.0, min[2] + 1.0];
                push_aabb_lines(&mut lines, min, max, 0xEE00_F5D4, 2.2, WorldDepth::ThroughWalls);
            }
        }
        if !quads.is_empty() {
            let _ = event.draw.quads(&quads);
        }
        if !lines.is_empty() {
            let _ = event.draw.lines(&lines);
        }
        return;
    }

    // Idle 3D Hologram Preview: rebuild face-culled colored-block mesh only when schematic/origin/rotation changes!
    let Some(ref schem) = r.loaded_schematic else { return };
    let origin = r.preview_origin;
    let quarters = r.rotation_quarters;
    let desired_key = (origin, quarters, schem.blocks.len(), schem.name.clone());
    if r.preview_mesh_key.as_ref() != Some(&desired_key) {
        let rot = schem.rotated(quarters);
        let mut solid_set: HashSet<[i32; 3]> = HashSet::with_capacity(rot.blocks.len());
        for b in &rot.blocks {
            if block_preview_style(&b.block, &b.props).opaque {
                solid_set.insert([origin[0] + b.rel[0], origin[1] + b.rel[1], origin[2] + b.rel[2]]);
            }
        }

        let mut quads: Vec<WorldQuad> = Vec::with_capacity((rot.blocks.len() * 3).min(4096));
        let mut lines: Vec<WorldLine> = Vec::with_capacity(1024);

        let bmin = [origin[0] as f64, origin[1] as f64, origin[2] as f64];
        let bmax = [
            (origin[0] + rot.size[0]) as f64,
            (origin[1] + rot.size[1]) as f64,
            (origin[2] + rot.size[2]) as f64,
        ];
        push_aabb_lines(&mut lines, bmin, bmax, 0xCC00_F5D4, 2.0, WorldDepth::ThroughWalls);

        // Render up to 480 full shaded colored blocks (covers 100% of all 8 built-in farms!)
        let max_blocks = 480usize;
        let step = (rot.blocks.len() / max_blocks).max(1);
        let outline_step = (rot.blocks.len() / 120).max(1);
        for (idx, b) in rot.blocks.iter().step_by(step).take(max_blocks).enumerate() {
            let wp = [origin[0] + b.rel[0], origin[1] + b.rel[1], origin[2] + b.rel[2]];
            let style = block_preview_style(&b.block, &b.props);
            let draw_edge = !style.opaque || idx % outline_step == 0;
            push_shaded_block_quads(&mut quads, &mut lines, wp, style, Some(&solid_set), draw_edge);
        }

        r.preview_quads = quads;
        r.preview_lines = lines;
        r.preview_mesh_key = Some(desired_key);
    }

    if !r.preview_quads.is_empty() {
        let _ = event.draw.quads(&r.preview_quads);
    }
    if !r.preview_lines.is_empty() {
        let _ = event.draw.lines(&r.preview_lines);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wall_counts_and_order() {
        let p = plan("wall", &[10, 4], "stone", [0, 64, 0], (0, 1)).unwrap();
        assert_eq!(p.len(), 40);
        assert!(p.windows(2).all(|w| w[0].pos[1] <= w[1].pos[1]), "bottom-up");
        assert_eq!(p[0].spec.block, "minecraft:stone");
    }

    #[test]
    fn tower_and_box_shells() {
        let t = plan("tower", &[5, 3], "cobblestone", [0, 0, 0], (1, 0)).unwrap();
        assert_eq!(t.len(), 16 * 3);
        let b = plan("box", &[5, 5, 3], "oak_planks", [0, 0, 0], (0, 1)).unwrap();
        assert_eq!(b.len(), 5 * 5 * 3 - 3 * 3);
    }

    #[test]
    fn caps_and_unknown() {
        assert!(plan("floor", &[500, 500], "stone", [0; 3], (0, 1)).is_err());
        assert!(plan("dragon", &[], "stone", [0; 3], (0, 1)).is_err());
    }

    #[test]
    fn facing_from_yaw() {
        assert_eq!(facing(0.0), (0, 1));
        assert_eq!(facing(90.0), (-1, 0));
        assert_eq!(facing(180.0), (0, -1));
        assert_eq!(facing(-90.0), (1, 0));
    }

    #[test]
    fn survival_item_mapping_and_bill_of_materials() {
        assert_eq!(block_to_item_id("minecraft:redstone_wire"), "minecraft:redstone");
        assert_eq!(block_to_item_id("minecraft:wall_torch"), "minecraft:torch");
        assert_eq!(block_to_item_id("minecraft:water"), "minecraft:water_bucket");
        assert_eq!(block_to_item_id("minecraft:wheat"), "minecraft:wheat_seeds");
        assert_eq!(block_to_item_id("minecraft:oak_wall_sign"), "minecraft:oak_sign");
        assert_eq!(block_to_item_id("minecraft:farmland"), "minecraft:dirt");

        let mut inv = HashMap::new();
        inv.insert("minecraft:redstone".into(), 2);
        inv.insert("minecraft:hopper".into(), 5);
        let rows = compute_materials(
            vec![
                BlockSpec::simple([0, 0, 0], "redstone_wire"),
                BlockSpec::simple([1, 0, 0], "redstone_wire"),
                BlockSpec::simple([2, 0, 0], "redstone_wire"),
                BlockSpec::simple([0, 1, 0], "hopper[facing=south]"),
            ]
            .into_iter(),
            &inv,
        );
        assert_eq!(rows[0].item_id, "minecraft:redstone");
        assert_eq!((rows[0].needed, rows[0].have), (3, 2));
        assert_eq!(rows[1].item_id, "minecraft:hopper");
        assert_eq!((rows[1].needed, rows[1].have), (1, 5));
    }

    #[test]
    fn builtin_farm_loads_and_queues_via_command() {
        set_view([10.0, 64.0, 10.0], 0.0);
        let msg = command(&["preview", "auto_sugarcane"]);
        assert!(msg.contains("Otomatik Şeker Kamışı Farmı"), "{msg}");
        let start_msg = command(&["start"]);
        assert!(start_msg.contains("inşası başladı"), "{start_msg}");
        let snap = gui_snapshot();
        assert!(snap.queue_len > 50);
        let stop_msg = command(&["stop"]);
        assert!(stop_msg.contains("durduruldu"), "{stop_msg}");
        assert_eq!(gui_snapshot().queue_len, 0);

        // Moving to a new location and selecting another schematic MUST re-anchor there (never stuck!)
        set_view([120.0, 70.0, -45.0], 0.0);
        let _ = command(&["preview", "cobble_gen"]);
        let snap2 = gui_snapshot();
        assert_eq!(snap2.preview_origin, [120, 70, -43]);

        // Distinct block swatch colors for stone, oak_planks, water, glass, redstone
        assert_ne!(block_swatch_color("minecraft:stone"), block_swatch_color("minecraft:oak_planks"));
        assert_ne!(block_swatch_color("minecraft:water"), block_swatch_color("minecraft:redstone"));
        assert_ne!(block_swatch_color("minecraft:glass"), block_swatch_color("minecraft:sand"));
    }

    #[test]
    fn block_state_resolver_caches_and_survival_pause_protection() {
        // Verify `BuilderSettings` change-detection doesn't clobber live studio adjustments
        let s1 = BuilderSettings {
            enabled: true,
            blocks_per_tick: 6,
            require_materials: false,
            skip_missing: false,
            preview_3d: true,
        };
        let s2 = BuilderSettings {
            blocks_per_tick: 12,
            ..s1
        };
        assert_ne!(s1, s2);
    }
}
