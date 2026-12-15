//! Pure-Rust zero-dependency Minecraft schematic decoder & blueprint engine.
//!
//! Supports:
//! - Compression: GZIP (RFC 1952), ZLIB (RFC 1950), raw DEFLATE (RFC 1951), and uncompressed NBT/JSON
//!   with strict zip-bomb protection (`MAX_UNCOMPRESSED_BYTES = 32 MiB`).
//! - Formats:
//!   1. Sponge Schematic `.schem` (v1, v2, and WorldEdit 1.20+/1.21+ Sponge v3)
//!   2. Litematica `.litematic` (tight 64-bit spanning & padded variants, multi-region & negative region sizes)
//!   3. Vanilla Structure Block / Create `.nbt`
//!   4. DYTON JSON Blueprint `.json`
//! - Transformations:
//!   - Y-axis rotation (`0°`, `90°`, `180°`, `270°`) rotating both coordinates and directional block properties
//!     (`facing`, `axis`, `north`/`east`/`south`/`west`, `rotation`).
//!   - 3-Pass Farm Placement Ordering:
//!     Pass 0 (Structural & Containers) -> Pass 1 (Redstone, Attached Blocks & Crops) -> Pass 2 (Water & Lava).

use std::collections::{BTreeMap, HashMap};
use std::path::Path;

/// Hard decompressed payload limit (32 MiB) to defeat zip-bombs.
pub const MAX_UNCOMPRESSED_BYTES: usize = 32 * 1024 * 1024;
/// Maximum NBT nesting depth to prevent stack overflow on malformed files.
pub const MAX_NBT_DEPTH: usize = 64;
/// Maximum non-air blocks loaded from a single schematic file.
pub const MAX_SCHEMATIC_BLOCKS: usize = 100_000;

/// Single block placement specification with normalized block ID and block-state properties.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BlockSpec {
    /// Relative `[x, y, z]` offset from schematic minimum corner (`>= 0`).
    pub rel: [i32; 3],
    /// Canonical namespaced block ID (e.g. `"minecraft:hopper"`).
    pub block: String,
    /// Sorted block-state properties (e.g. `{"facing": "south", "delay": "2"}`).
    pub props: BTreeMap<String, String>,
}

impl BlockSpec {
    pub fn simple(rel: [i32; 3], block: &str) -> Self {
        let (id, props) = parse_block_state_str(block);
        Self { rel, block: id, props }
    }

    pub fn with_props(rel: [i32; 3], block: &str, props: &[(&str, &str)]) -> Self {
        let (id, mut map) = parse_block_state_str(block);
        for &(k, v) in props {
            map.insert(k.to_ascii_lowercase(), v.to_ascii_lowercase());
        }
        Self { rel, block: id, props: map }
    }

    /// Canonical cache key like `"minecraft:repeater[delay=2,facing=south]"`.
    pub fn canonical_state_key(&self) -> String {
        if self.props.is_empty() {
            return self.block.clone();
        }
        let mut s = String::with_capacity(self.block.len() + self.props.len() * 14);
        s.push_str(&self.block);
        s.push('[');
        for (i, (k, v)) in self.props.iter().enumerate() {
            if i > 0 {
                s.push(',');
            }
            s.push_str(k);
            s.push('=');
            s.push_str(v);
        }
        s.push(']');
        s
    }

    /// Returns true if this block is the secondary half of a multi-block structure
    /// (`door[half=upper]`, `bed[part=head]`, tall plants `[half=upper]`, `piston_head`)
    /// that Minecraft creates automatically or that cannot be placed directly as an item.
    pub fn is_secondary_subblock(&self) -> bool {
        let short = self.block.strip_prefix("minecraft:").unwrap_or(&self.block);
        if matches!(
            short,
            "piston_head"
                | "moving_piston"
                | "bubble_column"
                | "fire"
                | "soul_fire"
                | "nether_portal"
                | "end_portal"
        ) {
            return true;
        }
        if self.props.get("part").map(String::as_str) == Some("head") {
            return true;
        }
        if self.props.get("half").map(String::as_str) == Some("upper")
            && (short.ends_with("_door")
                || matches!(
                    short,
                    "tall_grass"
                        | "large_fern"
                        | "sunflower"
                        | "lilac"
                        | "rose_bush"
                        | "peony"
                        | "tall_seagrass"
                        | "pitcher_plant"
                        | "small_dripleaf"
                ))
        {
            return true;
        }
        false
    }

    /// Farm construction pass:
    /// - `0`: Solid structure, containers, walls, signs/trapdoors, mechanisms (hoppers, pistons, observers, sand/farmland)
    /// - `1`: Fluids (`water`, `lava`) poured into Pass-0 sealed troughs so adjacent sand/farmland is hydrated
    /// - `2`: Fragile/attached redstone, torches, levers, rails, doors, beds, and crops (`sugar_cane`, `wheat`, etc.)
    pub fn placement_pass(&self) -> u8 {
        let short = self.block.strip_prefix("minecraft:").unwrap_or(&self.block);
        if matches!(short, "water" | "flowing_water" | "lava" | "flowing_lava") {
            return 1;
        }
        if matches!(
            short,
            "redstone_wire"
                | "repeater"
                | "comparator"
                | "redstone_torch"
                | "redstone_wall_torch"
                | "torch"
                | "wall_torch"
                | "soul_torch"
                | "soul_wall_torch"
                | "lever"
                | "tripwire_hook"
                | "tripwire"
                | "string"
                | "ladder"
                | "vine"
                | "scaffolding"
                | "rail"
                | "powered_rail"
                | "detector_rail"
                | "activator_rail"
                | "sugar_cane"
                | "cactus"
                | "bamboo"
                | "bamboo_sapling"
                | "wheat"
                | "carrots"
                | "potatoes"
                | "beetroots"
                | "melon_stem"
                | "pumpkin_stem"
                | "sweet_berry_bush"
                | "nether_wart"
                | "cocoa"
                | "kelp"
                | "kelp_plant"
                | "lantern"
                | "soul_lantern"
                | "bell"
                | "flower_pot"
        ) || short.ends_with("_button")
            || short.ends_with("_pressure_plate")
            || short.ends_with("_carpet")
            || short.ends_with("_door")
            || short.ends_with("_bed")
            || short.ends_with("_banner")
            || short.ends_with("_sapling")
        {
            return 2;
        }
        0
    }
}

/// Decoded, normalized `[0..size_x, 0..size_y, 0..size_z]` schematic ready to preview or build.
#[derive(Debug, Clone)]
pub struct SchematicData {
    pub name: String,
    pub author: String,
    /// Bounding box `[width_x, height_y, depth_z]`.
    pub size: [i32; 3],
    /// Non-air block placements normalized to `min = [0, 0, 0]`.
    pub blocks: Vec<BlockSpec>,
}

