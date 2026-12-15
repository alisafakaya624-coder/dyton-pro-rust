//! Legal schematic sources, built-in open-license farm library, local folder scanner,
//! curated JSON index reader, and non-blocking official GitHub REST API schematic browser.
//!
//! Security & Legal Guarantees:
//! - Zero scraping, zero auth/CAPTCHA bypass, zero unofficial endpoints.
//! - Remote calls use ONLY the official public GitHub REST API (`api.github.com` + `raw.githubusercontent.com`)
//!   and user-configured HTTPS JSON indices (`~/.local/share/horizon/schematics/sources.json`).
//! - All network I/O runs on a background worker thread via direct `Command::new("curl")`
//!   (`--proto '=https' --tlsv1.2 --max-filesize 16777216`), never blocking render or server ticks.

use std::path::PathBuf;
use std::process::Command;
use std::sync::{Mutex, OnceLock};

use super::schematic::{
    BlockSpec, SchematicData, decode_schematic_bytes, encode_json_blueprint, load_schematic_file,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SourceKind {
    Builtin,
    Local,
    Index,
    GitHub,
}

impl SourceKind {
    pub const fn badge(self) -> &'static str {
        match self {
            Self::Builtin => "DAHİLİ",
            Self::Local => "YEREL",
            Self::Index => "İNDEKS",
            Self::GitHub => "GITHUB",
        }
    }
}

#[derive(Debug, Clone)]
pub struct CatalogEntry {
    pub id: String,
    pub title: String,
    pub category: String,
    pub author: String,
    pub license: String,
    pub source: SourceKind,
    pub size: [i32; 3],
    pub block_count: usize,
    pub local_path: Option<PathBuf>,
    pub download_url: Option<String>,
}

/// Pluggable legal schematic source contract.
pub trait SchematicSource {
    fn source_name(&self) -> &'static str;
    fn collect(&self) -> Vec<CatalogEntry>;
}

#[derive(Debug)]
struct CatalogState {
    initialized: bool,
    entries: Vec<CatalogEntry>,
    selected_idx: usize,
    active_filter: usize, // 0=All, 1=Farm, 2=Redstone, 3=Yapı, 4=Yerel, 5=GitHub/İndeks
    busy: bool,
    status_line: String,
}

impl Default for CatalogState {
    fn default() -> Self {
        Self {
            initialized: false,
            entries: Vec::new(),
            selected_idx: 0,
            active_filter: 0,
            busy: false,
            status_line: "Hazır — dahili açık kaynak şematikler ve yerel klasör yüklendi.".into(),
        }
    }
}

static CATALOG_RT: OnceLock<Mutex<CatalogState>> = OnceLock::new();

fn rt() -> &'static Mutex<CatalogState> {
    CATALOG_RT.get_or_init(|| Mutex::new(CatalogState::default()))
}

pub const FILTER_TABS: [&str; 6] = ["Tümü", "Farm", "Redstone", "Yapı", "Yerel", "GitHub"];

/// Directory where user & cached schematics live (`~/.local/share/horizon/schematics`).
pub fn schematics_dir() -> PathBuf {
    if let Ok(custom) = std::env::var("DYTON_SCHEMATICS_DIR") {
        if !custom.trim().is_empty() {
            return PathBuf::from(custom);
        }
    }
    let home = std::env::var("HOME").unwrap_or_else(|_| "/tmp".into());
    PathBuf::from(home).join(".local/share/horizon/schematics")
}

pub fn ensure_schematics_dir() -> PathBuf {
    let dir = schematics_dir();
    let _ = std::fs::create_dir_all(dir.join("cache"));
    let readme = dir.join("README.txt");
    if !readme.exists() {
        let _ = std::fs::write(
            &readme,
            "DYTON PRO+ Şematik Klasörü\n\
             Buraya .schem, .litematic, .nbt veya .json şematik dosyalarını bırakabilirsiniz.\n\
             Oyun içinde ClickGUI -> [Şematik] sekmesinden veya `/dy build list` komutuyla anında görünür.\n",
        );
    }
    let sources_json = dir.join("sources.json");
    if !sources_json.exists() {
        let _ = std::fs::write(
            &sources_json,
            "{\n  \"index_urls\": [],\n  \"entries\": []\n}\n",
        );
    }
    dir
}

// ============================================================================
// 1. Built-in Open-License (MIT/CC0) Functional Minecraft Farm & Build Library
// ============================================================================

struct BuiltinSpec {
    id: &'static str,
    title: &'static str,
    category: &'static str,
    build: fn() -> SchematicData,
}

const BUILTINS: &[BuiltinSpec] = &[
    BuiltinSpec {
        id: "auto_sugarcane",
        title: "Otomatik Şeker Kamışı Farmı",
        category: "Farm",
        build: build_auto_sugarcane,
    },
    BuiltinSpec {
        id: "auto_bamboo",
        title: "Otomatik Bambu & Yakıt Farmı",
        category: "Farm",
        build: build_auto_bamboo,
    },
    BuiltinSpec {
        id: "auto_cactus",
        title: "Otomatik Kaktüs Farmı",
        category: "Farm",
        build: build_auto_cactus,
    },
    BuiltinSpec {
        id: "cobble_gen",
        title: "AFK Kırıktaş (Cobble) Üretici",
        category: "Redstone",
        build: build_cobble_gen,
    },
    BuiltinSpec {
        id: "crop_farm_9x9",
        title: "9x9 Tam Verimli Ekin Tarlası",
        category: "Farm",
        build: build_crop_farm_9x9,
    },
    BuiltinSpec {
        id: "chicken_cooker",
        title: "Otomatik Yumurta & Tavuk Farmı",
        category: "Redstone",
        build: build_chicken_farm,
    },
    BuiltinSpec {
        id: "iron_farm_pod",
        title: "Demir Golem Farm Çekirdeği",
        category: "Farm",
        build: build_iron_farm_pod,
    },
    BuiltinSpec {
        id: "survival_bunker",
        title: "Başlangıç Hayatta Kalma Sığınağı",
        category: "Yapı",
        build: build_survival_bunker,
    },
];

