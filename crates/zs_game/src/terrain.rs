//! The island's ground: the 5 km heightfield drawn with one shader of five blended layers.
//!
//! Off unless the `RADDEAD_TERRAIN` environment variable is set, because the test room has no
//! map yet. When on, the terrain covers the room's floor and the far ground fades into the
//! camera's fog like everything else.

pub(crate) mod water;

use std::collections::HashSet;

use bevy::{
    image::{
        ImageAddressMode, ImageFilterMode, ImageLoaderSettings, ImageSampler,
        ImageSamplerDescriptor,
    },
    pbr::{ExtendedMaterial, MaterialExtension, NotShadowCaster},
    asset::weak_handle,
    prelude::*,
    render::{
        mesh::{Indices, PrimitiveTopology},
        render_asset::RenderAssetUsages,
        render_resource::{
            AsBindGroup, Extent3d, ShaderRef, TextureDimension, TextureFormat, TextureViewDescriptor,
            TextureViewDimension,
        },
    },
};

const SHADER_PATH: &str = "shaders/terrain.wgsl";
/// Heightfield samples per side, row 0 = north edge, 5000 m across (see `Map build/map_info.json`).
const GRID: usize = 512;
const SIDE_METRES: f32 = 5000.0;
const CELL: f32 = SIDE_METRES / (GRID - 1) as f32;
/// Cells per mesh chunk, so off-screen ground is culled.
const CHUNK: usize = 32;
/// Map-frame point (metres east, metres south of the north edge) that becomes the world origin:
/// the flat ground of the central town.
pub(crate) const SPAWN_EAST: f32 = 1578.0;
pub(crate) const SPAWN_SOUTH: f32 = 2187.0;
/// Sky colour (linear) until `daynight.rs` sets the time of day's.
const HAZE: Color = Color::linear_rgb(0.05, 0.052, 0.058);

pub(crate) static HEIGHTFIELD: &[u8] = include_bytes!("../assets/terrain/terrain_heightfield.bin");
/// Five 256 px layers with mipmaps, made by `tools/nature_ground.py`.
static GROUND_LAYERS: &[u8] = include_bytes!("../assets/terrain/ground_layers.bin");
/// Where those layers are among the images, for the ground and the leaves (`grass/leaves.rs`).
pub(crate) const LAYERS_IMAGE: Handle<Image> = weak_handle!("5c1f0a53-5f0e-4b43-9d0c-8f6a2b7e41d6");
const LAYER_SIDE: u32 = 256;
const LAYERS: u32 = 5;
static SPLAT: &[u8] = include_bytes!("../assets/terrain/terrain_splat_rgba.bin");
/// Where the drawn land differs from the walked one: the mountain over the road tunnel (a height
/// per vertex) and the cells left open at its mouths (`hole`). Written by `tools/rework_map.py`.
static TUNNEL_COVER: &str = include_str!("../assets/terrain/tunnel_cover.csv");

/// Lays the mountain back over the tunnel and returns the cells that are not drawn.
fn cover_tunnel(h: &mut [f32]) -> HashSet<(usize, usize)> {
    let mut holes = HashSet::new();
    for line in TUNNEL_COVER.lines().skip(1) {
        let mut f = line.split(',');
        let (Some(Ok(row)), Some(Ok(col)), Some(value)) =
            (f.next().map(str::parse::<usize>), f.next().map(str::parse::<usize>), f.next())
        else {
            continue;
        };
        if value.trim() == "hole" {
            holes.insert((row, col));
        } else if let Ok(height) = value.trim().parse() {
            h[row * GRID + col] = height;
        }
    }
    holes
}

pub(crate) type TerrainMaterial = ExtendedMaterial<StandardMaterial, TerrainExt>;

#[derive(Asset, AsBindGroup, Reflect, Debug, Clone)]
pub struct TerrainExt {
    /// x, y = map-frame metres (east, south) of the world origin, z = how hard it rains (`weather.rs`).
    #[uniform(100)]
    pub(crate) place: Vec4,
    #[texture(101)]
    #[sampler(102)]
    splat: Handle<Image>,
    #[texture(103, dimension = "2d_array")]
    #[sampler(104)]
    layers: Handle<Image>,
    #[texture(105)]
    #[sampler(106)]
    noise: Handle<Image>,
    /// Tree cover, verges, burnt woods and water depth (`tools/nature_ground.py`).
    #[texture(107)]
    cover: Handle<Image>,
}

impl MaterialExtension for TerrainExt {
    fn fragment_shader() -> ShaderRef {
        SHADER_PATH.into()
    }

    fn deferred_fragment_shader() -> ShaderRef {
        SHADER_PATH.into()
    }
}

pub struct TerrainPlugin;

impl Plugin for TerrainPlugin {
    fn build(&self, app: &mut App) {
        if std::env::var_os("RADDEAD_TERRAIN").is_none() && !crate::map::is_on() {
            return;
        }
        app.world_mut().resource_mut::<Assets<Image>>().insert(&LAYERS_IMAGE, ground_layers());
        app.add_plugins(MaterialPlugin::<TerrainMaterial>::default())
            .add_plugins(MaterialPlugin::<water::WaterMaterial> {
                prepass_enabled: false,
                shadows_enabled: false,
                ..default()
            })
            .insert_resource(ClearColor(HAZE))
            .add_systems(Startup, spawn_terrain)
            .add_systems(Update, water::adopt);
    }
}

fn heights() -> Vec<f32> {
    HEIGHTFIELD
        .chunks_exact(4)
        .map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]]))
        .collect()
}