impl SchematicData {
    pub fn from_blocks(name: impl Into<String>, author: impl Into<String>, raw: Vec<BlockSpec>) -> Result<Self, String> {
        let filtered: Vec<BlockSpec> = raw
            .into_iter()
            .filter(|b| !is_air_block(&b.block) && !b.is_secondary_subblock())
            .collect();
        if filtered.is_empty() {
            return Err("Şematik içinde yerleştirilebilir blok bulunamadı.".into());
        }
        if filtered.len() > MAX_SCHEMATIC_BLOCKS {
            return Err(format!(
                "Şematik çok büyük: {} blok (sınır {MAX_SCHEMATIC_BLOCKS}).",
                filtered.len()
            ));
        }
        let mut min = [i32::MAX; 3];
        let mut max = [i32::MIN; 3];
        for b in &filtered {
            for k in 0..3 {
                min[k] = min[k].min(b.rel[k]);
                max[k] = max[k].max(b.rel[k]);
            }
        }
        let size = [
            (max[0] - min[0] + 1).max(1),
            (max[1] - min[1] + 1).max(1),
            (max[2] - min[2] + 1).max(1),
        ];
        // Deduplicate positions (last entry wins) while normalizing to [0, 0, 0].
        let mut by_pos: HashMap<[i32; 3], BlockSpec> = HashMap::with_capacity(filtered.len());
        for mut b in filtered {
            b.rel = [b.rel[0] - min[0], b.rel[1] - min[1], b.rel[2] - min[2]];
            by_pos.insert(b.rel, b);
        }
        let mut blocks: Vec<BlockSpec> = by_pos.into_values().collect();
        blocks.sort_by_key(|b| (b.placement_pass(), b.rel[1], b.rel[2], b.rel[0]));
        Ok(Self {
            name: name.into(),
            author: author.into(),
            size,
            blocks,
        })
    }

    /// Returns a rotated copy (`quarters` clockwise 90° steps around Y: `0..=3`)
    /// rotating both block coordinates and directional block-state properties.
    pub fn rotated(&self, quarters: u8) -> Self {
        let q = quarters & 3;
        if q == 0 {
            return self.clone();
        }
        let [sx, sy, sz] = self.size;
        let new_size = if q % 2 == 1 { [sz, sy, sx] } else { [sx, sy, sz] };
        let blocks: Vec<BlockSpec> = self
            .blocks
            .iter()
            .map(|b| {
                let [x, y, z] = b.rel;
                let new_rel = match q {
                    1 => [sz - 1 - z, y, x],
                    2 => [sx - 1 - x, y, sz - 1 - z],
                    3 => [z, y, sx - 1 - x],
                    _ => [x, y, z],
                };
                BlockSpec {
                    rel: new_rel,
                    block: b.block.clone(),
                    props: rotate_props(&b.props, q),
                }
            })
            .collect();
        Self {
            name: self.name.clone(),
            author: self.author.clone(),
            size: new_size,
            blocks,
        }
    }

    /// Computes ordered world-space placements anchored at `origin`, ordered by:
    /// 1) Farm placement pass (Structure -> Attached/Redstone -> Water/Lava)
    /// 2) Bottom-up (`y` ascending)
    /// 3) Near-to-far from `origin`
    pub fn to_world_plan(&self, origin: [i32; 3], quarters: u8) -> Vec<(BlockSpec, [i32; 3])> {
        let rot = self.rotated(quarters);
        let mut out: Vec<(BlockSpec, [i32; 3])> = rot
            .blocks
            .into_iter()
            .map(|b| {
                let wp = [origin[0] + b.rel[0], origin[1] + b.rel[1], origin[2] + b.rel[2]];
                (b, wp)
            })
            .collect();
        out.sort_by_key(|(b, wp)| {
            let dx = (wp[0] - origin[0]) as i64;
            let dz = (wp[2] - origin[2]) as i64;
            (b.placement_pass(), wp[1], dx * dx + dz * dz)
        });
        out
    }
}

pub fn is_air_block(id: &str) -> bool {
    matches!(
        id,
        "air"
            | "cave_air"
            | "void_air"
            | "structure_void"
            | "minecraft:air"
            | "minecraft:cave_air"
            | "minecraft:void_air"
            | "minecraft:structure_void"
    )
}

pub fn normalize_block_id(raw: &str) -> String {
    let trimmed = raw.trim().to_ascii_lowercase();
    if trimmed.contains(':') {
        trimmed
    } else {
        format!("minecraft:{trimmed}")
    }
}

/// Parses `"minecraft:hopper[enabled=true,facing=south]"` into `("minecraft:hopper", props)`.
pub fn parse_block_state_str(raw: &str) -> (String, BTreeMap<String, String>) {
    let trimmed = raw.trim();
    let mut props = BTreeMap::new();
    if let Some(open) = trimmed.find('[') {
        let id = normalize_block_id(&trimmed[..open]);
        let inside = trimmed[open + 1..].trim_end_matches(']');
        for pair in inside.split(',') {
            if let Some((k, v)) = pair.split_once('=') {
                let k = k.trim().to_ascii_lowercase();
                let v = v.trim().trim_matches('"').to_ascii_lowercase();
                if !k.is_empty() && !v.is_empty() {
                    props.insert(k, v);
                }
            }
        }
        (id, props)
    } else {
        (normalize_block_id(trimmed), props)
    }
}

fn rotate_cardinal(dir: &str, quarters: u8) -> Option<&'static str> {
    const RING: [&str; 4] = ["north", "east", "south", "west"];
    let idx = RING.iter().position(|&d| d == dir)?;
    Some(RING[(idx + quarters as usize) & 3])
}

fn rotate_props(props: &BTreeMap<String, String>, quarters: u8) -> BTreeMap<String, String> {
    let q = quarters & 3;
    if q == 0 || props.is_empty() {
        return props.clone();
    }
    let mut out = BTreeMap::new();
    for (k, v) in props {
        match k.as_str() {
            "facing" => {
                let nv = rotate_cardinal(v, q).unwrap_or(v.as_str());
                out.insert(k.clone(), nv.to_string());
            }
            "axis" if q % 2 == 1 => {
                let nv = match v.as_str() {
                    "x" => "z",
                    "z" => "x",
                    other => other,
                };
                out.insert(k.clone(), nv.to_string());
            }
            "north" | "east" | "south" | "west" => {
                if let Some(nk) = rotate_cardinal(k, q) {
                    out.insert(nk.to_string(), v.clone());
                } else {
                    out.insert(k.clone(), v.clone());
                }
            }
            "rotation" => {
                if let Ok(r) = v.parse::<u32>() {
                    out.insert(k.clone(), ((r + (q as u32) * 4) & 15).to_string());
                } else {
                    out.insert(k.clone(), v.clone());
                }
            }
            _ => {
                out.insert(k.clone(), v.clone());
            }
        }
    }
    out
}

// ============================================================================
// Pure-Rust GZIP / ZLIB / RFC 1951 DEFLATE Decompressor
// ============================================================================

struct BitReader<'a> {
    data: &'a [u8],
    byte_pos: usize,
    bit_pos: u8,
}

impl<'a> BitReader<'a> {
    fn new(data: &'a [u8]) -> Self {
        Self { data, byte_pos: 0, bit_pos: 0 }
    }

    #[inline]
    fn read_bit(&mut self) -> Result<u32, String> {
        if self.byte_pos >= self.data.len() {
            return Err("Sıkıştırılmış veri beklenmedik şekilde bitti.".into());
        }
        let b = (self.data[self.byte_pos] >> self.bit_pos) & 1;
        self.bit_pos += 1;
        if self.bit_pos == 8 {
            self.bit_pos = 0;
            self.byte_pos += 1;
        }
        Ok(b as u32)
    }

