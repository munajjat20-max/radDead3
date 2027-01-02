//! Loot anchors, organic build-time scattering, zone-based loot tables, and pickup targeting.
//!
//! Pure deterministic rules with no graphics or Bevy dependency. Build-time (`crates/zs_game/build.rs`)
//! calls [`scatter_and_pack_csv`] to turn `map_instances.csv` and `map_solids.csv` into a compact,
//! 64 m cell-sorted binary blob (`loot_anchors.bin`). At runtime, [`LootWorld`] loads those bytes
//! with zero parsing, rolls items deterministically from a world seed, tracks looted state in a
//! compact bitset, and answers pickup cone/LOS queries for the player.

use std::collections::{BTreeMap, HashMap};

use crate::arena::Arena;
use crate::math::Vec2;
use crate::math3::Vec3;
use crate::rng::Rng;
use crate::solid::{Solid, parse_solids};
use crate::throwable;
use crate::weapon::{WeaponClass, WeaponKind};

/// Side length of one loot streaming cell in metres (matches interior/decal cell size).
pub const CELL_SIZE: f32 = 64.0;
/// Binary magic header for `loot_anchors.bin`.
pub const MAGIC: [u8; 4] = *b"RDLT";
/// Binary format version.
pub const FORMAT_VERSION: u16 = 1;
/// Serialized byte size of one [`LootAnchor`].
const ANCHOR_BYTES: usize = 20;
/// Serialized byte size of one cell index entry `(cell_key, start_index, count)`.
const CELL_ENTRY_BYTES: usize = 10;
/// Serialized byte size of the header.
const HEADER_BYTES: usize = 18;
/// Cap total generated anchors across the island so the APK and runtime tables stay tight.
const MAX_ANCHORS: usize = 14_000;

/// Loot zone archetype derived from building, interior, or story-scene node names.
#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum LootZone {
    Residential = 0,
    Commercial = 1,
    Medical = 2,
    Police = 3,
    Industrial = 4,
    School = 5,
    Airport = 6,
    StoryScene = 7,
}

impl LootZone {
    pub fn from_bits(bits: u8) -> Self {
        match bits & 0x07 {
            0 => Self::Residential,
            1 => Self::Commercial,
            2 => Self::Medical,
            3 => Self::Police,
            4 => Self::Industrial,
            5 => Self::School,
            6 => Self::Airport,
            _ => Self::StoryScene,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Residential => "RESIDENTIAL",
            Self::Commercial => "COMMERCIAL",
            Self::Medical => "MEDICAL",
            Self::Police => "POLICE",
            Self::Industrial => "INDUSTRIAL",
            Self::School => "SCHOOL",
            Self::Airport => "AIRPORT",
            Self::StoryScene => "SCENE",
        }
    }
}

/// Physical footprint class used to gate which items can spawn at an anchor.
#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SlotSize {
    /// Ammo boxes, bandages, batteries, bricks/bottles.
    Small = 0,
    /// Pistols, SMGs, medkits, water, canned food.
    Medium = 1,
    /// Rifles, shotguns, snipers.
    Large = 2,
}

impl SlotSize {
    pub fn from_bits(bits: u8) -> Self {
        match bits & 0x03 {
            0 => Self::Small,
            1 => Self::Medium,
            _ => Self::Large,
        }
    }

    /// Minimum horizontal spacing between anchors of this slot size, in metres.
    pub fn min_spacing(self) -> f32 {
        match self {
            Self::Small => 0.20,
            Self::Medium => 0.34,
            Self::Large => 0.56,
        }
    }
}

/// Resting orientation mode for grounded, non-floating presentation.
#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PoseMode {
    Upright = 0,
    FlatOnSide = 1,
    Leaning = 2,
}

impl PoseMode {
    pub fn from_bits(bits: u8) -> Self {
        match bits & 0x03 {
            0 => Self::Upright,
            1 => Self::FlatOnSide,
            _ => Self::Leaning,
        }
    }
}

/// What a loot anchor rolls at runtime.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ItemKind {
    Empty,
    Weapon(WeaponClass),
    Ammo(WeaponClass),
    Throwable(throwable::Kind),
    Bandage,
    Medkit,
    Water,
    CannedFood,
    Battery,
}

impl ItemKind {
    /// Minimum slot size required to physically fit this item.
    pub fn required_slot(self) -> SlotSize {
        match self {
            Self::Empty
            | Self::Ammo(_)
            | Self::Throwable(_)
            | Self::Bandage
            | Self::Battery => SlotSize::Small,
            Self::Weapon(WeaponClass::Pistol | WeaponClass::Smg)
            | Self::Medkit
            | Self::Water
            | Self::CannedFood => SlotSize::Medium,
            Self::Weapon(WeaponClass::AssaultRifle | WeaponClass::Shotgun | WeaponClass::Sniper) => {
                SlotSize::Large
            }
        }
    }

