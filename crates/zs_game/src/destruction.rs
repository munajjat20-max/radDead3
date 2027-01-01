//! Post-apocalyptic urban density & destruction streaming for RadDead:
//!
//! Loads 3 Blender-built PBR GLB kits (`new_buildings_20.glb`, `ruined_buildings_30.glb`,
//! `destruction_props.glb`) and streams:
//! - **20 new building types** (stores, diner, pharmacy, fire station, garage, motel, clinic,
//!   chapel, watchtower, water tower, silos, container fort, quarantine checkpoint, radio shack…)
//! - **30 ruined / collapsed building variants** with blown-out walls, rubble, and moss
//! - **Crashed-into-building car wrecks** angled nose-first into building facades with brick spill
//! - **Abandoned cars with corpses inside** + dried blood pools
//! - **Scattered street corpses** around wrecks, ruins, and alleys
//!
//! Everything is ground-snapped via `Arena::floor_at`, kept out of water and clear of the player's
//! spawn point, and distance-streamed (`145 m` load / `175 m` unload) for Android performance.

use std::collections::HashMap;
use std::f32::consts::TAU;

use bevy::gltf::{Gltf, GltfMesh};
use bevy::pbr::NotShadowCaster;
use bevy::prelude::*;
use zs_core::{Rng, Vec2 as Ground};

use crate::map;
use crate::player::Player;
use crate::shared::ArenaRes;

const NEW_BLDGS_GLB: &str = "models/destruction/new_buildings_20.glb";
const RUINS_GLB: &str = "models/destruction/ruined_buildings_30.glb";
const PROPS_GLB: &str = "models/destruction/destruction_props.glb";

const STREAM_IN_DIST: f32 = 145.0;
const STREAM_OUT_DIST: f32 = 175.0;
const MAX_SPAWN_PER_FRAME: usize = 24;