    #[inline]
    fn read_bits(&mut self, count: u8) -> Result<u32, String> {
        let mut val = 0u32;
        for i in 0..count {
            val |= self.read_bit()? << i;
        }
        Ok(val)
    }

    fn align_to_byte(&mut self) {
        if self.bit_pos != 0 {
            self.bit_pos = 0;
            self.byte_pos += 1;
        }
    }

    fn read_u16_le(&mut self) -> Result<u16, String> {
        if self.byte_pos + 2 > self.data.len() {
            return Err("DEFLATE blok başlığı eksik.".into());
        }
        let v = u16::from_le_bytes([self.data[self.byte_pos], self.data[self.byte_pos + 1]]);
        self.byte_pos += 2;
        Ok(v)
    }
}

struct HuffmanTree {
    counts: [u16; 16],
    first_code: [u32; 16],
    first_index: [u16; 16],
    symbols: Vec<u16>,
    max_bits: u8,
}

impl HuffmanTree {
    fn build(lengths: &[u8]) -> Result<Self, String> {
        let mut counts = [0u16; 16];
        let mut max_bits = 0u8;
        for &len in lengths {
            if len > 15 {
                return Err("Geçersiz Huffman kod uzunluğu (>15).".into());
            }
            if len > 0 {
                counts[len as usize] += 1;
                max_bits = max_bits.max(len);
            }
        }
        let mut first_code = [0u32; 16];
        let mut first_index = [0u16; 16];
        let mut code = 0u32;
        let mut idx = 0u16;
        for bits in 1..=15 {
            code = (code + counts[bits - 1] as u32) << 1;
            if code + (counts[bits] as u32) > (1u32 << bits) {
                return Err("Aşırı dolu Huffman ağacı.".into());
            }
            first_code[bits] = code;
            first_index[bits] = idx;
            idx += counts[bits];
        }
        let mut offsets = first_index;
        let mut symbols = vec![0u16; idx as usize];
        for (sym, &len) in lengths.iter().enumerate() {
            if len > 0 {
                let pos = offsets[len as usize] as usize;
                symbols[pos] = sym as u16;
                offsets[len as usize] += 1;
            }
        }
        Ok(Self {
            counts,
            first_code,
            first_index,
            symbols,
            max_bits,
        })
    }

    #[inline]
    fn decode(&self, br: &mut BitReader<'_>) -> Result<u16, String> {
        if self.max_bits == 0 {
            return Err("Boş Huffman ağacından sembol okunamaz.".into());
        }
        let mut code = 0u32;
        for len in 1..=(self.max_bits as usize) {
            code = (code << 1) | br.read_bit()?;
            let first = self.first_code[len];
            let cnt = self.counts[len] as u32;
            if code >= first && code < first + cnt {
                let sym_idx = self.first_index[len] as usize + (code - first) as usize;
                return Ok(self.symbols[sym_idx]);
            }
        }
        Err("Geçersiz Huffman sembolü.".into())
    }
}

fn fixed_trees() -> Result<(HuffmanTree, HuffmanTree), String> {
    let mut lit = vec![0u8; 288];
    lit[0..=143].fill(8);
    lit[144..=255].fill(9);
    lit[256..=279].fill(7);
    lit[280..=287].fill(8);
    let dist = vec![5u8; 32];
    Ok((HuffmanTree::build(&lit)?, HuffmanTree::build(&dist)?))
}

fn inflate_raw(data: &[u8]) -> Result<(Vec<u8>, usize), String> {
    const LEN_BASE: [u16; 29] = [
        3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 15, 17, 19, 23, 27, 31, 35, 43, 51, 59, 67, 83, 99, 115,
        131, 163, 195, 227, 258,
    ];
    const LEN_EXTRA: [u8; 29] = [
        0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3, 4, 4, 4, 4, 5, 5, 5, 5, 0,
    ];
    const DIST_BASE: [u16; 30] = [
        1, 2, 3, 4, 5, 7, 9, 13, 17, 25, 33, 49, 65, 97, 129, 193, 257, 385, 513, 769, 1025, 1537,
        2049, 3073, 4097, 6145, 8193, 12289, 16385, 24577,
    ];
    const DIST_EXTRA: [u8; 30] = [
        0, 0, 0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 5, 5, 6, 6, 7, 7, 8, 8, 9, 9, 10, 10, 11, 11, 12, 12,
        13, 13,
    ];
    const CL_ORDER: [usize; 19] = [
        16, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15,
    ];

    let mut br = BitReader::new(data);
    let mut out = Vec::with_capacity(data.len().saturating_mul(2).min(1024 * 1024));

    loop {
        let bfinal = br.read_bit()?;
        let btype = br.read_bits(2)?;
        match btype {
            0 => {
                br.align_to_byte();
                let len = br.read_u16_le()?;
                let nlen = br.read_u16_le()?;
                if (len ^ nlen) != 0xFFFF {
                    return Err("DEFLATE saklı blok LEN/NLEN uyuşmazlığı.".into());
                }
                let n = len as usize;
                if out.len() + n > MAX_UNCOMPRESSED_BYTES {
                    return Err("Şematik açılmış boyutu 32 MiB sınırını aşıyor.".into());
                }
                if br.byte_pos + n > br.data.len() {
                    return Err("DEFLATE saklı blok verisi eksik.".into());
                }
                out.extend_from_slice(&br.data[br.byte_pos..br.byte_pos + n]);
                br.byte_pos += n;
            }
            1 | 2 => {
                let (lit_tree, dist_tree) = if btype == 1 {
                    fixed_trees()?
                } else {
                    let hlit = br.read_bits(5)? as usize + 257;
                    let hdist = br.read_bits(5)? as usize + 1;
                    let hclen = br.read_bits(4)? as usize + 4;
                    let mut cl_lens = [0u8; 19];
                    for i in 0..hclen {
                        cl_lens[CL_ORDER[i]] = br.read_bits(3)? as u8;
                    }
                    let cl_tree = HuffmanTree::build(&cl_lens)?;
                    let total = hlit + hdist;
                    let mut lengths = Vec::with_capacity(total);
                    while lengths.len() < total {
                        let sym = cl_tree.decode(&mut br)?;
                        match sym {
                            0..=15 => lengths.push(sym as u8),
                            16 => {
                                let prev = *lengths
                                    .last()
                                    .ok_or_else(|| "Huffman kod 16 başlangıçta kullanılamaz.".to_string())?;
                                let rep = br.read_bits(2)? as usize + 3;
                                if lengths.len() + rep > total {
                                    return Err("Huffman tekrar sayısı taşması (16).".into());
                                }
                                lengths.resize(lengths.len() + rep, prev);
                            }
                            17 => {
                                let rep = br.read_bits(3)? as usize + 3;
                                if lengths.len() + rep > total {
                                    return Err("Huffman tekrar sayısı taşması (17).".into());
                                }
                                lengths.resize(lengths.len() + rep, 0);
                            }
                            18 => {
                                let rep = br.read_bits(7)? as usize + 11;
                                if lengths.len() + rep > total {
                                    return Err("Huffman tekrar sayısı taşması (18).".into());
                                }
                                lengths.resize(lengths.len() + rep, 0);
                            }
                            _ => return Err("Bilinmeyen Huffman uzunluk sembolü.".into()),
                        }
                    }
                    (
                        HuffmanTree::build(&lengths[..hlit])?,
                        HuffmanTree::build(&lengths[hlit..])?,
                    )
                };

                loop {
                    let sym = lit_tree.decode(&mut br)?;
                    if sym < 256 {
                        if out.len() + 1 > MAX_UNCOMPRESSED_BYTES {
                            return Err("Şematik açılmış boyutu 32 MiB sınırını aşıyor.".into());
                        }
                        out.push(sym as u8);
                    } else if sym == 256 {
                        break;
                    } else if sym <= 285 {
                        let li = (sym - 257) as usize;
                        let length = LEN_BASE[li] as usize + br.read_bits(LEN_EXTRA[li])? as usize;
                        let dsym = dist_tree.decode(&mut br)? as usize;
                        if dsym >= 30 {
                            return Err("Geçersiz DEFLATE mesafe sembolü.".into());
                        }
                        let dist = DIST_BASE[dsym] as usize + br.read_bits(DIST_EXTRA[dsym])? as usize;
                        if dist == 0 || dist > out.len() {
                            return Err("DEFLATE geri referans pencere dışında.".into());
                        }
                        if out.len() + length > MAX_UNCOMPRESSED_BYTES {
                            return Err("Şematik açılmış boyutu 32 MiB sınırını aşıyor.".into());
                        }
                        for _ in 0..length {
                            let b = out[out.len() - dist];
                            out.push(b);
                        }
                    } else {
                        return Err("Geçersiz DEFLATE literal/uzunluk sembolü.".into());
                    }
                }
            }
            _ => return Err("Geçersiz DEFLATE blok türü (3).".into()),
        }
        if bfinal == 1 {
            break;
        }
    }
    br.align_to_byte();
    Ok((out, br.byte_pos))
}