fn build_plant_piston_farm(title: &str, soil: &str, crop: &str) -> SchematicData {
    let mut b = Vec::new();
    // Base floor (x=0..=6, z=0..=4)
    for x in 0..=6 {
        for z in 0..=4 {
            b.push(BlockSpec::simple([x, 0, z], "stone_bricks"));
        }
    }
    // 5-module mechanism along x=1..=5:
    // z=0: redstone shelf behind pistons/observers
    // z=1: solid support + piston[facing=south] at y=2 + observer[facing=south] at y=3
    // z=2: soil at y=1 + plant at y=2
    // z=3: enclosed water stream flowing x=1 -> x=6 into hopper[facing=south] -> chest[facing=south] at z=4
    for x in 1..=5 {
        b.push(BlockSpec::simple([x, 1, 0], "stone_bricks"));
        b.push(BlockSpec::simple([x, 2, 0], "stone_bricks"));
        b.push(BlockSpec::simple([x, 3, 0], "redstone_wire"));

        b.push(BlockSpec::simple([x, 1, 1], "stone_bricks"));
        b.push(BlockSpec::simple([x, 2, 1], "piston[facing=south]"));
        b.push(BlockSpec::simple([x, 3, 1], "observer[facing=south]"));

        b.push(BlockSpec::simple([x, 1, 2], soil));
        b.push(BlockSpec::simple([x, 2, 2], crop));

        // Front retaining lip + glass window
        b.push(BlockSpec::simple([x, 1, 4], "stone_bricks"));
        b.push(BlockSpec::simple([x, 2, 4], "glass"));
        b.push(BlockSpec::simple([x, 3, 4], "glass"));
        // Roof
        for z in 1..=4 {
            b.push(BlockSpec::simple([x, 4, z], "stone_brick_slab[type=bottom]"));
        }
    }
    // Water source at left end of trough; hopper + chest at right end
    b.push(BlockSpec::simple([1, 1, 3], "water"));
    b.push(BlockSpec::simple([6, 1, 3], "hopper[facing=south]"));
    b.push(BlockSpec::simple([6, 1, 4], "chest[facing=south]"));

    // Side walls (x=0 and x=6) sealing the chamber
    for y in 1..=3 {
        for z in 1..=4 {
            if !(y == 1 && z >= 3) {
                b.push(BlockSpec::simple([6, y, z], "stone_bricks"));
            }
            b.push(BlockSpec::simple([0, y, z], "stone_bricks"));
        }
    }
    b.push(BlockSpec::simple([6, 1, 2], "stone_bricks"));
    SchematicData::from_blocks(title, "DYTON Open Library (CC0)", b).expect("valid builtin farm")
}

fn build_auto_sugarcane() -> SchematicData {
    build_plant_piston_farm("Otomatik Şeker Kamışı Farmı", "sand", "sugar_cane")
}

fn build_auto_bamboo() -> SchematicData {
    build_plant_piston_farm("Otomatik Bambu & Yakıt Farmı", "dirt", "bamboo")
}

fn build_auto_cactus() -> SchematicData {
    let mut b = Vec::new();
    // 7x5x7 enclosed water-flush cactus farm with 4 sand columns at (2,z=2), (4,z=2), (2,z=4), (4,z=4)
    for x in 0..=6 {
        for z in 0..=6 {
            b.push(BlockSpec::simple([x, 0, z], "stone_bricks"));
            let border = x == 0 || x == 6 || z == 0 || z == 6;
            if border {
                b.push(BlockSpec::simple([x, 1, z], "stone_bricks"));
                b.push(BlockSpec::simple([x, 2, z], "glass"));
                b.push(BlockSpec::simple([x, 3, z], "glass"));
            }
        }
    }
    // Collection hopper + outer chest at front center (x=3, z=5 -> z=6)
    b.push(BlockSpec::simple([3, 1, 5], "hopper[facing=south]"));
    b.push(BlockSpec::simple([3, 1, 6], "chest[facing=south]"));
    // Two back-corner water sources flushing items toward front center
    b.push(BlockSpec::simple([1, 1, 1], "water"));
    b.push(BlockSpec::simple([5, 1, 1], "water"));

    // Raised sand pedestals (y=1 stone_bricks, y=2 sand, y=3 cactus) + breaker fence at (3, 3, 2) & (3, 3, 4)
    for &(sx, sz) in &[(2, 2), (4, 2), (2, 4), (4, 4)] {
        b.push(BlockSpec::simple([sx, 1, sz], "stone_bricks"));
        b.push(BlockSpec::simple([sx, 2, sz], "sand"));
        b.push(BlockSpec::simple([sx, 3, sz], "cactus"));
    }
    // Support column + fence posts adjacent to y=4 cactus growth height so grown cactus pops immediately!
    for &fz in &[2, 4] {
        b.push(BlockSpec::simple([3, 4, fz], "oak_fence"));
    }
    b.push(BlockSpec::simple([3, 4, 3], "stone_bricks"));
    for x in 0..=6 {
        b.push(BlockSpec::simple([x, 4, 0], "stone_brick_slab[type=bottom]"));
        b.push(BlockSpec::simple([x, 4, 6], "stone_brick_slab[type=bottom]"));
    }
    SchematicData::from_blocks("Otomatik Kaktüs Farmı", "DYTON Open Library (CC0)", b)
        .expect("valid cactus farm")
}

