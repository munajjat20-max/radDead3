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

/// Real SpotLight mounted directly on the front bezel of the gun's flashlight attachment.
#[derive(Component)]
pub(crate) struct GunFlashlightBeam;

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
                    no_shadow_on_attachment_meshes,
                    toggle_laser,
                    sync_lens_and_mounts,
                    update_laser_beam,
                ),
            );
    }
}

/// Ensures the flashlight GLB's own child meshes never cast a shadow onto its own SpotLight.
fn no_shadow_on_attachment_meshes(
    mut commands: Commands,
    mounts: Query<(), With<AttachmentMount>>,
    parents: Query<&ChildOf>,
    added: Query<Entity, Added<Mesh3d>>,
) {
    for entity in &added {
        if parents.iter_ancestors(entity).any(|a| mounts.contains(a)) {
            commands.entity(entity).try_insert(NotShadowCaster);
        }
    }
}

/// Real-world researched rail offset (in gun-local metres) for the compact 65.5 mm light/laser.
pub fn rail_mount_offset(kind: WeaponKind) -> Vec3 {
    let m = muzzle_point(kind);
    match kind {
        // 6 o'clock under-barrel dust-cover / Picatinny rail, tucked back from the muzzle.
        WeaponKind::M1911 => m + Vec3::new(0.0, -0.028, 0.055),
        WeaponKind::Glock19 => m + Vec3::new(0.0, -0.026, 0.045),
        // 11 o'clock forward handguard offset: mounted on the front handguard behind the sight post.
        WeaponKind::Ak47 => m + Vec3::new(-0.028, 0.004, 0.220),
        WeaponKind::M4 => m + Vec3::new(-0.028, 0.004, 0.255),
        // 9 o'clock side clamp / rail for shotgun forend & sniper chassis.
        WeaponKind::Shotgun => m + Vec3::new(-0.030, -0.010, 0.280),
        WeaponKind::Awm => m + Vec3::new(-0.030, 0.002, 0.380),
        // Compact SMG side rails.
        WeaponKind::Marten => m + Vec3::new(0.024, -0.006, 0.140),
        WeaponKind::Ump9 => m + Vec3::new(-0.028, -0.006, 0.145),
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

/// Attaches the Blender-modeled compact 65.5 × 29.9 × 38.1 mm anodized light/laser GLB
/// (`models/att_flashlight_laser.glb`) plus real front-bezel SpotLight to every spawned gun.
fn mount_on_guns(
    mut commands: Commands,
    assets: Res<AssetServer>,
    mut meshes: ResMut<Assets<Mesh>>,
    mats: Res<AttachmentMats>,
    guns: Query<(Entity, &GunModel), Added<GunModel>>,
) {
    if guns.is_empty() {
        return;
    }
    let scene: Handle<Scene> =
        assets.load(GltfAssetLabel::Scene(0).from_asset("models/att_flashlight_laser.glb"));
    let lens_mesh = meshes.add(
        Cylinder::new(0.0112, 0.002)
            .mesh()
            .build()
            .rotated_by(Quat::from_rotation_x(std::f32::consts::FRAC_PI_2)),
    );

    for (entity, gun) in &guns {
        let offset = rail_mount_offset(gun.0);
        let muzzle = muzzle_point(gun.0);
        commands.entity(entity).with_children(|parent| {
            parent
                .spawn((
                    AttachmentMount,
                    SceneRoot(scene.clone()),
                    Transform::from_translation(offset),
                    Visibility::default(),
                ))
                .with_children(|unit| {
                    // Emissive LED overlay disc at the front bezel (-Z) when gun light is ON.
                    unit.spawn((
                        AttachmentLens,
                        Mesh3d(lens_mesh.clone()),
                        MeshMaterial3d(mats.lens_off.clone()),
                        Transform::from_xyz(0.0, 0.001, -0.0405),
                        NotShadowCaster,
                    ));
                });
            // Actual SpotLight beam aligned to the flashlight rail axis (offset.x, offset.y)
            // and placed just ahead of the muzzle (-Z) so the gun's own barrel is never blown out
            // white or casting a partial tip shadow blob onto the wall ahead.
            parent.spawn((
                GunFlashlightBeam,
                SpotLight {
                    intensity: 4_400_000.0,
                    range: 52.0,
                    color: Color::srgb(1.0, 0.95, 0.84),
                    shadows_enabled: true,
                    shadow_depth_bias: 0.06,
                    inner_angle: 0.18,
                    outer_angle: 0.44,
                    ..default()
                },
                Transform::from_xyz(offset.x, offset.y, muzzle.z - 0.04),
                Visibility::Hidden,
            ));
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
    mut mounts: Query<&mut Visibility, (With<AttachmentMount>, Without<GunFlashlightBeam>)>,
    mut beams: Query<&mut Visibility, (With<GunFlashlightBeam>, Without<AttachmentMount>)>,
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
    let gun_lit = light_on.on
        && light_on.source == crate::flashlight::LightSource::Gun
        && config.flashlight_attached;
    let beam_vis = if gun_lit {
        Visibility::Inherited
    } else {
        Visibility::Hidden
    };
    for mut b in &mut beams {
        b.set_if_neq(beam_vis);
    }
    let want_mat = if gun_lit {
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