/// Ground mesh for the cells starting at (`row0`, `col0`), or `None` if it is all deep sea.
fn chunk_mesh(h: &[f32], holes: &HashSet<(usize, usize)>, row0: usize, col0: usize) -> Option<Mesh> {
    let row1 = (row0 + CHUNK).min(GRID - 1);
    let col1 = (col0 + CHUNK).min(GRID - 1);
    let at = |r: usize, c: usize| h[r.min(GRID - 1) * GRID + c.min(GRID - 1)];
    if (row0..=row1).all(|r| (col0..=col1).all(|c| at(r, c) < -1.0)) {
        return None;
    }

    let mut positions = Vec::new();
    let mut normals = Vec::new();
    let mut uvs = Vec::new();
    for r in row0..=row1 {
        for c in col0..=col1 {
            positions.push([c as f32 * CELL, at(r, c), r as f32 * CELL]);
            let slope_x = (at(r, c.saturating_sub(1)) - at(r, c + 1)) / (2.0 * CELL);
            let slope_z = (at(r.saturating_sub(1), c) - at(r + 1, c)) / (2.0 * CELL);
            normals.push(Vec3::new(slope_x, 1.0, slope_z).normalize().to_array());
            uvs.push([c as f32 / (GRID - 1) as f32, r as f32 / (GRID - 1) as f32]);
        }
    }

    let width = col1 - col0 + 1;
    let mut indices = Vec::new();
    for r in 0..(row1 - row0) {
        for c in 0..(col1 - col0) {
            if holes.contains(&(row0 + r, col0 + c)) {
                continue;
            }
            let a = (r * width + c) as u32;
            let b = a + 1;
            let below = a + width as u32;
            indices.extend([a, below, b, b, below, below + 1]);
        }
    }

    Some(
        Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default())
            .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
            .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
            .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uvs)
            .with_inserted_indices(Indices::U32(indices)),
    )
}

/// Loads a picture of numbers (not colours) that repeats.
pub(crate) fn tiling(settings: &mut ImageLoaderSettings) {
    settings.is_srgb = false;
    settings.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
        address_mode_u: ImageAddressMode::Repeat,
        address_mode_v: ImageAddressMode::Repeat,
        ..ImageSamplerDescriptor::linear()
    });
}

/// The five ground layers with their mipmaps: sharp texels close by, smooth far off.
fn ground_layers() -> Image {
    let mut image = Image::new_uninit(
        Extent3d { width: LAYER_SIDE, height: LAYER_SIDE, depth_or_array_layers: LAYERS },
        TextureDimension::D2,
        TextureFormat::Rgba8Unorm,
        RenderAssetUsages::RENDER_WORLD,
    );
    image.texture_descriptor.mip_level_count = LAYER_SIDE.ilog2() + 1;
    image.data = Some(GROUND_LAYERS.to_vec());
    image.texture_view_descriptor = Some(TextureViewDescriptor {
        dimension: Some(TextureViewDimension::D2Array),
        ..default()
    });
    image.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
        address_mode_u: ImageAddressMode::Repeat,
        address_mode_v: ImageAddressMode::Repeat,
        mag_filter: ImageFilterMode::Nearest,
        min_filter: ImageFilterMode::Linear,
        mipmap_filter: ImageFilterMode::Linear,
        ..default()
    });
    image
}

fn spawn_terrain(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut images: ResMut<Assets<Image>>,
    mut materials: ResMut<Assets<TerrainMaterial>>,
    mut waters: ResMut<Assets<water::WaterMaterial>>,
    assets: Res<AssetServer>,
) {
    let _span = crate::perf::span("spawn_terrain");
    let mut h = heights();
    let holes = cover_tunnel(&mut h);
    let splat = images.add(Image::new(
        Extent3d {
            width: GRID as u32,
            height: GRID as u32,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        SPLAT.to_vec(),
        TextureFormat::Rgba8Unorm,
        RenderAssetUsages::RENDER_WORLD,
    ));
    let material = materials.add(TerrainMaterial {
        base: StandardMaterial {
            perceptual_roughness: 1.0,
            reflectance: 0.2,
            ..default()
        },
        extension: TerrainExt {
            place: Vec4::new(SPAWN_EAST, SPAWN_SOUTH, 0.0, 0.0),
            splat,
            layers: LAYERS_IMAGE,
            noise: assets.load_with_settings("terrain/ground_noise.png", tiling),
            cover: assets.load_with_settings("terrain/land_cover.png", tiling),
        },
    });

    // Lay the ground 4 cm over the room's floor at the spawn point, so the dirt hides the grey floor without fighting it.
    let spawn_height = h[(SPAWN_SOUTH / CELL).round() as usize * GRID + (SPAWN_EAST / CELL).round() as usize];
    // map mode: world y is the absolute land height; test-room mode: sit just above the floor.
    let lift = if crate::map::is_on() { 0.0 } else { -spawn_height + 0.04 };
    let offset = Vec3::new(-SPAWN_EAST, lift, -SPAWN_SOUTH);
    if crate::map::is_on() {
        water::spawn(&mut commands, &mut meshes, &mut waters, &assets, &h, offset);
    }
    commands
        .spawn((Transform::from_translation(offset), Visibility::default()))
        .with_children(|parent| {
            for row0 in (0..GRID - 1).step_by(CHUNK) {
                for col0 in (0..GRID - 1).step_by(CHUNK) {
                    if let Some(mesh) = chunk_mesh(&h, &holes, row0, col0) {
                        // The land only takes shadows: the low hills cast none worth a pass, and
                        // the phone's coarse shadow map drew them as dark blocks.
                        parent.spawn((
                            Mesh3d(meshes.add(mesh)),
                            MeshMaterial3d(material.clone()),
                            NotShadowCaster,
                        ));
                    }
                }
            }
        });
}