fn build_cobble_gen() -> SchematicData {
    let mut b = Vec::new();
    // 6x3x4 classic enclosed cobblestone generator over hopper -> chest
    // x=1: water source + y=0 deeper dip at x=2 so water doesn't flood lava!
    // x=3: cobblestone forms at (3, 1, 1) above hopper[facing=south] at (3, 0, 1) -> chest at (3, 0, 2)
    // x=4: lava source at (4, 1, 1)
    for x in 0..=5 {
        for z in 0..=3 {
            if !(x == 3 && (z == 1 || z == 2)) && !(x == 2 && z == 1) {
                b.push(BlockSpec::simple([x, 0, z], "stone_bricks"));
            }
        }
    }
    // Water stair-step pit floor under (2, 0, 1) -> y=0 is water dip, keep sealed bottom with stone_bricks at z=0,2
    b.push(BlockSpec::simple([3, 0, 1], "hopper[facing=south]"));
    b.push(BlockSpec::simple([3, 0, 2], "chest[facing=south]"));

    // Retaining walls around y=1 (leaving front mining window open at (3, 1, 2)!)
    for x in 0..=5 {
        b.push(BlockSpec::simple([x, 1, 0], "stone_bricks"));
    }
    for x in [0, 1, 2, 4, 5] {
        b.push(BlockSpec::simple([x, 1, 2], "stone_bricks"));
    }
    b.push(BlockSpec::simple([0, 1, 1], "stone_bricks"));
    b.push(BlockSpec::simple([5, 1, 1], "stone_bricks"));

    // Fluids: water at (1,1,1) dips into (2,0,1) and hydrates adjacent (3,1,1) cobble point; lava at (4,1,1)
    b.push(BlockSpec::simple([1, 1, 1], "water"));
    b.push(BlockSpec::simple([4, 1, 1], "lava"));

    // Safety cap over lava & water
    for x in [1, 2, 4] {
        b.push(BlockSpec::simple([x, 2, 1], "stone_brick_slab[type=bottom]"));
    }
    SchematicData::from_blocks("AFK Kırıktaş (Cobble) Üretici", "DYTON Open Library (CC0)", b)
        .expect("valid cobble gen")
}

fn build_crop_farm_9x9() -> SchematicData {
    let mut b = Vec::new();
    // 11x3x11: stone_bricks border, 9x9 farmland (x=1..=9, z=1..=9) hydrated by single center water (5,1,5)
    for x in 0..=10 {
        for z in 0..=10 {
            b.push(BlockSpec::simple([x, 0, z], "dirt"));
            let border = x == 0 || x == 10 || z == 0 || z == 10;
            if border {
                b.push(BlockSpec::simple([x, 1, z], "stone_bricks"));
            } else if x == 5 && z == 5 {
                b.push(BlockSpec::simple([x, 1, z], "water"));
                b.push(BlockSpec::simple([x, 2, z], "stone_brick_slab[type=bottom]"));
            } else {
                b.push(BlockSpec::simple([x, 1, z], "farmland[moisture=7]"));
                b.push(BlockSpec::simple([x, 2, z], "wheat"));
            }
        }
    }
    for &(lx, lz) in &[(0, 0), (10, 0), (0, 10), (10, 10)] {
        b.push(BlockSpec::simple([lx, 2, lz], "lantern"));
    }
    b.push(BlockSpec::simple([5, 2, 10], "composter"));
    b.push(BlockSpec::simple([6, 2, 10], "barrel[facing=up]"));
    SchematicData::from_blocks("9x9 Tam Verimli Ekin Tarlası", "DYTON Open Library (CC0)", b)
        .expect("valid crop farm")
}

fn build_chicken_farm() -> SchematicData {
    let mut b = Vec::new();
    for x in 0..=4 {
        for z in 0..=5 {
            b.push(BlockSpec::simple([x, 0, z], "stone_bricks"));
        }
    }
    // Output chest at front (2,1,4), hopper behind it (2,1,3) under stone_slab, dispenser (2,1,2) shooting south
    b.push(BlockSpec::simple([2, 1, 4], "chest[facing=south]"));
    b.push(BlockSpec::simple([2, 1, 3], "hopper[facing=south]"));
    b.push(BlockSpec::simple([2, 2, 3], "stone_slab[type=bottom]"));
    b.push(BlockSpec::simple([2, 1, 2], "dispenser[facing=south]"));

    // Egg-laying upper hopper (2,2,2) feeding down into dispenser, surrounded by glass cage (y=3..=4)
    b.push(BlockSpec::simple([2, 2, 2], "hopper[facing=down]"));
    for &(gx, gz) in &[(1, 2), (3, 2), (2, 1), (2, 3)] {
        b.push(BlockSpec::simple([gx, 3, gz], "glass"));
        b.push(BlockSpec::simple([gx, 4, gz], "glass"));
    }
    for &(wx, wz) in &[(1, 3), (3, 3)] {
        b.push(BlockSpec::simple([wx, 1, wz], "glass"));
        b.push(BlockSpec::simple([wx, 2, wz], "glass"));
    }
    // Observer fast clock behind dispenser (z=0..=1)
    b.push(BlockSpec::simple([2, 1, 1], "observer[facing=north]"));
    b.push(BlockSpec::simple([2, 1, 0], "observer[facing=south]"));
    SchematicData::from_blocks("Otomatik Yumurta & Tavuk Farmı", "DYTON Open Library (CC0)", b)
        .expect("valid chicken farm")
}