const NEW_BUILDING_NAMES: [&str; 20] = [
    "bldg_01_corner_store",
    "bldg_02_diner",
    "bldg_03_pharmacy",
    "bldg_04_fire_station",
    "bldg_05_auto_garage",
    "bldg_06_motel_wing",
    "bldg_07_clinic",
    "bldg_08_pawn_shop",
    "bldg_09_laundromat",
    "bldg_10_police_post",
    "bldg_11_chapel",
    "bldg_12_hardware_store",
    "bldg_13_barbershop",
    "bldg_14_bus_depot",
    "bldg_15_water_tower",
    "bldg_16_grain_silo",
    "bldg_17_watchtower",
    "bldg_18_container_fort",
    "bldg_19_quarantine_gate",
    "bldg_20_radio_shack",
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
struct Placement {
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
    /// Extracted primitive lists per `(pack_id, mesh_name)` once GLTFs finish loading.
    cache: HashMap<(u8, String), Vec<(Handle<Mesh>, Handle<StandardMaterial>)>>,
    ready: bool,
}

#[derive(Resource, Default)]
struct DestructionWorld {
    items: Vec<Placement>,
    built: bool,
}

#[derive(Component)]
struct DestructionProp;

pub struct DestructionPlugin;

impl Plugin for DestructionPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<DestructionWorld>()
            .add_systems(Startup, load_kits)
            .add_systems(Update, (prepare_kits, build_world_layout, stream_destruction));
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

/// Deterministically places 20 new building types, 30 ruined building variants, crashed-into-building
/// cars, cars with corpses, and scattered street corpses across the island.
fn build_world_layout(
    arena: Res<ArenaRes>,
    kits: Res<DestructionKits>,
    mut world: ResMut<DestructionWorld>,
) {
    if world.built || !kits.ready || !map::is_on() {
        return;
    }
    world.built = true;

    let start = map::start(&arena.0);
    let mut rng = Rng::new(0x7100_DE57);
    let mut occupied: Vec<(Ground, f32)> = Vec::new();
    // Keep a safe 12 m clear bubble directly around the player's spawn point.
    occupied.push((start, 12.0));

    let try_place_ground = |at: Ground, clearance: f32, occ: &[(Ground, f32)]| -> Option<f32> {
        let y = arena.0.floor_at(at);
        if arena.0.water_depth(at, y) > 0.05 {
            return None;
        }
        // Avoid steep cliff faces: check 4 surrounding points within 2.5 m.
        for (dx, dz) in [(2.5, 0.0), (-2.5, 0.0), (0.0, 2.5), (0.0, -2.5)] {
            let ny = arena.0.floor_at(at + Ground::new(dx, dz));
            if (ny - y).abs() > 1.25 {
                return None;
            }
        }
        if !arena.0.is_walkable(at, clearance.min(4.0)) {
            return None;
        }
        for &(p, r) in occ {
            if p.distance(at) < r + clearance {
                return None;
            }
        }
        Some(y)
    };

    // Helper: pick candidate points — 35% concentrated in the starting town (22..160 m from start)
    // and 65% spread across the full island (up to 720 m radius).
    fn sample_spot(rng: &mut Rng, start: Ground, near_bias: f32) -> Ground {
        let angle = (rng.signed() + 1.0) * 0.5 * TAU;
        let dist = if rng.signed() < (near_bias * 2.0 - 1.0) {
            24.0 + (rng.signed() + 1.0) * 0.5 * 145.0
        } else {
            90.0 + (rng.signed() + 1.0) * 0.5 * 620.0
        };
        start + Ground::new(angle.cos() * dist, angle.sin() * dist)
    }

    let mut placed_buildings: Vec<(Ground, f32)> = Vec::new();

    // 1. Place all 20 new building types (~90 total across island, ensuring every type appears multiple times)
    let mut bldg_idx = 0usize;
    for _ in 0..750 {
        if bldg_idx >= 90 {
            break;
        }
        let at = sample_spot(&mut rng, start, 0.38);
        if let Some(y) = try_place_ground(at, 8.0, &occupied) {
            let name = NEW_BUILDING_NAMES[bldg_idx % NEW_BUILDING_NAMES.len()].to_string();
            let yaw = ((rng.signed() + 1.0) * 2.0).floor() * (TAU * 0.25) + rng.signed() * 0.12;
            world.items.push(Placement {
                pack: KitPack::NewBldgs,
                mesh_name: name,
                at: Vec3::new(at.x, y - 0.18, at.y),
                yaw,
                scale: 1.0,
                cast_shadows: true,
                entity: None,
            });
            occupied.push((at, 9.5));
            placed_buildings.push((at, yaw));
            bldg_idx += 1;
        }
    }

    // 2. Place all 30 ruined building variants (~140 ruins across towns & outskirts)
    let mut ruin_idx = 0usize;
    for _ in 0..1100 {
        if ruin_idx >= 140 {
            break;
        }
        let at = sample_spot(&mut rng, start, 0.42);
        if let Some(y) = try_place_ground(at, 7.2, &occupied) {
            let variant = (ruin_idx % 30) + 1;
            let yaw = (rng.signed() + 1.0) * 0.5 * TAU;
            world.items.push(Placement {
                pack: KitPack::Ruins,
                mesh_name: format!("ruin_{variant:02}"),
                at: Vec3::new(at.x, y - 0.18, at.y),
                yaw,
                scale: 1.0,
                cast_shadows: true,
                entity: None,
            });
            occupied.push((at, 8.5));
            placed_buildings.push((at, yaw));
            ruin_idx += 1;
        }
    }

    // 3. Place crashed-into-building cars (~55 wrecks angled nose-first directly into building facades!)
    for (i, &(bpos, byaw)) in placed_buildings.iter().enumerate() {
        if i % 4 != 0 || i > 220 {
            continue;
        }
        let side_angle = byaw + if i % 8 == 0 { 0.0 } else { std::f32::consts::FRAC_PI_2 };
        let normal = Ground::new(side_angle.sin(), side_angle.cos());
        let car_at = bpos + normal * 5.6;
        let y = arena.0.floor_at(car_at);
        if arena.0.water_depth(car_at, y) > 0.05 {
            continue;
        }
        // Nose points directly INTO the building wall with a slight dramatic crash skew.
        let crash_yaw = (-normal.x).atan2(-normal.y) + rng.signed() * 0.35;
        let name = CRASH_WRECK_NAMES[i % CRASH_WRECK_NAMES.len()].to_string();
        world.items.push(Placement {
            pack: KitPack::Props,
            mesh_name: name,
            at: Vec3::new(car_at.x, y - 0.05, car_at.y),
            yaw: crash_yaw,
            scale: 1.0,
            cast_shadows: true,
            entity: None,
        });
        // Add a scattered street corpse near half the crash sites
        if i % 8 == 0 {
            let corpse_at = car_at + Ground::new(normal.y, -normal.x) * 2.4;
            let cy = arena.0.floor_at(corpse_at);
            if arena.0.water_depth(corpse_at, cy) <= 0.05 {
                world.items.push(Placement {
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

    // 4. Place abandoned cars with corpses inside (~50 along town corridors & clearings)
    let mut car_count = 0usize;
    for _ in 0..420 {
        if car_count >= 50 {
            break;
        }
        let at = sample_spot(&mut rng, start, 0.45);
        if let Some(y) = try_place_ground(at, 3.2, &occupied) {
            let yaw = (rng.signed() + 1.0) * 0.5 * TAU;
            let name = CORPSE_CAR_NAMES[car_count % CORPSE_CAR_NAMES.len()].to_string();
            world.items.push(Placement {
                pack: KitPack::Props,
                mesh_name: name,
                at: Vec3::new(at.x, y - 0.04, at.y),
                yaw,
                scale: 1.0,
                cast_shadows: true,
                entity: None,
            });
            occupied.push((at, 3.8));
            car_count += 1;
        }
    }

    // 5. Place scattered corpses (~120 around towns, alleys, and ruins)
    let mut corpse_count = 0usize;
    for _ in 0..600 {
        if corpse_count >= 120 {
            break;
        }
        let at = sample_spot(&mut rng, start, 0.50);
        let y = arena.0.floor_at(at);
        if arena.0.water_depth(at, y) > 0.02 || !arena.0.is_walkable(at, 0.7) {
            continue;
        }
        if at.distance(start) < 6.0 {
            continue;
        }
        let name = CORPSE_NAMES[corpse_count % CORPSE_NAMES.len()].to_string();
        world.items.push(Placement {
            pack: KitPack::Props,
            mesh_name: name,
            at: Vec3::new(at.x, y + 0.01, at.y),
            yaw: (rng.signed() + 1.0) * 0.5 * TAU,
            scale: 1.0,
            cast_shadows: false,
            entity: None,
        });
        corpse_count += 1;
    }

    info!(
        "Destruction world ready: {} buildings, {} ruins, {} total props/wrecks/corpses",
        bldg_idx,
        ruin_idx,
        world.items.len()
    );
}

fn stream_destruction(
    mut commands: Commands,
    kits: Res<DestructionKits>,
    mut world: ResMut<DestructionWorld>,
    player: Single<&Player>,
) {
    if !kits.ready || !world.built {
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