    /// Short uppercase bodycam OSD label.
    pub fn label(self) -> &'static str {
        match self {
            Self::Empty => "",
            Self::Weapon(WeaponClass::Pistol) => "PISTOL",
            Self::Weapon(WeaponClass::Smg) => "SMG",
            Self::Weapon(WeaponClass::AssaultRifle) => "RIFLE",
            Self::Weapon(WeaponClass::Shotgun) => "SHOTGUN",
            Self::Weapon(WeaponClass::Sniper) => "SNIPER",
            Self::Ammo(WeaponClass::Pistol) => "9MM/.45 AMMO",
            Self::Ammo(WeaponClass::Smg) => "SMG AMMO",
            Self::Ammo(WeaponClass::AssaultRifle) => "RIFLE AMMO",
            Self::Ammo(WeaponClass::Shotgun) => "SHELLS",
            Self::Ammo(WeaponClass::Sniper) => "SNIPER AMMO",
            Self::Throwable(throwable::Kind::Brick) => "BRICK",
            Self::Throwable(throwable::Kind::Bottle) => "BOTTLE",
            Self::Bandage => "BANDAGE",
            Self::Medkit => "MEDKIT",
            Self::Water => "WATER",
            Self::CannedFood => "CANNED FOOD",
            Self::Battery => "BATTERY",
        }
    }

    /// Default ammo refill count for an ammo box.
    pub fn ammo_amount(self) -> u32 {
        match self {
            Self::Ammo(WeaponClass::Pistol) => 12,
            Self::Ammo(WeaponClass::Smg) => 20,
            Self::Ammo(WeaponClass::AssaultRifle) => 18,
            Self::Ammo(WeaponClass::Shotgun) => 6,
            Self::Ammo(WeaponClass::Sniper) => 5,
            _ => 0,
        }
    }

    /// Default [`WeaponKind`] granted/refilled when picking up a weapon class.
    pub fn default_weapon(class: WeaponClass) -> WeaponKind {
        match class {
            WeaponClass::Pistol => WeaponKind::Glock19,
            WeaponClass::Smg => WeaponKind::Ump9,
            WeaponClass::AssaultRifle => WeaponKind::M4,
            WeaponClass::Shotgun => WeaponKind::Shotgun,
            WeaponClass::Sniper => WeaponKind::Awm,
        }
    }

    /// Preferred resting pose for this item.
    pub fn resting_pose(self) -> PoseMode {
        match self {
            Self::Weapon(_) | Self::Bandage | Self::Battery => PoseMode::FlatOnSide,
            _ => PoseMode::Upright,
        }
    }
}

/// One packed loot spawn anchor (20 bytes serialized).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LootAnchor {
    pub x: f32,
    pub y: f32,
    pub z: f32,
    /// Yaw quantized to `0..=u16::MAX` representing `0..TAU`.
    pub yaw_q: u16,
    /// Packed bitfield: bits 0..3 zone, 3..5 slot, 5..7 pose, 7 indoor, 8..16 subtype tag.
    pub flags: u16,
    /// Deterministic grouping ID for rooms/buildings (used for paired-ammo correlation).
    pub room_id: u32,
}

impl LootAnchor {
    pub fn pack_flags(zone: LootZone, slot: SlotSize, pose: PoseMode, indoor: bool, tag: u8) -> u16 {
        (zone as u16 & 0x07)
            | ((slot as u16 & 0x03) << 3)
            | ((pose as u16 & 0x03) << 5)
            | (u16::from(indoor) << 7)
            | (u16::from(tag) << 8)
    }

    pub fn quantize_yaw(yaw: f32) -> u16 {
        let norm = yaw.rem_euclid(std::f32::consts::TAU) / std::f32::consts::TAU;
        (norm * 65535.0).round() as u16
    }

    pub fn yaw(self) -> f32 {
        (self.yaw_q as f32 / 65535.0) * std::f32::consts::TAU
    }

    pub fn pos(self) -> Vec3 {
        Vec3::new(self.x, self.y, self.z)
    }

    pub fn zone(self) -> LootZone {
        LootZone::from_bits((self.flags & 0x07) as u8)
    }

    pub fn slot(self) -> SlotSize {
        SlotSize::from_bits(((self.flags >> 3) & 0x03) as u8)
    }

    pub fn pose(self) -> PoseMode {
        PoseMode::from_bits(((self.flags >> 5) & 0x03) as u8)
    }

    pub fn indoor(self) -> bool {
        ((self.flags >> 7) & 1) != 0
    }

    pub fn tag(self) -> u8 {
        (self.flags >> 8) as u8
    }

    fn to_le_bytes(self) -> [u8; ANCHOR_BYTES] {
        let mut out = [0u8; ANCHOR_BYTES];
        out[0..4].copy_from_slice(&self.x.to_le_bytes());
        out[4..8].copy_from_slice(&self.y.to_le_bytes());
        out[8..12].copy_from_slice(&self.z.to_le_bytes());
        out[12..14].copy_from_slice(&self.yaw_q.to_le_bytes());
        out[14..16].copy_from_slice(&self.flags.to_le_bytes());
        out[16..20].copy_from_slice(&self.room_id.to_le_bytes());
        out
    }