fn build_iron_farm_pod() -> SchematicData {
    let mut b = Vec::new();
    // 9x6x9 Iron Golem spawning & villager pod core
    // Lower villager room (x=2..=6, z=2..=6, y=0..=3) with 3 beds & workstations
    for x in 2..=6 {
        for z in 2..=6 {
            b.push(BlockSpec::simple([x, 0, z], "stone_bricks"));
            let wall = x == 2 || x == 6 || z == 2 || z == 6;
            if wall {
                b.push(BlockSpec::simple([x, 1, z], "glass"));
                b.push(BlockSpec::simple([x, 2, z], "glass"));
            }
        }
    }
    for bx in 3..=5 {
        b.push(BlockSpec::simple([bx, 1, 3], "white_bed[facing=north,part=foot]"));
        b.push(BlockSpec::simple([bx, 1, 5], "composter"));
    }
    b.push(BlockSpec::simple([4, 2, 4], "lantern"));

    // Upper 9x9 spawning platform at y=3 with 2-high retaining walls (y=4..=5), corner water, center hopper drop
    for x in 0..=8 {
        for z in 0..=8 {
            let center_drop = (3..=5).contains(&x) && (3..=5).contains(&z);
            if !center_drop {
                b.push(BlockSpec::simple([x, 3, z], "stone_bricks"));
            }
            let edge = x == 0 || x == 8 || z == 0 || z == 8;
            if edge {
                b.push(BlockSpec::simple([x, 4, z], "stone_bricks"));
                b.push(BlockSpec::simple([x, 5, z], "stone_brick_wall"));
            }
        }
    }
    // Center collection floor at y=3: 3x3 hoppers feeding front chest
    for x in 3..=5 {
        for z in 3..=5 {
            b.push(BlockSpec::simple([x, 3, z], "hopper[facing=south]"));
        }
    }
    b.push(BlockSpec::simple([4, 3, 6], "hopper[facing=south]"));
    b.push(BlockSpec::simple([4, 3, 7], "hopper[facing=south]"));
    b.push(BlockSpec::simple([4, 3, 8], "chest[facing=south]"));
    for &(wx, wz) in &[(1, 1), (7, 1), (1, 7), (7, 7)] {
        b.push(BlockSpec::simple([wx, 4, wz], "water"));
    }
    SchematicData::from_blocks("Demir Golem Farm Çekirdeği", "DYTON Open Library (CC0)", b)
        .expect("valid iron farm")
}

fn build_survival_bunker() -> SchematicData {
    let mut b = Vec::new();
    for x in 0..=6 {
        for z in 0..=6 {
            b.push(BlockSpec::simple([x, 0, z], "cobblestone"));
            b.push(BlockSpec::simple([x, 4, z], "stone_bricks"));
            let wall = x == 0 || x == 6 || z == 0 || z == 6;
            let corner = (x == 0 || x == 6) && (z == 0 || z == 6);
            if wall {
                for y in 1..=3 {
                    if z == 6 && x == 3 && (y == 1 || y == 2) {
                        continue; // doorway
                    }
                    if corner {
                        b.push(BlockSpec::simple([x, y, z], "oak_log[axis=y]"));
                    } else if y == 2 && (x == 3 || z == 3) {
                        b.push(BlockSpec::simple([x, y, z], "glass_pane"));
                    } else {
                        b.push(BlockSpec::simple([x, y, z], "oak_planks"));
                    }
                }
            }
        }
    }
    b.push(BlockSpec::simple([3, 1, 6], "oak_door[facing=north,half=lower]"));
    b.push(BlockSpec::simple([1, 1, 1], "crafting_table"));
    b.push(BlockSpec::simple([2, 1, 1], "furnace[facing=south]"));
    b.push(BlockSpec::simple([3, 1, 1], "blast_furnace[facing=south]"));
    b.push(BlockSpec::simple([4, 1, 1], "chest[facing=south]"));
    b.push(BlockSpec::simple([5, 1, 2], "red_bed[facing=north,part=foot]"));
    b.push(BlockSpec::simple([3, 3, 3], "lantern"));
    for y in 1..=4 {
        b.push(BlockSpec::simple([1, y, 5], "ladder[facing=north]"));
    }
    SchematicData::from_blocks("Başlangıç Hayatta Kalma Sığınağı", "DYTON Open Library (CC0)", b)
        .expect("valid bunker")
}

struct BuiltinSource;
impl SchematicSource for BuiltinSource {
    fn source_name(&self) -> &'static str {
        "DYTON Open Library"
    }

    fn collect(&self) -> Vec<CatalogEntry> {
        BUILTINS
            .iter()
            .map(|spec| {
                let data = (spec.build)();
                CatalogEntry {
                    id: format!("builtin:{}", spec.id),
                    title: spec.title.to_string(),
                    category: spec.category.to_string(),
                    author: "DYTON Open Library".into(),
                    license: "CC0-1.0".into(),
                    source: SourceKind::Builtin,
                    size: data.size,
                    block_count: data.blocks.len(),
                    local_path: None,
                    download_url: None,
                }
            })
            .collect()
    }
}

// ============================================================================
// 2. Local Folder Source (`~/.local/share/horizon/schematics/`)
// ============================================================================

struct LocalFolderSource;
impl SchematicSource for LocalFolderSource {
    fn source_name(&self) -> &'static str {
        "Yerel Şematik Klasörü"
    }

    fn collect(&self) -> Vec<CatalogEntry> {
        let dir = ensure_schematics_dir();
        let mut files = Vec::new();
        for scan_dir in [&dir, &dir.join("cache")] {
            if let Ok(rd) = std::fs::read_dir(scan_dir) {
                for entry in rd.flatten() {
                    let p = entry.path();
                    if !p.is_file() {
                        continue;
                    }
                    let fname = p.file_name().and_then(|s| s.to_str()).unwrap_or("");
                    if fname.eq_ignore_ascii_case("sources.json") {
                        continue;
                    }
                    let ext = p.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
                    if matches!(ext.as_str(), "schem" | "schematic" | "litematic" | "nbt" | "json") {
                        files.push(p);
                    }
                }
            }
        }
        files.sort();
        let mut out = Vec::new();
        for p in files {
            let stem = p.file_stem().and_then(|s| s.to_str()).unwrap_or("schematic");
            let (title, author, size, block_count) = match load_schematic_file(&p) {
                Ok(d) => (d.name, d.author, d.size, d.blocks.len()),
                Err(_) => continue,
            };
            out.push(CatalogEntry {
                id: format!("local:{stem}"),
                title,
                category: "Yerel".into(),
                author,
                license: "Yerel Dosya".into(),
                source: SourceKind::Local,
                size,
                block_count,
                local_path: Some(p),
                download_url: None,
            });
        }
        out
    }
}

// ============================================================================
// 3. Curated JSON Index + Official Public GitHub REST API
// ============================================================================

