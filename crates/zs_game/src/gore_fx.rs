//! Visual gore, modular dismemberment stumps, procedural wound decals, and tactical special
//! zombie silhouette readability cues.
//!
//! 1. Modular Dismemberment: detects newly lost limbs (`Limbs`), attaches bloody bone-stump caps
//!    to the zombie, and spawns tumbling detached limb debris.
//! 2. Procedural Gore Decals: projects a 64×64 procedural ragged blood-splatter alpha decal at
//!    every `ZombieShot` impact point (capped for Android fill-rate).
//! 3. Tactical Silhouette Readability: adds subtle emissive diegetic threat cues (eyes, bile jaw,
//!    visor sheen, pustule glow) so dangerous special zombies read instantly in dark interiors.

use bevy::asset::RenderAssetUsages;
use bevy::pbr::{NotShadowCaster, NotShadowReceiver};
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use zs_core::{Archetype, BodyPart, LIMB_PARTS, Limb, Limbs, Rng, Vec2 as Ground};

use crate::player::PlayerCamera;
use crate::shared::{ArenaRes, MAX_STEP_SECONDS, ZombieShot};
use crate::zombies::{ZombieBrain, ZombieVariant};

#[cfg(target_os = "android")]
const MAX_WOUND_DECALS: usize = 48;
#[cfg(not(target_os = "android"))]
const MAX_WOUND_DECALS: usize = 120;

#[cfg(target_os = "android")]
const MAX_DETACHED_LIMBS: usize = 12;
#[cfg(not(target_os = "android"))]
const MAX_DETACHED_LIMBS: usize = 24;

#[derive(Component, Default)]
struct KnownLimbs(Limbs);

#[derive(Component)]
struct DetachedLimb {
    velocity: Vec3,
    spin: Vec3,
    age: f32,
}

#[derive(Component)]
struct WoundDecal {
    age: f32,
    lifetime: f32,
}

#[derive(Component)]
struct ThreatCueAttached;

#[derive(Resource)]
struct GoreAssets {
    stump_flesh_mesh: Handle<Mesh>,
    stump_bone_mesh: Handle<Mesh>,
    detached_mesh: Handle<Mesh>,
    decal_mesh: Handle<Mesh>,
    eye_mesh: Handle<Mesh>,
    visor_mesh: Handle<Mesh>,
    flesh_mat: Handle<StandardMaterial>,
    bone_mat: Handle<StandardMaterial>,
    decal_mat: Handle<StandardMaterial>,
    cue_crimson: Handle<StandardMaterial>,
    cue_cyan: Handle<StandardMaterial>,
    cue_bile: Handle<StandardMaterial>,
    cue_amber: Handle<StandardMaterial>,
    cue_pale: Handle<StandardMaterial>,
    cue_riot: Handle<StandardMaterial>,
}

pub struct GoreFxPlugin;

impl Plugin for GoreFxPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, setup_gore_assets).add_systems(
            Update,
            (
                attach_threat_cues,
                spawn_dismember_stumps,
                step_detached_limbs,
                spawn_wound_decals,
                age_wound_decals,
            )
                .run_if(crate::settings::playing),
        );
    }
}

