//! Draws the island's buildings, cars, props, debris, grass and trees, only near the player.
//!
//! `assets/models/map/map_kit.glb` holds one mesh per kind of thing and `map_instances.csv` says
//! where each one stands (packed by `build.rs`, see `zs_core::placements`). The map is cut into
//! squares; the squares within each kind's range are spawned, nearest first, and the ones that
//! fall behind are removed, so the phone never holds the whole island. Map mode only. Buildings and
//! cars are plain meshes (no scenes), so the same kind shares its mesh and draws in one batch;
//! small things are merged per square (`Cat::merged`) on a worker thread.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

use bevy::{
    gltf::{Gltf, GltfMesh, GltfNode},
    image::{ImageAddressMode, ImageSampler, ImageSamplerDescriptor},
    pbr::{DistanceFog, FogFalloff, NotShadowCaster},
    prelude::*,
    render::{
        mesh::{Indices, MeshVertexAttribute, PrimitiveTopology, VertexAttributeValues, VertexFormat},
        render_asset::RenderAssetUsages,
        render_resource::TextureFormat,
    },
    tasks::{AsyncComputeTaskPool, Task, block_on, futures_lite::future},
};
use zs_core::placements::{Cell, INTERIOR, Placed, Placements, square_side};

use crate::map;
use crate::player::{Player, PlayerCamera};
use crate::vehicles::{VehicleKit, spawn_wreck};

const KIT: &str = "models/map/map_kit.glb";
/// Streets and highways, already cut into 128 m pieces in world coordinates.
const ROADS: &str = "models/map/map_roads.glb";
/// Seconds between looks at which squares to spawn and remove.
const TICK: f32 = 0.25;
/// Time a frame may spend spawning squares. One is always spawned, so a slow phone gets there too.
const SPAWN_BUDGET: Duration = Duration::from_micros(1500);
/// Squares being merged at once, and merged squares handed to the graphics card in one frame.
const MERGES_AT_ONCE: usize = 4;
const UPLOADS_PER_FRAME: usize = 2;
/// A square stays this much longer than it takes to spawn, so walking back and forth on a
/// boundary does not rebuild it every time.
const KEEP_EXTRA: f32 = 40.0;
/// Haze over the far distance: same colour as `HAZE` in `terrain.rs`.
const FOG_DENSITY: f32 = 0.0045;

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Cat {
    Building,
    /// The furniture inside a house (`Int_` kinds): only seen through windows and doors, so
    /// only drawn near. A third of a town's triangles are furniture.
    Interior,
    Car,
    Prop,
    Debris,
    Foliage,
    Tree,
}

impl Cat {
    fn from_code(code: u8) -> Option<Self> {
        Some(match code {
            b'B' => Self::Building,
            INTERIOR => Self::Interior,
            b'C' => Self::Car,
            b'P' => Self::Prop,
            b'D' => Self::Debris,
            b'F' => Self::Foliage,
            b'T' => Self::Tree,
            _ => return None,
        })
    }

    /// How far from the player this kind is drawn, in metres.
    fn range(self) -> f32 {
        let phone = cfg!(target_os = "android");
        match self {
            Self::Building if phone => 320.0,
            Self::Building => 420.0,
            Self::Interior => 40.0,
            Self::Car => 200.0,
            Self::Prop => 150.0,
            Self::Debris => 125.0,
            Self::Foliage if phone => 72.0,
            Self::Foliage => 120.0,
            Self::Tree => tree_range(),
        }
    }

    /// Small, many things (trees, bushes, debris, rocks) are merged per square and material
    /// into one mesh when the square spawns: a forest square is then dozens of entities, not
    /// thousands. Buildings and cars stay instances of the shared kit meshes, which costs far
    /// less memory for big meshes.
    fn merged(self) -> bool {
        matches!(self, Self::Prop | Self::Debris | Self::Foliage | Self::Tree)
    }
    /// Only the big things cast shadows: every shadow is another pass over the thing. Furniture
    /// stands under a roof that already keeps the sun out.
    fn casts_shadow(self) -> bool {
        matches!(self, Self::Building | Self::Car)
    }
}