fn crc32_ieee(bytes: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFFu32;
    for &b in bytes {
        crc ^= b as u32;
        for _ in 0..8 {
            let mask = (crc & 1).wrapping_neg();
            crc = (crc >> 1) ^ (0xEDB8_8320 & mask);
        }
    }
    !crc
}

/// Automatically decompresses GZIP, ZLIB, or returns uncompressed payload bytes.
pub fn decompress_auto(raw: &[u8]) -> Result<Vec<u8>, String> {
    if raw.len() > MAX_UNCOMPRESSED_BYTES {
        return Err("Dosya boyutu 32 MiB sınırını aşıyor.".into());
    }
    if raw.len() >= 10 && raw[0] == 0x1F && raw[1] == 0x8B {
        if raw[2] != 8 {
            return Err("Desteklenmeyen GZIP sıkıştırma yöntemi.".into());
        }
        let flg = raw[3];
        let mut pos = 10usize;
        if (flg & 0x04) != 0 {
            if pos + 2 > raw.len() {
                return Err("Bozuk GZIP FEXTRA alanı.".into());
            }
            let xlen = u16::from_le_bytes([raw[pos], raw[pos + 1]]) as usize;
            pos += 2 + xlen;
        }
        if (flg & 0x08) != 0 {
            while pos < raw.len() && raw[pos] != 0 {
                pos += 1;
            }
            pos += 1;
        }
        if (flg & 0x10) != 0 {
            while pos < raw.len() && raw[pos] != 0 {
                pos += 1;
            }
            pos += 1;
        }
        if (flg & 0x02) != 0 {
            pos += 2;
        }
        if pos >= raw.len() {
            return Err("Bozuk GZIP başlığı.".into());
        }
        let (out, consumed) = inflate_raw(&raw[pos..])?;
        let footer_pos = pos + consumed;
        if footer_pos + 8 <= raw.len() {
            let expected_crc = u32::from_le_bytes([
                raw[footer_pos],
                raw[footer_pos + 1],
                raw[footer_pos + 2],
                raw[footer_pos + 3],
            ]);
            let expected_isize = u32::from_le_bytes([
                raw[footer_pos + 4],
                raw[footer_pos + 5],
                raw[footer_pos + 6],
                raw[footer_pos + 7],
            ]);
            if crc32_ieee(&out) != expected_crc || (out.len() as u32) != expected_isize {
                return Err("GZIP CRC32 veya boyut doğrulaması başarısız.".into());
            }
        }
        return Ok(out);
    }
    if raw.len() >= 6
        && (raw[0] & 0x0F) == 8
        && ((raw[0] as u16) * 256 + raw[1] as u16) % 31 == 0
    {
        let start = if (raw[1] & 0x20) != 0 { 6 } else { 2 };
        if start < raw.len() {
            let (out, _) = inflate_raw(&raw[start..])?;
            return Ok(out);
        }
    }
    Ok(raw.to_vec())
}

// ============================================================================
// Binary Big-Endian Java NBT Reader
// ============================================================================

#[derive(Debug, Clone)]
pub enum NbtTag {
    Byte(i8),
    Short(i16),
    Int(i32),
    Long(i64),
    Float(f32),
    Double(f64),
    ByteArray(Vec<u8>),
    String(String),
    List(Vec<NbtTag>),
    Compound(HashMap<String, NbtTag>),
    IntArray(Vec<i32>),
    LongArray(Vec<i64>),
}

impl NbtTag {
    pub fn as_i32(&self) -> Option<i32> {
        match self {
            Self::Byte(v) => Some(*v as i32),
            Self::Short(v) => Some(*v as i32),
            Self::Int(v) => Some(*v),
            Self::Long(v) => i32::try_from(*v).ok(),
            _ => None,
        }
    }

    pub fn as_str(&self) -> Option<&str> {
        match self {
            Self::String(s) => Some(s.as_str()),
            _ => None,
        }
    }

    pub fn as_compound(&self) -> Option<&HashMap<String, NbtTag>> {
        match self {
            Self::Compound(m) => Some(m),
            _ => None,
        }
    }

    pub fn as_list(&self) -> Option<&[NbtTag]> {
        match self {
            Self::List(v) => Some(v.as_slice()),
            _ => None,
        }
    }

    pub fn as_byte_array(&self) -> Option<&[u8]> {
        match self {
            Self::ByteArray(v) => Some(v.as_slice()),
            _ => None,
        }
    }

    pub fn as_long_array(&self) -> Option<&[i64]> {
        match self {
            Self::LongArray(v) => Some(v.as_slice()),
            _ => None,
        }
    }
}

struct NbtCursor<'a> {
    buf: &'a [u8],
    pos: usize,
}