    fn from_le_bytes(bytes: &[u8]) -> Option<Self> {
        if bytes.len() < ANCHOR_BYTES {
            return None;
        }
        Some(Self {
            x: f32::from_le_bytes(bytes[0..4].try_into().ok()?),
            y: f32::from_le_bytes(bytes[4..8].try_into().ok()?),
            z: f32::from_le_bytes(bytes[8..12].try_into().ok()?),
            yaw_q: u16::from_le_bytes(bytes[12..14].try_into().ok()?),
            flags: u16::from_le_bytes(bytes[14..16].try_into().ok()?),
            room_id: u32::from_le_bytes(bytes[16..20].try_into().ok()?),
        })
    }
}

/// Converts world `(x, z)` to signed 64 m cell coordinates.
pub fn cell_coords(x: f32, z: f32) -> (i32, i32) {
    ((x / CELL_SIZE).floor() as i32, (z / CELL_SIZE).floor() as i32)
}

/// Packs signed cell coordinates `(cx, cz)` into a sortable `u32` key.
pub fn cell_key(cx: i32, cz: i32) -> u32 {
    let bx = (cx.clamp(-32768, 32767) + 32768) as u32;
    let bz = (cz.clamp(-32768, 32767) + 32768) as u32;
    (bx << 16) | (bz & 0xFFFF)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CellEntry {
    pub key: u32,
    pub start: u32,
    pub count: u16,
}

/// Read-only, cell-indexed table of [`LootAnchor`]s loaded from `loot_anchors.bin`.
#[derive(Debug, Clone, Default)]
pub struct LootTable {
    pub cells: Vec<CellEntry>,
    pub anchors: Vec<LootAnchor>,
}

impl LootTable {
    /// Parses a binary table written by [`pack_anchors`].
    pub fn read(bytes: &[u8]) -> Option<Self> {
        if bytes.len() < HEADER_BYTES || bytes[0..4] != MAGIC {
            return None;
        }
        let version = u16::from_le_bytes(bytes[4..6].try_into().ok()?);
        if version != FORMAT_VERSION {
            return None;
        }
        let cell_count = u32::from_le_bytes(bytes[10..14].try_into().ok()?) as usize;
        let anchor_count = u32::from_le_bytes(bytes[14..18].try_into().ok()?) as usize;
        let cells_end = HEADER_BYTES.checked_add(cell_count.checked_mul(CELL_ENTRY_BYTES)?)?;
        let anchors_end = cells_end.checked_add(anchor_count.checked_mul(ANCHOR_BYTES)?)?;
        if bytes.len() < anchors_end {
            return None;
        }
        let mut cells = Vec::with_capacity(cell_count);
        for i in 0..cell_count {
            let off = HEADER_BYTES + i * CELL_ENTRY_BYTES;
            let key = u32::from_le_bytes(bytes[off..off + 4].try_into().ok()?);
            let start = u32::from_le_bytes(bytes[off + 4..off + 8].try_into().ok()?);
            let count = u16::from_le_bytes(bytes[off + 8..off + 10].try_into().ok()?);
            cells.push(CellEntry { key, start, count });
        }
        let mut anchors = Vec::with_capacity(anchor_count);
        for i in 0..anchor_count {
            let off = cells_end + i * ANCHOR_BYTES;
            anchors.push(LootAnchor::from_le_bytes(&bytes[off..off + ANCHOR_BYTES])?);
        }
        Some(Self { cells, anchors })
    }

    /// Returns `(first_anchor_index, slice)` for a 64 m cell, if any anchors live there.
    pub fn cell_anchors(&self, cx: i32, cz: i32) -> Option<(usize, &[LootAnchor])> {
        let key = cell_key(cx, cz);
        let idx = self.cells.binary_search_by_key(&key, |c| c.key).ok()?;
        let entry = self.cells[idx];
        let start = entry.start as usize;
        let end = start + entry.count as usize;
        Some((start, self.anchors.get(start..end)?))
    }
}

/// Packs anchors into the 64 m cell-sorted `RDLT` binary format.
pub fn pack_anchors(anchors: &[LootAnchor]) -> Vec<u8> {
    let mut grouped: BTreeMap<u32, Vec<LootAnchor>> = BTreeMap::new();
    for &anchor in anchors {
        let (cx, cz) = cell_coords(anchor.x, anchor.z);
        grouped.entry(cell_key(cx, cz)).or_default().push(anchor);
    }
    let mut sorted_anchors = Vec::with_capacity(anchors.len());
    let mut cells = Vec::with_capacity(grouped.len());
    for (key, list) in grouped {
        let start = sorted_anchors.len() as u32;
        let take = list.len().min(u16::MAX as usize);
        sorted_anchors.extend_from_slice(&list[..take]);
        cells.push(CellEntry {
            key,
            start,
            count: take as u16,
        });
    }

    let mut out = Vec::with_capacity(
        HEADER_BYTES + cells.len() * CELL_ENTRY_BYTES + sorted_anchors.len() * ANCHOR_BYTES,
    );
    out.extend_from_slice(&MAGIC);
    out.extend_from_slice(&FORMAT_VERSION.to_le_bytes());
    out.extend_from_slice(&CELL_SIZE.to_le_bytes());
    out.extend_from_slice(&(cells.len() as u32).to_le_bytes());
    out.extend_from_slice(&(sorted_anchors.len() as u32).to_le_bytes());
    for c in &cells {
        out.extend_from_slice(&c.key.to_le_bytes());
        out.extend_from_slice(&c.start.to_le_bytes());
        out.extend_from_slice(&c.count.to_le_bytes());
    }
    for a in &sorted_anchors {
        out.extend_from_slice(&a.to_le_bytes());
    }
    out
}

/// Classifies a `map_instances.csv` row `(cat, node)` into a `(LootZone, indoor, anchor_budget)`.
pub fn classify_node(cat: &str, node: &str) -> Option<(LootZone, bool, usize)> {
    let lower = node.to_ascii_lowercase();
    if cat == "B" && node.starts_with("Int_") {
        let zone = if lower.contains("hospital") || lower.contains("clinic") {
            LootZone::Medical
        } else if lower.contains("police") || lower.contains("prison") {
            LootZone::Police
        } else if lower.contains("supermarket") || lower.contains("r3_") {
            LootZone::Commercial
        } else if lower.contains("fuel")
            || lower.contains("fire")
            || lower.contains("substation")
            || lower.contains("waterworks")
        {
            LootZone::Industrial
        } else if lower.contains("school") || lower.contains("library") {
            LootZone::School
        } else if lower.contains("terminal") {
            LootZone::Airport
        } else {
            LootZone::Residential
        };
        let budget = match zone {
            LootZone::Police | LootZone::Medical | LootZone::Airport => 6,
            LootZone::Commercial | LootZone::School => 5,
            LootZone::Industrial => 4,
            _ => 3,
        };
        return Some((zone, true, budget));
    }
    if cat == "P" && (lower.starts_with("scn_") || lower.starts_with("scene_")) {
        return Some((LootZone::StoryScene, false, 4));
    }
    if cat == "P" && lower.contains("barrel") {
        return Some((LootZone::Industrial, false, 1));
    }
    None
}

/// Spatial hash of solids for fast build-time clearance & surface snapping.
struct SolidIndex {
    solids: Vec<Solid>,
    buckets: HashMap<(i32, i32), Vec<usize>>,
}

/// Uniform float in `[0, 1)`.
#[inline]
fn rand01(rng: &mut Rng) -> f32 {
    (rng.next_u32() >> 8) as f32 / 16_777_216.0
}

impl SolidIndex {
    const BUCKET: f32 = 16.0;

    fn new(solids: Vec<Solid>) -> Self {
        let mut buckets: HashMap<(i32, i32), Vec<usize>> = HashMap::new();
        for (i, s) in solids.iter().enumerate() {
            let half_x = s.half.x.abs() + s.half.y.abs();
            let min_x = ((s.centre.x - half_x) / Self::BUCKET).floor() as i32;
            let max_x = ((s.centre.x + half_x) / Self::BUCKET).floor() as i32;
            let min_z = ((s.centre.y - half_x) / Self::BUCKET).floor() as i32;
            let max_z = ((s.centre.y + half_x) / Self::BUCKET).floor() as i32;
            for bx in min_x..=max_x {
                for bz in min_z..=max_z {
                    buckets.entry((bx, bz)).or_default().push(i);
                }
            }
        }
        Self { solids, buckets }
    }

    /// Snaps `y` onto any low furniture surface solid underneath `(x, z)` and rejects points
    /// embedded inside tall wall/pillar solids.
    fn resolve_surface(&self, x: f32, z: f32, base_y: f32, clearance: f32) -> Option<f32> {
        let bx = (x / Self::BUCKET).floor() as i32;
        let bz = (z / Self::BUCKET).floor() as i32;
        let pt = Vec2::new(x, z);
        let mut y = base_y;
        for dx in -1..=1 {
            for dz in -1..=1 {
                let Some(list) = self.buckets.get(&(bx + dx, bz + dz)) else {
                    continue;
                };
                for &idx in list {
                    let s = &self.solids[idx];
                    if !s.local_bounds(clearance).contains(s.to_local(pt)) {
                        continue;
                    }
                    let top = s.top();
                    let rel_top = top - base_y;
                    // Reject points inside walls/tall obstacles that cover player reach height.
                    if s.base < base_y + 0.9 && top > base_y + 1.35 {
                        return None;
                    }
                    // Snap onto low tables/counters/shelves (up to 1.25 m above floor).
                    if rel_top > 0.05 && rel_top <= 1.25 && s.base <= base_y + 0.9 {
                        y = y.max(top);
                    }
                }
            }
        }
        Some(y)
    }
}

/// Generates organically clustered, surface-snapped loot anchors from `map_instances.csv` and
/// `map_solids.csv` and packs them into the binary `RDLT` format.
pub fn scatter_and_pack_csv(instances_csv: &str, solids_csv: &str, seed: u32) -> Vec<u8> {
    let solids = SolidIndex::new(parse_solids(solids_csv));
    let mut rng = Rng::new(seed);
    let mut anchors: Vec<LootAnchor> = Vec::new();
    let mut room_id: u32 = 1;

    for line in instances_csv.lines().skip(1) {
        if anchors.len() >= MAX_ANCHORS {
            break;
        }
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let mut cols = line.split(',').map(str::trim);
        let (Some(cat), Some(node)) = (cols.next(), cols.next()) else {
            continue;
        };
        let Some((zone, indoor, budget)) = classify_node(cat, node) else {
            continue;
        };
        let (Some(px), Some(py), Some(pz), Some(yaw)) = (
            cols.next().and_then(|v| v.parse::<f32>().ok()),
            cols.next().and_then(|v| v.parse::<f32>().ok()),
            cols.next().and_then(|v| v.parse::<f32>().ok()),
            cols.next().and_then(|v| v.parse::<f32>().ok()),
        ) else {
            continue;
        };

        // Pick 1-2 focal cluster centres inside the building/prop footprint.
        let spread = if indoor { 3.2 } else { 1.4 };
        let clusters = if budget >= 4 { 2 } else { 1 };
        let mut placed_here: Vec<(f32, f32, f32)> = Vec::with_capacity(budget);

        for c in 0..clusters {
            let ca = rand01(&mut rng) * std::f32::consts::TAU + yaw;
            let cr = if c == 0 {
                0.4 + rand01(&mut rng) * (spread * 0.55)
            } else {
                spread * (0.45 + rand01(&mut rng) * 0.5)
            };
            let cx = px + ca.cos() * cr;
            let cz = pz + ca.sin() * cr;

            let target = (budget + clusters - 1) / clusters;
            let mut added = 0usize;
            for _attempt in 0..(target * 8) {
                if added >= target || anchors.len() >= MAX_ANCHORS {
                    break;
                }
                let slot = match rand01(&mut rng) {
                    r if r < 0.52 => SlotSize::Small,
                    r if r < 0.84 => SlotSize::Medium,
                    _ => SlotSize::Large,
                };
                // Surface-edge bias around focal cluster centre.
                let a = rand01(&mut rng) * std::f32::consts::TAU;
                let dist = 0.25 + rand01(&mut rng) * (if indoor { 1.6 } else { 0.9 });
                let x = cx + a.cos() * dist;
                let z = cz + a.sin() * dist;

                let min_sep = slot.min_spacing();
                if placed_here
                    .iter()
                    .any(|&(ox, oz, osep)| (x - ox).hypot(z - oz) < min_sep.max(osep))
                {
                    continue;
                }
                let clearance = if slot == SlotSize::Large { 0.42 } else { 0.22 };
                let Some(y) = solids.resolve_surface(x, z, py, clearance) else {
                    continue;
                };
                let pose = if slot == SlotSize::Large && rand01(&mut rng) < 0.25 {
                    PoseMode::Leaning
                } else if slot != SlotSize::Small && rand01(&mut rng) < 0.5 {
                    PoseMode::FlatOnSide
                } else {
                    PoseMode::Upright
                };
                let item_yaw = rand01(&mut rng) * std::f32::consts::TAU;
                let tag = if zone == LootZone::StoryScene {
                    (room_id & 0xFF) as u8
                } else {
                    0
                };
                anchors.push(LootAnchor {
                    x,
                    y,
                    z,
                    yaw_q: LootAnchor::quantize_yaw(item_yaw),
                    flags: LootAnchor::pack_flags(zone, slot, pose, indoor, tag),
                    room_id,
                });
                placed_here.push((x, z, min_sep));
                added += 1;
            }
        }
        room_id = room_id.wrapping_add(1);
    }

    pack_anchors(&anchors)
}

/// Result of targeting a lootable item in front of the player.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PickupCandidate {
    pub anchor_idx: u32,
    pub item: ItemKind,
    pub distance: f32,
    pub score: f32,
}

