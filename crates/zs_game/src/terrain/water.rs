//! The sea, the rivers and the lakes: one opaque sheet at sea level, laid only where the land dips
//! under it. Each corner knows how deep it is and how sandy the bed, so `water.wgsl` fades to the
//! wet shore with no blending and no look at what lies behind.

use bevy::{
    pbr::{NotShadowCaster, NotShadowReceiver},
    prelude::*,
    render::{
        mesh::{Indices, PrimitiveTopology},
        render_asset::RenderAssetUsages,
        render_resource::{AsBindGroup, ShaderRef},
    },
};

use super::{CELL, CHUNK, GRID, SIDE_METRES, SPLAT};
use crate::weather::SkyColours;

/// Deeper than this the bed cannot be seen, so a square needs no detail.
const DEEP: f32 = 4.0;
/// How far the open sea goes on past the map, in metres.
const BEYOND: f32 = 1500.0;

#[derive(Asset, TypePath, AsBindGroup, Debug, Clone)]
pub struct WaterMaterial {
    /// The sky it mirrors; `weather.rs` keeps it the same as the dome's.
    #[uniform(0)]
    pub(crate) sky: SkyColours,
    #[texture(1)]
    #[sampler(2)]
    noise: Handle<Image>,
}

impl WaterMaterial {
    pub(crate) fn new(assets: &AssetServer) -> Self {
        Self {
            sky: SkyColours::default(),
            noise: assets.load_with_settings("terrain/ground_noise.png", super::tiling),
        }
    }
}

impl Material for WaterMaterial {
    fn fragment_shader() -> ShaderRef {
        "shaders/water.wgsl".into()
    }
}

/// The mountain lake and its stream come with the map kit; they get this water too.
#[derive(Resource)]
pub(super) struct Water(Handle<WaterMaterial>);

fn sheet(corners: Vec<[f32; 3]>, beds: Vec<[f32; 2]>, indices: Vec<u32>) -> Mesh {
    let up = vec![[0.0, 1.0, 0.0]; corners.len()];
    Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD)
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, corners)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, up)
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, beds)
        .with_inserted_indices(Indices::U32(indices))
}

/// A flat square of open sea.
fn open_sea(x: (f32, f32), z: (f32, f32)) -> Mesh {
    let corners = vec![[x.0, 0.0, z.0], [x.1, 0.0, z.0], [x.0, 0.0, z.1], [x.1, 0.0, z.1]];
    sheet(corners, vec![[DEEP * 2.0, 1.0]; 4], vec![0, 2, 1, 1, 2, 3])
}

/// The water over the ground square at (`row0`, `col0`), or `None` if it is dry. Its cells are cut
/// the same way as the ground's, so the water's edge is exactly where the depth reaches zero.
fn chunk(h: &[f32], row0: usize, col0: usize) -> Option<Mesh> {
    let (row1, col1) = ((row0 + CHUNK).min(GRID - 1), (col0 + CHUNK).min(GRID - 1));
    let at = |r: usize, c: usize| h[r * GRID + c];
    let all = |test: &dyn Fn(f32) -> bool| (row0..=row1).all(|r| (col0..=col1).all(|c| test(at(r, c))));
    if all(&|y| y >= 0.0) {
        return None;
    }
    let metres = |cells: usize| cells as f32 * CELL;
    if all(&|y| y < -DEEP) {
        return Some(open_sea((metres(col0), metres(col1)), (metres(row0), metres(row1))));
    }
    let width = col1 - col0 + 1;
    let (mut corners, mut beds, mut indices) = (Vec::new(), Vec::new(), Vec::new());
    for r in row0..=row1 {
        for c in col0..=col1 {
            corners.push([metres(c), 0.0, metres(r)]);
            beds.push([-at(r, c), f32::from(SPLAT[(r * GRID + c) * 4 + 3]) / 255.0]);
        }
    }
    for r in row0..row1 {
        for c in col0..col1 {
            if at(r, c).min(at(r, c + 1)).min(at(r + 1, c)).min(at(r + 1, c + 1)) >= 0.0 {
                continue;
            }
            let a = ((r - row0) * width + c - col0) as u32;
            let below = a + width as u32;
            indices.extend([a, below, a + 1, a + 1, below, below + 1]);
        }
    }
    Some(sheet(corners, beds, indices))
}

/// Lays the water; `offset` is where the ground's own meshes start.
pub(super) fn spawn(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<WaterMaterial>,
    assets: &AssetServer,
    h: &[f32],
    offset: Vec3,
) {
    let material = materials.add(WaterMaterial::new(assets));
    commands.insert_resource(Water(material.clone()));
    let (near, far) = (-BEYOND, SIDE_METRES + BEYOND);
    let all = (near, far);
    let rim = [
        open_sea(all, (near, 0.0)),
        open_sea(all, (SIDE_METRES, far)),
        open_sea((near, 0.0), (0.0, SIDE_METRES)),
        open_sea((SIDE_METRES, far), (0.0, SIDE_METRES)),
    ];
    let starts = || (0..GRID - 1).step_by(CHUNK);
    let inland = starts().flat_map(|r| starts().map(move |c| (r, c))).filter_map(|(r, c)| chunk(h, r, c));
    for mesh in inland.chain(rim) {
        commands.spawn((
            Mesh3d(meshes.add(mesh)),
            MeshMaterial3d(material.clone()),
            Transform::from_translation(offset),
            NotShadowCaster,
            NotShadowReceiver,
        ));
    }
}

/// Gives the kit's own water (`RD_water`, the mountain lake) this material as it is spawned.
pub(super) fn adopt(
    mut commands: Commands,
    water: Option<Res<Water>>,
    kits: Res<Assets<bevy::gltf::Gltf>>,
    fresh: Query<(Entity, &MeshMaterial3d<StandardMaterial>), Added<MeshMaterial3d<StandardMaterial>>>,
) {
    let Some(water) = water else { return };
    let Some(plain) = kits.iter().find_map(|(_, kit)| kit.named_materials.get("RD_water")) else { return };
    // "try": a square can be dropped again in the frame it appeared.
    for (entity, material) in &fresh {
        if material.0 == *plain {
            commands
                .entity(entity)
                .try_remove::<MeshMaterial3d<StandardMaterial>>()
                .try_insert((MeshMaterial3d(water.0.clone()), NotShadowCaster));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn water_lies_only_where_the_land_dips_under_it() {
        let mut land = vec![2.0; GRID * GRID];
        assert!(chunk(&land, 0, 0).is_none());
        land[5 * GRID + 5] = -1.0;
        let pond = chunk(&land, 0, 0).expect("a pond");
        assert_eq!(pond.indices().map(Indices::len), Some(4 * 6), "the four squares round the low point");
        let sea = vec![-8.0; GRID * GRID];
        assert_eq!(chunk(&sea, 0, 0).and_then(|m| m.indices().map(Indices::len)), Some(6));
    }
}