/// How far full trees are drawn, in metres. Whatever stands in for them further out starts here.
pub(crate) fn tree_range() -> f32 {
    if cfg!(target_os = "android") { 140.0 } else { 230.0 }
}

type Parts = Vec<(Handle<Mesh>, Handle<StandardMaterial>)>;

/// Materials of building parts that lie flat on a wall or on the ground: their shadows would not
/// be seen, and they are nearly half of a town's parts.
const NO_SHADOW: [&str; 4] = ["Glass", "RD_foundation", "RD_decor", "RD_signs"];

/// Indices into `Placements::names` for nature groups that expand deterministically to 3x density.
struct NatureKinds {
    tree_kinds: Vec<usize>,
    foliage_kinds: Vec<usize>,
    rock_kinds: Vec<usize>,
}

/// The kit's meshes, sorted by how they are drawn.
struct Kit {
    /// The meshes and materials of each kind that is drawn as it is (in `Placements::names` order).
    parts: Vec<Parts>,
    /// The meshes of the kinds that are only ever merged, for the worker to read.
    sources: Arc<Vec<Vec<(Mesh, Handle<StandardMaterial>)>>>,
    /// Classified tree, foliage, and rock kind indices for deterministic 3x expansion.
    nature: Arc<NatureKinds>,
    /// The materials in `NO_SHADOW`.
    no_shadow: Vec<Handle<StandardMaterial>>,
}

/// A square that is spawned, or on its way.
enum Live {
    Merging(Task<Vec<(Mesh, Handle<StandardMaterial>)>>),
    Drawn(Entity),
}

#[derive(Resource)]
struct Visuals {
    gltf: Handle<Gltf>,
    map: Placements,
    /// Player starting point in world space (kept clear of extra generated nature).
    start: zs_core::Vec2,
    /// By place in `Placements::cells`.
    live: HashMap<usize, Live>,
    /// Squares in range that are not spawned yet, the nearest last.
    missing: Vec<usize>,
    kit: Option<Kit>,
    since_tick: f32,
}

/// Marks a shadowless map cell (`Foliage`, `Debris`, `Interior`) for behind-camera culling.
#[derive(Component)]
struct ShadowlessCell {
    center: Vec2,
}

pub struct MapVisualsPlugin;

impl Plugin for MapVisualsPlugin {
    fn build(&self, app: &mut App) {
        if map::is_on() {
            app.add_systems(Startup, load)
                .add_systems(Update, (stream, cull_shadowless_cells, add_fog, spawn_roads));
        }
    }
}

fn cell_center(cell: &Cell) -> Vec2 {
    let side = square_side(cell.category);
    Vec2::new((cell.x as f32 + 0.5) * side, (cell.z as f32 + 0.5) * side)
}

/// Hides shadowless flora/debris/interior cells well behind the camera so mobile GPUs skip them
/// while shadow-casting trees and buildings keep casting accurate shadows into the view.
fn cull_shadowless_cells(
    camera: Single<&GlobalTransform, With<crate::player::PlayerCamera>>,
    mut cells: Query<(&ShadowlessCell, &mut Visibility)>,
) {
    let eye = camera.translation();
    let ahead = camera.forward().as_vec3();
    let ahead_xz = Vec2::new(ahead.x, ahead.z).normalize_or_zero();
    let eye_xz = Vec2::new(eye.x, eye.z);
    for (cell, mut vis) in &mut cells {
        let to = cell.center - eye_xz;
        let dist = to.length();
        let behind = dist > 36.0 && (to / dist).dot(ahead_xz) < -0.30;
        vis.set_if_neq(if behind {
            Visibility::Hidden
        } else {
            Visibility::Inherited
        });
    }
}

#[derive(Resource)]
struct RoadsGltf(Handle<Gltf>, bool);

