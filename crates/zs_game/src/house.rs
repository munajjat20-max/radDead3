//! A suburban house in the test room: its model, the walls you collide with, and the room inside.
//!
//! The model is the map's `R2_A_10x5_shed` (10 by 5 m, a doorway in one long wall), at its real size.
//! The doorway faces north, toward where you start.

use std::f32::consts::PI;

use bevy::prelude::*;
use zs_core::{Aabb, Arena, Obstacle, Vec2 as Flat};

use crate::shared::Interiors;

/// Where the middle of the house is on the floor, x and z.
const CENTRE: (f32, f32) = (9.0, 15.5);
/// Wall height in metres.
const WALL_HEIGHT: f32 = 2.5;
/// The house floor sits this far above the room floor, so the two never flicker against each other.
const LIFT: f32 = 0.02;
const MODEL: &str = "models/props/house_r2.glb";

/// A box given in the house's own frame (x, z). The house is turned half a circle, so its doorway
/// faces north: a house-frame point (x, z) is at (centre - x, centre - z) in the room.
fn world_box(x0: f32, x1: f32, z0: f32, z1: f32) -> Aabb {
    Aabb::from_corners(
        Flat::new(CENTRE.0 - x0, CENTRE.1 - z0),
        Flat::new(CENTRE.0 - x1, CENTRE.1 - z1),
    )
}

/// The four outer walls, the south one with a 1 m doorway at x -4.25 to -3.25.
fn walls() -> [Aabb; 5] {
    [
        world_box(-5.15, 5.15, -2.65, -2.35),
        world_box(-5.15, -4.25, 2.35, 2.65),
        world_box(-3.25, 5.15, 2.35, 2.65),
        world_box(-5.15, -4.85, -2.65, 2.65),
        world_box(4.85, 5.15, -2.65, 2.65),
    ]
}

/// The model's floor is 10 cm thick on top of its base, which stands `LIFT` above the room.
const FLOOR_TOP: f32 = LIFT + 0.1;

/// The test room with the house's walls and floor added. The floor is a low box, stepped onto
/// at the doorway, so feet stand on the boards and not 12 cm under them.
pub fn arena_with_house() -> Arena {
    let base = Arena::test_room();
    let floor = Obstacle {
        bounds: world_box(-4.85, 4.85, -2.35, 2.65),
        height: FLOOR_TOP,
    };
    let obstacles = base
        .obstacles()
        .iter()
        .copied()
        .chain(walls().map(|bounds| Obstacle { bounds, height: WALL_HEIGHT }))
        .chain(std::iter::once(floor))
        .collect();
    Arena::new(base.half_extent(), obstacles)
}

/// The floor inside the walls: shots fired here sound like a room.
pub fn interiors() -> Interiors {
    Interiors(vec![world_box(-4.85, 4.85, -2.35, 2.35)])
}

/// Whether a box is one of the house's walls. The model draws those, so the grey boxes are skipped.
pub fn is_wall(bounds: &Aabb) -> bool {
    let outer = world_box(-5.2, 5.2, -2.7, 2.7);
    bounds.min.x >= outer.min.x
        && bounds.max.x <= outer.max.x
        && bounds.min.y >= outer.min.y
        && bounds.max.y <= outer.max.y
}

pub struct HousePlugin;

impl Plugin for HousePlugin {
    fn build(&self, app: &mut App) {
        // The test house stands in the test room only; the island has its own.
        if !crate::map::is_on() {
            app.add_systems(Startup, spawn_house);
        }
    }
}

fn spawn_house(mut commands: Commands, assets: Res<AssetServer>) {
    commands.spawn((
        SceneRoot(assets.load(GltfAssetLabel::Scene(0).from_asset(MODEL))),
        Transform::from_xyz(CENTRE.0, LIFT, CENTRE.1).with_rotation(Quat::from_rotation_y(PI)),
    ));
}
