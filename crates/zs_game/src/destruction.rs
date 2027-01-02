//! Road-following post-apocalyptic urban density, starting survivor settlement, 2× city expansion,
//! real-city zoning, enterable shells, & loot:
//!
//! Loads 3 Blender-built PBR GLB kits (`new_buildings_20.glb`, `ruined_buildings_30.glb`,
//! `destruction_props.glb`) styled with the original `map_kit.glb` & `rusty_cars.glb` textures,
//! and organizes them around the fortified starting settlement and the island's real road network:
//! - Places a 100% enterable fortified starting survivor settlement around `map::start`
//! - Scans `grass_mask.bin` road edges and computes exact local road normals/tangents
//! - Generates multi-block 2× city expansion grids aligned to the top 2 urban hubs' street axes
//! - Snaps lots within 28 m of existing `map_instances.csv` buildings to the town's exact street
//!   axis (0° alignment error in towns, smooth curve-following on rural highways)
//! - Zones every lot from `map::places()` town centers into Downtown Commercial (Zone A),
//!   Civic / Emergency anchors (Zone B), clustered Ruined Residential blocks (Zone C), and
//!   Industrial / Perimeter Outskirts (Zone D)
//! - Builds **enterable hollow perimeter `zs_core::Solid` shells** with centered `2.4 m` front
//!   doorways (and thin corner pillars for open-frame towers/gates) plus interior `LootAnchor`s
//! - Places **doorway-safe crashed-into-building car wrecks** offset into facade corners,
//!   **abandoned cars with corpses** parallel to road shoulders, and **scattered street corpses**
//!   aligned to the exact rendered terrain triangle normal so nothing floats on slopes.

use std::collections::HashMap;
use std::f32::consts::{FRAC_PI_2, PI, TAU};

use bevy::gltf::{Gltf, GltfMesh};
use bevy::pbr::NotShadowCaster;
use bevy::prelude::*;
use zs_core::loot::{LootAnchor, LootZone, PoseMode, SlotSize};
use zs_core::{Arena, Rng, Solid, Vec2 as Ground};

use crate::grass::{self, MASK_SIDE, MASK_STEP};
use crate::map;
use crate::player::Player;
use crate::terrain::{SPAWN_EAST, SPAWN_SOUTH};

const NEW_BLDGS_GLB: &str = "models/destruction/new_buildings_20.glb";
const RUINS_GLB: &str = "models/destruction/ruined_buildings_30.glb";
const PROPS_GLB: &str = "models/destruction/destruction_props.glb";

const STREAM_IN_DIST: f32 = 160.0;
const STREAM_OUT_DIST: f32 = 190.0;
const MAX_SPAWN_PER_FRAME: usize = 32;

/// `(mesh_name, width_x, depth_z, height_y)` matching `new_buildings_20.glb`.
const NEW_BUILDING_SPECS: [(&str, f32, f32, f32); 20] = [
    ("bldg_01_corner_store", 9.5, 7.5, 4.5),
    ("bldg_02_diner", 11.0, 6.8, 4.1),
    ("bldg_03_pharmacy", 8.5, 8.0, 7.1),
    ("bldg_04_fire_station", 12.5, 9.5, 6.8),
    ("bldg_05_auto_garage", 11.5, 8.5, 4.9),
    ("bldg_06_motel_wing", 15.0, 6.5, 6.9),
    ("bldg_07_clinic", 12.0, 9.0, 7.5),
    ("bldg_08_pawn_shop", 7.2, 8.2, 6.7),
    ("bldg_09_laundromat", 10.0, 7.0, 4.3),
    ("bldg_10_police_post", 10.5, 8.5, 5.5),
    ("bldg_11_chapel", 8.5, 12.5, 6.5),
    ("bldg_12_hardware_store", 13.5, 9.5, 5.5),
    ("bldg_13_barbershop", 6.8, 7.5, 6.8),
    ("bldg_14_bus_depot", 14.0, 6.0, 4.7),
    ("bldg_15_water_tower", 5.2, 5.2, 10.5),
    ("bldg_16_grain_silo", 8.5, 5.0, 11.0),
    ("bldg_17_watchtower", 4.2, 4.2, 8.8),
    ("bldg_18_container_fort", 9.0, 6.5, 5.4),
    ("bldg_19_quarantine_gate", 11.0, 4.5, 4.8),
    ("bldg_20_radio_shack", 6.5, 5.5, 4.2),
];

const CRASH_WRECK_NAMES: [&str; 4] = [
    "wreck_crash_sedan",
    "wreck_crash_suv",
    "wreck_crash_pickup",
    "wreck_crash_van",
];

const CORPSE_CAR_NAMES: [&str; 2] = ["wreck_corpse_sedan", "wreck_corpse_van"];

const CORPSE_NAMES: [&str; 4] = [
    "corpse_supine",
    "corpse_prone",
    "corpse_slumped",
    "corpse_reaching",
];

#[derive(Clone, Copy)]
enum KitPack {
    NewBldgs,
    Ruins,
    Props,
}

#[derive(Clone)]
pub struct Placement {
    pack: KitPack,
    mesh_name: String,
    at: Vec3,
    rotation: Quat,
    scale: f32,
    cast_shadows: bool,
    entity: Option<Entity>,
}

#[derive(Resource)]
struct DestructionKits {
    new_bldgs: Handle<Gltf>,
    ruins: Handle<Gltf>,
    props: Handle<Gltf>,
    cache: HashMap<(u8, String), Vec<(Handle<Mesh>, Handle<StandardMaterial>)>>,
    ready: bool,
}

/// Safe zone radius around the starting survivor settlement courtyard, in metres.
pub const SETTLEMENT_SAFE_RADIUS: f32 = 38.0;

/// Returns the centre of the fortified starting survivor settlement (`map::start`).
pub fn settlement_center(arena: &Arena) -> Ground {
    map::start(arena)
}

#[derive(Resource, Default)]
pub struct DestructionWorld {
    pub items: Vec<Placement>,
    pub summary: String,
}

#[derive(Component)]
struct DestructionProp;

pub struct DestructionPlugin;

impl Plugin for DestructionPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, (load_kits, log_destruction_summary))
            .add_systems(Update, (prepare_kits, stream_destruction));
    }
}

fn log_destruction_summary(world: Res<DestructionWorld>) {
    if !world.summary.is_empty() {
        info!("{}", world.summary);
    }
}

fn load_kits(mut commands: Commands, assets: Res<AssetServer>) {
    commands.insert_resource(DestructionKits {
        new_bldgs: assets.load(NEW_BLDGS_GLB),
        ruins: assets.load(RUINS_GLB),
        props: assets.load(PROPS_GLB),
        cache: HashMap::new(),
        ready: false,
    });
}

fn prepare_kits(
    mut kits: ResMut<DestructionKits>,
    gltfs: Res<Assets<Gltf>>,
    gltf_meshes: Res<Assets<GltfMesh>>,
    default_mat: Local<Option<Handle<StandardMaterial>>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    if kits.ready {
        return;
    }
    let (Some(g0), Some(g1), Some(g2)) = (
        gltfs.get(&kits.new_bldgs),
        gltfs.get(&kits.ruins),
        gltfs.get(&kits.props),
    ) else {
        return;
    };
    let fallback = default_mat.clone().unwrap_or_else(|| {
        materials.add(StandardMaterial {
            base_color: Color::srgb(0.32, 0.30, 0.28),
            perceptual_roughness: 0.95,
            ..default()
        })
    });

    for (pack_id, gltf) in [(0u8, g0), (1u8, g1), (2u8, g2)] {
        for (name, mesh_handle) in &gltf.named_meshes {
            let Some(gm) = gltf_meshes.get(mesh_handle) else {
                continue;
            };
            let prims: Vec<_> = gm
                .primitives
                .iter()
                .map(|p| {
                    (
                        p.mesh.clone(),
                        p.material.clone().unwrap_or_else(|| fallback.clone()),
                    )
                })
                .collect();
            if !prims.is_empty() {
                let clean = name.split('.').next().unwrap_or(name).to_string();
                kits.cache.insert((pack_id, clean), prims);
            }
        }
    }
    kits.ready = true;
}