fn load(mut commands: Commands, assets: Res<AssetServer>, arena: Res<crate::shared::ArenaRes>) {
    let _span = crate::perf::span("map_load");
    commands.insert_resource(RoadsGltf(assets.load(ROADS), false));
    commands.insert_resource(Visuals {
        gltf: assets.load(KIT),
        map: map::placements(),
        start: map::start(&arena.0),
        live: HashMap::new(),
        missing: Vec::new(),
        kit: None,
        since_tick: TICK,
    });
}

/// How far `at` is from a square of the map, 0 inside it.
fn distance_to_cell(at: zs_core::Vec2, cell: &Cell) -> f32 {
    let side = square_side(cell.category);
    let (x0, z0) = (cell.x as f32 * side, cell.z as f32 * side);
    let dx = (x0 - at.x).max(at.x - (x0 + side)).max(0.0);
    let dz = (z0 - at.y).max(at.y - (z0 + side)).max(0.0);
    dx.hypot(dz)
}

/// Finds the kit's mesh for every name on the map. Meshes that are only merged are taken out of
/// `meshes`: nothing draws them, so the graphics card need not hold them.
fn unpack_kit(
    map: &Placements,
    kit: &Gltf,
    nodes: &Assets<GltfNode>,
    gltf_meshes: &Assets<GltfMesh>,
    meshes: &mut Assets<Mesh>,
) -> Kit {
    let mut parts: Vec<Parts> = map
        .names
        .iter()
        .map(|&name| {
            let mesh = kit
                .named_nodes
                .get(name)
                .and_then(|node| nodes.get(node))
                .and_then(|node| node.mesh.as_ref())
                .and_then(|mesh| gltf_meshes.get(mesh));
            mesh.map(|mesh| {
                mesh.primitives.iter().map(|p| (p.mesh.clone(), p.material.clone().unwrap_or_default())).collect()
            })
            .unwrap_or_default()
        })
        .collect();
    let mut merged = vec![false; parts.len()];
    let mut drawn = vec![false; parts.len()];
    for cell in &map.cells {
        let is_merged = Cat::from_code(cell.category).is_some_and(Cat::merged);
        for thing in map.things(cell) {
            if is_merged { merged[thing.kind] = true } else { drawn[thing.kind] = true }
        }
    }
    let sources: Vec<Vec<(Mesh, Handle<StandardMaterial>)>> = parts
        .iter_mut()
        .enumerate()
        .map(|(kind, parts)| match (merged[kind], drawn[kind]) {
            (false, _) => Vec::new(),
            (true, true) => parts.iter().filter_map(|(m, material)| Some((meshes.get(m)?.clone(), material.clone()))).collect(),
            (true, false) => parts.drain(..).filter_map(|(m, material)| Some((meshes.remove(&m)?, material))).collect(),
        })
        .collect();
    let mut tree_kinds = Vec::new();
    let mut foliage_kinds = Vec::new();
    let mut rock_kinds = Vec::new();
    for (kind, &name) in map.names.iter().enumerate() {
        if sources[kind].is_empty() {
            continue;
        }
        if name.starts_with("Veg2_") || name.starts_with("tree_") {
            tree_kinds.push(kind);
        } else if name.starts_with("Fol_") {
            foliage_kinds.push(kind);
        } else if name.starts_with("Lm_rock_") {
            rock_kinds.push(kind);
        }
    }
    let no_shadow = NO_SHADOW.iter().filter_map(|&name| kit.named_materials.get(name).cloned()).collect();
    Kit {
        parts,
        sources: Arc::new(sources),
        nature: Arc::new(NatureKinds { tree_kinds, foliage_kinds, rock_kinds }),
        no_shadow,
    }
}

