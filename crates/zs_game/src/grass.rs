//! Grass tufts round the player, so the open ground is not bare.
//!
//! The island is far too big to store its grass, so each 16 m square near the player gets one
//! mesh of tufts, placed by a hash of the spot (the same spot always grows the same tuft).
//! `tools/make_grass_mask.py` says where grass may grow.

pub mod far_trees;
pub mod leaves;

use std::collections::HashMap;

use bevy::{
    pbr::NotShadowCaster,
    prelude::*,
    render::{
        mesh::{Indices, PrimitiveTopology},
        render_asset::RenderAssetUsages,
    },
};

use self::leaves::Leaf;
use crate::map;
use crate::player::{Player, PlayerCamera};
use crate::terrain::{HEIGHTFIELD, SPAWN_EAST, SPAWN_SOUTH};

/// Marks a 16 m shadowless grass patch with its world `(x, z)` centre for view-cone culling.
#[derive(Component)]
struct GrassPatch {
    center: Vec2,
}

static MASK: &[u8] = include_bytes!("../assets/terrain/grass_mask.bin");
/// The mask's squares: 2 m, 2500 along a side.
pub(crate) const MASK_STEP: f32 = 2.0;
pub(crate) const MASK_SIDE: usize = 2500;
/// The heightfield, as `terrain.rs` draws it.
const GRID: usize = 512;
const CELL: f32 = 5000.0 / 511.0;
const PATCH: f32 = 16.0;
/// Metres between tufts (~2x denser than 0.38 m spacing for lush ground cover).
const SPACING: f32 = 0.27;
const SPAWNS_PER_TICK: usize = 2;

/// How far from the player grass grows.
fn range() -> f32 {
    if cfg!(target_os = "android") { 30.0 } else { 52.0 }
}

pub struct GrassPlugin;

impl Plugin for GrassPlugin {
    fn build(&self, app: &mut App) {
        if map::is_on() {
            app.add_plugins((leaves::plugin, far_trees::plugin))
                .add_systems(Update, (grow, cull_behind_camera));
        }
    }
}

/// Whether grass may grow at a `(col, row)` cell in `grass_mask.bin`.
#[inline]
pub(crate) fn grows_cell(col: usize, row: usize) -> bool {
    let bit = row * MASK_SIDE + col;
    col < MASK_SIDE && row < MASK_SIDE && MASK.get(bit / 8).is_some_and(|b| b >> (bit % 8) & 1 == 1)
}

/// Whether grass may grow at map-frame metres (`east`, `south`).
fn grows(east: f32, south: f32) -> bool {
    if east < 0.0 || south < 0.0 {
        return false;
    }
    grows_cell((east / MASK_STEP) as usize, (south / MASK_STEP) as usize)
}

/// Whether grass may grow at a world-space point.
#[inline]
pub(crate) fn grows_world(at: zs_core::Vec2) -> bool {
    grows(at.x + SPAWN_EAST, at.y + SPAWN_SOUTH)
}

/// Exact rendered terrain triangle height at a world-space point.
pub(crate) fn drawn_ground(at: zs_core::Vec2) -> f32 {
    height(at.x + SPAWN_EAST, at.y + SPAWN_SOUTH)
}

/// Whether a road, yard or other bare ground lies at a point of the world. The mask leaves a square
/// free round each road, so the road itself has no grass anywhere beside it.
pub fn paved(at: zs_core::Vec2) -> bool {
    let (east, south) = (at.x + SPAWN_EAST, at.y + SPAWN_SOUTH);
    (-1..=1).all(|x| (-1..=1).all(|z| !grows(east + x as f32 * MASK_STEP, south + z as f32 * MASK_STEP)))
}

/// Height of the drawn ground (the same two triangles a cell is drawn with).
fn height(east: f32, south: f32) -> f32 {
    let at = |r: usize, c: usize| {
        let i = (r.min(GRID - 1) * GRID + c.min(GRID - 1)) * 4;
        f32::from_le_bytes([HEIGHTFIELD[i], HEIGHTFIELD[i + 1], HEIGHTFIELD[i + 2], HEIGHTFIELD[i + 3]])
    };
    let (x, y) = (east / CELL, south / CELL);
    let (c, r) = (x as usize, y as usize);
    let (fx, fy) = (x - c as f32, y - r as f32);
    let (a, b, d, e) = (at(r, c), at(r, c + 1), at(r + 1, c), at(r + 1, c + 1));
    if fx + fy <= 1.0 {
        a + (b - a) * fx + (d - a) * fy
    } else {
        e + (d - e) * (1.0 - fx) + (b - e) * (1.0 - fy)
    }
}

/// Four numbers in 0..1 fixed by a spot.
fn roll(i: i32, j: i32) -> [f32; 4] {
    let mut n = (i as u32).wrapping_mul(0x8da6_b343) ^ (j as u32).wrapping_mul(0xd816_3841);
    std::array::from_fn(|_| {
        n ^= n << 13;
        n ^= n >> 17;
        n ^= n << 5;
        (n >> 8) as f32 / 16_777_216.0
    })
}

