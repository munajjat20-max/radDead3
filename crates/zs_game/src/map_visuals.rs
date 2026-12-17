//! Draws the island's buildings, cars, props, debris, grass and trees, only near the player.
//!
//! `assets/models/map/map_kit.glb` holds one mesh per kind of thing and `map_instances.csv` says
//! where each one stands. The map is cut into 128 m squares; the squares within each kind's range
//! are spawned and the ones that fall behind are removed, so the phone never holds the whole
//! island. Map mode only. Buildings and cars are plain meshes (no scenes), so the same kind shares
//! its mesh and draws in one batch; small things are merged per square (`Cat::merged`).

use std::collections::HashMap;

use bevy::{
    gltf::{Gltf, GltfMesh, GltfNode},
    pbr::{DistanceFog, FogFalloff, NotShadowCaster},
    prelude::*,
    render::{
        mesh::{Indices, PrimitiveTopology, VertexAttributeValues},
        render_asset::RenderAssetUsages,
    },
};

use crate::map;
use crate::player::{Player, PlayerCamera};
use crate::vehicles::{VehicleKit, spawn_wreck};

const KIT: &str = "models/map/map_kit.glb";
/// Streets and highways, already cut into 128 m pieces in world coordinates.
const ROADS: &str = "models/map/map_roads.glb";
static INSTANCES: &str = include_str!("../assets/terrain/map_instances.csv");
/// Side of a square of the map that is spawned or removed as a unit, in metres.
const CHUNK: f32 = 128.0;
/// Seconds between looks at which squares to spawn and remove.
const TICK: f32 = 0.25;
/// At most this many squares are spawned per look, so crossing a boundary never hitches.
const SPAWNS_PER_TICK: usize = 3;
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
    fn from_code(code: &str) -> Option<Self> {
        Some(match code {
            "B" => Self::Building,
            "C" => Self::Car,
            "P" => Self::Prop,
            "D" => Self::Debris,
            "F" => Self::Foliage,
            "T" => Self::Tree,
            _ => return None,
        })
    }

    /// How far from the player this kind is drawn, in metres.
    fn range(self) -> f32 {
        let phone = cfg!(target_os = "android");
        match self {
            Self::Building if phone => 320.0,
            Self::Building => 420.0,
            Self::Interior if phone => 80.0,
            Self::Interior => 120.0,
            Self::Car => 200.0,
            Self::Prop => 150.0,
            Self::Debris => 100.0,
            Self::Foliage if phone => 40.0,
            Self::Foliage => 70.0,
            Self::Tree if phone => 140.0,
            Self::Tree => 230.0,
        }
    }

    /// Small, many things (trees, bushes, debris, rocks) are merged per square and material
    /// into one mesh when the square spawns: a forest square is then dozens of entities, not
    /// thousands. Buildings and cars stay instances of the shared kit meshes, which costs far
    /// less memory for big meshes.
    fn merged(self) -> bool {
        matches!(self, Self::Prop | Self::Debris | Self::Foliage | Self::Tree)
    }
    /// Only the big things cast shadows: every shadow is another pass over the thing.
    fn casts_shadow(self) -> bool {
        matches!(self, Self::Building | Self::Interior | Self::Car)
    }
}

struct Instance {
    kind: usize,
    at: Vec3,
    yaw: f32,
    scale: Vec3,
}

type Parts = Vec<(Handle<Mesh>, Handle<StandardMaterial>)>;

#[derive(Resource)]
struct Visuals {
    kit: Handle<Gltf>,
    names: Vec<String>,
    cells: HashMap<(i32, i32, Cat), Vec<Instance>>,
    live: HashMap<(i32, i32, Cat), Entity>,
    /// The meshes and materials of each kind (in `names` order), once the kit has loaded.
    parts: Option<Vec<Parts>>,
    since_tick: f32,
}

pub struct MapVisualsPlugin;

impl Plugin for MapVisualsPlugin {
    fn build(&self, app: &mut App) {
        if map::is_on() {
            app.add_systems(Startup, load)
                .add_systems(Update, (stream, add_fog, spawn_roads));
        }
    }
}

#[derive(Resource)]
struct RoadsGltf(Handle<Gltf>, bool);

