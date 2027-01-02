//! Tactical special-zombie silhouette readability cues.
//!
//! Adds subtle emissive diegetic threat cues (eyes, bile jaw, visor sheen) on upright special
//! zombies and hides them automatically when the zombie falls or dies so nothing ever floats.
//! Ground blood splatters and pools are handled cleanly by `blood.rs` (floor-snapped).

use bevy::pbr::NotShadowCaster;
use bevy::prelude::*;
use zs_core::Archetype;

use crate::zombies::{ZombieBrain, ZombieVariant};

#[derive(Component)]
struct ThreatCueAttached;

#[derive(Component)]
struct ThreatCueNode;

#[derive(Resource)]
struct GoreAssets {
    eye_mesh: Handle<Mesh>,
    visor_mesh: Handle<Mesh>,
    cue_crimson: Handle<StandardMaterial>,
    cue_cyan: Handle<StandardMaterial>,
    cue_bile: Handle<StandardMaterial>,
    cue_amber: Handle<StandardMaterial>,
    cue_pale: Handle<StandardMaterial>,
    cue_riot: Handle<StandardMaterial>,
    cue_iron: Handle<StandardMaterial>,
    cue_ember: Handle<StandardMaterial>,
    cue_maw: Handle<StandardMaterial>,
}

pub struct GoreFxPlugin;

impl Plugin for GoreFxPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, setup_gore_assets).add_systems(
            Update,
            (attach_threat_cues, sync_threat_cue_visibility).run_if(crate::settings::playing),
        );
    }
}

fn emissive_mat(
    materials: &mut Assets<StandardMaterial>,
    base: Color,
    glow: LinearRgba,
) -> Handle<StandardMaterial> {
    materials.add(StandardMaterial {
        base_color: base,
        emissive: glow,
        unlit: true,
        ..default()
    })
}

fn setup_gore_assets(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let cue_crimson = emissive_mat(&mut materials, Color::srgb(1.0, 0.12, 0.08), LinearRgba::rgb(6.5, 0.4, 0.2));
    let cue_cyan = emissive_mat(&mut materials, Color::srgb(0.55, 0.92, 1.0), LinearRgba::rgb(1.6, 3.8, 4.5));
    let cue_bile = emissive_mat(&mut materials, Color::srgb(0.45, 1.0, 0.20), LinearRgba::rgb(1.4, 5.2, 0.5));
    let cue_amber = emissive_mat(&mut materials, Color::srgb(1.0, 0.72, 0.14), LinearRgba::rgb(3.2, 2.0, 0.2));
    let cue_pale = emissive_mat(&mut materials, Color::srgb(0.95, 0.96, 1.0), LinearRgba::rgb(3.6, 3.8, 4.2));
    let cue_riot = emissive_mat(&mut materials, Color::srgb(0.28, 0.46, 0.72), LinearRgba::rgb(0.6, 1.2, 2.2));
    let cue_iron = emissive_mat(&mut materials, Color::srgb(0.82, 0.86, 0.92), LinearRgba::rgb(1.8, 2.0, 2.3));
    let cue_ember = emissive_mat(&mut materials, Color::srgb(1.0, 0.34, 0.06), LinearRgba::rgb(6.0, 1.3, 0.15));
    let cue_maw = emissive_mat(&mut materials, Color::srgb(1.0, 0.42, 0.48), LinearRgba::rgb(4.6, 0.9, 1.2));
    commands.insert_resource(GoreAssets {
        eye_mesh: meshes.add(Sphere::new(0.014).mesh().ico(1).unwrap()),
        visor_mesh: meshes.add(Cuboid::new(0.14, 0.045, 0.035)),
        cue_crimson,
        cue_cyan,
        cue_bile,
        cue_amber,
        cue_pale,
        cue_riot,
        cue_iron,
        cue_ember,
        cue_maw,
    });
}

