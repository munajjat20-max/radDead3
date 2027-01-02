//! The woods seen from far off: past the range where `map_visuals.rs` draws whole trees, each tree
//! is a plain crown of a few triangles, one mesh per square of the map. Without them the forests
//! ended 140 m away and the hills behind stood bare.

use std::collections::HashMap;

use bevy::{
    pbr::{NotShadowCaster, NotShadowReceiver},
    prelude::*,
    render::{
        mesh::{Indices, PrimitiveTopology},
        render_asset::RenderAssetUsages,
    },
};

use super::leaves::Leaf;
use crate::player::Player;
use crate::terrain::{SPAWN_EAST, SPAWN_SOUTH};

/// Eight bytes a tree, see `tools/nature_ground.py`.
static TREES: &[u8] = include_bytes!("../../assets/terrain/far_trees.bin");
/// The squares `map_visuals.rs` streams by, so the two hand over a square at a time.
const SQUARE: f32 = 128.0;
/// How far from the player the woods are drawn at all; the haze has them by then.
const FAR: f32 = if cfg!(target_os = "android") { 640.0 } else { 800.0 };
/// Whole trees are drawn up to here (the range of `Cat::Tree` in `map_visuals.rs`).
const NEAR: f32 = if cfg!(target_os = "android") { 140.0 } else { 230.0 };
const TICK: f32 = 0.25;
const SPAWNS_PER_TICK: usize = 6;

/// Crown colour, foot, waist and top (metres, at size 1), and half width, by kind.
struct Shape {
    colour: [f32; 3],
    foot: f32,
    waist: f32,
    top: f32,
    half: f32,
}

/// In the order of `FAR` in `tools/make_trees.py`: pine, fir, oak, birch, tropical, jungle. The
/// colours are the near trees' crowns, a little darker for the shade between the leaves.
const SHAPES: [Shape; 6] = [
    Shape { colour: [0.019, 0.045, 0.021], foot: 1.0, waist: 3.0, top: 12.0, half: 2.4 },
    Shape { colour: [0.016, 0.040, 0.029], foot: 0.6, waist: 2.0, top: 8.0, half: 1.7 },
    Shape { colour: [0.048, 0.068, 0.019], foot: 1.4, waist: 4.6, top: 6.7, half: 2.7 },
    Shape { colour: [0.100, 0.098, 0.027], foot: 1.6, waist: 4.8, top: 7.2, half: 1.3 },
    Shape { colour: [0.028, 0.060, 0.017], foot: 6.0, waist: 9.0, top: 10.8, half: 3.2 },
    Shape { colour: [0.017, 0.050, 0.018], foot: 1.5, waist: 5.0, top: 7.5, half: 2.6 },
];

type Square = (i32, i32);

/// Which trees stand in each square, and the squares drawn now.
#[derive(Resource, Default)]
struct Woods {
    trees: HashMap<Square, Vec<u32>>,
    live: HashMap<Square, Entity>,
    since: f32,
}

pub(super) fn plugin(app: &mut App) {
    app.insert_resource(Woods { trees: sort_trees(), ..default() }).add_systems(Update, stream);
}

/// Where a tree stands in the world, its kind and its size.
fn tree(index: u32) -> (Vec3, usize, f32) {
    let b = &TREES[index as usize * 8..][..8];
    let metres = |i: usize| f32::from(u16::from_le_bytes([b[i], b[i + 1]])) / 10.0;
    let at = Vec3::new(metres(0) - SPAWN_EAST, metres(4) - 20.0, metres(2) - SPAWN_SOUTH);
    (at, usize::from(b[6]), f32::from(b[7]) / 50.0)
}

fn sort_trees() -> HashMap<Square, Vec<u32>> {
    let mut squares: HashMap<Square, Vec<u32>> = HashMap::new();
    for i in 0..(TREES.len() / 8) as u32 {
        let (at, ..) = tree(i);
        squares.entry(((at.x / SQUARE).floor() as i32, (at.z / SQUARE).floor() as i32)).or_default().push(i);
    }
    squares
}

fn distance(at: zs_core::Vec2, (x, z): Square) -> f32 {
    let (x0, z0) = (x as f32 * SQUARE, z as f32 * SQUARE);
    let dx = (x0 - at.x).max(at.x - (x0 + SQUARE)).max(0.0);
    let dz = (z0 - at.y).max(at.y - (z0 + SQUARE)).max(0.0);
    dx.hypot(dz)
}