/// Exact drawn surface height: uses rendered terrain triangles on natural ground (eliminating
/// bilinear-vs-triangle floating sag) and `arena.floor_at` on elevated decks/bridges.
#[inline]
fn surface_height(arena: &Arena, p: Ground) -> f32 {
    let floor = arena.floor_at(p);
    let ground_bilinear = arena.ground(p);
    if (floor - ground_bilinear).abs() > 0.25 {
        floor
    } else {
        grass::drawn_ground(p)
    }
}

/// Computes a terrain-normal-aligned `(position, rotation)` for a lying corpse or car wreck.
/// Returns `None` if the footprint straddles a cliff/curb steeper than `max_slope_drop`.
fn ground_on_slope(
    arena: &Arena,
    at: Ground,
    yaw: f32,
    span: f32,
    sink: f32,
    max_slope_drop: f32,
) -> Option<(Vec3, Quat)> {
    let yc = surface_height(arena, at);
    let hx_p = surface_height(arena, at + Ground::new(span, 0.0));
    let hx_n = surface_height(arena, at - Ground::new(span, 0.0));
    let hz_p = surface_height(arena, at + Ground::new(0.0, span));
    let hz_n = surface_height(arena, at - Ground::new(0.0, span));

    let min_h = yc.min(hx_p).min(hx_n).min(hz_p).min(hz_n);
    let max_h = yc.max(hx_p).max(hx_n).max(hz_p).max(hz_n);
    if max_h - min_h > max_slope_drop {
        return None;
    }

    let normal = Vec3::new(
        (hx_n - hx_p) / (2.0 * span),
        1.0,
        (hz_n - hz_p) / (2.0 * span),
    )
    .normalize_or(Vec3::Y);

    let y_avg = 0.25 * (hx_p + hx_n + hz_p + hz_n);
    let y = yc.min(y_avg) - sink;
    let rotation = Quat::from_rotation_arc(Vec3::Y, normal) * Quat::from_rotation_y(yaw);
    Some((Vec3::new(at.x, y, at.y), rotation))
}

#[inline]
fn cell_key(p: Ground, cell: f32) -> (i32, i32) {
    ((p.x / cell).floor() as i32, (p.y / cell).floor() as i32)
}

fn occ_clear(occ: &HashMap<(i32, i32), Vec<(Ground, f32)>>, at: Ground, rad: f32, pad: f32) -> bool {
    let (cx, cz) = cell_key(at, 32.0);
    for dx in -1..=1 {
        for dz in -1..=1 {
            if let Some(list) = occ.get(&(cx + dx, cz + dz)) {
                for &(p, r) in list {
                    if p.distance(at) < r + rad + pad {
                        return false;
                    }
                }
            }
        }
    }
    true
}

fn occ_insert(occ: &mut HashMap<(i32, i32), Vec<(Ground, f32)>>, at: Ground, rad: f32) {
    occ.entry(cell_key(at, 32.0)).or_default().push((at, rad));
}

/// Scans `grass_mask.bin` to extract road-edge candidates `(edge_pos, outward_normal)`
/// across the island, rejecting beaches, cliffs, existing buildings, runways, and junctions.
fn extract_road_edges(arena: &Arena) -> Vec<(Ground, Ground)> {
    // Index existing town buildings (`B`) to snap road normals to exact town street axes.
    let mut bldg_grid: HashMap<(i32, i32), Vec<(Ground, f32)>> = HashMap::new();
    for b in map::placements().all(b'B') {
        let pos = Ground::new(b.at[0], b.at[2]);
        bldg_grid
            .entry(cell_key(pos, 32.0))
            .or_default()
            .push((pos, b.yaw));
    }

    let mut edges = Vec::with_capacity(8192);
    // Stride 2 cells (4 m) across the 2500×2500 grass mask (~4 ms).
    for row in (8..(MASK_SIDE - 8)).step_by(2) {
        for col in (8..(MASK_SIDE - 8)).step_by(2) {
            if grass::grows_cell(col, row) {
                continue;
            }
            // Must sit directly on a !grows -> grows boundary.
            if !(grass::grows_cell(col + 1, row)
                || grass::grows_cell(col - 1, row)
                || grass::grows_cell(col, row + 1)
                || grass::grows_cell(col, row - 1))
            {
                continue;
            }

            // 9×9 circular Gaussian moment points from road into grassy lot.
            let (mut gx, mut gz) = (0.0f32, 0.0f32);
            for dr in -4_isize..=4 {
                for dc in -4_isize..=4 {
                    let r2 = dc * dc + dr * dr;
                    if r2 == 0 || r2 > 16 {
                        continue;
                    }
                    if grass::grows_cell((col as isize + dc) as usize, (row as isize + dr) as usize)
                    {
                        let w = (-(r2 as f32) / 8.0).exp();
                        gx += w * dc as f32;
                        gz += w * dr as f32;
                    }
                }
            }
            let len = gx.hypot(gz);
            if len < 0.5 {
                continue;
            }
            let mut n_out = Ground::new(gx / len, gz / len);
            let edge_pos = Ground::new(
                (col as f32 + 0.5) * MASK_STEP - SPAWN_EAST,
                (row as f32 + 0.5) * MASK_STEP - SPAWN_SOUTH,
            );

            // True-road discriminator: road interior must be paved, dry, walkable, and flat.
            let p_lane = edge_pos - n_out * 3.0;
            let p_mid = edge_pos - n_out * 5.5;
            if !grass::paved(p_mid) {
                continue;
            }
            let g_mid = arena.ground(p_mid);
            if g_mid < 1.5 {
                continue;
            }
            if !arena.is_walkable(p_lane, 0.45) || !arena.is_walkable(p_mid, 0.45) {
                continue;
            }
            if (arena.floor_at(p_mid) - g_mid).abs() > 0.25 {
                continue;
            }
            if (g_mid - arena.ground(edge_pos + n_out * 2.0)).abs() > 1.2 {
                continue;
            }
            // Reject wide flat pads (runways, prison yard, rock flats > 15 m wide).
            let p_far = edge_pos - n_out * 15.0;
            if grass::paved(p_far)
                && arena.is_walkable(p_far, 0.5)
                && (arena.floor_at(p_far) - arena.ground(p_far)).abs() < 0.25
            {
                continue;
            }

            // Straightness check: avoid sharp road junctions & corners.
            let tangent = Ground::new(-n_out.y, n_out.x);
            if !grass::grows_world(edge_pos + n_out * 2.5 + tangent * 5.0)
                || !grass::grows_world(edge_pos + n_out * 2.5 - tangent * 5.0)
            {
                continue;
            }

            // Snap normal to nearby existing town building street axes (within 12° -> 0° error).
            let (cx, cz) = cell_key(edge_pos, 32.0);
            let mut best_dot = 0.978_f32;
            let mut snapped = n_out;
            for dx in -1..=1 {
                for dz in -1..=1 {
                    if let Some(list) = bldg_grid.get(&(cx + dx, cz + dz)) {
                        for &(bp, byaw) in list {
                            if bp.distance(edge_pos) > 28.0 {
                                continue;
                            }
                            for k in 0..4 {
                                let a = byaw + k as f32 * FRAC_PI_2;
                                let dir = Ground::new(a.sin(), a.cos());
                                let d = dir.x * n_out.x + dir.y * n_out.y;
                                if d > best_dot {
                                    best_dot = d;
                                    snapped = dir;
                                }
                            }
                        }
                    }
                }
            }
            n_out = snapped;
            edges.push((edge_pos, n_out));
        }
    }
    edges
}