fn load(mut commands: Commands, assets: Res<AssetServer>) {
    commands.insert_resource(RoadsGltf(assets.load(ROADS), false));
    let mut names: Vec<String> = Vec::new();
    let mut cells: HashMap<(i32, i32, Cat), Vec<Instance>> = HashMap::new();
    for line in INSTANCES.lines().skip(1) {
        let f: Vec<&str> = line.split(',').collect();
        let (Some(cat), [x, y, z, yaw, sx, sy, sz]) = (Cat::from_code(f[0]), &f[2..]) else {
            continue;
        };
        let n: Vec<f32> = [x, y, z, yaw, sx, sy, sz].iter().filter_map(|s| s.parse().ok()).collect();
        if n.len() != 7 {
            continue;
        }
        let cat = if cat == Cat::Building && f[1].starts_with("Int_") { Cat::Interior } else { cat };
        let kind = names.iter().position(|name| name == f[1]).unwrap_or_else(|| {
            names.push(f[1].to_string());
            names.len() - 1
        });
        let key = ((n[0] / CHUNK).floor() as i32, (n[2] / CHUNK).floor() as i32, cat);
        cells.entry(key).or_default().push(Instance {
            kind,
            at: Vec3::new(n[0], n[1], n[2]),
            yaw: n[3],
            scale: Vec3::new(n[4], n[5], n[6]),
        });
    }
    commands.insert_resource(Visuals {
        kit: assets.load(KIT),
        names,
        cells,
        live: HashMap::new(),
        parts: None,
        since_tick: TICK,
    });
}

/// How far `at` is from a square of the map, 0 inside it.
fn distance_to_cell(at: zs_core::Vec2, (cx, cz): (i32, i32)) -> f32 {
    let (x0, z0) = (cx as f32 * CHUNK, cz as f32 * CHUNK);
    let dx = (x0 - at.x).max(at.x - (x0 + CHUNK)).max(0.0);
    let dz = (z0 - at.y).max(at.y - (z0 + CHUNK)).max(0.0);
    dx.hypot(dz)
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
    visuals.since_tick += time.delta_secs();
    if visuals.since_tick < TICK {
        return;
    }
    visuals.since_tick = 0.0;

    if visuals.parts.is_none() {
        let Some(kit) = gltfs.get(&visuals.kit) else {
            return;
        };
        let parts = visuals
            .names
            .iter()
            .map(|name| {
                let mesh = kit
                    .named_nodes
                    .get(name.as_str())
                    .and_then(|node| nodes.get(node))
                    .and_then(|node| node.mesh.as_ref())
                    .and_then(|mesh| gltf_meshes.get(mesh));
                mesh.map(|mesh| {
                    mesh.primitives
                        .iter()
                        .map(|p| (p.mesh.clone(), p.material.clone().unwrap_or_default()))
                        .collect()
                })
                .unwrap_or_default()
            })
            .collect();
        visuals.parts = Some(parts);
    }

    let at = player.body.position;
    let mut spawned = 0;
    let keys: Vec<_> = visuals.cells.keys().copied().collect();
    for key in keys {
        let (cx, cz, cat) = key;
        let distance = distance_to_cell(at, (cx, cz));
        let live = visuals.live.contains_key(&key);
        if live && distance > cat.range() + KEEP_EXTRA {
            if let Some(entity) = visuals.live.remove(&key) {
                commands.entity(entity).despawn();
            }
        } else if !live && distance <= cat.range() && spawned < SPAWNS_PER_TICK {
            spawned += 1;
            let entity = spawn_cell(&mut commands, &visuals, key, &mut meshes, &vehicles);
            visuals.live.insert(key, entity);
        }
    }
}

