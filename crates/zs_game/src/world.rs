//! Builds the grey test room from the arena data.

use bevy::prelude::*;
use bevy::render::view::RenderLayers;

use crate::player::SHADOW_ONLY_LAYER;
use crate::shared::ArenaRes;

/// Metres between the floor grid lines. The grid is there so movement is easy to judge.
const GRID_SPACING: f32 = 5.0;

fn flat(color: Color) -> StandardMaterial {
    StandardMaterial {
        base_color: color,
        perceptual_roughness: 1.0,
        ..default()
    }
}

/// Spawns the floor, grid lines, walls, cover and lights.
pub fn setup_world(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    arena: Res<ArenaRes>,
) {
    if crate::map::is_on() {
        // The island is drawn by `terrain.rs`: no grey floor, grid or boxes.
        spawn_lights(&mut commands);
        return;
    }
    let half = arena.0.half_extent();
    let side = half * 2.0;

    commands.spawn((
        Mesh3d(meshes.add(Plane3d::default().mesh().size(side, side))),
        MeshMaterial3d(materials.add(flat(Color::srgb(0.16, 0.17, 0.18)))),
    ));

    let line_material = materials.add(flat(Color::srgb(0.28, 0.30, 0.32)));
    let line_along_z = meshes.add(Cuboid::new(0.06, 0.02, side));
    let line_along_x = meshes.add(Cuboid::new(side, 0.02, 0.06));
    let line_count = (side / GRID_SPACING) as usize;
    for index in 0..=line_count {
        let offset = -half + index as f32 * GRID_SPACING;
        commands.spawn((
            Mesh3d(line_along_z.clone()),
            MeshMaterial3d(line_material.clone()),
            Transform::from_xyz(offset, 0.01, 0.0),
        ));
        commands.spawn((
            Mesh3d(line_along_x.clone()),
            MeshMaterial3d(line_material.clone()),
            Transform::from_xyz(0.0, 0.01, offset),
        ));
    }

    let wall_material = materials.add(flat(Color::srgb(0.36, 0.37, 0.40)));
    let cover_material = materials.add(flat(Color::srgb(0.32, 0.25, 0.18)));
    for obstacle in arena.0.obstacles() {
        // The house model draws its own walls.
        if crate::house::is_wall(&obstacle.bounds) {
            continue;
        }
        let size = obstacle.bounds.size();
        let centre = obstacle.bounds.center();
        let material = if obstacle.blocks_sight() {
            wall_material.clone()
        } else {
            cover_material.clone()
        };
        commands.spawn((
            Mesh3d(meshes.add(Cuboid::new(size.x, obstacle.height, size.y))),
            MeshMaterial3d(material),
            Transform::from_xyz(centre.x, obstacle.height / 2.0, centre.y),
        ));
    }

    spawn_lights(&mut commands);
}

fn spawn_lights(commands: &mut Commands) {
    commands.spawn((
        DirectionalLight {
            illuminance: 2500.0,
            shadows_enabled: true,
            ..default()
        },
        Transform::from_xyz(8.0, 20.0, 6.0).looking_at(Vec3::ZERO, Vec3::Y),
        // The sun also sees the soldier's head and neck, which only shadows draw, so the
        // player's shadow has a head while the camera inside it never sees one.
        RenderLayers::from_layers(&[0, SHADOW_ONLY_LAYER]),
    ));
    commands.insert_resource(AmbientLight {
        color: Color::srgb(0.70, 0.75, 0.90),
        brightness: 180.0,
        ..default()
    });
}