/// Validates that a URL is strictly HTTPS, contains no whitespace/control characters,
/// and has an explicit hostname (defeating `file://`, `ftp://`, argument injection, etc.).
pub fn validate_https_url(url: &str) -> Result<&str, String> {
    let trimmed = url.trim();
    if trimmed.len() > 1024 {
        return Err("URL çok uzun.".into());
    }
    let Some(rest) = trimmed.strip_prefix("https://") else {
        return Err("Güvenlik gereği yalnızca https:// kaynakları desteklenir.".into());
    };
    if rest.is_empty()
        || trimmed.starts_with('-')
        || trimmed.chars().any(|c| c.is_control() || c.is_whitespace())
    {
        return Err("Geçersiz URL karakterleri.".into());
    }
    let host = rest.split('/').next().unwrap_or("");
    if host.is_empty() || !host.contains('.') || host.contains("..") {
        return Err("Geçersiz HTTPS sunucu adı.".into());
    }
    Ok(trimmed)
}

pub fn sanitize_cache_filename(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len().min(64));
    for ch in raw.chars() {
        if ch.is_ascii_alphanumeric() || matches!(ch, '_' | '-' | '.') {
            out.push(ch);
        } else {
            out.push('_');
        }
        if out.len() >= 64 {
            break;
        }
    }
    while out.contains("..") {
        out = out.replace("..", "_");
    }
    let trimmed = out.trim_matches('.').trim_matches('_');
    if trimmed.is_empty() {
        "schematic.schem".into()
    } else {
        trimmed.to_string()
    }
}

fn curl_get_bytes(url: &str, max_bytes: usize) -> Result<Vec<u8>, String> {
    let valid = validate_https_url(url)?;
    let max_str = max_bytes.to_string();
    let output = Command::new("curl")
        .args([
            "--proto",
            "=https",
            "--tlsv1.2",
            "--silent",
            "--show-error",
            "--fail",
            "--location",
            "--connect-timeout",
            "5",
            "--max-time",
            "15",
            "--max-filesize",
            &max_str,
            "-H",
            "User-Agent: DytonPro-SchematicBrowser/2.1",
            "-H",
            "Accept: application/vnd.github+json",
            valid,
        ])
        .output()
        .map_err(|e| format!("curl çalıştırılamadı: {e}"))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(format!("HTTPS isteği başarısız: {}", stderr.trim()));
    }
    if output.stdout.len() > max_bytes {
        return Err("İndirilen veri boyut sınırını aştı.".into());
    }
    Ok(output.stdout)
}

fn json_string_field<'a>(obj: &'a str, key: &str) -> Option<String> {
    let pat = format!("\"{key}\"");
    let idx = obj.find(&pat)? + pat.len();
    let colon = obj[idx..].find(':')? + idx + 1;
    let rest = obj[colon..].trim_start();
    if !rest.starts_with('"') {
        return None;
    }
    let mut out = String::new();
    let mut chars = rest[1..].chars();
    while let Some(c) = chars.next() {
        if c == '\\' {
            if let Some(esc) = chars.next() {
                out.push(esc);
            }
        } else if c == '"' {
            return Some(out);
        } else {
            out.push(c);
        }
    }
    None
}

fn json_usize_field(obj: &str, key: &str) -> Option<usize> {
    let pat = format!("\"{key}\"");
    let idx = obj.find(&pat)? + pat.len();
    let colon = obj[idx..].find(':')? + idx + 1;
    let rest = obj[colon..].trim_start();
    let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
    digits.parse().ok()
}

/// Parses curated JSON index text (`{"entries":[{"title":"...","category":"Farm","author":"...","license":"MIT","url":"https://..."}]}`).
pub fn parse_curated_index_json(text: &str) -> Vec<CatalogEntry> {
    let Some(epos) = text.find("\"entries\"") else {
        return Vec::new();
    };
    let tail = &text[epos..];
    let mut out = Vec::new();
    let mut cur = 0usize;
    while let Some(o) = tail[cur..].find('{') {
        let s = cur + o;
        let Some(c) = tail[s..].find('}') else { break };
        let obj = &tail[s..=s + c];
        cur = s + c + 1;
        let Some(url) = json_string_field(obj, "url") else { continue };
        if validate_https_url(&url).is_err() {
            continue;
        }
        let title = json_string_field(obj, "title").unwrap_or_else(|| "Uzaktan Şematik".into());
        let category = json_string_field(obj, "category").unwrap_or_else(|| "Farm".into());
        let author = json_string_field(obj, "author").unwrap_or_else(|| "Topluluk".into());
        let license = json_string_field(obj, "license").unwrap_or_else(|| "Açık Lisans".into());
        let blocks = json_usize_field(obj, "blocks").unwrap_or(0);
        let id = format!("index:{}", sanitize_cache_filename(&title));
        out.push(CatalogEntry {
            id,
            title,
            category,
            author,
            license,
            source: SourceKind::Index,
            size: [0, 0, 0],
            block_count: blocks,
            local_path: None,
            download_url: Some(url),
        });
    }
    out
}

