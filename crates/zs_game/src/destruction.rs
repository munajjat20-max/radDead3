//! Organized post-apocalyptic urban density & destruction streaming for RadDead:
//!
//! Loads 3 Blender-built PBR GLB kits (`new_buildings_20.glb`, `ruined_buildings_30.glb`,
//! `destruction_props.glb`) and organizes them onto **orthogonal street-aligned city blocks**
//! (`20 m` lots separated by `14 m` street avenues, clear of existing buildings, roads, cars,
//! water, and the player's starting square):
//! - **20 new building types** (stores, diner, pharmacy, fire station, garage, motel, clinic,
//!   chapel, watchtower, water tower, silos, container fort, quarantine checkpoint, radio shack…)
//! - **30 ruined / collapsed building variants** with blown-out walls, rubble, and moss
//! - **Crashed-into-building car wrecks** angled nose-first into street-facing building facades
//! - **Abandoned cars with corpses inside** parked along street shoulders
//! - **Scattered street corpses** on sidewalks & alleys
//!
//! `compute_layout(&arena)` runs at startup before `NavGrid` is built and returns real
//! `zs_core::Solid` collision boxes for every building, ruin, and car wreck so players,
//! zombies, bullets, and vehicles collide cleanly with them.

use std::collections::HashMap;
use std::f32::consts::{FRAC_PI_2, PI, TAU};

use bevy::gltf::{Gltf, GltfMesh};
use bevy::pbr::NotShadowCaster;
use bevy::prelude::*;
use zs_core::{Arena, Rng, Solid, Vec2 as Ground};

use crate::map;
use crate::player::Player;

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
    yaw: f32,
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

#[derive(Resource, Default)]
pub struct DestructionWorld {
    pub items: Vec<Placement>,
}

#[derive(Component)]
struct DestructionProp;

pub struct DestructionPlugin;

impl Plugin for DestructionPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, load_kits)
            .add_systems(Update, (prepare_kits, stream_destruction));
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
            perceptual_roughness: 0.9,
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