fn stream(
    mut commands: Commands,
    time: Res<Time>,
    mut visuals: ResMut<Visuals>,
    gltfs: Res<Assets<Gltf>>,
    nodes: Res<Assets<GltfNode>>,
    gltf_meshes: Res<Assets<GltfMesh>>,
    mut meshes: ResMut<Assets<Mesh>>,
    player: Single<&Player>,
    vehicles: Res<VehicleKit>,
) {
    let _span = crate::perf::span("map_stream");
    let Visuals { gltf, map, start, live, missing, kit, since_tick } = &mut *visuals;
    if kit.is_none() {
        let Some(loaded) = gltfs.get(&*gltf) else {
            return;
        };
        *kit = Some(unpack_kit(map, loaded, &nodes, &gltf_meshes, &mut meshes));
        crate::perf::mark("kit loaded");
    }
    let Some(kit) = kit else {
        return;
    };

    *since_tick += time.delta_secs();
    if *since_tick >= TICK {
        *since_tick = 0.0;
        look_around(&mut commands, player.body.position, map, live, missing);
    }

    // Squares the worker has finished.
    let mut merging = 0;
    let mut uploads = 0;
    for (&index, state) in live.iter_mut() {
        let Live::Merging(task) = state else { continue };
        if uploads == UPLOADS_PER_FRAME {
            merging += 1;
        } else if let Some(merged) = block_on(future::poll_once(task)) {
            uploads += 1;
            let cell = &map.cells[index];
            let shadows = Cat::from_code(cell.category).is_some_and(Cat::casts_shadow);
            let entity = spawn_merged(&mut commands, merged, shadows, &mut meshes);
            if !shadows {
                commands.entity(entity).insert(ShadowlessCell {
                    center: cell_center(cell),
                });
            }
            *state = Live::Drawn(entity);
        } else {
            merging += 1;
        }
    }

    let began = Instant::now();
    while let Some(index) = missing.pop() {
        let cell = map.cells[index];
        let Some(cat) = Cat::from_code(cell.category) else { continue };
        if cat.merged() {
            if merging == MERGES_AT_ONCE {
                missing.push(index);
                break;
            }
            merging += 1;
            let (sources, nature, start, things) = (
                kit.sources.clone(),
                kit.nature.clone(),
                *start,
                map.things(&cell),
            );
            live.insert(
                index,
                Live::Merging(AsyncComputeTaskPool::get().spawn(async move {
                    let expanded = expand_nature(
                        things.collect(),
                        cat,
                        start,
                        &nature.tree_kinds,
                        &nature.foliage_kinds,
                        &nature.rock_kinds,
                    );
                    merge(expanded.into_iter(), &sources)
                })),
            );
        } else {
            let entity = spawn_cell(&mut commands, map, &cell, cat, kit, &vehicles);
            if !cat.casts_shadow() {
                commands.entity(entity).insert(ShadowlessCell {
                    center: cell_center(&cell),
                });
            }
            live.insert(index, Live::Drawn(entity));
        }
        if began.elapsed() > SPAWN_BUDGET {
            break;
        }
    }
}

/// Removes the squares that fell behind and lists the ones in range that are not there yet.
fn look_around(
    commands: &mut Commands,
    at: zs_core::Vec2,
    map: &Placements,
    live: &mut HashMap<usize, Live>,
    missing: &mut Vec<usize>,
) {
    let mut found = Vec::new();
    for (index, cell) in map.cells.iter().enumerate() {
        let Some(cat) = Cat::from_code(cell.category) else { continue };
        let distance = distance_to_cell(at, cell);
        if distance <= cat.range() {
            if !live.contains_key(&index) {
                found.push((distance, index));
            }
        } else if distance > cat.range() + KEEP_EXTRA
            && let Some(Live::Drawn(entity)) = live.remove(&index)
        {
            commands.entity(entity).despawn();
        }
    }
    found.sort_by(|a, b| b.0.total_cmp(&a.0));
    *missing = found.into_iter().map(|(_, index)| index).collect();
}