/// Parses GitHub `/git/trees/<branch>?recursive=1` JSON response and extracts `.schem`/`.litematic`/`.nbt` files.
pub fn parse_github_tree_entries(
    owner_repo: &str,
    branch: &str,
    license: &str,
    tree_json: &str,
    filter_query: &str,
) -> Vec<CatalogEntry> {
    let q_low = filter_query.trim().to_ascii_lowercase();
    let mut out = Vec::new();
    let mut cur = 0usize;
    while let Some(o) = tree_json[cur..].find('{') {
        let s = cur + o;
        let Some(c) = tree_json[s..].find('}') else { break };
        let obj = &tree_json[s..=s + c];
        cur = s + c + 1;
        let Some(path) = json_string_field(obj, "path") else { continue };
        let lower = path.to_ascii_lowercase();
        let is_schem = lower.ends_with(".schem")
            || lower.ends_with(".litematic")
            || lower.ends_with(".nbt");
        if !is_schem {
            continue;
        }
        let size_bytes = json_usize_field(obj, "size").unwrap_or(0);
        if size_bytes > 8 * 1024 * 1024 {
            continue;
        }
        let file_name = path.rsplit('/').next().unwrap_or(&path);
        if !q_low.is_empty()
            && !q_low.contains('/')
            && !lower.contains(&q_low)
            && !owner_repo.to_ascii_lowercase().contains(&q_low)
        {
            continue;
        }
        let encoded_path = path
            .split('/')
            .map(url_encode_segment)
            .collect::<Vec<_>>()
            .join("/");
        let raw_url = format!(
            "https://raw.githubusercontent.com/{owner_repo}/{branch}/{encoded_path}"
        );
        if validate_https_url(&raw_url).is_err() {
            continue;
        }
        out.push(CatalogEntry {
            id: format!("github:{owner_repo}:{file_name}"),
            title: file_name.to_string(),
            category: "GitHub".into(),
            author: owner_repo.to_string(),
            license: license.to_string(),
            source: SourceKind::GitHub,
            size: [0, 0, 0],
            block_count: 0,
            local_path: None,
            download_url: Some(raw_url),
        });
        if out.len() >= 24 {
            break;
        }
    }
    out
}

fn url_encode_segment(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

fn extract_github_repos_from_search(search_json: &str) -> Vec<(String, String)> {
    // Extracts up to 3 `(full_name, default_branch)` pairs from `/search/repositories` JSON.
    let mut repos = Vec::new();
    let mut cur = 0usize;
    while let Some(pos) = search_json[cur..].find("\"full_name\"") {
        let slice_start = cur + pos;
        let window_end = (slice_start + 2400).min(search_json.len());
        let window = &search_json[slice_start..window_end];
        if let Some(full_name) = json_string_field(window, "full_name") {
            let branch = json_string_field(window, "default_branch").unwrap_or_else(|| "main".into());
            if full_name.contains('/') && !repos.iter().any(|(r, _)| r == &full_name) {
                repos.push((full_name, branch));
                if repos.len() >= 3 {
                    break;
                }
            }
        }
        cur = slice_start + 11;
    }
    repos
}

struct CuratedLocalIndexSource;
impl SchematicSource for CuratedLocalIndexSource {
    fn source_name(&self) -> &'static str {
        "Küratörlü JSON İndeksi"
    }

    fn collect(&self) -> Vec<CatalogEntry> {
        let p = ensure_schematics_dir().join("sources.json");
        std::fs::read_to_string(p)
            .map(|t| parse_curated_index_json(&t))
            .unwrap_or_default()
    }
}

// ============================================================================
// Public Catalog API (Thread-Safe, Zero Blocking on Render/Server Threads)
// ============================================================================

/// Synchronously refreshes fast local sources (8 built-ins + local folder + `sources.json`).
pub fn refresh_local_catalog() -> usize {
    let sources: [&dyn SchematicSource; 3] = [
        &BuiltinSource,
        &LocalFolderSource,
        &CuratedLocalIndexSource,
    ];
    let mut combined = Vec::new();
    for src in sources {
        combined.extend(src.collect());
    }
    let count = combined.len();
    if let Ok(mut s) = rt().lock() {
        // Preserve any active GitHub search results at the end so a local refresh doesn't wipe them.
        let gh: Vec<CatalogEntry> = s
            .entries
            .iter()
            .filter(|e| e.source == SourceKind::GitHub)
            .cloned()
            .collect();
        combined.extend(gh);
        s.entries = combined;
        if s.selected_idx >= s.entries.len() {
            s.selected_idx = 0;
        }
        s.initialized = true;
    }
    count
}

pub fn ensure_initialized() {
    let need = rt().lock().map(|s| !s.initialized).unwrap_or(false);
    if need {
        refresh_local_catalog();
    }
}

/// Snapshot of catalog state for ClickGUI rendering (fast clone under short lock).
pub fn snapshot_for_gui(query: &str) -> (Vec<(usize, CatalogEntry)>, usize, usize, bool, String) {
    ensure_initialized();
    let Ok(s) = rt().lock() else {
        return (Vec::new(), 0, 0, false, String::new());
    };
    let q = query.trim().to_ascii_lowercase();
    let filtered: Vec<(usize, CatalogEntry)> = s
        .entries
        .iter()
        .enumerate()
        .filter(|(_, e)| {
            let tab_ok = match s.active_filter {
                1 => e.category.eq_ignore_ascii_case("Farm"),
                2 => e.category.eq_ignore_ascii_case("Redstone"),
                3 => e.category.eq_ignore_ascii_case("Yapı"),
                4 => e.source == SourceKind::Local,
                5 => matches!(e.source, SourceKind::GitHub | SourceKind::Index),
                _ => true,
            };
            if !tab_ok {
                return false;
            }
            if q.is_empty() {
                return true;
            }
            e.title.to_ascii_lowercase().contains(&q)
                || e.category.to_ascii_lowercase().contains(&q)
                || e.author.to_ascii_lowercase().contains(&q)
                || e.id.to_ascii_lowercase().contains(&q)
        })
        .map(|(i, e)| (i, e.clone()))
        .collect();
    (
        filtered,
        s.selected_idx,
        s.active_filter,
        s.busy,
        s.status_line.clone(),
    )
}

pub fn set_selected_index(idx: usize) {
    if let Ok(mut s) = rt().lock() {
        if idx < s.entries.len() {
            s.selected_idx = idx;
        }
    }
}

pub fn set_active_filter(tab: usize) {
    if let Ok(mut s) = rt().lock() {
        s.active_filter = tab.min(FILTER_TABS.len() - 1);
    }
}

pub fn selected_entry() -> Option<CatalogEntry> {
    ensure_initialized();
    let s = rt().lock().ok()?;
    s.entries.get(s.selected_idx).cloned()
}