fn attach_threat_cues(
    mut commands: Commands,
    assets: Res<GoreAssets>,
    zombies: Query<(Entity, &ZombieVariant), Without<ThreatCueAttached>>,
) {
    for (entity, variant) in &zombies {
        commands.entity(entity).insert(ThreatCueAttached);
        let s = variant.0.scale;
        match variant.0.archetype {
            Archetype::Berserker => {
                commands.entity(entity).with_children(|p| {
                    for x in [-0.036, 0.036] {
                        p.spawn((
                            ThreatCueNode,
                            Mesh3d(assets.eye_mesh.clone()),
                            MeshMaterial3d(assets.cue_crimson.clone()),
                            Transform::from_xyz(x * s, 1.66 * s, -0.105 * s),
                            NotShadowCaster,
                        ));
                    }
                });
            }
            Archetype::Stalker => {
                commands.entity(entity).with_children(|p| {
                    for x in [-0.032, 0.032] {
                        p.spawn((
                            ThreatCueNode,
                            Mesh3d(assets.eye_mesh.clone()),
                            MeshMaterial3d(assets.cue_cyan.clone()),
                            Transform::from_xyz(x * s, 1.56 * s, -0.10 * s),
                            NotShadowCaster,
                        ));
                    }
                });
            }
            Archetype::Spitter => {
                commands.entity(entity).with_children(|p| {
                    p.spawn((
                        ThreatCueNode,
                        Mesh3d(assets.eye_mesh.clone()),
                        MeshMaterial3d(assets.cue_bile.clone()),
                        Transform::from_xyz(0.0, 1.58 * s, -0.115 * s).with_scale(Vec3::splat(2.1)),
                        NotShadowCaster,
                    ));
                });
            }
            Archetype::Bloater => {
                commands.entity(entity).with_children(|p| {
                    p.spawn((
                        ThreatCueNode,
                        Mesh3d(assets.eye_mesh.clone()),
                        MeshMaterial3d(assets.cue_bile.clone()),
                        Transform::from_xyz(0.0, 1.18 * s, -0.22 * s).with_scale(Vec3::splat(3.4)),
                        NotShadowCaster,
                    ));
                });
            }
            Archetype::Screamer => {
                commands.entity(entity).with_children(|p| {
                    for x in [-0.032, 0.032] {
                        p.spawn((
                            ThreatCueNode,
                            Mesh3d(assets.eye_mesh.clone()),
                            MeshMaterial3d(assets.cue_pale.clone()),
                            Transform::from_xyz(x * s, 1.62 * s, -0.10 * s),
                            NotShadowCaster,
                        ));
                    }
                });
            }
            Archetype::Hazmat => {
                commands.entity(entity).with_children(|p| {
                    p.spawn((
                        ThreatCueNode,
                        Mesh3d(assets.visor_mesh.clone()),
                        MeshMaterial3d(assets.cue_amber.clone()),
                        Transform::from_xyz(0.0, 1.65 * s, -0.105 * s),
                        NotShadowCaster,
                    ));
                });
            }
            Archetype::Riot => {
                commands.entity(entity).with_children(|p| {
                    p.spawn((
                        ThreatCueNode,
                        Mesh3d(assets.visor_mesh.clone()),
                        MeshMaterial3d(assets.cue_riot.clone()),
                        Transform::from_xyz(0.0, 1.66 * s, -0.11 * s),
                        NotShadowCaster,
                    ));
                });
            }
            Archetype::Spider => {
                commands.entity(entity).with_children(|p| {
                    for (x, y, z, scale) in [
                        (-0.046, 0.48, -0.66, 0.78),
                        (0.046, 0.48, -0.66, 0.78),
                        (-0.020, 0.495, -0.68, 0.62),
                        (0.020, 0.495, -0.68, 0.62),
                    ] {
                        p.spawn((
                            ThreatCueNode,
                            Mesh3d(assets.eye_mesh.clone()),
                            MeshMaterial3d(assets.cue_crimson.clone()),
                            Transform::from_xyz(x * s, y * s, z * s).with_scale(Vec3::splat(scale)),
                            NotShadowCaster,
                        ));
                    }
                });
            }
            Archetype::Knuckle => {
                commands.entity(entity).with_children(|p| {
                    for x in [-0.036, 0.036] {
                        p.spawn((
                            ThreatCueNode,
                            Mesh3d(assets.eye_mesh.clone()),
                            MeshMaterial3d(assets.cue_crimson.clone()),
                            Transform::from_xyz(x * s, 0.78 * s, -0.62 * s),
                            NotShadowCaster,
                        ));
                    }
                });
            }
            Archetype::Leaper => {
                commands.entity(entity).with_children(|p| {
                    for x in [-0.034, 0.034] {
                        p.spawn((
                            ThreatCueNode,
                            Mesh3d(assets.eye_mesh.clone()),
                            MeshMaterial3d(assets.cue_amber.clone()),
                            Transform::from_xyz(x * s, 1.58 * s, -0.10 * s),
                            NotShadowCaster,
                        ));
                    }
                });
            }
            Archetype::Juggernaut => {
                commands.entity(entity).with_children(|p| {
                    p.spawn((
                        ThreatCueNode,
                        Mesh3d(assets.visor_mesh.clone()),
                        MeshMaterial3d(assets.cue_iron.clone()),
                        Transform::from_xyz(0.0, 1.74 * s, -0.125 * s),
                        NotShadowCaster,
                    ));
                });
            }
            Archetype::Cinder => {
                commands.entity(entity).with_children(|p| {
                    p.spawn((
                        ThreatCueNode,
                        Mesh3d(assets.eye_mesh.clone()),
                        MeshMaterial3d(assets.cue_ember.clone()),
                        Transform::from_xyz(0.0, 1.28 * s, -0.145 * s).with_scale(Vec3::splat(2.6)),
                        NotShadowCaster,
                    ));
                    p.spawn((
                        ThreatCueNode,
                        Mesh3d(assets.eye_mesh.clone()),
                        MeshMaterial3d(assets.cue_ember.clone()),
                        Transform::from_xyz(0.0, 1.58 * s, -0.11 * s).with_scale(Vec3::splat(1.6)),
                        NotShadowCaster,
                    ));
                });
            }
            Archetype::Maw => {
                commands.entity(entity).with_children(|p| {
                    for x in [-0.022, 0.022] {
                        p.spawn((
                            ThreatCueNode,
                            Mesh3d(assets.eye_mesh.clone()),
                            MeshMaterial3d(assets.cue_maw.clone()),
                            Transform::from_xyz(x * s, 1.60 * s, -0.115 * s).with_scale(Vec3::splat(1.55)),
                            NotShadowCaster,
                        ));
                    }
                });
            }
            _ => {}
        }
    }
}

/// Hides emissive threat cues whenever a zombie is knocked down or dead so nothing floats in air.
fn sync_threat_cue_visibility(
    zombies: Query<(&ZombieBrain, &Children), With<ThreatCueAttached>>,
    mut cues: Query<&mut Visibility, With<ThreatCueNode>>,
) {
    for (brain, children) in &zombies {
        let vis = if brain.0.is_dead() || brain.0.is_down() {
            Visibility::Hidden
        } else {
            Visibility::Inherited
        };
        for child in children.iter() {
            if let Ok(mut v) = cues.get_mut(child) {
                v.set_if_neq(vis);
            }
        }
    }
}
