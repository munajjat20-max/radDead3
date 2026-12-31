//! Compact universal weapon-mounted flashlight + laser combo attachment.
//!
//! Sized after the real Streamlight TLR-8 X (65.5 mm × 29.9 mm × 38.1 mm) so one tiny modular
//! unit fits every firearm in RadDead without clipping or blocking iron sights.
//!
//! Real-world researched rail positions (gun-local frame: `-Z` forward, `+Y` up, `+X` right):
//! - M1911 / Glock 19: 6 o'clock under-barrel dust-cover / Picatinny rail
//! - AK-47 / M4: 11 o'clock forward handguard offset (eliminates barrel/front-sight shadow)
//! - Shotgun: 9 o'clock side forend / mag-tube clamp
//! - AWM: 9 o'clock forward chassis rail (clears scope optic)
//! - Marten 9: 3 o'clock compact side rail
//! - UMP9: 9 o'clock integrated handguard rail
//!
//! Controls:
//! - `L` toggles the flashlight (handled by `flashlight.rs`; lens glow stays synced here)
//! - `K` toggles the tactical laser sight beam & dot

use bevy::pbr::NotShadowCaster;
use bevy::prelude::*;
use zs_core::WeaponKind;

use crate::bullets::muzzle_point;
use crate::flashlight::FlashlightOn;
use crate::shared::{ArenaRes, SightRay};
use crate::weapons::GunModel;

/// Maximum laser beam reach in metres.
const LASER_MAX_RANGE: f32 = 35.0;
/// Click sound reused when toggling laser.
const CLICK: &str = "audio/player/flashlight_click.ogg";

/// Configuration for optional weapon-mounted light & laser attachments.
#[derive(Resource)]
pub struct WeaponAttachmentConfig {
    pub flashlight_attached: bool,
    pub laser_attached: bool,
    pub laser_on: bool,
}

impl Default for WeaponAttachmentConfig {
    fn default() -> Self {
        Self {
            flashlight_attached: true,
            laser_attached: true,
            laser_on: false,
        }
    }
}

#[derive(Component)]
struct AttachmentMount;

#[derive(Component)]
struct AttachmentLens;

#[derive(Component)]
struct LaserBeam;

#[derive(Component)]
struct LaserDot;

#[derive(Resource)]
struct AttachmentMats {
    lens_on: Handle<StandardMaterial>,
    lens_off: Handle<StandardMaterial>,
}

pub struct WeaponAttachmentsPlugin;

impl Plugin for WeaponAttachmentsPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<WeaponAttachmentConfig>()
            .add_systems(Startup, spawn_laser_fx)
            .add_systems(
                Update,
                (
                    mount_on_guns,
                    toggle_laser,
                    sync_lens_and_mounts,
                    update_laser_beam,
                ),
            );
    }
}

/// Real-world researched rail offset (in gun-local metres) for the compact 65.5 mm light/laser.
pub fn rail_mount_offset(kind: WeaponKind) -> Vec3 {
    let m = muzzle_point(kind);
    match kind {
        // 6 o'clock under-barrel dust-cover / Picatinny rail, tucked back from the muzzle.
        WeaponKind::M1911 => m + Vec3::new(0.0, -0.028, 0.055),
        WeaponKind::Glock19 => m + Vec3::new(0.0, -0.026, 0.045),
        // 11 o'clock forward handguard offset: avoids front-sight & barrel shadow.
        WeaponKind::Ak47 => m + Vec3::new(-0.028, 0.008, 0.165),
        WeaponKind::M4 => m + Vec3::new(-0.030, 0.012, 0.165),
        // 9 o'clock side clamp / rail for shotgun forend & sniper chassis.
        WeaponKind::Shotgun => m + Vec3::new(-0.032, -0.012, 0.260),
        WeaponKind::Awm => m + Vec3::new(-0.034, 0.004, 0.340),
        // Compact SMG side rails.
        WeaponKind::Marten => m + Vec3::new(0.026, -0.006, 0.120),
        WeaponKind::Ump9 => m + Vec3::new(-0.030, -0.006, 0.125),
    }
}