fn spawn_cell(commands: &mut Commands, visuals: &Visuals, key: (i32, i32, Cat), meshes: &mut Assets<Mesh>, vehicles: &VehicleKit) -> Entity {
    let cat = key.2;
    let parts = visuals.parts.as_ref().expect("kit is loaded before cells spawn");
    let merged = if cat.merged() { merge(&visuals.cells[&key], parts, meshes) } else { Vec::new() };
    commands
        .spawn((Transform::default(), Visibility::default()))
        .with_children(|parent| {
            for (mesh, material) in &merged {
                let mut part = parent.spawn((Mesh3d(mesh.clone()), MeshMaterial3d(material.clone()), Transform::default()));
                if !cat.casts_shadow() {
                    part.insert(NotShadowCaster);
                }
            }
            if cat.merged() {
                return;
            }
            for instance in &visuals.cells[&key] {
                // Two car wrecks in three become a wreck of one of the drivable models.
                let name = &visuals.names[instance.kind];
                let seed = seed_of(instance.at);
                if cat == Cat::Car && name.starts_with("Car_") && seed % 3 != 0 {
                    let length = if name.starts_with("Car_A") { 3.96 } else { 3.43 };
                    spawn_wreck(parent, vehicles, instance.at, instance.yaw, length, seed / 3);
                    continue;
                }
                for (mesh, material) in &parts[instance.kind] {
                    let mut part = parent.spawn((
                        Mesh3d(mesh.clone()),
                        MeshMaterial3d(material.clone()),
                        Transform {
                            translation: instance.at,
                            rotation: Quat::from_rotation_y(instance.yaw),
                            scale: instance.scale,
                        },
                    ));
                    if !cat.casts_shadow() {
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

/// Where every car on the map stands, and which way it points.
pub fn car_spots() -> impl Iterator<Item = (zs_core::Vec2, f32)> {
    INSTANCES.lines().filter(|line| line.starts_with("C,")).filter_map(|line| {
        let f: Vec<f32> = line.split(',').skip(2).filter_map(|s| s.parse().ok()).collect();
        Some((zs_core::Vec2::new(*f.first()?, *f.get(2)?), *f.get(3)?))
    })
}

/// One mesh per material holding every instance of a square, each part moved into place.
fn merge(instances: &[Instance], parts: &[Parts], meshes: &mut Assets<Mesh>) -> Vec<(Handle<Mesh>, Handle<StandardMaterial>)> {
    struct Build {
        material: Handle<StandardMaterial>,
        positions: Vec<[f32; 3]>,
        normals: Vec<[f32; 3]>,
        uvs: Vec<[f32; 2]>,
        colours: Vec<[f32; 4]>,
        coloured: bool,
        indices: Vec<u32>,
    }
    let mut builds: HashMap<AssetId<StandardMaterial>, Build> = HashMap::new();
    for instance in instances {
        let place = Mat4::from_scale_rotation_translation(instance.scale, Quat::from_rotation_y(instance.yaw), instance.at);
        let turn = Mat3::from_mat4(place).inverse().transpose();
        for (mesh, material) in &parts[instance.kind] {
            let Some(source) = meshes.get(mesh) else { continue };
            let (Some(VertexAttributeValues::Float32x3(p)), Some(VertexAttributeValues::Float32x3(n))) =
                (source.attribute(Mesh::ATTRIBUTE_POSITION), source.attribute(Mesh::ATTRIBUTE_NORMAL))
            else {
                continue;
            };
            let build = builds.entry(material.id()).or_insert_with(|| Build {
                material: material.clone(),
                positions: Vec::new(),
                normals: Vec::new(),
                uvs: Vec::new(),
                colours: Vec::new(),
                coloured: false,
                indices: Vec::new(),
            });
            let base = build.positions.len() as u32;
            build.positions.extend(p.iter().map(|v| place.transform_point3(Vec3::from(*v)).to_array()));
            build.normals.extend(n.iter().map(|v| (turn * Vec3::from(*v)).normalize_or_zero().to_array()));
            match source.attribute(Mesh::ATTRIBUTE_UV_0) {
                Some(VertexAttributeValues::Float32x2(uv)) => build.uvs.extend_from_slice(uv),
                _ => build.uvs.extend(std::iter::repeat_n([0.0, 0.0], p.len())),
            }
            // bushes take their green from vertex colours; white where a part has none
            match source.attribute(Mesh::ATTRIBUTE_COLOR) {
                Some(VertexAttributeValues::Float32x4(c)) => {
                    build.colours.extend_from_slice(c);
                    build.coloured = true;
                }
                _ => build.colours.extend(std::iter::repeat_n([1.0; 4], p.len())),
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
                .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, b.normals)
                .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, b.uvs)
                .with_inserted_indices(Indices::U32(b.indices));
            if b.coloured {
                mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, b.colours);
            }
            (meshes.add(mesh), b.material)
        })
        .collect()
}

/// Haze that swallows the distance, so things are not seen popping in at the edge of their range.
fn add_fog(mut commands: Commands, cameras: Query<Entity, Added<PlayerCamera>>) {
    for camera in &cameras {
        commands.entity(camera).insert(DistanceFog {
            color: Color::linear_rgb(0.05, 0.052, 0.058),
            falloff: FogFalloff::Exponential { density: FOG_DENSITY },
            ..default()
        });
    }
}

/// Spawns every road piece once, a few hundred meshes that the camera culls on its own.
///
/// The roads (`tools/rebuild_roads.py`) lie a few centimetres over the drawn terrain everywhere
/// and every junction is one surface, so nothing needs pulling toward the camera to stay on top.
fn spawn_roads(
    mut commands: Commands,
    mut roads: ResMut<RoadsGltf>,
    gltfs: Res<Assets<Gltf>>,
    nodes: Res<Assets<GltfNode>>,
    gltf_meshes: Res<Assets<GltfMesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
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
            }
            commands.spawn((Mesh3d(p.mesh.clone()), MeshMaterial3d(material), NotShadowCaster));
        }
    }
}