/// Generates a ragged 64×64 procedural blood-splatter alpha texture (zero external asset bloat).
fn procedural_splatter_texture() -> Image {
    const SIZE: usize = 64;
    let mut rng = Rng::new(0x607E_591A);
    let mut data = Vec::with_capacity(SIZE * SIZE * 4);
    for y in 0..SIZE {
        for x in 0..SIZE {
            let u = (x as f32 / (SIZE - 1) as f32) * 2.0 - 1.0;
            let v = (y as f32 / (SIZE - 1) as f32) * 2.0 - 1.0;
            let angle = v.atan2(u);
            let r = u.hypot(v);
            // Irregular radial lobes + micro droplets.
            let lobe = 0.62
                + 0.18 * (angle * 5.0).sin()
                + 0.12 * (angle * 9.0 + 1.1).cos()
                + 0.08 * rng.signed();
            let core = ((lobe - r) * 6.5).clamp(0.0, 1.0);
            let droplet = if r > 0.62 && r < 0.94 && ((u * 17.0).sin() * (v * 19.0).cos()) > 0.72 {
                0.75
            } else {
                0.0
            };
            let a = core.max(droplet);
            data.extend_from_slice(&[96, 8, 8, (a * 235.0) as u8]);
        }
    }
    Image::new(
        Extent3d {
            width: SIZE as u32,
            height: SIZE as u32,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        data,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::default(),
    )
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
    mut images: ResMut<Assets<Image>>,
) {
    let decal_tex = images.add(procedural_splatter_texture());
    let flesh_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.32, 0.02, 0.02),
        perceptual_roughness: 0.25,
        ..default()
    });
    let bone_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.84, 0.79, 0.68),
        perceptual_roughness: 0.55,
        ..default()
    });
    let decal_mat = materials.add(StandardMaterial {
        base_color: Color::srgba(0.62, 0.04, 0.04, 0.86),
        base_color_texture: Some(decal_tex),
        alpha_mode: AlphaMode::Blend,
        double_sided: true,
        cull_mode: None,
        unlit: true,
        ..default()
    });
    let cue_crimson = emissive_mat(&mut materials, Color::srgb(1.0, 0.12, 0.08), LinearRgba::rgb(6.5, 0.4, 0.2));
    let cue_cyan = emissive_mat(&mut materials, Color::srgb(0.55, 0.92, 1.0), LinearRgba::rgb(1.6, 3.8, 4.5));
    let cue_bile = emissive_mat(&mut materials, Color::srgb(0.45, 1.0, 0.20), LinearRgba::rgb(1.4, 5.2, 0.5));
    let cue_amber = emissive_mat(&mut materials, Color::srgb(1.0, 0.72, 0.14), LinearRgba::rgb(3.2, 2.0, 0.2));
    let cue_pale = emissive_mat(&mut materials, Color::srgb(0.95, 0.96, 1.0), LinearRgba::rgb(3.6, 3.8, 4.2));
    let cue_riot = emissive_mat(&mut materials, Color::srgb(0.28, 0.46, 0.72), LinearRgba::rgb(0.6, 1.2, 2.2));
    commands.insert_resource(GoreAssets {
        stump_flesh_mesh: meshes.add(Cylinder::new(0.058, 0.045)),
        stump_bone_mesh: meshes.add(Cylinder::new(0.018, 0.075)),
        detached_mesh: meshes.add(Capsule3d::new(0.052, 0.30)),
        decal_mesh: meshes.add(Rectangle::new(0.24, 0.24)),
        eye_mesh: meshes.add(Sphere::new(0.014).mesh().ico(1).unwrap()),
        visor_mesh: meshes.add(Cuboid::new(0.14, 0.045, 0.035)),
        flesh_mat,
        bone_mat,
        decal_mat,
        cue_crimson,
        cue_cyan,
        cue_bile,
        cue_amber,
        cue_pale,
        cue_riot,
    });
}

/// Attaches subtle diegetic emissive threat cues to dangerous special zombies so silhouettes
/// read immediately in dark bodycam rooms.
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
                        Mesh3d(assets.visor_mesh.clone()),
                        MeshMaterial3d(assets.cue_riot.clone()),
                        Transform::from_xyz(0.0, 1.66 * s, -0.11 * s),
                        NotShadowCaster,
                    ));
                });
            }
            _ => {}
        }
    }
}

fn part_offset(part: BodyPart, scale: f32) -> Vec3 {
    let sx = |side: Limb| if side == Limb::Left { -1.0 } else { 1.0 };
    match part {
        BodyPart::Hand(s) => Vec3::new(sx(s) * 0.34, 0.92, 0.0) * scale,
        BodyPart::Forearm(s) => Vec3::new(sx(s) * 0.28, 1.16, 0.0) * scale,
        BodyPart::UpperArm(s) => Vec3::new(sx(s) * 0.20, 1.40, 0.0) * scale,
        BodyPart::Foot(s) => Vec3::new(sx(s) * 0.11, 0.12, 0.0) * scale,
        BodyPart::Shin(s) => Vec3::new(sx(s) * 0.11, 0.50, 0.0) * scale,
        BodyPart::Thigh(s) => Vec3::new(sx(s) * 0.10, 0.88, 0.0) * scale,
        _ => Vec3::new(0.0, 1.48, 0.0) * scale,
    }
}