/// Deterministic values in `[0.0, 1.0)` for extra far-tree crowns.
fn crown_hash(tree_index: u32, copy_idx: u32) -> [f32; 3] {
    let mut n = tree_index
        .wrapping_mul(0x8da6_b343)
        .wrapping_add(copy_idx.wrapping_mul(0xd816_3841))
        .wrapping_add(0x9e37_79b9);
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

/// Emits one crown at `at`: four sides to the top and four down to the foot.
#[allow(clippy::too_many_arguments)]
fn push_crown(
    positions: &mut Vec<[f32; 3]>,
    normals: &mut Vec<[f32; 3]>,
    colours: &mut Vec<[f32; 4]>,
    indices: &mut Vec<u32>,
    at: Vec3,
    shape: &Shape,
    size: f32,
    seed: u32,
) {
    let base = positions.len() as u32;
    let shade = 0.8 + 0.4 * (seed.wrapping_mul(2_654_435_761) >> 16 & 255) as f32 / 255.0;
    let mut corner = |offset: Vec3, normal: Vec3, light: f32| {
        positions.push((at + offset * size).to_array());
        normals.push(normal.normalize().to_array());
        let [r, g, b] = shape.colour.map(|c| c * shade * light);
        colours.push([r, g, b, 0.0]);
    };
    corner(Vec3::Y * shape.top, Vec3::Y, 1.2);
    for k in 0..4 {
        let (sin, cos) = (seed as f32 * 1.7 + k as f32 * std::f32::consts::FRAC_PI_2).sin_cos();
        let out = Vec3::new(cos, 0.0, sin);
        corner(out * shape.half + Vec3::Y * shape.waist, out + Vec3::Y * 0.5, 0.95);
    }
    corner(Vec3::Y * shape.foot, Vec3::NEG_Y, 0.35);
    for k in 0..4 {
        let (a, b) = (base + 1 + k, base + 1 + (k + 1) % 4);
        indices.extend([base, b, a, base + 5, a, b]);
    }
}

/// Three crowns per tree entry (original + 2 offset copies) so distant hills match near forests.
fn crowns(trees: &[u32]) -> Mesh {
    let start = zs_core::Vec2::ZERO;
    let mut positions: Vec<[f32; 3]> = Vec::with_capacity(trees.len() * 18);
    let mut normals: Vec<[f32; 3]> = Vec::with_capacity(trees.len() * 18);
    let mut colours: Vec<[f32; 4]> = Vec::with_capacity(trees.len() * 18);
    let mut indices: Vec<u32> = Vec::with_capacity(trees.len() * 72);
    for &i in trees {
        let (at, kind, size) = tree(i);
        let shape = &SHAPES[kind.min(SHAPES.len() - 1)];
        push_crown(&mut positions, &mut normals, &mut colours, &mut indices, at, shape, size, i);
        for copy_idx in 1u32..=2 {
            let [u_ang, u_dist, u_scale] = crown_hash(i, copy_idx);
            let angle = u_ang * std::f32::consts::TAU;
            let dist = 5.0 + u_dist * (15.0 - 5.0);
            let p = zs_core::Vec2::new(at.x + angle.cos() * dist, at.z + angle.sin() * dist);
            if p.distance(start) <= 38.0 || !crate::grass::grows_world(p) {
                continue;
            }
            let y = crate::grass::drawn_ground(p);
            if y <= 1.35 {
                continue;
            }
            let copy_size = size * (0.76 + u_scale * (1.28 - 0.76));
            let seed = i.wrapping_mul(31).wrapping_add(copy_idx.wrapping_mul(997));
            push_crown(
                &mut positions,
                &mut normals,
                &mut colours,
                &mut indices,
                Vec3::new(p.x, y, p.y),
                shape,
                copy_size,
                seed,
            );
        }
    }
    let uvs = vec![[1.0_f32, 0.0]; positions.len()];
    Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD)
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uvs)
        .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, colours)
        .with_inserted_indices(Indices::U32(indices))
}

fn stream(
    mut commands: Commands,
    time: Res<Time>,
    mut woods: ResMut<Woods>,
    mut meshes: ResMut<Assets<Mesh>>,
    leaf: Res<Leaf>,
    player: Single<&Player>,
) {
    woods.since += time.delta_secs();
    if woods.since < TICK {
        return;
    }
    woods.since = 0.0;
    let at = player.body.position;
    let Woods { trees, live, .. } = &mut *woods;
    live.retain(|&square, entity| {
        let d = distance(at, square);
        // Gone once the whole trees stand (they spawn at `NEAR`, a few squares a tick).
        let keep = d > NEAR - 15.0 && d < FAR + SQUARE;
        if !keep {
            commands.entity(*entity).despawn();
        }
        keep
    });
    let mut wanted: Vec<_> = trees
        .keys()
        .map(|&square| (distance(at, square), square))
        .filter(|(d, square)| *d > NEAR && *d < FAR && !live.contains_key(square))
        .collect();
    wanted.sort_by(|a, b| a.0.total_cmp(&b.0));
    for (_, square) in wanted.into_iter().take(SPAWNS_PER_TICK) {
        let entity = commands
            .spawn((
                Mesh3d(meshes.add(crowns(&trees[&square]))),
                MeshMaterial3d(leaf.0.clone()),
                NotShadowCaster,
                NotShadowReceiver,
            ))
            .id();
        live.insert(square, entity);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_far_tree_is_on_the_island_and_of_a_known_kind() {
        assert_eq!(TREES.len() % 8, 0);
        for i in 0..(TREES.len() / 8) as u32 {
            let (at, kind, size) = tree(i);
            assert!((-1600.0..3500.0).contains(&at.x) && (-2200.0..2900.0).contains(&at.z), "tree {i} at {at}");
            assert!(kind < SHAPES.len() && (0.3..5.1).contains(&size), "tree {i}: kind {kind}, size {size}");
        }
    }
}