fn spawn_laser_fx(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let lens_on = materials.add(StandardMaterial {
        base_color: Color::srgb(1.0, 0.96, 0.84),
        emissive: LinearRgba::rgb(6.0, 5.2, 3.8),
        unlit: true,
        ..default()
    });
    let lens_off = materials.add(StandardMaterial {
        base_color: Color::srgb(0.28, 0.30, 0.32),
        metallic: 0.4,
        perceptual_roughness: 0.15,
        ..default()
    });
    commands.insert_resource(AttachmentMats { lens_on, lens_off });

    // Thin additive red tactical laser beam & impact dot.
    commands.spawn((
        LaserBeam,
        Mesh3d(meshes.add(Cuboid::new(0.0022, 0.0022, 1.0))),
        MeshMaterial3d(materials.add(StandardMaterial {
            base_color: Color::srgba(1.0, 0.12, 0.10, 0.55),
            emissive: LinearRgba::rgb(8.0, 0.4, 0.3),
            unlit: true,
            alpha_mode: AlphaMode::Add,
            ..default()
        })),
        Transform::default(),
        Visibility::Hidden,
        NotShadowCaster,
    ));
    commands.spawn((
        LaserDot,
        Mesh3d(meshes.add(Sphere::new(0.011).mesh().ico(1).unwrap())),
        MeshMaterial3d(materials.add(StandardMaterial {
            base_color: Color::srgb(1.0, 0.15, 0.12),
            emissive: LinearRgba::rgb(14.0, 0.8, 0.5),
            unlit: true,
            ..default()
        })),
        Transform::default(),
        Visibility::Hidden,
        NotShadowCaster,
    ));
}

/// Attaches the compact 65.5 × 29.9 × 38.1 mm anodized light/laser module to every spawned gun.
fn mount_on_guns(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mats: Res<AttachmentMats>,
    guns: Query<(Entity, &GunModel), Added<GunModel>>,
) {
    if guns.is_empty() {
        return;
    }
    let body_mesh = meshes.add(Cuboid::new(0.026, 0.026, 0.056));
    let clamp_mesh = meshes.add(Cuboid::new(0.029, 0.010, 0.036));
    let bezel_mesh = meshes.add(
        Cylinder::new(0.0135, 0.016)
            .mesh()
            .build()
            .rotated_by(Quat::from_rotation_x(std::f32::consts::FRAC_PI_2)),
    );
    let lens_mesh = meshes.add(
        Cylinder::new(0.0115, 0.004)
            .mesh()
            .build()
            .rotated_by(Quat::from_rotation_x(std::f32::consts::FRAC_PI_2)),
    );
    let diode_mesh = meshes.add(
        Cylinder::new(0.0045, 0.018)
            .mesh()
            .build()
            .rotated_by(Quat::from_rotation_x(std::f32::consts::FRAC_PI_2)),
    );

    let body_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.09, 0.095, 0.10),
        metallic: 0.72,
        perceptual_roughness: 0.36,
        ..default()
    });
    let diode_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.35, 0.08, 0.08),
        emissive: LinearRgba::rgb(1.4, 0.1, 0.1),
        metallic: 0.5,
        perceptual_roughness: 0.25,
        ..default()
    });

    for (entity, gun) in &guns {
        let offset = rail_mount_offset(gun.0);
        commands.entity(entity).with_children(|parent| {
            parent
                .spawn((
                    AttachmentMount,
                    Mesh3d(body_mesh.clone()),
                    MeshMaterial3d(body_mat.clone()),
                    Transform::from_translation(offset),
                    NotShadowCaster,
                ))
                .with_children(|unit| {
                    // Picatinny rail clamp on top.
                    unit.spawn((
                        Mesh3d(clamp_mesh.clone()),
                        MeshMaterial3d(body_mat.clone()),
                        Transform::from_xyz(0.0, 0.014, 0.004),
                        NotShadowCaster,
                    ));
                    // Forward light bezel ring.
                    unit.spawn((
                        Mesh3d(bezel_mesh.clone()),
                        MeshMaterial3d(body_mat.clone()),
                        Transform::from_xyz(0.0, -0.002, -0.030),
                        NotShadowCaster,
                    ));
                    // LED lens (glows warm white while flashlight is ON).
                    unit.spawn((
                        AttachmentLens,
                        Mesh3d(lens_mesh.clone()),
                        MeshMaterial3d(mats.lens_off.clone()),
                        Transform::from_xyz(0.0, -0.002, -0.038),
                        NotShadowCaster,
                    ));
                    // Integrated laser emitter pod tucked beneath bezel.
                    unit.spawn((
                        Mesh3d(diode_mesh.clone()),
                        MeshMaterial3d(diode_mat.clone()),
                        Transform::from_xyz(0.007, -0.013, -0.022),
                        NotShadowCaster,
                    ));
                });
        });
    }
}