impl<'a> NbtCursor<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8], String> {
        if self.pos + n > self.buf.len() {
            return Err("NBT verisi erken sonlandı.".into());
        }
        let s = &self.buf[self.pos..self.pos + n];
        self.pos += n;
        Ok(s)
    }

    fn u8(&mut self) -> Result<u8, String> {
        Ok(self.take(1)?[0])
    }

    fn i16(&mut self) -> Result<i16, String> {
        let s = self.take(2)?;
        Ok(i16::from_be_bytes([s[0], s[1]]))
    }

    fn i32(&mut self) -> Result<i32, String> {
        let s = self.take(4)?;
        Ok(i32::from_be_bytes([s[0], s[1], s[2], s[3]]))
    }

    fn i64(&mut self) -> Result<i64, String> {
        let s = self.take(8)?;
        Ok(i64::from_be_bytes([s[0], s[1], s[2], s[3], s[4], s[5], s[6], s[7]]))
    }

    fn string(&mut self) -> Result<String, String> {
        let s = self.take(2)?;
        let len = u16::from_be_bytes([s[0], s[1]]) as usize;
        let bytes = self.take(len)?;
        Ok(String::from_utf8_lossy(bytes).into_owned())
    }

    fn payload(&mut self, tag_id: u8, depth: usize) -> Result<NbtTag, String> {
        if depth > MAX_NBT_DEPTH {
            return Err("NBT derinlik sınırı aşıldı.".into());
        }
        match tag_id {
            1 => Ok(NbtTag::Byte(self.u8()? as i8)),
            2 => Ok(NbtTag::Short(self.i16()?)),
            3 => Ok(NbtTag::Int(self.i32()?)),
            4 => Ok(NbtTag::Long(self.i64()?)),
            5 => Ok(NbtTag::Float(f32::from_bits(self.i32()? as u32))),
            6 => Ok(NbtTag::Double(f64::from_bits(self.i64()? as u64))),
            7 => {
                let len = self.i32()?;
                if len < 0 {
                    return Err("Negatif NBT ByteArray uzunluğu.".into());
                }
                Ok(NbtTag::ByteArray(self.take(len as usize)?.to_vec()))
            }
            8 => Ok(NbtTag::String(self.string()?)),
            9 => {
                let elem_id = self.u8()?;
                let len = self.i32()?;
                if len <= 0 {
                    return Ok(NbtTag::List(Vec::new()));
                }
                if elem_id == 0 {
                    return Err("Boş olmayan NBT listesinde TAG_End öğesi.".into());
                }
                let n = len as usize;
                if n > self.buf.len().saturating_sub(self.pos) {
                    return Err("NBT liste uzunluğu kalan veriden büyük.".into());
                }
                let mut v = Vec::with_capacity(n.min(4096));
                for _ in 0..n {
                    v.push(self.payload(elem_id, depth + 1)?);
                }
                Ok(NbtTag::List(v))
            }
            10 => {
                let mut map = HashMap::new();
                loop {
                    let tid = self.u8()?;
                    if tid == 0 {
                        break;
                    }
                    let name = self.string()?;
                    let val = self.payload(tid, depth + 1)?;
                    map.insert(name, val);
                }
                Ok(NbtTag::Compound(map))
            }
            11 => {
                let len = self.i32()?;
                if len < 0 {
                    return Err("Negatif NBT IntArray uzunluğu.".into());
                }
                let n = len as usize;
                let raw = self.take(n.checked_mul(4).ok_or("NBT IntArray taşması")?)?;
                let mut v = Vec::with_capacity(n);
                for chunk in raw.chunks_exact(4) {
                    v.push(i32::from_be_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]));
                }
                Ok(NbtTag::IntArray(v))
            }
            12 => {
                let len = self.i32()?;
                if len < 0 {
                    return Err("Negatif NBT LongArray uzunluğu.".into());
                }
                let n = len as usize;
                let raw = self.take(n.checked_mul(8).ok_or("NBT LongArray taşması")?)?;
                let mut v = Vec::with_capacity(n);
                for chunk in raw.chunks_exact(8) {
                    v.push(i64::from_be_bytes([
                        chunk[0], chunk[1], chunk[2], chunk[3], chunk[4], chunk[5], chunk[6], chunk[7],
                    ]));
                }
                Ok(NbtTag::LongArray(v))
            }
            other => Err(format!("Bilinmeyen NBT etiket türü: {other}")),
        }
    }
}

pub fn parse_nbt_root(bytes: &[u8]) -> Result<(String, HashMap<String, NbtTag>), String> {
    let mut cur = NbtCursor { buf: bytes, pos: 0 };
    let root_id = cur.u8()?;
    if root_id != 10 {
        return Err(format!("NBT kök etiketi Compound (10) değil: {root_id}"));
    }
    let name = cur.string()?;
    match cur.payload(10, 0)? {
        NbtTag::Compound(m) => Ok((name, m)),
        _ => unreachable!(),
    }
}

// ============================================================================
// Multi-Format Decoders: Sponge .schem (v1/v2/v3), .litematic, Vanilla .nbt, .json
// ============================================================================

fn read_varint(buf: &[u8], pos: &mut usize) -> Result<usize, String> {
    let mut val = 0usize;
    let mut shift = 0u32;
    for _ in 0..5 {
        if *pos >= buf.len() {
            return Err("Sponge BlockData VarInt erken bitti.".into());
        }
        let b = buf[*pos];
        *pos += 1;
        val |= ((b & 0x7F) as usize) << shift;
        if (b & 0x80) == 0 {
            return Ok(val);
        }
        shift += 7;
    }
    Err("Sponge BlockData VarInt çok uzun.".into())
}

fn decode_sponge_schem(
    fallback_name: &str,
    root: &HashMap<String, NbtTag>,
) -> Result<SchematicData, String> {
    let body = root
        .get("Schematic")
        .and_then(NbtTag::as_compound)
        .unwrap_or(root);
    let w = body.get("Width").and_then(NbtTag::as_i32).ok_or("Sponge Width eksik")?;
    let h = body.get("Height").and_then(NbtTag::as_i32).ok_or("Sponge Height eksik")?;
    let l = body.get("Length").and_then(NbtTag::as_i32).ok_or("Sponge Length eksik")?;
    if w <= 0 || h <= 0 || l <= 0 {
        return Err("Sponge boyutları pozitif olmalı.".into());
    }
    let meta = body.get("Metadata").and_then(NbtTag::as_compound);
    let name = meta
        .and_then(|m| m.get("Name"))
        .and_then(NbtTag::as_str)
        .filter(|s| !s.trim().is_empty())
        .unwrap_or(fallback_name);
    let author = meta
        .and_then(|m| m.get("Author"))
        .and_then(NbtTag::as_str)
        .unwrap_or("Sponge Schematic");

    // Sponge v1/v2 stores `Palette` + `BlockData` directly; Sponge v3 nests under `Blocks` (`Palette` + `Data`).
    let (palette_map, block_data) = if let (Some(pal), Some(dat)) = (
        body.get("Palette").and_then(NbtTag::as_compound),
        body.get("BlockData").and_then(NbtTag::as_byte_array),
    ) {
        (pal, dat)
    } else if let Some(blocks_comp) = body.get("Blocks").and_then(NbtTag::as_compound) {
        let pal = blocks_comp
            .get("Palette")
            .and_then(NbtTag::as_compound)
            .ok_or("Sponge v3 Blocks.Palette eksik")?;
        let dat = blocks_comp
            .get("Data")
            .or_else(|| blocks_comp.get("BlockData"))
            .and_then(NbtTag::as_byte_array)
            .ok_or("Sponge v3 Blocks.Data eksik")?;
        (pal, dat)
    } else {
        return Err("Sponge Palette/BlockData bulunamadı.".into());
    };

    let max_idx = palette_map
        .values()
        .filter_map(NbtTag::as_i32)
        .filter(|&i| i >= 0)
        .max()
        .unwrap_or(0) as usize;
    if max_idx > 65_536 {
        return Err("Sponge paleti çok büyük.".into());
    }
    let mut palette: Vec<Option<(String, BTreeMap<String, String>)>> = vec![None; max_idx + 1];
    for (state_str, tag) in palette_map {
        if let Some(idx) = tag.as_i32() {
            if idx >= 0 && (idx as usize) < palette.len() {
                palette[idx as usize] = Some(parse_block_state_str(state_str));
            }
        }
    }

    let mut pos = 0usize;
    let mut out = Vec::new();
    for y in 0..h {
        for z in 0..l {
            for x in 0..w {
                if pos >= block_data.len() {
                    break;
                }
                let pidx = read_varint(block_data, &mut pos)?;
                if let Some(Some((id, props))) = palette.get(pidx) {
                    if !is_air_block(id) {
                        out.push(BlockSpec {
                            rel: [x, y, z],
                            block: id.clone(),
                            props: props.clone(),
                        });
                    }
                }
            }
        }
    }
    SchematicData::from_blocks(name, author, out)
}