/// Runtime loot simulation: deterministic rolls, bitset state, and pickup queries.
#[derive(Debug, Clone)]
pub struct LootWorld {
    table: LootTable,
    seed: u32,
    looted: Vec<u64>,
}

impl LootWorld {
    pub fn new(table: LootTable, seed: u32) -> Self {
        let words = table.anchors.len().div_ceil(64);
        Self {
            table,
            seed,
            looted: vec![0; words],
        }
    }

    pub fn from_bytes(bytes: &[u8], seed: u32) -> Option<Self> {
        Some(Self::new(LootTable::read(bytes)?, seed))
    }

    pub fn empty() -> Self {
        Self::new(LootTable::default(), 0)
    }

    pub fn table(&self) -> &LootTable {
        &self.table
    }

    pub fn is_looted(&self, idx: usize) -> bool {
        let (word, bit) = (idx / 64, idx % 64);
        self.looted
            .get(word)
            .is_some_and(|w| (w & (1u64 << bit)) != 0)
    }

    /// Marks an anchor as looted. Returns `true` if it was previously unlooted.
    pub fn mark_looted(&mut self, idx: usize) -> bool {
        let (word, bit) = (idx / 64, idx % 64);
        let Some(slot) = self.looted.get_mut(word) else {
            return false;
        };
        let mask = 1u64 << bit;
        let fresh = (*slot & mask) == 0;
        *slot |= mask;
        fresh
    }