fn spawn_merged(
    commands: &mut Commands,
    merged: Vec<(Mesh, Handle<StandardMaterial>)>,
    shadows: bool,
    meshes: &mut Assets<Mesh>,
) -> Entity {
    commands
        .spawn((Transform::default(), Visibility::default()))
        .with_children(|parent| {
            for (mesh, material) in merged {
                let mut part = parent.spawn((Mesh3d(meshes.add(mesh)), MeshMaterial3d(material)));
                if !shadows {
                    part.insert(NotShadowCaster);
                }
            }
        })
        .id()
}

/// Spawns a square's buildings, furniture or cars, each a copy of its kit meshes.
fn spawn_cell(
    commands: &mut Commands,
    map: &Placements,
    cell: &Cell,
    cat: Cat,
    kit: &Kit,
    vehicles: &VehicleKit,
) -> Entity {
    let _span = crate::perf::span("map_spawn_cell");
    commands
        .spawn((Transform::default(), Visibility::default()))
        .with_children(|parent| {
            for thing in map.things(cell) {
                let at = Vec3::from(thing.at);
                // Two car wrecks in three become a wreck of one of the drivable models.
                let name = map.names[thing.kind];
                let seed = seed_of(at);
                if cat == Cat::Car && name.starts_with("Car_") && seed % 3 != 0 {
                    let length = if name.starts_with("Car_A") { 3.96 } else { 3.43 };
                    spawn_wreck(parent, vehicles, at, thing.yaw, length, seed / 3);
                    continue;
                }
                for (mesh, material) in &kit.parts[thing.kind] {
                    let mut part = parent.spawn((
                        Mesh3d(mesh.clone()),
                        MeshMaterial3d(material.clone()),
                        Transform {
                            translation: at,
                            rotation: Quat::from_rotation_y(thing.yaw),
                            scale: Vec3::from(thing.scale),
                        },
                    ));
                    if !cat.casts_shadow() || kit.no_shadow.contains(material) {
                        part.insert(NotShadowCaster);
                    }
                }
            }
        })
        .id()
}

/// A number that is always the same for the same spot.
fn seed_of(at: Vec3) -> u32 {
    let mixed = (at.x * 10.0) as i32 as u32 ^ ((at.z * 10.0) as i32 as u32).rotate_left(16);
    mixed.wrapping_mul(2_654_435_761) >> 8
}

/// Deterministic values in `[0.0, 1.0)` keyed by `(x, z, copy_idx)`.
fn nature_hash(x: f32, z: f32, copy_idx: u32) -> [f32; 5] {
    let mut n = ((x * 10.0).round() as i32 as u32)
        .wrapping_mul(0x8da6_b343)
        .wrapping_add(((z * 10.0).round() as i32 as u32).wrapping_mul(0xd816_3841))
        .wrapping_add(copy_idx.wrapping_mul(0x9e37_79b9))
        .wrapping_add(0x1b87_3593);
    if n == 0 {
        n = 0x9e37_79b9;
    }
    std::array::from_fn(|_| {
        n ^= n << 13;
        n ^= n >> 17;
        n ^= n << 5;
        (n >> 8) as f32 / 16_777_216.0
    })
}