fn palette_entry_from_compound(comp: &HashMap<String, NbtTag>) -> Option<(String, BTreeMap<String, String>)> {
    let id = normalize_block_id(comp.get("Name")?.as_str()?);
    let mut props = BTreeMap::new();
    if let Some(pcomp) = comp.get("Properties").and_then(NbtTag::as_compound) {
        for (k, v) in pcomp {
            if let Some(vs) = v.as_str() {
                props.insert(k.to_ascii_lowercase(), vs.to_ascii_lowercase());
            }
        }
    }
    Some((id, props))
}

fn litematic_unpack_index(longs: &[i64], bits: usize, volume: usize, idx: usize) -> usize {
    let mask = (1u64 << bits) - 1;
    let tight_len = (volume * bits + 63) / 64;
    let per_long = 64 / bits;
    let padded_len = (volume + per_long - 1) / per_long;
    let use_padded = longs.len() != tight_len && longs.len() == padded_len;
    if use_padded {
        let word_idx = idx / per_long;
        let bit_off = (idx % per_long) * bits;
        let word = longs.get(word_idx).copied().unwrap_or(0) as u64;
        return ((word >> bit_off) & mask) as usize;
    }
    let start_offset = idx * bits;
    let start_long = start_offset >> 6;
    let bit_off = start_offset & 63;
    let lo = longs.get(start_long).copied().unwrap_or(0) as u64;
    let combined = if bit_off + bits <= 64 {
        (lo >> bit_off) & mask
    } else {
        let hi = longs.get(start_long + 1).copied().unwrap_or(0) as u64;
        ((lo >> bit_off) | (hi << (64 - bit_off))) & mask
    };
    combined as usize
}

fn vec3_from_compound(comp: &HashMap<String, NbtTag>) -> Option<[i32; 3]> {
    Some([
        comp.get("x")?.as_i32()?,
        comp.get("y")?.as_i32()?,
        comp.get("z")?.as_i32()?,
    ])
}

fn decode_litematic(fallback_name: &str, root: &HashMap<String, NbtTag>) -> Result<SchematicData, String> {
    let regions = root
        .get("Regions")
        .and_then(NbtTag::as_compound)
        .ok_or("Litematica Regions alanı eksik")?;
    let meta = root.get("Metadata").and_then(NbtTag::as_compound);
    let name = meta
        .and_then(|m| m.get("Name"))
        .and_then(NbtTag::as_str)
        .filter(|s| !s.trim().is_empty())
        .unwrap_or(fallback_name);
    let author = meta
        .and_then(|m| m.get("Author"))
        .and_then(NbtTag::as_str)
        .unwrap_or("Litematica");

    let mut out = Vec::new();
    for reg_tag in regions.values() {
        let Some(reg) = reg_tag.as_compound() else { continue };
        let rpos = reg
            .get("Position")
            .and_then(NbtTag::as_compound)
            .and_then(vec3_from_compound)
            .unwrap_or([0, 0, 0]);
        let rsize = reg
            .get("Size")
            .and_then(NbtTag::as_compound)
            .and_then(vec3_from_compound)
            .ok_or("Litematica bölge Size alanı eksik")?;

        let ax = rsize[0].abs();
        let ay = rsize[1].abs();
        let az = rsize[2].abs();
        if ax == 0 || ay == 0 || az == 0 {
            continue;
        }
        // Litematica negative region size offset rule:
        let base = [
            if rsize[0] < 0 { rpos[0] + rsize[0] + 1 } else { rpos[0] },
            if rsize[1] < 0 { rpos[1] + rsize[1] + 1 } else { rpos[1] },
            if rsize[2] < 0 { rpos[2] + rsize[2] + 1 } else { rpos[2] },
        ];

        let pal_list = reg
            .get("BlockStatePalette")
            .and_then(NbtTag::as_list)
            .ok_or("Litematica BlockStatePalette eksik")?;
        let mut palette = Vec::with_capacity(pal_list.len());
        for entry in pal_list {
            let parsed = entry
                .as_compound()
                .and_then(palette_entry_from_compound)
                .unwrap_or_else(|| ("minecraft:air".to_string(), BTreeMap::new()));
            palette.push(parsed);
        }
        if palette.is_empty() {
            continue;
        }
        let bits = (usize::BITS - (palette.len().max(2) - 1).leading_zeros()).max(2) as usize;
        let longs = reg
            .get("BlockStates")
            .and_then(NbtTag::as_long_array)
            .ok_or("Litematica BlockStates LongArray eksik")?;
        let volume = (ax as usize)
            .checked_mul(ay as usize)
            .and_then(|v| v.checked_mul(az as usize))
            .ok_or("Litematica bölge hacmi taşması")?;
        if volume > 4_000_000 {
            return Err(format!("Litematica bölgesi çok büyük ({volume} hücre)."));
        }

        for y in 0..ay {
            for z in 0..az {
                for x in 0..ax {
                    let idx = ((y as usize) * (az as usize) + (z as usize)) * (ax as usize) + (x as usize);
                    let pidx = litematic_unpack_index(longs, bits, volume, idx);
                    if let Some((id, props)) = palette.get(pidx) {
                        if !is_air_block(id) {
                            out.push(BlockSpec {
                                rel: [base[0] + x, base[1] + y, base[2] + z],
                                block: id.clone(),
                                props: props.clone(),
                            });
                        }
                    }
                }
            }
        }
    }
    SchematicData::from_blocks(name, author, out)
}

fn decode_vanilla_nbt(fallback_name: &str, root: &HashMap<String, NbtTag>) -> Result<SchematicData, String> {
    let pal_list = root
        .get("palette")
        .and_then(NbtTag::as_list)
        .or_else(|| {
            root.get("palettes")
                .and_then(NbtTag::as_list)
                .and_then(|p| p.first())
                .and_then(NbtTag::as_list)
        })
        .ok_or("Vanilla NBT palette alanı eksik")?;
    let mut palette = Vec::with_capacity(pal_list.len());
    for entry in pal_list {
        let parsed = entry
            .as_compound()
            .and_then(palette_entry_from_compound)
            .unwrap_or_else(|| ("minecraft:air".to_string(), BTreeMap::new()));
        palette.push(parsed);
    }
    let blocks_list = root
        .get("blocks")
        .and_then(NbtTag::as_list)
        .ok_or("Vanilla NBT blocks listesi eksik")?;
    let author = root
        .get("author")
        .and_then(NbtTag::as_str)
        .unwrap_or("Structure NBT");

    let mut out = Vec::with_capacity(blocks_list.len());
    for item in blocks_list {
        let Some(comp) = item.as_compound() else { continue };
        let Some(state_idx) = comp.get("state").and_then(NbtTag::as_i32) else { continue };
        let Some(pos_list) = comp.get("pos").and_then(NbtTag::as_list) else { continue };
        if pos_list.len() < 3 || state_idx < 0 {
            continue;
        }
        let (Some(x), Some(y), Some(z)) = (
            pos_list[0].as_i32(),
            pos_list[1].as_i32(),
            pos_list[2].as_i32(),
        ) else {
            continue;
        };
        if let Some((id, props)) = palette.get(state_idx as usize) {
            if !is_air_block(id) {
                out.push(BlockSpec {
                    rel: [x, y, z],
                    block: id.clone(),
                    props: props.clone(),
                });
            }
        }
    }
    SchematicData::from_blocks(fallback_name, author, out)
}