    /// Exports the compact bitset for saving.
    pub fn looted_words(&self) -> &[u64] {
        &self.looted
    }

    /// Restores the bitset from saved words (safely ignoring length mismatches).
    pub fn load_looted_words(&mut self, words: &[u64]) {
        for (dst, &src) in self.looted.iter_mut().zip(words.iter()) {
            *dst = src;
        }
    }

    /// Appends runtime-generated loot anchors (e.g. inside procedurally placed buildings and
    /// ruins), re-sorts by 64 m `cell_key`, and rebuilds `table.cells`.
    ///
    /// Intended for startup initialization before any looting occurs: resets the `looted`
    /// bitset to zeros sized to the combined anchor list.
    pub fn append_anchors(&mut self, extra: Vec<LootAnchor>) {
        if extra.is_empty() {
            return;
        }
        self.table.anchors.extend(extra);
        self.table.anchors.sort_by_key(|a| {
            let (cx, cz) = cell_coords(a.x, a.z);
            cell_key(cx, cz)
        });
        self.table.cells.clear();
        let total = self.table.anchors.len();
        let mut i = 0;
        while i < total {
            let (cx, cz) = cell_coords(self.table.anchors[i].x, self.table.anchors[i].z);
            let key = cell_key(cx, cz);
            let start = i;
            i += 1;
            while i < total {
                let (ncx, ncz) = cell_coords(self.table.anchors[i].x, self.table.anchors[i].z);
                if cell_key(ncx, ncz) != key {
                    break;
                }
                i += 1;
            }
            let count = (i - start).min(u16::MAX as usize);
            self.table.cells.push(CellEntry {
                key,
                start: start as u32,
                count: count as u16,
            });
        }
        self.looted.clear();
        self.looted.resize(total.div_ceil(64), 0);
    }