fn toggle_laser(
    mut commands: Commands,
    assets: Res<AssetServer>,
    keys: Res<ButtonInput<KeyCode>>,
    mut config: ResMut<WeaponAttachmentConfig>,
) {
    if keys.just_pressed(KeyCode::KeyK) && config.laser_attached {
        config.laser_on = !config.laser_on;
        commands.spawn((
            AudioPlayer::new(assets.load(CLICK)),
            PlaybackSettings::DESPAWN,
        ));
    }
}

fn sync_lens_and_mounts(
    config: Res<WeaponAttachmentConfig>,
    light_on: Res<FlashlightOn>,
    mats: Res<AttachmentMats>,
    mut mounts: Query<&mut Visibility, With<AttachmentMount>>,
    mut lenses: Query<&mut MeshMaterial3d<StandardMaterial>, With<AttachmentLens>>,
) {
    let show = config.flashlight_attached || config.laser_attached;
    let vis = if show {
        Visibility::Inherited
    } else {
        Visibility::Hidden
    };
    for mut v in &mut mounts {
        v.set_if_neq(vis);
    }
    let want_mat = if light_on.on
        && light_on.source == crate::flashlight::LightSource::Gun
        && config.flashlight_attached
    {
        &mats.lens_on
    } else {
        &mats.lens_off
    };
    for mut mat in &mut lenses {
        if mat.0 != *want_mat {
            mat.0 = want_mat.clone();
        }
    }
}

fn update_laser_beam(
    config: Res<WeaponAttachmentConfig>,
    sight: Res<SightRay>,
    arena: Res<ArenaRes>,
    mut beam: Single<(&mut Transform, &mut Visibility), (With<LaserBeam>, Without<LaserDot>)>,
    mut dot: Single<(&mut Transform, &mut Visibility), (With<LaserDot>, Without<LaserBeam>)>,
) {
    if !config.laser_attached || !config.laser_on {
        beam.1.set_if_neq(Visibility::Hidden);
        dot.1.set_if_neq(Visibility::Hidden);
        return;
    }
    let Some(ray) = sight.0 else {
        beam.1.set_if_neq(Visibility::Hidden);
        dot.1.set_if_neq(Visibility::Hidden);
        return;
    };
    let dir = *ray.direction;
    let start = ray.origin + dir * 0.35;
    let end_far = ray.origin + dir * LASER_MAX_RANGE;
    let t = arena
        .0
        .first_obstacle(
            zs_core::Vec2::new(start.x, start.z),
            zs_core::Vec2::new(end_far.x, end_far.z),
            start.y,
            end_far.y,
        )
        .map_or(1.0, |(frac, _)| frac);
    let hit = start.lerp(end_far, t);
    let len = start.distance(hit).max(0.05);
    let mid = (start + hit) * 0.5;

    beam.0.translation = mid;
    beam.0.look_to(dir, Vec3::Y);
    beam.0.scale = Vec3::new(1.0, 1.0, len);
    beam.1.set_if_neq(Visibility::Inherited);

    dot.0.translation = hit - dir * 0.02;
    dot.1.set_if_neq(Visibility::Inherited);
}