/// Expands trees, foliage, and rocks deterministically to 3x density without extra draw calls.
fn expand_nature(
    things: Vec<Placed>,
    cat: Cat,
    start: zs_core::Vec2,
    tree_kinds: &[usize],
    foliage_kinds: &[usize],
    rock_kinds: &[usize],
) -> Vec<Placed> {
    if !matches!(cat, Cat::Tree | Cat::Foliage | Cat::Prop | Cat::Debris) {
        return things;
    }
    let cap = if matches!(cat, Cat::Tree | Cat::Foliage) {
        things.len() * 3
    } else {
        things.len()
    };
    let mut out = Vec::with_capacity(cap);
    for item in things {
        out.push(item);
        let group = match cat {
            Cat::Tree => tree_kinds,
            Cat::Foliage => foliage_kinds,
            Cat::Prop | Cat::Debris if rock_kinds.contains(&item.kind) => rock_kinds,
            _ => continue,
        };
        for copy_idx in 1u32..=2 {
            let [u_ang, u_dist, u_scale, u_kind, u_yaw] =
                nature_hash(item.at[0], item.at[2], copy_idx);
            let angle = u_ang * std::f32::consts::TAU;
            let dist = 4.5 + u_dist * (15.0 - 4.5);
            let p = zs_core::Vec2::new(
                item.at[0] + angle.cos() * dist,
                item.at[2] + angle.sin() * dist,
            );
            if p.distance(start) <= 38.0
                || !crate::grass::grows_world(p)
                || crate::grass::paved(p)
            {
                continue;
            }
            let y = crate::grass::drawn_ground(p);
            if y <= 1.35 {
                continue;
            }
            let kind = if group.is_empty() {
                item.kind
            } else {
                group[(u_kind * group.len() as f32) as usize % group.len()]
            };
            let s = 0.76 + u_scale * (1.28 - 0.76);
            out.push(Placed {
                kind,
                at: [p.x, y, p.y],
                yaw: u_yaw * std::f32::consts::TAU,
                scale: [item.scale[0] * s, item.scale[1] * s, item.scale[2] * s],
            });
        }
    }
    out
}

/// Where every car on the map stands, and which way it points.
pub fn car_spots() -> Vec<(zs_core::Vec2, f32)> {
    map::placements().all(b'C').map(|c| (zs_core::Vec2::new(c.at[0], c.at[2]), c.yaw)).collect()
}

/// Normals in one byte an axis. The attribute's number is what the shader finds it by; the
/// format is only how it is stored, and a merged square of bushes is a quarter smaller for it.
const SMALL_NORMAL: MeshVertexAttribute =
    MeshVertexAttribute { format: VertexFormat::Snorm8x4, ..Mesh::ATTRIBUTE_NORMAL };