/// Loads `SchematicData` for a built-in ID, catalog index, or local filename/path.
pub fn resolve_schematic(query: &str) -> Result<SchematicData, String> {
    ensure_initialized();
    let trimmed = query.trim();
    if let Some(bid) = trimmed.strip_prefix("builtin:") {
        if let Some(spec) = BUILTINS.iter().find(|b| b.id.eq_ignore_ascii_case(bid)) {
            return Ok((spec.build)());
        }
    }
    if let Some(spec) = BUILTINS
        .iter()
        .find(|b| b.id.eq_ignore_ascii_case(trimmed) || b.title.eq_ignore_ascii_case(trimmed))
    {
        return Ok((spec.build)());
    }

    // Check catalog entries by ID or title
    let matched = rt().lock().ok().and_then(|s| {
        s.entries
            .iter()
            .find(|e| {
                e.id.eq_ignore_ascii_case(trimmed)
                    || e.title.eq_ignore_ascii_case(trimmed)
                    || e.id
                        .split(':')
                        .next_back()
                        .map(|tail| tail.eq_ignore_ascii_case(trimmed))
                        .unwrap_or(false)
            })
            .cloned()
    });
    if let Some(entry) = matched {
        if let Some(bid) = entry.id.strip_prefix("builtin:") {
            if let Some(spec) = BUILTINS.iter().find(|b| b.id == bid) {
                return Ok((spec.build)());
            }
        }
        if let Some(path) = entry.local_path {
            return load_schematic_file(&path);
        }
        if entry.download_url.is_some() {
            return Err(format!(
                "'{}' henüz indirilmedi. Önce ClickGUI [İndir] veya `/dy build download {}` çalıştırın.",
                entry.title, entry.title
            ));
        }
    }

    // Try direct file inside `~/.local/share/horizon/schematics/` (preventing `..` path traversal)
    if !trimmed.contains("..") && !trimmed.starts_with('/') {
        let dir = ensure_schematics_dir();
        for cand in [
            dir.join(trimmed),
            dir.join(format!("{trimmed}.schem")),
            dir.join(format!("{trimmed}.litematic")),
            dir.join(format!("{trimmed}.nbt")),
            dir.join(format!("{trimmed}.json")),
            dir.join("cache").join(trimmed),
        ] {
            if cand.is_file() {
                return load_schematic_file(&cand);
            }
        }
    }
    Err(format!(
        "Şematik bulunamadı: '{trimmed}'. Listelemek için `/dy build list` kullanın."
    ))
}

/// Exports all 8 built-in farms into `~/.local/share/horizon/schematics/` as `.json` blueprints if requested.
pub fn export_builtins_to_folder() -> Result<usize, String> {
    let dir = ensure_schematics_dir();
    let mut written = 0usize;
    for spec in BUILTINS {
        let data = (spec.build)();
        let path = dir.join(format!("{}.json", spec.id));
        std::fs::write(&path, encode_json_blueprint(&data))
            .map_err(|e| format!("Yazma hatası ({}): {e}", path.display()))?;
        written += 1;
    }
    refresh_local_catalog();
    Ok(written)
}

/// Launches an async background search against the official public GitHub REST API.
/// Accepts either `"owner/repo"` directly or a free-text query like `"iron farm"`.
pub fn search_github_async(query: &str) -> String {
    let q = query.trim().to_string();
    if let Ok(mut s) = rt().lock() {
        if s.busy {
            return "[DYTON+] Arka plan şematik isteği zaten çalışıyor, lütfen bekleyin.".into();
        }
        s.busy = true;
        s.status_line = format!("GitHub API aranıyor: '{}'...", if q.is_empty() { "litematic farm" } else { &q });
    }

    std::thread::spawn(move || {
        let effective = if q.is_empty() { "minecraft farm litematic".to_string() } else { q.clone() };
        let result: Result<Vec<CatalogEntry>, String> = (|| {
            let repos: Vec<(String, String)> = if effective.contains('/') && !effective.contains(' ') {
                let parts: Vec<&str> = effective.split('/').collect();
                if parts.len() != 2
                    || parts[0].is_empty()
                    || parts[1].is_empty()
                    || !effective
                        .chars()
                        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '/' | '-' | '_' | '.'))
                {
                    return Err("Geçersiz GitHub depo adı (örnek: owner/repo).".into());
                }
                let meta_url = format!("https://api.github.com/repos/{effective}");
                let meta_bytes = curl_get_bytes(&meta_url, 512 * 1024)?;
                let meta_str = String::from_utf8_lossy(&meta_bytes);
                let branch = json_string_field(&meta_str, "default_branch").unwrap_or_else(|| "main".into());
                vec![(effective.clone(), branch)]
            } else {
                let enc = url_encode_segment(&format!("{effective} schematic OR litematic"));
                let search_url = format!(
                    "https://api.github.com/search/repositories?q={enc}&sort=stars&per_page=3"
                );
                let bytes = curl_get_bytes(&search_url, 1024 * 1024)?;
                let text = String::from_utf8_lossy(&bytes);
                extract_github_repos_from_search(&text)
            };

            if repos.is_empty() {
                return Ok(Vec::new());
            }

            let mut found = Vec::new();
            for (repo, branch) in repos {
                let tree_url = format!(
                    "https://api.github.com/repos/{repo}/git/trees/{}?recursive=1",
                    url_encode_segment(&branch)
                );
                if let Ok(tree_bytes) = curl_get_bytes(&tree_url, 4 * 1024 * 1024) {
                    let tree_str = String::from_utf8_lossy(&tree_bytes);
                    let mut items = parse_github_tree_entries(
                        &repo,
                        &branch,
                        "GitHub Açık Depo",
                        &tree_str,
                        &q,
                    );
                    found.append(&mut items);
                    if found.len() >= 24 {
                        found.truncate(24);
                        break;
                    }
                }
            }
            Ok(found)
        })();

        if let Ok(mut s) = rt().lock() {
            s.busy = false;
            match result {
                Ok(items) => {
                    s.entries.retain(|e| e.source != SourceKind::GitHub);
                    let n = items.len();
                    s.entries.extend(items);
                    s.status_line = if n == 0 {
                        "GitHub aramasında uygun .schem/.litematic/.nbt dosyası bulunamadı.".into()
                    } else {
                        format!("GitHub API: {n} açık şematik bulundu.")
                    };
                }
                Err(err) => {
                    s.status_line = format!("GitHub API hatası: {err}");
                }
            }
        }
    });

    "[DYTON+] GitHub açık şematik araması arka planda başlatıldı.".into()
}