const ZONE_A_COMMERCIAL: [usize; 8] = [0, 1, 2, 5, 7, 8, 11, 12];
const ZONE_B_CIVIC: [usize; 5] = [3, 6, 9, 10, 13];
const ZONE_D_INDUSTRIAL: [usize; 7] = [4, 14, 15, 16, 17, 18, 19];

#[derive(Clone, Copy, PartialEq, Eq)]
enum UrbanZone {
    Commercial,
    Civic,
    Ruined,
    Industrial,
}

#[inline]
fn is_open_frame(mesh_name: &str) -> bool {
    matches!(
        mesh_name,
        "bldg_15_water_tower" | "bldg_17_watchtower" | "bldg_19_quarantine_gate"
    )
}

fn loot_zone_for_mesh(mesh_name: &str, idx: usize) -> LootZone {
    match mesh_name {
        "bldg_03_pharmacy" | "bldg_07_clinic" => LootZone::Medical,
        "bldg_10_police_post" | "bldg_17_watchtower" | "bldg_19_quarantine_gate" => {
            LootZone::Police
        }
        "bldg_01_corner_store"
        | "bldg_02_diner"
        | "bldg_08_pawn_shop"
        | "bldg_09_laundromat"
        | "bldg_12_hardware_store"
        | "bldg_13_barbershop"
        | "bldg_06_motel_wing"
        | "bldg_14_bus_depot" => LootZone::Commercial,
        "bldg_05_auto_garage"
        | "bldg_04_fire_station"
        | "bldg_15_water_tower"
        | "bldg_16_grain_silo"
        | "bldg_18_container_fort"
        | "bldg_20_radio_shack" => LootZone::Industrial,
        _ if idx % 3 == 0 => LootZone::StoryScene,
        _ => LootZone::Residential,
    }
}

/// Derives weighted town/district centers from `map::places()` so urban zoning follows real
/// settlements instead of arbitrary map coordinates.
fn extract_town_centers(start: Ground) -> Vec<Ground> {
    let mut cells: HashMap<(i32, i32), (f32, f32, u32)> = HashMap::new();
    for (pos, weight) in map::places() {
        let key = cell_key(pos, 96.0);
        let entry = cells.entry(key).or_insert((0.0, 0.0, 0));
        entry.0 += pos.x * weight as f32;
        entry.1 += pos.y * weight as f32;
        entry.2 += weight;
    }

    let mut raw: Vec<(Ground, u32)> = cells
        .into_values()
        .filter(|&(_, _, w)| w >= 5)
        .map(|(sx, sz, w)| (Ground::new(sx / w as f32, sz / w as f32), w))
        .collect();
    raw.sort_by(|a, b| b.1.cmp(&a.1));

    let mut centers: Vec<Ground> = Vec::new();
    for (c, _) in raw {
        if centers.iter().all(|prev| prev.distance(c) >= 90.0) {
            centers.push(c);
        }
    }
    if centers.is_empty() {
        centers.push(start);
    }
    centers
}

#[inline]
fn nearest_dist(p: Ground, centers: &[Ground]) -> f32 {
    centers
        .iter()
        .map(|&c| p.distance(c))
        .fold(f32::MAX, f32::min)
}

/// Emits 5 thin perimeter wall `Solid` boxes leaving a centered front doorway along `-v_axis`
/// (the road-facing facade), matching Bevy's `Quat::from_rotation_y(bevy_yaw)` and
/// `zs_core::Solid::to_world` with `yaw = -bevy_yaw`.
fn push_enterable_shell(
    solids: &mut Vec<Solid>,
    lot: Ground,
    bevy_yaw: f32,
    w: f32,
    d: f32,
    h: f32,
    min_y: f32,
    door_w: f32,
) {
    let solid_yaw = -bevy_yaw;
    let (sin_y, cos_y) = bevy_yaw.sin_cos();
    let u_axis = Ground::new(cos_y, -sin_y);
    let v_axis = Ground::new(sin_y, cos_y);
    let hw = w * 0.5;
    let hd = d * 0.5;
    let t = 0.35_f32;
    let door = door_w.min(w * 0.55).max(1.8);
    let side_w = (w - door) * 0.5;
    let base = min_y - 0.5;
    let height = h + 0.5;

    // Back wall (+v_axis)
    solids.push(Solid {
        centre: lot + v_axis * (hd - t * 0.5),
        half: Ground::new(hw, t * 0.5),
        yaw: solid_yaw,
        base,
        height,
    });
    // Left wall (-u_axis)
    solids.push(Solid {
        centre: lot - u_axis * (hw - t * 0.5),
        half: Ground::new(t * 0.5, hd),
        yaw: solid_yaw,
        base,
        height,
    });
    // Right wall (+u_axis)
    solids.push(Solid {
        centre: lot + u_axis * (hw - t * 0.5),
        half: Ground::new(t * 0.5, hd),
        yaw: solid_yaw,
        base,
        height,
    });
    if side_w > 0.05 {
        let front_centre = lot - v_axis * (hd - t * 0.5);
        let offset = door * 0.5 + side_w * 0.5;
        // Front-left wall (-v_axis, -u_axis)
        solids.push(Solid {
            centre: front_centre - u_axis * offset,
            half: Ground::new(side_w * 0.5, t * 0.5),
            yaw: solid_yaw,
            base,
            height,
        });
        // Front-right wall (-v_axis, +u_axis)
        solids.push(Solid {
            centre: front_centre + u_axis * offset,
            half: Ground::new(side_w * 0.5, t * 0.5),
            yaw: solid_yaw,
            base,
            height,
        });
    }
}

/// Emits 4 thin corner leg pillars for open-frame structures (water towers, watchtowers,
/// quarantine gates) so players can walk straight underneath and through them.
fn push_open_frame_pillars(
    solids: &mut Vec<Solid>,
    lot: Ground,
    bevy_yaw: f32,
    w: f32,
    d: f32,
    h: f32,
    min_y: f32,
) {
    let solid_yaw = -bevy_yaw;
    let (sin_y, cos_y) = bevy_yaw.sin_cos();
    let u_axis = Ground::new(cos_y, -sin_y);
    let v_axis = Ground::new(sin_y, cos_y);
    let half_leg = 0.225_f32;
    let u_off = (w * 0.5 - half_leg).max(0.5);
    let v_off = (d * 0.5 - half_leg).max(0.5);
    let base = min_y - 0.5;
    let height = h + 0.5;

    for su in [-1.0_f32, 1.0_f32] {
        for sv in [-1.0_f32, 1.0_f32] {
            solids.push(Solid {
                centre: lot + u_axis * (su * u_off) + v_axis * (sv * v_off),
                half: Ground::new(half_leg, half_leg),
                yaw: solid_yaw,
                base,
                height,
            });
        }
    }
}

