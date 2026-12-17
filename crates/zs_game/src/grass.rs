//! Grass tufts round the player, so the open ground is not bare.
//!
//! The island is far too big to store its grass, so each 16 m square near the player gets one
//! mesh of tufts, placed by a hash of the spot (the same spot always grows the same tuft).
//! `tools/make_grass_mask.py` says where grass may grow.

use std::collections::HashMap;

use bevy::{
    pbr::NotShadowCaster,
    prelude::*,
    render::{
        mesh::{Indices, PrimitiveTopology},
        render_asset::RenderAssetUsages,
    },
};

use crate::map;
use crate::player::Player;
use crate::terrain::{HEIGHTFIELD, SPAWN_EAST, SPAWN_SOUTH};

static MASK: &[u8] = include_bytes!("../assets/terrain/grass_mask.bin");
/// The mask's squares: 2 m, 2500 along a side.
const MASK_STEP: f32 = 2.0;
const MASK_SIDE: usize = 2500;
/// The heightfield, as `terrain.rs` draws it.
const GRID: usize = 512;
const CELL: f32 = 5000.0 / 511.0;
const PATCH: f32 = 16.0;
/// Metres between tufts.
const SPACING: f32 = 1.0;
const SPAWNS_PER_TICK: usize = 3;

/// How far from the player grass grows.
fn range() -> f32 {
    if cfg!(target_os = "android") { 30.0 } else { 45.0 }
}

pub struct GrassPlugin;

impl Plugin for GrassPlugin {
    fn build(&self, app: &mut App) {
        if map::is_on() {
            app.add_systems(Update, grow);
        }
    }
}

/// Whether grass may grow at map-frame metres (`east`, `south`).
fn grows(east: f32, south: f32) -> bool {
    let (col, row) = ((east / MASK_STEP) as usize, (south / MASK_STEP) as usize);
    let bit = row * MASK_SIDE + col;
    col < MASK_SIDE && row < MASK_SIDE && MASK.get(bit / 8).is_some_and(|b| b >> (bit % 8) & 1 == 1)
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
            let tall = 0.18 + 0.3 * size * size;
            let shade = 0.8 + 0.4 * u;
            // three blades leaning out from one root
            for k in 0..3 {
                let a = (turn + k as f32 / 3.0) * std::f32::consts::TAU;
                let out = Vec3::new(a.cos(), 0.0, a.sin());
                let across = Vec3::new(-out.z, 0.0, out.x) * 0.045;
                positions.push((base + out * 0.05 - across).to_array());
                positions.push((base + out * 0.05 + across).to_array());
                positions.push((base + out * (0.08 + 0.12 * v) + Vec3::Y * tall).to_array());
                let root = [0.035 * shade, 0.065 * shade, 0.018 * shade, 1.0];
                colours.extend([root, root, [0.1 * shade, 0.16 * shade, 0.04 * shade, 1.0]]);
            }
        }
    }
    if positions.is_empty() {
        return None;
    }
    // Lit like the ground under them, so a blade is never black from behind.
    let normals = vec![[0.0, 1.0, 0.0]; positions.len()];
    let indices = Indices::U32((0..positions.len() as u32).collect());
    Some(
        Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD)
            .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
            .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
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
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut material: Local<Option<Handle<StandardMaterial>>>,
    mut live: Local<HashMap<(i32, i32), Option<Entity>>>,
    player: Single<&Player>,
) {
    let material = material
        .get_or_insert_with(|| {
            materials.add(StandardMaterial {
                perceptual_roughness: 1.0,
                reflectance: 0.1,
                double_sided: true,
                cull_mode: None,
                ..default()
            })
        })
        .clone();
    let at = player.body.position;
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
    missing.sort_by(|a, b| distance(at, *a).total_cmp(&distance(at, *b)));
    for patch in missing.into_iter().take(SPAWNS_PER_TICK) {
        let entity = patch_mesh(patch).map(|mesh| {
            commands
                .spawn((Mesh3d(meshes.add(mesh)), MeshMaterial3d(material.clone()), NotShadowCaster))
                .id()
        });
        live.insert(patch, entity);
    }
}