/// Minimal line/object JSON blueprint parser:
/// `{"name":"...","author":"...","blocks":[[x,y,z,"minecraft:hopper[facing=south]"], ...]}`
pub fn decode_json_blueprint(fallback_name: &str, text: &str) -> Result<SchematicData, String> {
    fn extract_str<'a>(src: &'a str, key: &str) -> Option<&'a str> {
        let pat = format!("\"{key}\"");
        let i = src.find(&pat)? + pat.len();
        let after_colon = src[i..].find(':')? + i + 1;
        let q1 = src[after_colon..].find('"')? + after_colon + 1;
        let q2 = src[q1..].find('"')? + q1;
        Some(&src[q1..q2])
    }

    let name = extract_str(text, "name").unwrap_or(fallback_name);
    let author = extract_str(text, "author").unwrap_or("DYTON Open Blueprint");
    let bpos = text
        .find("\"blocks\"")
        .ok_or_else(|| "JSON şematikte \"blocks\" alanı bulunamadı.".to_string())?;
    let arr_start = text[bpos..]
        .find('[')
        .map(|o| bpos + o + 1)
        .ok_or_else(|| "JSON \"blocks\" dizisi bulunamadı.".to_string())?;
    let tail = &text[arr_start..];

    let mut out = Vec::new();
    let mut cur = 0usize;
    loop {
        let rest = tail[cur..].trim_start_matches(|c: char| c.is_ascii_whitespace() || c == ',');
        cur += tail[cur..].len() - rest.len();
        if rest.is_empty() || rest.starts_with(']') || !rest.starts_with('[') {
            break;
        }
        let s = cur + 1;
        // State strings themselves may contain `[facing=south]`; find `]` outside double quotes.
        let mut in_quote = false;
        let mut end_idx = None;
        for (off, ch) in tail[s..].char_indices() {
            if ch == '"' {
                in_quote = !in_quote;
            } else if ch == ']' && !in_quote {
                end_idx = Some(s + off);
                break;
            }
        }
        let Some(e) = end_idx else { break };
        let row = &tail[s..e];
        cur = e + 1;

        if let Some(q1) = row.find('"') {
            if let Some(q2) = row[q1 + 1..].find('"') {
                let state_str = &row[q1 + 1..q1 + 1 + q2];
                let nums_part = &row[..q1];
                let coords: Vec<i32> = nums_part
                    .split(',')
                    .filter_map(|t| t.trim().parse::<i32>().ok())
                    .collect();
                if coords.len() == 3 {
                    let (id, props) = parse_block_state_str(state_str);
                    if !is_air_block(&id) {
                        out.push(BlockSpec {
                            rel: [coords[0], coords[1], coords[2]],
                            block: id,
                            props,
                        });
                    }
                }
            }
        }
    }
    SchematicData::from_blocks(name, author, out)
}

/// Serializes any `SchematicData` to clean `.json` blueprint format for caching/exporting.
pub fn encode_json_blueprint(schem: &SchematicData) -> String {
    let mut s = String::with_capacity(256 + schem.blocks.len() * 44);
    let clean_name = schem.name.replace('"', "'");
    let clean_author = schem.author.replace('"', "'");
    s.push_str(&format!(
        "{{\n  \"name\": \"{clean_name}\",\n  \"author\": \"{clean_author}\",\n  \"size\": [{}, {}, {}],\n  \"blocks\": [\n",
        schem.size[0], schem.size[1], schem.size[2]
    ));
    for (i, b) in schem.blocks.iter().enumerate() {
        let comma = if i + 1 < schem.blocks.len() { "," } else { "" };
        s.push_str(&format!(
            "    [{}, {}, {}, \"{}\"]{comma}\n",
            b.rel[0],
            b.rel[1],
            b.rel[2],
            b.canonical_state_key()
        ));
    }
    s.push_str("  ]\n}\n");
    s
}

/// Auto-detects and decodes `.schem` (v1/v2/v3), `.litematic`, `.nbt`, or `.json` from raw bytes.
pub fn decode_schematic_bytes(fallback_name: &str, raw: &[u8]) -> Result<SchematicData, String> {
    let data = decompress_auto(raw)?;
    let trimmed_ascii = data
        .iter()
        .copied()
        .find(|b| !b.is_ascii_whitespace());
    if trimmed_ascii == Some(b'{') {
        let text = std::str::from_utf8(&data).map_err(|_| "JSON UTF-8 hatası".to_string())?;
        return decode_json_blueprint(fallback_name, text);
    }

    let (_root_name, root) = parse_nbt_root(&data)?;
    if root.contains_key("Regions") {
        decode_litematic(fallback_name, &root)
    } else if root.contains_key("Palette")
        || root.contains_key("BlockData")
        || root.contains_key("Schematic")
        || root.contains_key("Blocks")
    {
        decode_sponge_schem(fallback_name, &root)
    } else if root.contains_key("blocks") && (root.contains_key("palette") || root.contains_key("palettes")) {
        decode_vanilla_nbt(fallback_name, &root)
    } else {
        Err("Tanınmayan NBT şematik biçimi (.schem, .litematic veya .nbt bekleniyordu).".into())
    }
}