/// One mesh per material holding every thing of a square, each part moved into place.
fn merge(
    things: impl Iterator<Item = Placed>,
    sources: &[Vec<(Mesh, Handle<StandardMaterial>)>],
) -> Vec<(Mesh, Handle<StandardMaterial>)> {
    #[derive(Default)]
    struct Build {
        material: Handle<StandardMaterial>,
        positions: Vec<[f32; 3]>,
        normals: Vec<[i8; 4]>,
        uvs: Vec<[f32; 2]>,
        colours: Vec<[f32; 4]>,
        coloured: bool,
        indices: Vec<u32>,
    }
    let mut builds: HashMap<AssetId<StandardMaterial>, Build> = HashMap::new();
    for thing in things {
        let (scale, turn) = (Vec3::from(thing.scale), Quat::from_rotation_y(thing.yaw));
        let place = Mat4::from_scale_rotation_translation(scale, turn, thing.at.into());
        for (source, material) in &sources[thing.kind] {
            let (Some(VertexAttributeValues::Float32x3(p)), Some(VertexAttributeValues::Float32x3(n))) =
                (source.attribute(Mesh::ATTRIBUTE_POSITION), source.attribute(Mesh::ATTRIBUTE_NORMAL))
            else {
                continue;
            };
            let build = builds
                .entry(material.id())
                .or_insert_with(|| Build { material: material.clone(), ..Default::default() });
            let base = build.positions.len() as u32;
            build.positions.extend(p.iter().map(|v| place.transform_point3(Vec3::from(*v)).to_array()));
            build.normals.extend(n.iter().map(|v| {
                let n = (turn * (Vec3::from(*v) / scale)).normalize_or_zero() * 127.0;
                [n.x.round() as i8, n.y.round() as i8, n.z.round() as i8, 0]
            }));
            match source.attribute(Mesh::ATTRIBUTE_UV_0) {
                Some(VertexAttributeValues::Float32x2(uv)) => build.uvs.extend_from_slice(uv),
                _ => build.uvs.extend(std::iter::repeat_n([0.0, 0.0], p.len())),
            }
            // Dramatic Last-of-Us world-space weathering: heavy soot/mud base grime, lush damp
            // moss on horizontal roofs/ledges, rain streaks, and rust pockets (0 extra draw calls).
            let weather_tint = |world_pos: Vec3, world_n: Vec3| -> [f32; 4] {
                let patch = ((world_pos.x * 0.17).sin() * (world_pos.z * 0.21).cos() * 0.5 + 0.5)
                    .clamp(0.0, 1.0);
                let streak = ((world_pos.x * 0.9 + world_pos.z * 0.9).sin() * 0.5 + 0.5).powi(2);
                // Heavy dried mud / scorched soot near ground & foundations.
                let mud = (1.0 - ((world_pos.y - thing.at[1]) / 2.2).clamp(0.0, 1.0)) * 0.42;
                // Overgrown damp moss on upward-facing surfaces & ledges.
                let moss = ((world_n.y - 0.45) / 0.55).clamp(0.0, 1.0) * 0.36 * (0.4 + 0.6 * patch);
                // Rust & water-damage streaking on weathered walls.
                let rust = (patch - 0.52).max(0.0) * 0.48 + streak * 0.10;
                [
                    (0.94 - mud * 0.58 - moss * 0.55 + rust * 0.14).clamp(0.38, 1.02),
                    (0.93 - mud * 0.62 + moss * 0.18 - rust * 0.22).clamp(0.40, 1.02),
                    (0.90 - mud * 0.72 - moss * 0.60 - rust * 0.34).clamp(0.34, 1.00),
                    1.0,
                ]
            };
            match source.attribute(Mesh::ATTRIBUTE_COLOR) {
                Some(VertexAttributeValues::Float32x4(c)) => {
                    build.colours.extend(c.iter().enumerate().map(|(i, base_c)| {
                        let wp = place.transform_point3(Vec3::from(p[i]));
                        let wn = (turn * (Vec3::from(n[i]) / scale)).normalize_or_zero();
                        let w = weather_tint(wp, wn);
                        [base_c[0] * w[0], base_c[1] * w[1], base_c[2] * w[2], base_c[3]]
                    }));
                    build.coloured = true;
                }
                _ => {
                    build.colours.extend((0..p.len()).map(|i| {
                        let wp = place.transform_point3(Vec3::from(p[i]));
                        let wn = (turn * (Vec3::from(n[i]) / scale)).normalize_or_zero();
                        weather_tint(wp, wn)
                    }));
                    build.coloured = true;
                }
            }
            match source.indices() {
                Some(indices) => build.indices.extend(indices.iter().map(|i| base + i as u32)),
                None => build.indices.extend(base..base + p.len() as u32),
            }
        }
    }
    builds
        .into_values()
        .map(|b| {
            let mut mesh = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD)
                .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, b.positions)
                .with_inserted_attribute(SMALL_NORMAL, VertexAttributeValues::Snorm8x4(b.normals))
                .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, b.uvs)
                .with_inserted_indices(Indices::U32(b.indices));
            if b.coloured {
                mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, b.colours);
            }
            (mesh, b.material)
        })
        .collect()
}

/// Layered atmospheric depth fog with directional scattering that builds tension and smoothly
/// hides low-poly background geometry.
fn add_fog(mut commands: Commands, cameras: Query<Entity, Added<PlayerCamera>>) {
    for camera in &cameras {
        commands.entity(camera).insert(DistanceFog {
            color: Color::linear_rgb(0.048, 0.054, 0.062),
            directional_light_color: Color::linear_rgba(0.18, 0.20, 0.24, 0.45),
            directional_light_exponent: 12.0,
            falloff: FogFalloff::ExponentialSquared {
                density: FOG_DENSITY * 1.15,
            },
        });
    }
}