fn new_building_spec(name: &str) -> (&'static str, f32, f32, f32) {
    NEW_BUILDING_SPECS
        .iter()
        .copied()
        .find(|&(n, _, _, _)| n == name)
        .expect("known building spec in NEW_BUILDING_SPECS")
}

/// Emits interior `LootAnchor`s well inside the hollow footprint.
/// When `count_override` is `Some(n)`, emits exactly `n` anchors (clamped to 1..=4).
#[allow(clippy::too_many_arguments)]
fn push_interior_loot_ex(
    arena: &Arena,
    loot_out: &mut Vec<LootAnchor>,
    lot: Ground,
    bevy_yaw: f32,
    w: f32,
    d: f32,
    mesh_name: &str,
    room_id: u32,
    rng: &mut Rng,
    count_override: Option<usize>,
    zone_override: Option<LootZone>,
) -> usize {
    let (sin_y, cos_y) = bevy_yaw.sin_cos();
    let u_axis = Ground::new(cos_y, -sin_y);
    let v_axis = Ground::new(sin_y, cos_y);
    let u_lim = (w * 0.5 - 1.1).max(0.2);
    let v_lim = (d * 0.5 - 1.1).max(0.2);
    let zone = zone_override.unwrap_or_else(|| loot_zone_for_mesh(mesh_name, room_id as usize));
    let count = count_override
        .unwrap_or_else(|| {
            if w * d >= 80.0 {
                4
            } else if w * d >= 45.0 {
                3
            } else {
                2
            }
        })
        .clamp(1, 4);
    const CORNERS: [(f32, f32); 4] = [(-0.72, 0.58), (0.72, 0.58), (-0.65, -0.45), (0.65, -0.45)];
    let mut added = 0usize;
    for k in 0..count {
        let (cu, cv) = CORNERS[(k + (room_id as usize % 4)) % 4];
        let u = (cu * u_lim + rng.signed() * (u_lim * 0.16)).clamp(-u_lim, u_lim);
        let v = (cv * v_lim + rng.signed() * (v_lim * 0.16)).clamp(-v_lim, v_lim);
        let p = lot + u_axis * u + v_axis * v;
        let y = surface_height(arena, p) + 0.04;
        if !y.is_finite() {
            continue;
        }
        let slot = match k {
            0 => SlotSize::Large,
            1 => SlotSize::Medium,
            _ => SlotSize::Small,
        };
        let yaw = (rng.signed() + 1.0) * 0.5 * TAU;
        loot_out.push(LootAnchor {
            x: p.x,
            y,
            z: p.y,
            yaw_q: LootAnchor::quantize_yaw(yaw),
            flags: LootAnchor::pack_flags(zone, slot, PoseMode::Upright, true, (k as u8) + 1),
            room_id,
        });
        added += 1;
    }
    added
}

/// Emits 2–4 grounded interior `LootAnchor`s well inside the hollow footprint.
fn push_interior_loot(
    arena: &Arena,
    loot_out: &mut Vec<LootAnchor>,
    lot: Ground,
    bevy_yaw: f32,
    w: f32,
    d: f32,
    mesh_name: &str,
    room_id: u32,
    rng: &mut Rng,
) -> usize {
    push_interior_loot_ex(
        arena,
        loot_out,
        lot,
        bevy_yaw,
        w,
        d,
        mesh_name,
        room_id,
        rng,
        None,
        None,
    )
}

/// Output counts produced by [`build_starting_settlement`].
struct SettlementStats {
    buildings: usize,
    barricades: usize,
    loot_anchors: usize,
}