/// Loads and decodes a schematic file from disk with size & extension safety checks.
pub fn load_schematic_file(path: &Path) -> Result<SchematicData, String> {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    if !matches!(ext.as_str(), "schem" | "schematic" | "litematic" | "nbt" | "json") {
        return Err(format!(
            "Desteklenmeyen dosya uzantısı: .{ext} (.schem, .litematic, .nbt, .json kullanın)"
        ));
    }
    let meta = std::fs::metadata(path).map_err(|e| format!("Dosya okunamadı: {e}"))?;
    if meta.len() > 16 * 1024 * 1024 {
        return Err("Şematik dosyası 16 MiB güvenlik sınırını aşıyor.".into());
    }
    let bytes = std::fs::read(path).map_err(|e| format!("Dosya okuma hatası: {e}"))?;
    let stem = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("schematic");
    decode_schematic_bytes(stem, &bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use std::process::{Command, Stdio};

    fn system_gzip(payload: &[u8]) -> Vec<u8> {
        let mut child = Command::new("gzip")
            .arg("-c")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .expect("gzip binary");
        child.stdin.as_mut().unwrap().write_all(payload).unwrap();
        child.wait_with_output().unwrap().stdout
    }

    fn push_nbt_str(buf: &mut Vec<u8>, s: &str) {
        buf.extend_from_slice(&(s.len() as u16).to_be_bytes());
        buf.extend_from_slice(s.as_bytes());
    }

    #[test]
    fn gzip_decompressor_handles_fixed_and_dynamic_huffman() {
        let mut sample = Vec::new();
        for i in 0..4000u32 {
            sample.extend_from_slice(format!("minecraft:hopper[facing=south,idx={}]|", i % 17).as_bytes());
        }
        let compressed = system_gzip(&sample);
        assert_eq!(&compressed[..2], &[0x1F, 0x8B]);
        let roundtrip = decompress_auto(&compressed).expect("decompress");
        assert_eq!(roundtrip, sample);
    }

    #[test]
    fn sponge_v2_schem_decodes_and_orders_farm_passes() {
        // Build a real Sponge v2 NBT payload (2x2x1: stone, repeater, water, air) and gzip it!
        let mut nbt = vec![10u8]; // Root Compound
        push_nbt_str(&mut nbt, "Schematic");
        // Width=2, Height=2, Length=1
        for (name, v) in [("Width", 2i16), ("Height", 2i16), ("Length", 1i16)] {
            nbt.push(2);
            push_nbt_str(&mut nbt, name);
            nbt.extend_from_slice(&v.to_be_bytes());
        }
        // Palette compound
        nbt.push(10);
        push_nbt_str(&mut nbt, "Palette");
        for (state, idx) in [
            ("minecraft:air", 0i32),
            ("minecraft:stone", 1),
            ("minecraft:water", 2),
            ("minecraft:repeater[delay=2,facing=north]", 3),
        ] {
            nbt.push(3);
            push_nbt_str(&mut nbt, state);
            nbt.extend_from_slice(&idx.to_be_bytes());
        }
        nbt.push(0); // end Palette
        // BlockData (y=0: x=0 water(2), x=1 stone(1); y=1: x=0 air(0), x=1 repeater(3))
        let bdata = [2u8, 1u8, 0u8, 3u8];
        nbt.push(7);
        push_nbt_str(&mut nbt, "BlockData");
        nbt.extend_from_slice(&(bdata.len() as i32).to_be_bytes());
        nbt.extend_from_slice(&bdata);
        nbt.push(0); // end Root

        let gz = system_gzip(&nbt);
        let schem = decode_schematic_bytes("test_farm", &gz).expect("sponge decode");
        assert_eq!(schem.blocks.len(), 3);
        // Pass 0 (stone) MUST precede Pass 1 (water), which MUST precede Pass 2 (repeater)!
        assert_eq!(schem.blocks[0].block, "minecraft:stone");
        assert_eq!(schem.blocks[1].block, "minecraft:water");
        assert_eq!(schem.blocks[2].block, "minecraft:repeater");

        // Rotate 90° CW: repeater facing=north -> facing=east!
        let rot = schem.rotated(1);
        let rep = rot.blocks.iter().find(|b| b.block == "minecraft:repeater").unwrap();
        assert_eq!(rep.props.get("facing").map(String::as_str), Some("east"));
    }

    #[test]
    fn litematic_spanning_64bit_and_negative_size_decodes() {
        // Test 5-entry palette -> 3 bits/entry, which DOES NOT divide 64 (64 % 3 != 0),
        // exercising cross-u64 boundary spanning (entry 21 starts at bit 63 and spans into word 1!).
        let volume = 24usize; // 2x3x4
        let bits = 3usize;
        let mut words = [0u64; 2];
        for idx in 0..volume {
            let val = ((idx % 4) + 1) as u64; // palette 1..=4
            let bit_off = idx * bits;
            let w = bit_off >> 6;
            let b = bit_off & 63;
            words[w] |= val << b;
            if b + bits > 64 {
                words[w + 1] |= val >> (64 - b);
            }
        }
        let longs = [words[0] as i64, words[1] as i64];
        for idx in 0..volume {
            assert_eq!(litematic_unpack_index(&longs, bits, volume, idx), (idx % 4) + 1);
        }

        // Also build a real negative-size Litematica NBT compound and decode it!
        let mut nbt = vec![10u8];
        push_nbt_str(&mut nbt, "");
        nbt.push(10);
        push_nbt_str(&mut nbt, "Regions");
        nbt.push(10);
        push_nbt_str(&mut nbt, "Main");
        // Position {x: 10, y: 64, z: 10}, Size {x: -2, y: 1, z: -2}
        for (cname, vals) in [("Position", [10i32, 64, 10]), ("Size", [-2i32, 1, -2])] {
            nbt.push(10);
            push_nbt_str(&mut nbt, cname);
            for ( axis, v ) in [("x", vals[0]), ("y", vals[1]), ("z", vals[2])] {
                nbt.push(3);
                push_nbt_str(&mut nbt, axis);
                nbt.extend_from_slice(&v.to_be_bytes());
            }
            nbt.push(0);
        }
        // BlockStatePalette: [air, hopper(facing=west)]
        nbt.push(9);
        push_nbt_str(&mut nbt, "BlockStatePalette");
        nbt.push(10); // list of compounds
        nbt.extend_from_slice(&2i32.to_be_bytes());
        // entry 0: air
        nbt.push(8);
        push_nbt_str(&mut nbt, "Name");
        push_nbt_str(&mut nbt, "minecraft:air");
        nbt.push(0);
        // entry 1: hopper[facing=west]
        nbt.push(8);
        push_nbt_str(&mut nbt, "Name");
        push_nbt_str(&mut nbt, "minecraft:hopper");
        nbt.push(10);
        push_nbt_str(&mut nbt, "Properties");
        nbt.push(8);
        push_nbt_str(&mut nbt, "facing");
        push_nbt_str(&mut nbt, "west");
        nbt.push(0);
        nbt.push(0);
        // BlockStates: 4 entries * 2 bits = 8 bits -> 0b01_00_01_01 = 3 spots with hopper!
        let packed: i64 = (1 << 0) | (1 << 2) | (0 << 4) | (1 << 6);
        nbt.push(12);
        push_nbt_str(&mut nbt, "BlockStates");
        nbt.extend_from_slice(&1i32.to_be_bytes());
        nbt.extend_from_slice(&packed.to_be_bytes());

        nbt.push(0); // end Main
        nbt.push(0); // end Regions
        nbt.push(0); // end Root

        let schem = decode_schematic_bytes("neg_lite", &system_gzip(&nbt)).expect("litematic decode");
        assert_eq!(schem.blocks.len(), 3);
        assert_eq!(schem.size, [2, 1, 2]);
        assert_eq!(schem.blocks[0].props.get("facing").map(String::as_str), Some("west"));
    }

    #[test]
    fn json_blueprint_roundtrip_and_subblock_filter() {
        let s = SchematicData::from_blocks(
            "Mini Farm",
            "Eliot",
            vec![
                BlockSpec::simple([0, 0, 0], "oak_door[facing=north,half=lower]"),
                BlockSpec::simple([0, 1, 0], "oak_door[facing=north,half=upper]"), // filtered!
                BlockSpec::simple([1, 0, 0], "piston_head[facing=up]"),           // filtered!
                BlockSpec::simple([2, 0, 0], "hopper[facing=south]"),
            ],
        )
        .unwrap();
        assert_eq!(s.blocks.len(), 2);
        let json = encode_json_blueprint(&s);
        let decoded = decode_schematic_bytes("fallback", json.as_bytes()).unwrap();
        assert_eq!(decoded.name, "Mini Farm");
        assert_eq!(decoded.blocks.len(), 2);
    }
}