/// Detects newly dismembered limbs, caps the socket with a bloody bone stump, and launches a
/// detached tumbling limb prop.
fn spawn_dismember_stumps(
    mut commands: Commands,
    assets: Res<GoreAssets>,
    mut zombies: Query<(Entity, &ZombieBrain, &ZombieVariant, &GlobalTransform, Option<&mut KnownLimbs>)>,
    detached: Query<(), With<DetachedLimb>>,
    mut rng: Local<Option<Rng>>,
) {
    let rng = rng.get_or_insert_with(|| Rng::new(0xD151_B347));
    let mut room = MAX_DETACHED_LIMBS.saturating_sub(detached.iter().count());

    for (entity, brain, variant, gt, known) in &mut zombies {
        let now = *brain.0.limbs();
        let Some(mut prev) = known else {
            commands.entity(entity).insert(KnownLimbs(now));
            continue;
        };
        if prev.0 == now {
            continue;
        }
        for part in LIMB_PARTS {
            if now.is_lost(part) && !prev.0.is_lost(part) {
                let local = part_offset(part, variant.0.scale);
                // Attach bloody tissue cap + protruding bone shaft to the zombie root.
                commands.entity(entity).with_children(|p| {
                    p.spawn((
                        Mesh3d(assets.stump_flesh_mesh.clone()),
                        MeshMaterial3d(assets.flesh_mat.clone()),
                        Transform::from_translation(local),
                        NotShadowCaster,
                    ));
                    p.spawn((
                        Mesh3d(assets.stump_bone_mesh.clone()),
                        MeshMaterial3d(assets.bone_mat.clone()),
                        Transform::from_translation(local + Vec3::Y * 0.025),
                        NotShadowCaster,
                    ));
                });
                // Launch tumbling detached limb debris.
                if room > 0 {
                    room -= 1;
                    let world = gt.transform_point(local);
                    let vel = Vec3::new(
                        rng.signed() * 2.4,
                        1.8 + (rng.signed() + 1.0) * 1.1,
                        rng.signed() * 2.4,
                    );
                    commands.spawn((
                        DetachedLimb {
                            velocity: vel,
                            spin: Vec3::new(rng.signed() * 8.0, rng.signed() * 8.0, rng.signed() * 8.0),
                            age: 0.0,
                        },
                        Mesh3d(assets.detached_mesh.clone()),
                        MeshMaterial3d(assets.flesh_mat.clone()),
                        Transform::from_translation(world),
                        NotShadowCaster,
                    ));
                }
            }
        }
        prev.0 = now;
    }
}

fn step_detached_limbs(
    mut commands: Commands,
    time: Res<Time>,
    arena: Res<ArenaRes>,
    mut limbs: Query<(Entity, &mut DetachedLimb, &mut Transform)>,
) {
    let dt = time.delta_secs().min(MAX_STEP_SECONDS);
    for (entity, mut limb, mut tf) in &mut limbs {
        limb.age += dt;
        if limb.age > 8.0 {
            commands.entity(entity).despawn();
            continue;
        }
        limb.velocity.y -= 9.8 * dt;
        tf.translation += limb.velocity * dt;
        let floor = arena
            .0
            .surface_below(Ground::new(tf.translation.x, tf.translation.z), tf.translation.y + 0.2)
            + 0.05;
        if tf.translation.y <= floor {
            tf.translation.y = floor;
            limb.velocity.y = (-limb.velocity.y * 0.25).max(0.0);
            limb.velocity.x *= 0.65;
            limb.velocity.z *= 0.65;
            limb.spin *= 0.5;
        }
        tf.rotate_x(limb.spin.x * dt);
        tf.rotate_y(limb.spin.y * dt);
        tf.rotate_z(limb.spin.z * dt);
    }
}

/// Projects a procedural ragged gore decal at the exact `ZombieShot` impact point.
fn spawn_wound_decals(
    mut commands: Commands,
    mut shots: EventReader<ZombieShot>,
    assets: Res<GoreAssets>,
    cam: Single<&GlobalTransform, With<PlayerCamera>>,
    existing: Query<(), With<WoundDecal>>,
    mut rng: Local<Option<Rng>>,
) {
    let rng = rng.get_or_insert_with(|| Rng::new(0xB100_D3CA));
    let mut room = MAX_WOUND_DECALS.saturating_sub(existing.iter().count());
    let eye = cam.translation();
    for shot in shots.read() {
        if room == 0 {
            break;
        }
        room -= 1;
        let scale = if shot.killed { 1.35 } else { 0.85 } * (0.85 + (rng.signed() + 1.0) * 0.2);
        let mut tf = Transform::from_translation(shot.at).looking_at(eye, Vec3::Y);
        tf.rotate_local_z(rng.signed() * std::f32::consts::PI);
        tf.scale = Vec3::splat(scale);
        commands.spawn((
            WoundDecal {
                age: 0.0,
                lifetime: 1.8,
            },
            Mesh3d(assets.decal_mesh.clone()),
            MeshMaterial3d(assets.decal_mat.clone()),
            tf,
            NotShadowCaster,
            NotShadowReceiver,
        ));
    }
}

fn age_wound_decals(
    mut commands: Commands,
    time: Res<Time>,
    mut decals: Query<(Entity, &mut WoundDecal, &mut Transform)>,
) {
    let dt = time.delta_secs().min(MAX_STEP_SECONDS);
    for (entity, mut decal, mut tf) in &mut decals {
        decal.age += dt;
        if decal.age >= decal.lifetime {
            commands.entity(entity).despawn();
            continue;
        }
        if decal.age > decal.lifetime * 0.65 {
            let t = (decal.age - decal.lifetime * 0.65) / (decal.lifetime * 0.35);
            tf.scale *= (1.0 - t * 0.06).max(0.01);
        }
    }
}