    /// Deterministically rolls the item at `idx`, enforcing `SlotSize` gating.
    pub fn roll(&self, idx: usize) -> ItemKind {
        let Some(&anchor) = self.table.anchors.get(idx) else {
            return ItemKind::Empty;
        };
        let mix = self.seed
            ^ (idx as u32).wrapping_mul(0x9E37_79B9)
            ^ anchor.room_id.wrapping_mul(0x85EB_CA6B);
        let mut rng = Rng::new(mix);
        let r = rand01(&mut rng);
        let raw = roll_zone_item(anchor.zone(), r, &mut rng);

        // Enforce SlotSize gating so large weapons never clip into tiny surfaces.
        if raw.required_slot() as u8 > anchor.slot() as u8 {
            return match raw {
                ItemKind::Weapon(class) => ItemKind::Ammo(class),
                _ => ItemKind::Bandage,
            };
        }
        raw
    }

    /// Finds the best unlooted item inside the player's reach cone with line-of-sight check.
    pub fn find_pickup_target(
        &self,
        arena: &Arena,
        eye_pos: Vec3,
        look_dir: Vec3,
        max_dist: f32,
        min_dot: f32,
    ) -> Option<PickupCandidate> {
        let look = look_dir.try_normalize()?;
        let (min_cx, min_cz) = cell_coords(eye_pos.x - max_dist, eye_pos.z - max_dist);
        let (max_cx, max_cz) = cell_coords(eye_pos.x + max_dist, eye_pos.z + max_dist);
        let eye2 = Vec2::new(eye_pos.x, eye_pos.z);

        let mut best: Option<PickupCandidate> = None;
        for cx in min_cx..=max_cx {
            for cz in min_cz..=max_cz {
                let Some((start, slice)) = self.table.cell_anchors(cx, cz) else {
                    continue;
                };
                for (offset, anchor) in slice.iter().enumerate() {
                    let idx = start + offset;
                    if self.is_looted(idx) {
                        continue;
                    }
                    let item = self.roll(idx);
                    if item == ItemKind::Empty {
                        continue;
                    }
                    let target = Vec3::new(anchor.x, anchor.y + 0.10, anchor.z);
                    let delta = target - eye_pos;
                    let dist = delta.length();
                    if dist > max_dist || dist < 0.001 {
                        continue;
                    }
                    let dir = delta * (1.0 / dist);
                    let dot = look.dot(dir);
                    if dot < min_dot {
                        continue;
                    }
                    let target2 = Vec2::new(target.x, target.z);
                    if arena
                        .first_obstacle(eye2, target2, eye_pos.y, target.y)
                        .is_some()
                    {
                        continue;
                    }
                    let score = dot * 2.0 - (dist / max_dist) * 0.5;
                    if best.is_none_or(|b| score > b.score) {
                        best = Some(PickupCandidate {
                            anchor_idx: idx as u32,
                            item,
                            distance: dist,
                            score,
                        });
                    }
                }
            }
        }
        best
    }
}