/// Computes an organized, orthogonal city-block layout of 20 new building types, 30 ruined
/// building variants, crashed-into-building cars, cars with corpses, and scattered street corpses,
/// returning `(placements, solids)` so every structure and wreck has real `Arena` physics collision.
pub fn compute_layout(arena: &Arena) -> (Vec<Placement>, Vec<Solid>) {
    let mut items = Vec::new();
    let mut solids = Vec::new();
    if !map::is_on() {
        return (items, solids);
    }

    let start = map::start(arena);
    let mut rng = Rng::new(0x7100_DE57);

    // Existing cars mark road corridors & parking lots; keep buildings clear of them!
    let existing_cars: Vec<Ground> = map::placements()
        .all(b'C')
        .map(|c| Ground::new(c.at[0], c.at[2]))
        .collect();

    let mut occupied: Vec<(Ground, f32)> = Vec::new();
    // Keep a generous 20 m clear plaza around the player's starting square.
    occupied.push((start, 20.0));

    let footprint_clear = |at: Ground, hx: f32, hz: f32, occ: &[(Ground, f32)]| -> Option<f32> {
        let y = arena.floor_at(at);
        if arena.water_depth(at, y) > 0.02 || y < 1.1 {
            return None;
        }
        let rad = hx.hypot(hz) + 1.5;
        for &(p, r) in occ {
            if p.distance(at) < r + rad {
                return None;
            }
        }
        // Keep away from road-parked cars so buildings never sit on asphalt roads.
        for &c in &existing_cars {
            if c.distance(at) < rad + 7.5 {
                return None;
            }
        }
        // Verify center, all 4 corners, AND a 4 m road-setback halo are flat, dry, off paved
        // roads/yards (`grass::paved`), and clear of existing buildings/solids.
        let checks = [
            at,
            at + Ground::new(hx, hz),
            at + Ground::new(-hx, hz),
            at + Ground::new(hx, -hz),
            at + Ground::new(-hx, -hz),
            at + Ground::new(hx + 4.0, 0.0),
            at + Ground::new(-hx - 4.0, 0.0),
            at + Ground::new(0.0, hz + 4.0),
            at + Ground::new(0.0, -hz - 4.0),
        ];
        for (idx, p) in checks.into_iter().enumerate() {
            if crate::grass::paved(p) {
                return None;
            }
            if idx < 5 {
                let py = arena.floor_at(p);
                if (py - y).abs() > 0.95 || arena.water_depth(p, py) > 0.02 {
                    return None;
                }
                if !arena.is_walkable(p, 1.4) {
                    return None;
                }
            }
        }
        Some(y)
    };

    // Build an organized orthogonal city-block grid around the central town and outer districts:
    // - Lots spaced every 20 m inside 2×2 building blocks
    // - Every 3rd grid line is reserved as a 20 m wide N-S / E-W street avenue (never built on!)
    let mut candidate_lots: Vec<(Ground, f32)> = Vec::new();
    const CELL: f32 = 20.0;
    for gx in -18_i32..=18 {
        if gx.rem_euclid(3) == 0 {
            continue; // N-S avenue corridor
        }
        for gz in -18_i32..=18 {
            if gz.rem_euclid(3) == 0 {
                continue; // E-W avenue corridor
            }
            let pos = Ground::new(gx as f32 * CELL, gz as f32 * CELL);
            // Face the nearest street avenue cleanly along cardinal axes!
            let yaw = if gx.rem_euclid(3) == 1 {
                FRAC_PI_2 // faces West avenue
            } else if gz.rem_euclid(3) == 1 {
                0.0 // faces North avenue
            } else {
                PI // faces South avenue
            };
            candidate_lots.push((pos, yaw));
        }
    }
    // Sort lots from town center outward so central blocks fill cleanly first.
    candidate_lots.sort_by(|a, b| {
        a.0.distance(start)
            .partial_cmp(&b.0.distance(start))
            .unwrap_or(std::cmp::Ordering::Equal)
    });

    let mut placed_buildings: Vec<(Ground, f32, f32, f32)> = Vec::new();
    let mut bldg_count = 0usize;
    let mut ruin_count = 0usize;

    for (idx, (lot, yaw)) in candidate_lots.into_iter().enumerate() {
        if bldg_count >= 80 && ruin_count >= 120 {
            break;
        }
        // Alternate ~40% new buildings and ~60% ruined buildings across town blocks.
        let place_ruin = (idx % 5 == 0 || idx % 5 == 2 || idx % 5 == 4) && ruin_count < 120;
        if !place_ruin && bldg_count < 80 {
            let (name, w, d, h) = NEW_BUILDING_SPECS[bldg_count % NEW_BUILDING_SPECS.len()];
            let (hx, hz) = if (yaw - FRAC_PI_2).abs() < 0.1 {
                (d * 0.5, w * 0.5)
            } else {
                (w * 0.5, d * 0.5)
            };
            if let Some(y) = footprint_clear(lot, hx, hz, &occupied) {
                items.push(Placement {
                    pack: KitPack::NewBldgs,
                    mesh_name: name.to_string(),
                    at: Vec3::new(lot.x, y - 0.15, lot.y),
                    yaw,
                    scale: 1.0,
                    cast_shadows: true,
                    entity: None,
                });
                solids.push(Solid {
                    centre: lot,
                    half: Ground::new(w * 0.5, d * 0.5),
                    yaw,
                    base: y - 0.5,
                    height: h + 0.5,
                });
                occupied.push((lot, hx.hypot(hz) + 1.5));
                placed_buildings.push((lot, yaw, w * 0.5, d * 0.5));
                bldg_count += 1;
            }
        } else if ruin_count < 120 {
            let variant = (ruin_count % 30) + 1;
            let (w, d, h) = (10.2, 8.8, 5.2);
            let (hx, hz) = if (yaw - FRAC_PI_2).abs() < 0.1 {
                (d * 0.5, w * 0.5)
            } else {
                (w * 0.5, d * 0.5)
            };
            if let Some(y) = footprint_clear(lot, hx, hz, &occupied) {
                items.push(Placement {
                    pack: KitPack::Ruins,
                    mesh_name: format!("ruin_{variant:02}"),
                    at: Vec3::new(lot.x, y - 0.15, lot.y),
                    yaw,
                    scale: 1.0,
                    cast_shadows: true,
                    entity: None,
                });
                solids.push(Solid {
                    centre: lot,
                    half: Ground::new(w * 0.48, d * 0.48),
                    yaw,
                    base: y - 0.5,
                    height: h + 0.5,
                });
                occupied.push((lot, hx.hypot(hz) + 1.5));
                placed_buildings.push((lot, yaw, w * 0.5, d * 0.5));
                ruin_count += 1;
            }
        }
    }

    // Crashed-into-building car wrecks angled nose-first against street-facing walls (+ real Solid!)
    for (i, &(bpos, byaw, bw, bd)) in placed_buildings.iter().enumerate() {
        if i % 4 != 0 || i > 200 {
            continue;
        }
        // Street-facing front normal (-Z in local building frame rotated by yaw)
        let front = Ground::new(-byaw.sin(), -byaw.cos());
        let car_at = bpos + front * (bd + 2.2);
        let y = arena.floor_at(car_at);
        if arena.water_depth(car_at, y) > 0.02 || !arena.is_walkable(car_at, 1.0) {
            continue;
        }
        // Nose points straight into the building wall with a slight crash angle.
        let crash_yaw = byaw + rng.signed() * 0.28;
        let name = CRASH_WRECK_NAMES[i % CRASH_WRECK_NAMES.len()].to_string();
        items.push(Placement {
            pack: KitPack::Props,
            mesh_name: name,
            at: Vec3::new(car_at.x, y - 0.04, car_at.y),
            yaw: crash_yaw,
            scale: 1.0,
            cast_shadows: true,
            entity: None,
        });
        solids.push(Solid {
            centre: car_at,
            half: Ground::new(1.0, 2.3),
            yaw: crash_yaw,
            base: y - 0.2,
            height: 1.65,
        });
        // Add a grounded street corpse beside half the crash sites
        if i % 8 == 0 {
            let side = Ground::new(front.y, -front.x);
            let corpse_at = car_at + side * (bw.min(2.6));
            let cy = arena.floor_at(corpse_at);
            if arena.water_depth(corpse_at, cy) <= 0.02 {
                items.push(Placement {
                    pack: KitPack::Props,
                    mesh_name: CORPSE_NAMES[i % CORPSE_NAMES.len()].to_string(),
                    at: Vec3::new(corpse_at.x, cy + 0.01, corpse_at.y),
                    yaw: (rng.signed() + 1.0) * 0.5 * TAU,
                    scale: 1.0,
                    cast_shadows: false,
                    entity: None,
                });
            }
        }
    }

    // Abandoned cars with corpses along avenue shoulders (+ real Solid!)
    let mut car_count = 0usize;
    for gx in -12_i32..=12 {
        if gx.rem_euclid(3) != 0 {
            continue;
        }
        for gz in -12_i32..=12 {
            if car_count >= 45 || (gx + gz).rem_euclid(3) != 0 {
                continue;
            }
            let at = Ground::new(gx as f32 * CELL + 4.5, gz as f32 * CELL + 3.0);
            let y = arena.floor_at(at);
            if arena.water_depth(at, y) > 0.02
                || at.distance(start) < 16.0
                || crate::grass::paved(at)
                || !arena.is_walkable(at, 1.5)
            {
                continue;
            }
            let yaw = rng.signed() * 0.35;
            let name = CORPSE_CAR_NAMES[car_count % CORPSE_CAR_NAMES.len()].to_string();
            items.push(Placement {
                pack: KitPack::Props,
                mesh_name: name,
                at: Vec3::new(at.x, y - 0.04, at.y),
                yaw,
                scale: 1.0,
                cast_shadows: true,
                entity: None,
            });
            solids.push(Solid {
                centre: at,
                half: Ground::new(0.95, 2.25),
                yaw,
                base: y - 0.2,
                height: 1.6,
            });
            car_count += 1;
        }
    }

    // Scattered corpses along avenues and sidewalks near ruins
    let mut corpse_count = 0usize;
    for (i, &(bpos, byaw, bw, bd)) in placed_buildings.iter().enumerate() {
        if corpse_count >= 90 || i % 2 != 0 {
            continue;
        }
        let side = Ground::new(byaw.cos(), -byaw.sin());
        let front = Ground::new(-byaw.sin(), -byaw.cos());
        let at = bpos + front * (bd + 3.2) + side * (rng.signed() * bw);
        let y = arena.floor_at(at);
        if arena.water_depth(at, y) > 0.02 || at.distance(start) < 8.0 {
            continue;
        }
        items.push(Placement {
            pack: KitPack::Props,
            mesh_name: CORPSE_NAMES[corpse_count % CORPSE_NAMES.len()].to_string(),
            at: Vec3::new(at.x, y + 0.01, at.y),
            yaw: (rng.signed() + 1.0) * 0.5 * TAU,
            scale: 1.0,
            cast_shadows: false,
            entity: None,
        });
        corpse_count += 1;
    }

    info!(
        "Destruction city-block layout: {} new buildings, {} ruins, {} solid colliders, {} total props",
        bldg_count,
        ruin_count,
        solids.len(),
        items.len()
    );
    (items, solids)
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
                        .with_rotation(Quat::from_rotation_y(item.yaw))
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