/// Downloads a remote catalog entry (`GitHub` or `Index`) asynchronously, validates its NBT/JSON structure,
/// caches it in `~/.local/share/horizon/schematics/cache/`, and updates its size & block count.
pub fn download_entry_async(entry_idx: usize) -> String {
    ensure_initialized();
    let (title, url) = {
        let Ok(mut s) = rt().lock() else {
            return "[DYTON+] Katalog kilidi alınamadı.".into();
        };
        if s.busy {
            return "[DYTON+] Arka plan indirmesi zaten sürüyor.".into();
        }
        let Some(e) = s.entries.get(entry_idx) else {
            return "[DYTON+] Geçersiz katalog öğesi.".into();
        };
        if e.local_path.is_some() || e.source == SourceKind::Builtin {
            return format!("[DYTON+] '{}' zaten yerel olarak hazır.", e.title);
        }
        let Some(u) = e.download_url.clone() else {
            return "[DYTON+] Bu öğenin indirme adresi yok.".into();
        };
        let t = e.title.clone();
        s.busy = true;
        s.status_line = format!("İndiriliyor: {t}...");
        (t, u)
    };

    let ret_msg = format!("[DYTON+] '{title}' arka planda indiriliyor...");
    std::thread::spawn(move || {
        let outcome: Result<(PathBuf, [i32; 3], usize), String> = (|| {
            let bytes = curl_get_bytes(&url, 16 * 1024 * 1024)?;
            let decoded = decode_schematic_bytes(&title, &bytes)?;
            let raw_fname = url.rsplit('/').next().unwrap_or(&title);
            let mut safe = sanitize_cache_filename(raw_fname);
            let low = safe.to_ascii_lowercase();
            if !(low.ends_with(".schem")
                || low.ends_with(".litematic")
                || low.ends_with(".nbt")
                || low.ends_with(".json"))
            {
                safe.push_str(".schem");
            }
            let dest = ensure_schematics_dir().join("cache").join(safe);
            std::fs::write(&dest, &bytes).map_err(|e| format!("Önbellek yazma hatası: {e}"))?;
            Ok((dest, decoded.size, decoded.blocks.len()))
        })();

        if let Ok(mut s) = rt().lock() {
            s.busy = false;
            match outcome {
                Ok((path, size, count)) => {
                    if let Some(e) = s.entries.get_mut(entry_idx) {
                        e.local_path = Some(path);
                        e.size = size;
                        e.block_count = count;
                    }
                    s.status_line = format!("İndirildi ve doğrulandı: {title} ({count} blok).");
                }
                Err(err) => {
                    s.status_line = format!("İndirme başarısız ({title}): {err}");
                }
            }
        }
    });

    ret_msg
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_eight_builtin_farms_build_cleanly_and_order_fluids_safely() {
        assert_eq!(BUILTINS.len(), 8);
        for spec in BUILTINS {
            let data = (spec.build)();
            assert!(!data.blocks.is_empty(), "{} empty", spec.id);
            assert!(data.size[0] >= 4 && data.size[1] >= 2 && data.size[2] >= 3);
            // Verify Pass 0 walls always come before Pass 1 fluids, and Pass 1 fluids before Pass 2 crops/redstone!
            let mut max_pass_seen = 0u8;
            for b in &data.blocks {
                assert!(b.block.starts_with("minecraft:"));
                let p = b.placement_pass();
                assert!(p >= max_pass_seen, "{} pass regression on {}", spec.id, b.block);
                max_pass_seen = p;
            }
        }
    }

    #[test]
    fn url_and_filename_security_guards() {
        assert!(validate_https_url("https://raw.githubusercontent.com/u/r/main/farm.litematic").is_ok());
        assert!(validate_https_url("http://insecure.example.com/a.schem").is_err());
        assert!(validate_https_url("file:///etc/passwd").is_err());
        assert!(validate_https_url("-o /tmp/pwn https://example.com").is_err());
        assert!(validate_https_url("https://example.com/a b.schem").is_err());
        assert_eq!(sanitize_cache_filename("../../etc/passwd"), "etc_passwd");
    }

    #[test]
    fn github_tree_and_curated_index_parsers() {
        let tree = r#"{
          "tree": [
            {"path": "README.md", "type": "blob", "size": 120},
            {"path": "farms/iron_farm.litematic", "type": "blob", "size": 4096},
            {"path": "redstone/sorter.schem", "type": "blob", "size": 2048}
          ]
        }"#;
        let entries = parse_github_tree_entries("alice/mc-farms", "main", "MIT", tree, "iron");
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].title, "iron_farm.litematic");
        assert_eq!(
            entries[0].download_url.as_deref(),
            Some("https://raw.githubusercontent.com/alice/mc-farms/main/farms/iron_farm.litematic")
        );

        let idx_json = r#"{
          "entries": [
            {"title": "Gold Farm", "category": "Farm", "author": "Bob", "license": "CC0", "url": "https://example.org/gold.schem", "blocks": 350},
            {"title": "Bad", "url": "http://bad.org/x.schem"}
          ]
        }"#;
        let parsed = parse_curated_index_json(idx_json);
        assert_eq!(parsed.len(), 1);
        assert_eq!(parsed[0].title, "Gold Farm");
        assert_eq!(parsed[0].block_count, 350);
    }
}