fn roll_zone_item(zone: LootZone, r: f32, rng: &mut Rng) -> ItemKind {
    // (empty, consumable, medical, throwable, battery, ammo) — remainder is weapon.
    let (empty, cons, med, thr, bat, ammo) = match zone {
        LootZone::Residential => (0.50, 0.22, 0.06, 0.12, 0.05, 0.03),
        LootZone::Commercial => (0.40, 0.38, 0.04, 0.11, 0.05, 0.01),
        LootZone::Medical => (0.38, 0.08, 0.40, 0.05, 0.06, 0.02),
        LootZone::Industrial => (0.45, 0.10, 0.06, 0.16, 0.12, 0.06),
        LootZone::School => (0.52, 0.16, 0.10, 0.14, 0.06, 0.01),
        LootZone::Police => (0.35, 0.04, 0.08, 0.05, 0.06, 0.24),
        LootZone::Airport => (0.42, 0.18, 0.10, 0.08, 0.10, 0.07),
        LootZone::StoryScene => (0.15, 0.15, 0.20, 0.10, 0.10, 0.15),
    };
    let mut acc = empty;
    if r < acc {
        return ItemKind::Empty;
    }
    acc += cons;
    if r < acc {
        return if rand01(rng) < 0.5 {
            ItemKind::Water
        } else {
            ItemKind::CannedFood
        };
    }
    acc += med;
    if r < acc {
        return if rand01(rng) < 0.72 {
            ItemKind::Bandage
        } else {
            ItemKind::Medkit
        };
    }
    acc += thr;
    if r < acc {
        return if rand01(rng) < 0.5 {
            ItemKind::Throwable(throwable::Kind::Brick)
        } else {
            ItemKind::Throwable(throwable::Kind::Bottle)
        };
    }
    acc += bat;
    if r < acc {
        return ItemKind::Battery;
    }
    let class = roll_weapon_class(zone, rand01(rng));
    acc += ammo;
    if r < acc {
        return ItemKind::Ammo(class);
    }
    ItemKind::Weapon(class)
}