/// Builds a fortified, 100% enterable survivor settlement in a neat perimeter (`15–34 m`) around
/// `start`, keeping the central courtyard open and the paved highway completely unobstructed.
#[allow(clippy::too_many_arguments)]
fn build_starting_settlement(
    arena: &Arena,
    start: Ground,
    town_centers: &[Ground],
    occ: &mut HashMap<(i32, i32), Vec<(Ground, f32)>>,
    items: &mut Vec<Placement>,
    solids: &mut Vec<Solid>,
    loot_anchors: &mut Vec<LootAnchor>,
    next_room_id: &mut u32,
    rng: &mut Rng,
    door_width: f32,
) -> SettlementStats {
    // Aim the quarantine gate toward the primary urban hub (default +X if degenerate).
    let raw_city = town_centers
        .first()
        .copied()
        .map(|c| c - start)
        .unwrap_or(Ground::new(1.0, 0.0));
    let city_len = raw_city.x.hypot(raw_city.y);
    let city_bearing = if city_len > 1.0 {
        raw_city.y.atan2(raw_city.x)
    } else {
        0.0
    };

    // `(mesh_name, bearing_offset_from_city_rad, loot_spec: Option<(count, zone)>)`
    const SETTLEMENT_PLAN: [(&str, f32, Option<(usize, LootZone)>); 9] = [
        ("bldg_19_quarantine_gate", 0.0, Some((2, LootZone::Police))),
        ("bldg_17_watchtower", -0.44, Some((2, LootZone::Police))),
        ("bldg_17_watchtower", 0.44, Some((2, LootZone::Police))),
        ("bldg_03_pharmacy", -1.08, Some((4, LootZone::Medical))),
        ("bldg_10_police_post", 1.08, Some((4, LootZone::Police))),
        ("bldg_01_corner_store", -2.02, Some((4, LootZone::Commercial))),
        ("bldg_18_container_fort", 2.02, Some((3, LootZone::Industrial))),
        ("bldg_20_radio_shack", -2.82, Some((3, LootZone::Industrial))),
        ("bldg_15_water_tower", 2.75, None),
    ];

    const ANGLE_OFFSETS: [f32; 22] = [
        0.0, 0.14, -0.14, 0.28, -0.28, 0.44, -0.44, 0.62, -0.62, 0.82, -0.82, 1.05, -1.05, 1.32,
        -1.32, 1.62, -1.62, 1.96, -1.96, 2.34, -2.34, PI,
    ];
    const RING_RADII: [f32; 8] = [19.0, 22.0, 25.0, 28.0, 16.5, 31.0, 15.0, 34.0];

    let check_settlement_lot = |center: Ground,
                                tangent: Ground,
                                n_out: Ground,
                                w: f32,
                                d: f32,
                                occ: &HashMap<(i32, i32), Vec<(Ground, f32)>>|
     -> Option<f32> {
        let rad = (w * 0.5).hypot(d * 0.5);
        if !occ_clear(occ, center, rad, 1.2) {
            return None;
        }
        let y0 = surface_height(arena, center);
        if !y0.is_finite() || arena.water_depth(center, y0) > 0.02 || y0 < 1.3 {
            return None;
        }
        let hw = w * 0.5;
        let hd = d * 0.5;
        let mut min_y = y0;
        for &u in &[-hw, 0.0, hw] {
            for &v in &[-hd, 0.0, hd] {
                let p = center + tangent * u + n_out * v;
                // Keep paved highway and central courtyard completely clear.
                if grass::paved(p) || p.distance(start) < 8.5 {
                    return None;
                }
                let g = arena.ground(p);
                let fy = surface_height(arena, p);
                if !fy.is_finite()
                    || g < 1.3
                    || arena.water_depth(p, fy) > 0.02
                    || (fy - y0).abs() > 0.95
                    || (arena.floor_at(p) - g).abs() > 0.25
                    || !arena.is_walkable(p, 0.9)
                {
                    return None;
                }
                min_y = min_y.min(fy);
            }
        }
        // Keep the courtyard-facing doorway apron dry and walkable.
        let apron = center - n_out * (hd + 1.4);
        let ay = surface_height(arena, apron);
        if !ay.is_finite() || arena.water_depth(apron, ay) > 0.02 || !arena.is_walkable(apron, 0.7) {
            return None;
        }
        Some(min_y)
    };

    let mut stats = SettlementStats {
        buildings: 0,
        barricades: 0,
        loot_anchors: 0,
    };

    for &(mesh_name, bearing_off, loot_spec) in &SETTLEMENT_PLAN {
        let (_, w, d, h) = new_building_spec(mesh_name);
        let base_bearing = city_bearing + bearing_off;
        let mut placed = false;

        'search: for &r in &RING_RADII {
            for &da in &ANGLE_OFFSETS {
                let a = base_bearing + da;
                let n_out = Ground::new(a.cos(), a.sin());
                let tangent = Ground::new(-n_out.y, n_out.x);
                let lot = start + n_out * r;
                let Some(min_y) = check_settlement_lot(lot, tangent, n_out, w, d, occ) else {
                    continue;
                };

                // Local -Z (`-n_out`) faces straight inward toward the starting courtyard.
                let bevy_yaw = n_out.x.atan2(n_out.y);
                if is_open_frame(mesh_name) {
                    push_open_frame_pillars(solids, lot, bevy_yaw, w, d, h, min_y);
                } else {
                    push_enterable_shell(solids, lot, bevy_yaw, w, d, h, min_y, door_width);
                }
                if let Some((count, zone)) = loot_spec {
                    stats.loot_anchors += push_interior_loot_ex(
                        arena,
                        loot_anchors,
                        lot,
                        bevy_yaw,
                        w,
                        d,
                        mesh_name,
                        *next_room_id,
                        rng,
                        Some(count),
                        Some(zone),
                    );
                    *next_room_id = next_room_id.wrapping_add(1);
                }

                items.push(Placement {
                    pack: KitPack::NewBldgs,
                    mesh_name: mesh_name.to_string(),
                    at: Vec3::new(lot.x, min_y - 0.08, lot.y),
                    rotation: Quat::from_rotation_y(bevy_yaw),
                    scale: 1.0,
                    cast_shadows: true,
                    entity: None,
                });
                occ_insert(occ, lot, (w * 0.5).hypot(d * 0.5));
                stats.buildings += 1;
                placed = true;
                break 'search;
            }
        }
        if !placed {
            warn!("Starting settlement could not find dry non-paved slot for {mesh_name}");
        }
    }

    // 2 defensive crashed barricade wrecks angled outside the outer perimeter, clear of roads/doors.
    const BARRICADE_BEARINGS: [f32; 2] = [-0.74, 0.74];
    const BARRICADE_RADII: [f32; 5] = [27.5, 30.5, 33.5, 24.5, 36.0];
    for (bi, &bearing_off) in BARRICADE_BEARINGS.iter().enumerate() {
        let base_bearing = city_bearing + bearing_off;
        'wreck: for &r in &BARRICADE_RADII {
            for &da in &ANGLE_OFFSETS {
                let a = base_bearing + da;
                let n_out = Ground::new(a.cos(), a.sin());
                let tangent = Ground::new(-n_out.y, n_out.x);
                let wreck_at = start + n_out * r;
                if !occ_clear(occ, wreck_at, 2.8, 1.8) {
                    continue;
                }
                let slant = if bi == 0 { 0.32 } else { -0.32 };
                let wreck_yaw = tangent.x.atan2(tangent.y) + slant;
                let (sin_y, cos_y) = wreck_yaw.sin_cos();
                let wu = Ground::new(cos_y, -sin_y);
                let wv = Ground::new(sin_y, cos_y);
                // Ensure the entire barricade wreck footprint stays off paved asphalt and dry.
                let mut clear = true;
                for &su in &[-0.95_f32, 0.0, 0.95] {
                    for &sv in &[-2.25_f32, 0.0, 2.25] {
                        let p = wreck_at + wu * su + wv * sv;
                        let py = surface_height(arena, p);
                        if grass::paved(p)
                            || !py.is_finite()
                            || arena.water_depth(p, py) > 0.02
                            || !arena.is_walkable(p, 0.65)
                        {
                            clear = false;
                            break;
                        }
                    }
                    if !clear {
                        break;
                    }
                }
                if !clear {
                    continue;
                }
                let Some((pos, rot)) = ground_on_slope(arena, wreck_at, wreck_yaw, 1.4, 0.06, 0.85)
                else {
                    continue;
                };
                let name = CRASH_WRECK_NAMES[(bi * 2) % CRASH_WRECK_NAMES.len()].to_string();
                items.push(Placement {
                    pack: KitPack::Props,
                    mesh_name: name,
                    at: pos,
                    rotation: rot,
                    scale: 1.0,
                    cast_shadows: true,
                    entity: None,
                });
                solids.push(Solid {
                    centre: wreck_at,
                    half: Ground::new(0.95, 2.25),
                    yaw: -wreck_yaw,
                    base: pos.y - 0.2,
                    height: 1.65,
                });
                occ_insert(occ, wreck_at, 2.8);
                stats.barricades += 1;
                break 'wreck;
            }
        }
    }

    stats
}