/// Spawns every road piece once, a few hundred meshes that the camera culls on its own.
///
/// The roads (`tools/rebuild_roads.py`) lie a few centimetres over the drawn terrain everywhere
/// and every junction is one surface, so nothing needs pulling toward the camera to stay on top.
/// Smaller copies of a road picture, read with a sampler that looks along the road: without them the
/// painted lines crumble into flicker a few metres off. Pictures are as wide and high as powers of two.
fn add_mipmaps(image: &mut Image) {
    let size = image.texture_descriptor.size;
    let levels = size.width.max(size.height).ilog2() + 1;
    if image.texture_descriptor.mip_level_count == levels || image.texture_descriptor.format != TextureFormat::Rgba8UnormSrgb {
        return;
    }
    let Some(data) = image.data.as_mut() else {
        return;
    };
    let (mut w, mut h, mut start) = (size.width as usize, size.height as usize, 0);
    while w > 1 || h > 1 {
        let (nw, nh) = ((w / 2).max(1), (h / 2).max(1));
        for y in 0..nh {
            for x in 0..nw {
                for c in 0..4 {
                    let at = |dx: usize, dy: usize| {
                        let (px, py) = ((2 * x + dx).min(w - 1), (2 * y + dy).min(h - 1));
                        u32::from(data[start + (py * w + px) * 4 + c])
                    };
                    let mean = (at(0, 0) + at(1, 0) + at(0, 1) + at(1, 1) + 2) / 4;
                    data.push(mean as u8);
                }
            }
        }
        start += w * h * 4;
        (w, h) = (nw, nh);
    }
    image.texture_descriptor.mip_level_count = levels;
    image.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
        address_mode_u: ImageAddressMode::Repeat,
        address_mode_v: ImageAddressMode::Repeat,
        anisotropy_clamp: 8,
        ..ImageSamplerDescriptor::linear()
    });
}

fn spawn_roads(
    mut commands: Commands,
    mut roads: ResMut<RoadsGltf>,
    gltfs: Res<Assets<Gltf>>,
    nodes: Res<Assets<GltfNode>>,
    gltf_meshes: Res<Assets<GltfMesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut images: ResMut<Assets<Image>>,
) {
    let _span = crate::perf::span("map_spawn_roads");
    if roads.1 {
        return;
    }
    let Some(gltf) = gltfs.get(&roads.0) else {
        return;
    };
    roads.1 = true;
    for node in gltf.nodes.iter().filter_map(|n| nodes.get(n)) {
        let Some(mesh) = node.mesh.as_ref().and_then(|m| gltf_meshes.get(m)) else {
            continue;
        };
        for p in &mesh.primitives {
            let material = p.material.clone().unwrap_or_default();
            if let Some(m) = materials.get_mut(&material) {
                m.perceptual_roughness = 0.95;
                if let Some(image) = m.base_color_texture.as_ref().and_then(|t| images.get_mut(t)) {
                    add_mipmaps(image);
                }
            }
            commands.spawn((Mesh3d(p.mesh.clone()), MeshMaterial3d(material), NotShadowCaster));
        }
    }
}

#[cfg(test)]
mod tests {
    use bevy::render::render_resource::{Extent3d, TextureDimension};

    use super::*;

    #[test]
    fn a_road_picture_gets_every_smaller_copy() {
        let texels = [[0u8; 4], [100; 4], [200; 4], [100; 4], [40; 4], [40; 4], [40; 4], [40; 4]].concat();
        let size = Extent3d { width: 4, height: 2, depth_or_array_layers: 1 };
        let mut image = Image::new(size, TextureDimension::D2, texels, TextureFormat::Rgba8UnormSrgb, RenderAssetUsages::default());
        add_mipmaps(&mut image);
        add_mipmaps(&mut image);
        assert_eq!(image.texture_descriptor.mip_level_count, 3);
        let data = image.data.expect("kept");
        assert_eq!(data.len(), (8 + 2 + 1) * 4);
        assert_eq!((data[32], data[36], data[40]), (45, 95, 70));
    }
}