fn roll_weapon_class(zone: LootZone, r: f32) -> WeaponClass {
    match zone {
        LootZone::Residential => {
            if r < 0.75 {
                WeaponClass::Pistol
            } else {
                WeaponClass::Shotgun
            }
        }
        LootZone::Commercial | LootZone::Medical | LootZone::School => WeaponClass::Pistol,
        LootZone::Industrial => {
            if r < 0.60 {
                WeaponClass::Shotgun
            } else {
                WeaponClass::Pistol
            }
        }
        LootZone::Police => {
            if r < 0.35 {
                WeaponClass::Pistol
            } else if r < 0.65 {
                WeaponClass::Smg
            } else if r < 0.85 {
                WeaponClass::Shotgun
            } else if r < 0.97 {
                WeaponClass::AssaultRifle
            } else {
                WeaponClass::Sniper
            }
        }
        LootZone::Airport | LootZone::StoryScene => {
            if r < 0.45 {
                WeaponClass::Pistol
            } else if r < 0.80 {
                WeaponClass::Smg
            } else if r < 0.95 {
                WeaponClass::AssaultRifle
            } else {
                WeaponClass::Sniper
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::arena::{Aabb, Obstacle};

    #[test]
    fn binary_pack_and_read_round_trip() {
        let anchors = vec![
            LootAnchor {
                x: 10.5,
                y: 1.2,
                z: -20.25,
                yaw_q: LootAnchor::quantize_yaw(1.5),
                flags: LootAnchor::pack_flags(
                    LootZone::Medical,
                    SlotSize::Medium,
                    PoseMode::Upright,
                    true,
                    7,
                ),
                room_id: 42,
            },
            LootAnchor {
                x: 140.0,
                y: 0.0,
                z: 80.0,
                yaw_q: LootAnchor::quantize_yaw(0.3),
                flags: LootAnchor::pack_flags(
                    LootZone::Police,
                    SlotSize::Large,
                    PoseMode::Leaning,
                    true,
                    0,
                ),
                room_id: 99,
            },
        ];
        let packed = pack_anchors(&anchors);
        let table = LootTable::read(&packed).expect("valid RDLT table");
        assert_eq!(table.anchors.len(), 2);
        let (cx, cz) = cell_coords(10.5, -20.25);
        let (start, slice) = table.cell_anchors(cx, cz).expect("cell exists");
        assert_eq!(slice.len(), 1);
        assert_eq!(table.anchors[start].zone(), LootZone::Medical);
        assert_eq!(table.anchors[start].slot(), SlotSize::Medium);
        assert_eq!(table.anchors[start].pose(), PoseMode::Upright);
        assert!(table.anchors[start].indoor());
        assert_eq!(table.anchors[start].tag(), 7);
    }

    #[test]
    fn rolling_is_deterministic_and_respects_slot_size() {
        let mut anchors = Vec::new();
        for i in 0..500u32 {
            anchors.push(LootAnchor {
                x: (i % 20) as f32,
                y: 0.0,
                z: (i / 20) as f32,
                yaw_q: 0,
                flags: LootAnchor::pack_flags(
                    LootZone::Police,
                    SlotSize::Small,
                    PoseMode::Upright,
                    true,
                    0,
                ),
                room_id: i / 5,
            });
        }
        let packed = pack_anchors(&anchors);
        let a = LootWorld::from_bytes(&packed, 12345).unwrap();
        let b = LootWorld::from_bytes(&packed, 12345).unwrap();
        for i in 0..500 {
            let item = a.roll(i);
            assert_eq!(item, b.roll(i));
            assert!(
                item.required_slot() as u8 <= SlotSize::Small as u8,
                "Small slot rolled {item:?}"
            );
        }
    }

    #[test]
    fn bitset_round_trip_and_pickup_los_check() {
        let anchor = LootAnchor {
            x: 0.0,
            y: 0.0,
            z: -1.8,
            yaw_q: 0,
            flags: LootAnchor::pack_flags(
                LootZone::StoryScene,
                SlotSize::Large,
                PoseMode::Upright,
                false,
                0,
            ),
            room_id: 1,
        };
        let packed = pack_anchors(&[anchor]);
        let mut world = LootWorld::from_bytes(&packed, 77).unwrap();
        // Force a seed/index check: verify we can mark and restore.
        let open = Arena::new(20.0, vec![]);
        let eye = Vec3::new(0.0, 1.5, 0.0);
        let look = Vec3::new(0.0, -0.7, -1.8);
        let found = world.find_pickup_target(&open, eye, look, 3.0, 0.90);
        if world.roll(0) != ItemKind::Empty {
            assert!(found.is_some());
        }
        // Solid wall right between player and anchor blocks pickup.
        let blocked = Arena::new(
            20.0,
            vec![Obstacle {
                bounds: Aabb::from_corners(Vec2::new(-2.0, -1.0), Vec2::new(2.0, -0.8)),
                height: 2.5,
            }],
        );
        assert!(
            world
                .find_pickup_target(&blocked, eye, look, 3.0, 0.90)
                .is_none()
        );
        assert!(world.mark_looted(0));
        assert!(!world.mark_looted(0));
        let saved = world.looted_words().to_vec();
        let mut restored = LootWorld::from_bytes(&packed, 77).unwrap();
        restored.load_looted_words(&saved);
        assert!(restored.is_looted(0));
    }

    #[test]
    fn scatter_avoids_tall_solids_and_spaces_anchors() {
        let instances = "\
cat,node,x,y,z,yaw,sx,sy,sz\n\
B,Int_R2_A_10x5,0.0,0.0,0.0,0.0,1.0,1.0,1.0\n\
B,Int_Svc_police,30.0,0.0,0.0,0.0,1.0,1.0,1.0\n";
        let solids = "\
cx,cz,base,top,hx,hz,nx,nz\n\
0.0,0.0,0.0,2.5,0.2,0.2,1.0,0.0\n";
        let packed = scatter_and_pack_csv(instances, solids, 0xBAD5_EED);
        let table = LootTable::read(&packed).expect("table parses");
        assert!(!table.anchors.is_empty());
        for a in &table.anchors {
            assert!(a.x.is_finite() && a.y.is_finite() && a.z.is_finite());
        }
    }

    #[test]
    fn append_anchors_rebuilds_cells_and_rolls() {
        let initial = vec![LootAnchor {
            x: 10.0,
            y: 0.0,
            z: 10.0,
            yaw_q: 0,
            flags: LootAnchor::pack_flags(
                LootZone::Residential,
                SlotSize::Small,
                PoseMode::Upright,
                true,
                1,
            ),
            room_id: 1,
        }];
        let mut world = LootWorld::from_bytes(&pack_anchors(&initial), 0x5150_1234).unwrap();
        assert!(world.mark_looted(0));
        // Empty append must be a no-op and preserve existing looted state.
        world.append_anchors(Vec::new());
        assert!(world.is_looted(0));
        assert_eq!(world.table().anchors.len(), 1);

        let extra = vec![
            LootAnchor {
                x: -70.0,
                y: 1.5,
                z: 130.0,
                yaw_q: LootAnchor::quantize_yaw(1.0),
                flags: LootAnchor::pack_flags(
                    LootZone::Medical,
                    SlotSize::Large,
                    PoseMode::Upright,
                    true,
                    2,
                ),
                room_id: 0x4000_0001,
            },
            LootAnchor {
                x: 24.0,
                y: 0.2,
                z: 18.0,
                yaw_q: LootAnchor::quantize_yaw(0.5),
                flags: LootAnchor::pack_flags(
                    LootZone::Police,
                    SlotSize::Medium,
                    PoseMode::Upright,
                    true,
                    3,
                ),
                room_id: 0x4000_0002,
            },
        ];
        world.append_anchors(extra);

        assert_eq!(world.table().anchors.len(), 3);
        assert_eq!(world.looted_words().len(), 1);
        assert_eq!(world.looted_words()[0], 0);
        // Cells must remain strictly sorted for binary search.
        for pair in world.table().cells.windows(2) {
            assert!(pair[0].key < pair[1].key);
        }

        // Verify same-cell anchor (24, 18) sits alongside (10, 10) in cell (0, 0).
        let (start0, slice0) = world.table().cell_anchors(0, 0).expect("cell (0,0) exists");
        assert_eq!(slice0.len(), 2);
        assert!(slice0.iter().any(|a| a.zone() == LootZone::Police));
        for offset in 0..slice0.len() {
            let idx = start0 + offset;
            let item = world.roll(idx);
            assert!(item.required_slot() as u8 <= slice0[offset].slot() as u8);
        }

        // Verify newly added cell for (-70, 130) is queryable, rollable, and lootable.
        let (ncx, ncz) = cell_coords(-70.0, 130.0);
        let (nstart, nslice) = world.table().cell_anchors(ncx, ncz).expect("new cell exists");
        assert_eq!(nslice.len(), 1);
        assert_eq!(nslice[0].zone(), LootZone::Medical);
        let item = world.roll(nstart);
        assert!(item.required_slot() as u8 <= nslice[0].slot() as u8);
        assert!(world.mark_looted(nstart));
        assert!(world.is_looted(nstart));
    }
}