/// Generates organized multi-block city expansion lots extending `~320 m` outward from the top
/// 2 urban hubs, aligned to each hub's dominant existing building street axis. Uses an `18.5 m`
/// lot pitch along blocks while reserving every 3rd row/column as a clear avenue/cross-street.
fn extract_city_expansion_lots(
    arena: &Arena,
    town_centers: &[Ground],
    start: Ground,
) -> Vec<(Ground, Ground)> {
    const LOT_PITCH: f32 = 18.5;
    const GRID_HALF_STEPS: i32 = 17; // 17 * 18.5 m = 314.5 m (~320 m outward)
    const EXPANSION_RADIUS: f32 = 320.0;
    const AXIS_SCAN_RADIUS: f32 = 180.0;

    let existing_bldgs: Vec<(Ground, f32)> = map::placements()
        .all(b'B')
        .map(|b| (Ground::new(b.at[0], b.at[2]), b.yaw))
        .collect();

    let mut lots = Vec::new();
    for &hub in town_centers.iter().take(2) {
        // 4-fold circular mean recovers the dominant street grid orientation modulo 90°.
        let (mut sum_cos4, mut sum_sin4) = (0.0_f32, 0.0_f32);
        for &(bp, byaw) in &existing_bldgs {
            if bp.distance(hub) <= AXIS_SCAN_RADIUS {
                let a4 = 4.0 * byaw;
                sum_cos4 += a4.cos();
                sum_sin4 += a4.sin();
            }
        }
        let grid_yaw = if sum_cos4.hypot(sum_sin4) > 0.5 {
            0.25 * sum_sin4.atan2(sum_cos4)
        } else {
            0.0
        };
        let u_axis = Ground::new(grid_yaw.cos(), -grid_yaw.sin());
        let v_axis = Ground::new(grid_yaw.sin(), grid_yaw.cos());

        for iu in -GRID_HALF_STEPS..=GRID_HALF_STEPS {
            // Reserve every 3rd column as a clear wide avenue (>= 15 m).
            let mu = iu.rem_euclid(3);
            if mu == 0 {
                continue;
            }
            for iv in -GRID_HALF_STEPS..=GRID_HALF_STEPS {
                // Reserve every 3rd row as a clear wide cross-street (>= 15 m).
                let mv = iv.rem_euclid(3);
                if mv == 0 {
                    continue;
                }
                let p = hub + u_axis * (iu as f32 * LOT_PITCH) + v_axis * (iv as f32 * LOT_PITCH);
                if p.distance(hub) > EXPANSION_RADIUS || p.distance(start) < SETTLEMENT_SAFE_RADIUS
                {
                    continue;
                }
                if grass::paved(p) {
                    continue;
                }
                let y = surface_height(arena, p);
                if !y.is_finite()
                    || y < 1.3
                    || arena.water_depth(p, y) > 0.02
                    || !arena.is_walkable(p, 1.0)
                {
                    continue;
                }
                // Face each lot's front (-n_out) straight out toward its adjacent reserved avenue.
                let n_out = if (iu + iv) % 2 == 0 {
                    if mu == 1 { u_axis } else { -u_axis }
                } else if mv == 1 {
                    v_axis
                } else {
                    -v_axis
                };
                lots.push((p, n_out));
            }
        }
    }

    lots.sort_by(|a, b| {
        nearest_dist(a.0, town_centers)
            .partial_cmp(&nearest_dist(b.0, town_centers))
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    lots
}

/// Computes a fortified starting survivor settlement, road-following urban layout, and 2×
/// multi-block city expansion zoned around real town centers with enterable hollow colliders,
/// interior loot anchors, doorway-safe crash wrecks, shoulder-parked cars, and corpses.
pub fn compute_layout(arena: &Arena) -> (Vec<Placement>, Vec<Solid>, Vec<LootAnchor>, String) {
    let mut items = Vec::new();
    let mut solids = Vec::new();
    let mut loot_anchors = Vec::new();
    if !map::is_on() {
        return (items, solids, loot_anchors, String::new());
    }

    let start = settlement_center(arena);
    let town_centers = extract_town_centers(start);
    let mut rng = Rng::new(0x7100_DE57);

    let mut occ: HashMap<(i32, i32), Vec<(Ground, f32)>> = HashMap::new();
    // Seed occupied grid with existing parked cars so nothing blocks or overlaps them.
    let existing_cars: Vec<Ground> = map::placements()
        .all(b'C')
        .map(|c| Ground::new(c.at[0], c.at[2]))
        .collect();
    for &c in &existing_cars {
        occ_insert(&mut occ, c, 5.5);
    }

    const DOOR_WIDTH: f32 = 2.4;
    let mut next_room_id = 0x4000_0000_u32;

    // 1. Place the fortified starting settlement FIRST so all city buildings respect its footprint.
    let settlement = build_starting_settlement(
        arena,
        start,
        &town_centers,
        &mut occ,
        &mut items,
        &mut solids,
        &mut loot_anchors,
        &mut next_room_id,
        &mut rng,
        DOOR_WIDTH,
    );
    // Reserve the open central settlement courtyard against any subsequent city/prop lots.
    occ_insert(&mut occ, start, 20.0);

    // 2. Collect primary road-edge lots (sorted from spawn outward) + 2× city expansion grid lots.
    let mut road_edges = extract_road_edges(arena);
    road_edges.sort_by(|a, b| {
        a.0.distance(start)
            .partial_cmp(&b.0.distance(start))
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    let expansion_lots = extract_city_expansion_lots(arena, &town_centers, start);
    let primary_edge_count = road_edges.len();
    let expansion_candidate_count = expansion_lots.len();
    let candidate_lots: Vec<(Ground, Ground, bool)> = road_edges
        .iter()
        .map(|&(pos, n)| (pos, n, false))
        .chain(expansion_lots.into_iter().map(|(pos, n)| (pos, n, true)))
        .collect();

    // Check oriented 9-point footprint + 2 front-buffer points off paved asphalt.
    let check_lot = |center: Ground,
                     tangent: Ground,
                     n_out: Ground,
                     w: f32,
                     d: f32,
                     occ: &HashMap<(i32, i32), Vec<(Ground, f32)>>|
     -> Option<f32> {
        let rad = (w * 0.5).hypot(d * 0.5);
        if !occ_clear(occ, center, rad, 1.8) {
            return None;
        }
        let y0 = surface_height(arena, center);
        if arena.water_depth(center, y0) > 0.02 || y0 < 1.3 {
            return None;
        }
        let mut min_y = y0;
        let hw = w * 0.5;
        let hd = d * 0.5;
        for &u in &[-hw, 0.0, hw] {
            for &v in &[-hd, 0.0, hd] {
                let p = center + tangent * u + n_out * v;
                if grass::paved(p) {
                    return None;
                }
                let g = arena.ground(p);
                let fy = surface_height(arena, p);
                if g < 1.3
                    || arena.water_depth(p, fy) > 0.02
                    || (fy - y0).abs() > 0.65
                    || (arena.floor_at(p) - g).abs() > 0.25
                    || !arena.is_walkable(p, 1.2)
                {
                    return None;
                }
                min_y = min_y.min(fy);
            }
        }
        // Front sidewalk buffer: ensure facade never overhangs road asphalt.
        for &u in &[-w * 0.4, w * 0.4] {
            let p = center + tangent * u - n_out * (hd + 1.2);
            if grass::paved(p) {
                return None;
            }
        }
        Some(min_y)
    };

    const MAX_PER_64M_TILE: usize = 16;
    const ZONE_A_CAP: usize = 125;
    const ZONE_B_CAP: usize = 50;
    const ZONE_C_CAP: usize = 300;
    const ZONE_D_CAP: usize = 95;
    const CIVIC_MIN_SPACING: f32 = 55.0;

    let mut tile_counts: HashMap<(i32, i32), usize> = HashMap::new();
    let mut ruin_cluster_counts: HashMap<(i32, i32), usize> = HashMap::new();
    let mut civic_positions: Vec<Ground> = Vec::new();
    // `(lot_center, bevy_yaw, n_out, tangent, half_w, half_d, zone, open_frame)`
    let mut placed_buildings: Vec<(Ground, f32, Ground, Ground, f32, f32, UrbanZone, bool)> =
        Vec::new();
    let mut zone_a_count = 0usize;
    let mut zone_b_count = 0usize;
    let mut zone_c_count = 0usize;
    let mut zone_d_count = 0usize;
    let mut expansion_placed = 0usize;
    let mut interior_loot_count = settlement.loot_anchors;

    for (idx, &(edge_pos, n_out, is_expansion)) in candidate_lots.iter().enumerate() {
        if zone_a_count >= ZONE_A_CAP
            && zone_b_count >= ZONE_B_CAP
            && zone_c_count >= ZONE_C_CAP
            && zone_d_count >= ZONE_D_CAP
        {
            break;
        }
        let tile = cell_key(edge_pos, 64.0);
        if tile_counts.get(&tile).copied().unwrap_or(0) >= MAX_PER_64M_TILE {
            continue;
        }
        let tangent = Ground::new(-n_out.y, n_out.x);
        // Local -Z faces the road (`-n_out`), so bevy_yaw = atan2(n_out.x, n_out.y).
        let bevy_yaw = n_out.x.atan2(n_out.y);

        let dist_to_town = nearest_dist(edge_pos, &town_centers);
        let block = cell_key(edge_pos, 42.0);
        let block_hash = (block.0.wrapping_mul(73_856_093) ^ block.1.wrapping_mul(19_349_663))
            .unsigned_abs();
        let cluster_cap = if is_expansion {
            4 + (block_hash % 3) as usize
        } else {
            3 + (block_hash % 4) as usize
        };
        let cluster_used = ruin_cluster_counts.get(&block).copied().unwrap_or(0);

        let urban_lot_ordinal = zone_a_count + zone_b_count + zone_c_count;
        let wants_civic = dist_to_town <= 185.0
            && zone_b_count < ZONE_B_CAP
            && (urban_lot_ordinal % 10 == 3 || idx % 17 == 0)
            && civic_positions
                .iter()
                .all(|c| c.distance(edge_pos) >= CIVIC_MIN_SPACING);

        let wants_ruin_cluster = dist_to_town >= 65.0
            && dist_to_town <= 320.0
            && zone_c_count < ZONE_C_CAP
            && cluster_used < cluster_cap
            && if dist_to_town <= 125.0 {
                block_hash % 3 == 0
            } else {
                block_hash % 4 != 0
            };

        let target_zone = if wants_civic {
            UrbanZone::Civic
        } else if wants_ruin_cluster {
            UrbanZone::Ruined
        } else if dist_to_town <= 135.0 && zone_a_count < ZONE_A_CAP {
            UrbanZone::Commercial
        } else if dist_to_town > 160.0 && zone_d_count < ZONE_D_CAP {
            UrbanZone::Industrial
        } else if zone_c_count < ZONE_C_CAP && cluster_used < cluster_cap && dist_to_town <= 320.0 {
            UrbanZone::Ruined
        } else {
            continue;
        };

        let (pack, mesh_name, w, d, h, setback) = match target_zone {
            UrbanZone::Commercial => {
                let spec_idx = ZONE_A_COMMERCIAL[zone_a_count % ZONE_A_COMMERCIAL.len()];
                let (name, w, d, h) = NEW_BUILDING_SPECS[spec_idx];
                (KitPack::NewBldgs, name.to_string(), w, d, h, 1.8_f32)
            }
            UrbanZone::Civic => {
                let spec_idx = ZONE_B_CIVIC[zone_b_count % ZONE_B_CIVIC.len()];
                let (name, w, d, h) = NEW_BUILDING_SPECS[spec_idx];
                (KitPack::NewBldgs, name.to_string(), w, d, h, 2.6_f32)
            }
            UrbanZone::Ruined => {
                let variant = (zone_c_count % 30) + 1;
                (
                    KitPack::Ruins,
                    format!("ruin_{variant:02}"),
                    10.2_f32,
                    8.8_f32,
                    5.2_f32,
                    2.0_f32,
                )
            }
            UrbanZone::Industrial => {
                let spec_idx = ZONE_D_INDUSTRIAL[zone_d_count % ZONE_D_INDUSTRIAL.len()];
                let (name, w, d, h) = NEW_BUILDING_SPECS[spec_idx];
                (KitPack::NewBldgs, name.to_string(), w, d, h, 3.0_f32)
            }
        };

        let lot = if is_expansion {
            edge_pos
        } else {
            edge_pos + n_out * (setback + d * 0.5)
        };
        let Some(min_y) = check_lot(lot, tangent, n_out, w, d, &occ) else {
            continue;
        };

        let open_frame = matches!(pack, KitPack::NewBldgs) && is_open_frame(&mesh_name);
        if open_frame {
            push_open_frame_pillars(&mut solids, lot, bevy_yaw, w, d, h, min_y);
        } else {
            push_enterable_shell(&mut solids, lot, bevy_yaw, w, d, h, min_y, DOOR_WIDTH);
        }
        interior_loot_count += push_interior_loot(
            arena,
            &mut loot_anchors,
            lot,
            bevy_yaw,
            w,
            d,
            &mesh_name,
            next_room_id,
            &mut rng,
        );
        next_room_id = next_room_id.wrapping_add(1);

        items.push(Placement {
            pack,
            mesh_name,
            at: Vec3::new(lot.x, min_y - 0.08, lot.y),
            rotation: Quat::from_rotation_y(bevy_yaw),
            scale: 1.0,
            cast_shadows: true,
            entity: None,
        });
        occ_insert(&mut occ, lot, (w * 0.5).hypot(d * 0.5));
        *tile_counts.entry(tile).or_default() += 1;
        if is_expansion {
            expansion_placed += 1;
        }
        placed_buildings.push((
            lot,
            bevy_yaw,
            n_out,
            tangent,
            w * 0.5,
            d * 0.5,
            target_zone,
            open_frame,
        ));
        match target_zone {
            UrbanZone::Commercial => zone_a_count += 1,
            UrbanZone::Civic => {
                zone_b_count += 1;
                civic_positions.push(lot);
            }
            UrbanZone::Ruined => {
                zone_c_count += 1;
                *ruin_cluster_counts.entry(block).or_default() += 1;
            }
            UrbanZone::Industrial => zone_d_count += 1,
        }
    }

    // Doorway-safe crashed-into-building car wrecks offset into facade corners so every centered
    // 2.4 m front doorway remains 100% unobstructed (+ slope tilt + Solid + story loot).
    let mut crash_count = 0usize;
    let mut crash_loot_count = 0usize;
    for (i, &(bpos, byaw, n_out, tangent, bw, bd, zone, open_frame)) in
        placed_buildings.iter().enumerate()
    {
        if open_frame || crash_count >= 80 {
            continue;
        }
        let eligible = match zone {
            UrbanZone::Civic => true,
            UrbanZone::Ruined => i % 3 == 0,
            UrbanZone::Industrial => i % 4 == 0,
            UrbanZone::Commercial => i % 7 == 0,
        };
        if !eligible {
            continue;
        }
        let face = -n_out;
        let side_sign = if (crash_count + i) % 2 == 0 {
            1.0_f32
        } else {
            -1.0_f32
        };
        // Always stay well outside the centered 2.4 m doorway even with ±0.24 rad yaw.
        let lateral = (bw * 0.55).max(2.75);
        let car_at = bpos + face * (bd + 2.1) + tangent * (side_sign * lateral);
        let y_check = surface_height(arena, car_at);
        if arena.water_depth(car_at, y_check) > 0.02
            || !arena.is_walkable(car_at, 0.9)
            || !occ_clear(&occ, car_at, 2.2, 0.5)
        {
            continue;
        }
        let crash_yaw = byaw + rng.signed() * 0.24;
        let Some((pos, rot)) = ground_on_slope(arena, car_at, crash_yaw, 1.4, 0.06, 0.85) else {
            continue;
        };
        let name = CRASH_WRECK_NAMES[crash_count % CRASH_WRECK_NAMES.len()].to_string();
        items.push(Placement {
            pack: KitPack::Props,
            mesh_name: name,
            at: pos,
            rotation: rot,
            scale: 1.0,
            cast_shadows: true,
            entity: None,
        });
        solids.push(Solid {
            centre: car_at,
            half: Ground::new(0.95, 2.25),
            yaw: -crash_yaw,
            base: pos.y - 0.2,
            height: 1.65,
        });
        occ_insert(&mut occ, car_at, 2.4);
        crash_count += 1;

        // Story-scene loot anchor beside half the crash wrecks (clear of the car Solid).
        if crash_count % 2 == 0 {
            let loot_at = car_at + tangent * (side_sign * 2.15);
            let ly = surface_height(arena, loot_at);
            if ly.is_finite()
                && arena.water_depth(loot_at, ly) <= 0.02
                && arena.is_walkable(loot_at, 0.7)
            {
                let slot = if crash_count % 4 == 0 {
                    SlotSize::Large
                } else {
                    SlotSize::Medium
                };
                loot_anchors.push(LootAnchor {
                    x: loot_at.x,
                    y: ly + 0.04,
                    z: loot_at.y,
                    yaw_q: LootAnchor::quantize_yaw((rng.signed() + 1.0) * 0.5 * TAU),
                    flags: LootAnchor::pack_flags(
                        LootZone::StoryScene,
                        slot,
                        PoseMode::Upright,
                        false,
                        10,
                    ),
                    room_id: next_room_id,
                });
                next_room_id = next_room_id.wrapping_add(1);
                crash_loot_count += 1;
            }
        }

        // Grounded, slope-aligned street corpse beside half the crash sites.
        if crash_count % 2 == 0 {
            let corpse_at = car_at + tangent * (side_sign * bw.min(2.6));
            let cy = surface_height(arena, corpse_at);
            if arena.water_depth(corpse_at, cy) <= 0.02
                && arena.is_walkable(corpse_at, 0.75)
                && occ_clear(&occ, corpse_at, 0.9, 0.2)
            {
                let corpse_yaw = (rng.signed() + 1.0) * 0.5 * TAU;
                if let Some((cpos, crot)) =
                    ground_on_slope(arena, corpse_at, corpse_yaw, 0.85, 0.03, 0.40)
                {
                    items.push(Placement {
                        pack: KitPack::Props,
                        mesh_name: CORPSE_NAMES[crash_count % CORPSE_NAMES.len()].to_string(),
                        at: cpos,
                        rotation: crot,
                        scale: 1.0,
                        cast_shadows: false,
                        entity: None,
                    });
                }
            }
        }
    }

    // Abandoned cars with corpses parked PARALLEL to real road shoulders (+ slope tilt + Solid).
    let mut car_count = 0usize;
    let mut parked_cars: Vec<Ground> = Vec::new();
    for &(edge_pos, n_out) in &road_edges {
        if car_count >= 80 {
            break;
        }
        let shoulder_at = edge_pos - n_out * 1.1;
        if shoulder_at.distance(start) < 26.0 {
            continue;
        }
        if parked_cars.iter().any(|p| p.distance(shoulder_at) < 28.0) {
            continue;
        }
        let y_check = surface_height(arena, shoulder_at);
        if arena.water_depth(shoulder_at, y_check) > 0.02
            || !arena.is_walkable(shoulder_at, 1.0)
            || !occ_clear(&occ, shoulder_at, 2.3, 1.0)
        {
            continue;
        }
        let tangent = Ground::new(-n_out.y, n_out.x);
        let dir = if rng.signed() >= 0.0 {
            tangent
        } else {
            -tangent
        };
        let car_yaw = dir.x.atan2(dir.y) + rng.signed() * 0.08;
        let Some((pos, rot)) = ground_on_slope(arena, shoulder_at, car_yaw, 1.4, 0.06, 0.80) else {
            continue;
        };
        let name = CORPSE_CAR_NAMES[car_count % CORPSE_CAR_NAMES.len()].to_string();
        items.push(Placement {
            pack: KitPack::Props,
            mesh_name: name,
            at: pos,
            rotation: rot,
            scale: 1.0,
            cast_shadows: true,
            entity: None,
        });
        solids.push(Solid {
            centre: shoulder_at,
            half: Ground::new(0.90, 2.15),
            yaw: -car_yaw,
            base: pos.y - 0.2,
            height: 1.6,
        });
        occ_insert(&mut occ, shoulder_at, 2.4);
        parked_cars.push(shoulder_at);
        car_count += 1;
    }

    // Scattered corpses along sidewalks in front of road-aligned buildings (slope-aligned, never floating).
    let mut corpse_count = 0usize;
    for (i, &(bpos, _byaw, n_out, tangent, bw, bd, _zone, _open_frame)) in
        placed_buildings.iter().enumerate()
    {
        if corpse_count >= 140 || i % 2 != 0 {
            continue;
        }
        let face = -n_out;
        let at = bpos + face * (bd + 2.6) + tangent * (rng.signed() * (bw * 0.8));
        let y_check = surface_height(arena, at);
        if arena.water_depth(at, y_check) > 0.02
            || at.distance(start) < 8.0
            || !arena.is_walkable(at, 0.75)
            || !occ_clear(&occ, at, 0.9, 0.2)
        {
            continue;
        }
        let yaw = (rng.signed() + 1.0) * 0.5 * TAU;
        let Some((pos, rot)) = ground_on_slope(arena, at, yaw, 0.85, 0.03, 0.40) else {
            continue;
        };
        items.push(Placement {
            pack: KitPack::Props,
            mesh_name: CORPSE_NAMES[corpse_count % CORPSE_NAMES.len()].to_string(),
            at: pos,
            rotation: rot,
            scale: 1.0,
            cast_shadows: false,
            entity: None,
        });
        corpse_count += 1;
    }

    let summary = format!(
        "Zoned destruction layout: settlement={} bldgs + {} barricades ({} loot), {} town centers, {} road edges + {} expansion lots ({} placed) -> A(commercial)={}, B(civic)={}, C(ruins)={}, D(industrial)={}, {} crash wrecks, {} corpse cars, {} street corpses ({} solids, {} interior + {} crash loot anchors)",
        settlement.buildings,
        settlement.barricades,
        settlement.loot_anchors,
        town_centers.len(),
        primary_edge_count,
        expansion_candidate_count,
        expansion_placed,
        zone_a_count,
        zone_b_count,
        zone_c_count,
        zone_d_count,
        crash_count,
        car_count,
        corpse_count,
        solids.len(),
        interior_loot_count,
        crash_loot_count
    );
    (items, solids, loot_anchors, summary)
}

fn stream_destruction(
    mut commands: Commands,
    kits: Res<DestructionKits>,
    mut world: ResMut<DestructionWorld>,
    player: Single<&Player>,
) {
    if !kits.ready {
        return;
    }
    let you = player.body.position;
    let in_sq = STREAM_IN_DIST * STREAM_IN_DIST;
    let out_sq = STREAM_OUT_DIST * STREAM_OUT_DIST;
    let mut spawned = 0usize;

    for item in &mut world.items {
        let dx = item.at.x - you.x;
        let dz = item.at.z - you.y;
        let d2 = dx * dx + dz * dz;

        if let Some(ent) = item.entity {
            if d2 > out_sq {
                commands.entity(ent).despawn();
                item.entity = None;
            }
        } else if d2 <= in_sq && spawned < MAX_SPAWN_PER_FRAME {
            let pack_id = match item.pack {
                KitPack::NewBldgs => 0,
                KitPack::Ruins => 1,
                KitPack::Props => 2,
            };
            let Some(prims) = kits.cache.get(&(pack_id, item.mesh_name.clone())) else {
                continue;
            };
            let parent = commands
                .spawn((
                    DestructionProp,
                    Transform::from_translation(item.at)
                        .with_rotation(item.rotation)
                        .with_scale(Vec3::splat(item.scale)),
                    Visibility::default(),
                ))
                .with_children(|p| {
                    for (mesh, mat) in prims {
                        let mut child = p.spawn((Mesh3d(mesh.clone()), MeshMaterial3d(mat.clone())));
                        if !item.cast_shadows {
                            child.insert(NotShadowCaster);
                        }
                    }
                })
                .id();
            item.entity = Some(parent);
            spawned += 1;
        }
    }
}