/// The tufts of one patch, in world coordinates, or `None` where nothing grows.
fn patch_mesh((px, pz): (i32, i32)) -> Option<Mesh> {
    let mut positions: Vec<[f32; 3]> = Vec::new();
    let mut colours: Vec<[f32; 4]> = Vec::new();
    let side = (PATCH / SPACING) as i32;
    for i in px * side..(px + 1) * side {
        for j in pz * side..(pz + 1) * side {
            let [u, v, size, turn] = roll(i, j);
            let (x, z) = ((i as f32 + u) * SPACING, (j as f32 + v) * SPACING);
            let (east, south) = (x + SPAWN_EAST, z + SPAWN_SOUTH);
            if !grows(east, south) {
                continue;
            }
            let base = Vec3::new(x, height(east, south) - 0.02, z);
            let tall = 0.20 + 0.38 * size * size;
            let shade = 0.75 + 0.45 * u;
            // Richer mix of lush forest green, deep fern green, and dry golden tufts.
            let tint = if turn < 0.18 {
                [0.17, 0.135, 0.06]
            } else if turn < 0.55 {
                [0.055, 0.095, 0.028]
            } else {
                [0.075, 0.11, 0.034]
            };
            // Four blades leaning out from one root for fuller ground cover.
            for k in 0..4 {
                let a = (turn + k as f32 / 4.0) * std::f32::consts::TAU;
                let out = Vec3::new(a.cos(), 0.0, a.sin());
                let across = Vec3::new(-out.z, 0.0, out.x) * 0.045;
                positions.push((base + out * 0.05 - across).to_array());
                positions.push((base + out * 0.05 + across).to_array());
                positions.push((base + out * (0.08 + 0.12 * v) + Vec3::Y * tall).to_array());
                // The alpha is how far the wind moves the tip (`leaves.wgsl`).
                let [r, g, b] = tint.map(|c| c * shade);
                let root = [r * 0.35, g * 0.35, b * 0.35, 0.0];
                colours.extend([root, root, [r, g, b, 0.1 * tall]]);
            }
        }
    }
    if positions.is_empty() {
        return None;
    }
    // Lit like the ground under them, so a blade is never black from behind.
    let normals = vec![[0.0, 1.0, 0.0]; positions.len()];
    let uvs = vec![[0.5, 0.0]; positions.len()];
    let indices = Indices::U32((0..positions.len() as u32).collect());
    Some(
        Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD)
            .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
            .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
            .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uvs)
            .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, colours)
            .with_inserted_indices(indices),
    )
}

/// Distance from `at` to a patch, 0 inside it.
fn distance(at: zs_core::Vec2, (px, pz): (i32, i32)) -> f32 {
    let (x0, z0) = (px as f32 * PATCH, pz as f32 * PATCH);
    let dx = (x0 - at.x).max(at.x - (x0 + PATCH)).max(0.0);
    let dz = (z0 - at.y).max(at.y - (z0 + PATCH)).max(0.0);
    dx.hypot(dz)
}

fn grow(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    leaf: Res<Leaf>,
    mut live: Local<HashMap<(i32, i32), Option<Entity>>>,
    player: Single<&Player>,
) {
    let _span = crate::perf::span("grass");
    let at = player.body.position;
    let ahead = zs_core::math::forward(player.body.yaw);
    live.retain(|&patch, entity| {
        let keep = distance(at, patch) <= range() + PATCH;
        if let (false, Some(entity)) = (keep, entity) {
            commands.entity(*entity).despawn();
        }
        keep
    });
    let reach = (range() / PATCH).ceil() as i32;
    let (cx, cz) = ((at.x / PATCH).floor() as i32, (at.y / PATCH).floor() as i32);
    let mut missing: Vec<(i32, i32)> = (cx - reach..=cx + reach)
        .flat_map(|x| (cz - reach..=cz + reach).map(move |z| (x, z)))
        .filter(|p| !live.contains_key(p) && distance(at, *p) <= range())
        .collect();
    // Build patches inside the camera's forward cone before patches behind the player.
    let score = |p: &(i32, i32)| {
        let d = distance(at, *p);
        let center = zs_core::Vec2::new((p.0 as f32 + 0.5) * PATCH, (p.1 as f32 + 0.5) * PATCH);
        let dir = (center - at).normalized_or_zero();
        if dir.dot(ahead) >= 0.0 { d } else { d + PATCH * 2.0 }
    };
    missing.sort_by(|a, b| score(a).total_cmp(&score(b)));
    for patch in missing.into_iter().take(SPAWNS_PER_TICK) {
        let center = Vec2::new((patch.0 as f32 + 0.5) * PATCH, (patch.1 as f32 + 0.5) * PATCH);
        let entity = patch_mesh(patch).map(|mesh| {
            commands
                .spawn((
                    GrassPatch { center },
                    Mesh3d(meshes.add(mesh)),
                    MeshMaterial3d(leaf.0.clone()),
                    NotShadowCaster,
                ))
                .id()
        });
        live.insert(patch, entity);
    }
}

/// Hides shadowless 16 m grass patches sitting well behind the camera (zero pop-in, zero
/// despawn/respawn thrash, and tree shadows stay completely intact).
fn cull_behind_camera(
    camera: Single<&GlobalTransform, With<PlayerCamera>>,
    mut patches: Query<(&GrassPatch, &mut Visibility)>,
) {
    let eye = camera.translation();
    let ahead = camera.forward().as_vec3();
    let ahead_xz = Vec2::new(ahead.x, ahead.z).normalize_or_zero();
    let eye_xz = Vec2::new(eye.x, eye.z);
    for (patch, mut vis) in &mut patches {
        let to = patch.center - eye_xz;
        let dist = to.length();
        // Keep nearby patches visible so quick downward looks or flicks never pop.
        let behind = dist > 14.0 && (to / dist).dot(ahead_xz) < -0.25;
        vis.set_if_neq(if behind {
            Visibility::Hidden
        } else {
            Visibility::Inherited
        });
    }
}
