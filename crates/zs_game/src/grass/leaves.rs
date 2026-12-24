//! The one material of everything that grows. Its colours are in the mesh (`tools/make_trees.py`,
//! `grass.rs`), `leaves.wgsl` sways it in the wind and breaks big crowns up into leaves.
//!
//! `map_visuals.rs` spawns the map's plants with the kit's plain `Veg_leaf` material; that is
//! swapped for this one as they appear.

use bevy::{
    gltf::Gltf,
    pbr::{ExtendedMaterial, MaterialExtension},
    prelude::*,
    render::render_resource::{AsBindGroup, ShaderRef},
};

use crate::terrain::LAYERS_IMAGE;
use crate::weather::Skies;

const SHADER: &str = "shaders/leaves.wgsl";
const KIT_MATERIAL: &str = "Veg_leaf";
/// Change in the wind worth telling the shader about (each one re-uploads the material).
const WIND_STEP: f32 = 0.05;

pub type LeafMaterial = ExtendedMaterial<StandardMaterial, Leaves>;

#[derive(Asset, AsBindGroup, Reflect, Debug, Clone)]
pub struct Leaves {
    /// x = how hard the wind blows: 1 on a calm day.
    #[uniform(100)]
    wind: Vec4,
    /// The ground's layers: the leaf litter also makes the leaves of a crown.
    #[texture(101, dimension = "2d_array")]
    #[sampler(102)]
    layers: Handle<Image>,
}

impl MaterialExtension for Leaves {
    fn vertex_shader() -> ShaderRef {
        SHADER.into()
    }

    fn fragment_shader() -> ShaderRef {
        SHADER.into()
    }
}

/// The material, for whoever makes a plant.
#[derive(Resource)]
pub struct Leaf(pub Handle<LeafMaterial>);

pub(super) fn plugin(app: &mut App) {
    app.add_plugins(MaterialPlugin::<LeafMaterial> { prepass_enabled: false, shadows_enabled: false, ..default() })
        .add_systems(PreStartup, make)
        .add_systems(Update, (adopt, blow));
}

fn make(mut commands: Commands, mut materials: ResMut<Assets<LeafMaterial>>) {
    commands.insert_resource(Leaf(materials.add(LeafMaterial {
        base: StandardMaterial {
            perceptual_roughness: 0.9,
            reflectance: 0.15,
            cull_mode: None,
            ..default()
        },
        extension: Leaves { wind: Vec4::X, layers: LAYERS_IMAGE },
    })));
}

fn adopt(
    mut commands: Commands,
    leaf: Res<Leaf>,
    kits: Res<Assets<Gltf>>,
    fresh: Query<(Entity, &MeshMaterial3d<StandardMaterial>), Added<MeshMaterial3d<StandardMaterial>>>,
) {
    if fresh.is_empty() {
        return;
    }
    let Some(plain) = kits.iter().find_map(|(_, kit)| kit.named_materials.get(KIT_MATERIAL)) else { return };
    // "try": a square can be dropped again in the frame it appeared.
    for (entity, material) in &fresh {
        if material.0 == *plain {
            commands
                .entity(entity)
                .try_remove::<MeshMaterial3d<StandardMaterial>>()
                .try_insert(MeshMaterial3d(leaf.0.clone()));
        }
    }
}

/// The wind rises with the clouds and blows hardest in a downpour.
fn blow(weather: Res<Skies>, leaf: Res<Leaf>, mut materials: ResMut<Assets<LeafMaterial>>) {
    let wind = 0.7 + 0.6 * weather.cloud + 1.2 * weather.rain;
    let stale = materials.get(&leaf.0).is_some_and(|m| (m.extension.wind.x - wind).abs() > WIND_STEP);
    if let Some(material) = stale.then(|| materials.get_mut(&leaf.0)).flatten() {
        material.extension.wind.x = wind;
    }
}
