//! The gun in the player's hands: models, keys, firing and the bodycam sway.
//!
//! The rules (rounds, reloads, switching) live in `zs_core::Armory` and the
//! springs in `zs_core::Bodycam`. This file loads the models, reads keys and
//! the mouse, and moves the gun pivot.

use bevy::gltf::GltfAssetLabel;
use bevy::prelude::*;
use bevy::render::render_asset::RenderAssetUsages;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat, TextureUsages};
use bevy::window::{CursorGrabMode, PrimaryWindow};
use zs_core::fp_rig::{self, Grip};
use zs_core::gun_action;
use zs_core::math3 as m3;
use zs_core::soldier_data as soldier;
use zs_core::weapon_hold;
use zs_core::{
    BodycamInput, BodycamPose, Held, Noise, ReloadMotion, SightInput, SprintPose, Vec2 as Ground, Viewport, WeaponClass,
    WeaponKind, reload_for,
};

use crate::player::{FIELD_OF_VIEW_DEGREES, PITCH_LIMIT, Player, PlayerCamera, SoldierRig};
use crate::shared::{GunSound, MAX_STEP_SECONDS, NoiseBus, SightRay, SwayConfigRes};

/// How far into the sprint tuck the gun may be and still fire (0 ready, 1 tucked).
const MAX_SPRINT_BLEND_TO_FIRE: f32 = 0.3;

/// How hard a drawn gun dips as it stops at the ready, and how hard it rocks as the sights stop,
/// per unit of weight (see `Bodycam::nudge`).
const DRAW_SETTLE: f32 = 0.14;
const AIM_SETTLE: f32 = 0.07;

/// Where the gun must be: the aim, relative to the camera. [`drive_weapons`] moves it every
/// frame (sights, sway, recoil, sprint carry); the right hand is solved onto it and the guns
/// hang from that hand, so when the hand reaches (it always does, see `zs_core::weapon_hold`)
/// the gun is exactly here and the barrel runs along the aim.
#[derive(Component)]
pub struct WeaponPivot;

/// The socket the guns hang from. It starts under the pivot and moves onto the soldier's right
/// hand bone once the model has loaded (see `player::bind_soldier`).
#[derive(Component)]
pub struct WeaponSocket;

/// Marks the socket once it is on the hand bone.
#[derive(Component)]
pub struct SocketOnHand;

/// One gun model under the socket. All of them are loaded once and only
/// shown or hidden, because respawning models mid-game left empty hands.
#[derive(Component)]
pub struct GunModel(pub WeaponKind);

/// The magazine of one gun, a separate model under the socket. During a reload it moves with
/// the left hand (see [`update_magazines`]).
#[derive(Component)]
pub struct MagazineModel(pub WeaponKind);

/// A spent magazine falling to the ground after a reload.
#[derive(Component)]
pub struct DroppedMagazine {
    velocity: Vec3,
    spin: Vec3,
    resting: bool,
    seconds: f32,
}

/// Seconds a dropped magazine lies on the ground before it is cleared away.
const DROPPED_MAGAZINE_SECONDS: f32 = 20.0;

/// The model files of a gun. Where it sits and where the hands go are in
/// `zs_core::weapon_hold`, next to the skeleton they are tested against.
pub struct GunLook {
    /// Baked model. See `tools/prepare_weapons.py`.
    pub model: &'static str,
    /// Its magazine as its own model, sharing the gun's origin (`tools/prepare_weapons.py
    /// --split`, `tools/split_magazine.py`), or `None` for a gun with no magazine (the shotgun).
    pub magazine: Option<&'static str>,
}

/// Model files for `kind`.
pub fn gun_look(kind: WeaponKind) -> GunLook {
    let (model, magazine) = match kind {
        WeaponKind::M1911 => ("models/wpn_m1911.glb", Some("models/wpn_m1911_mag.glb")),
        WeaponKind::Glock19 => ("models/wpn_g19.glb", Some("models/wpn_g19_mag.glb")),
        WeaponKind::Ak47 => ("models/wpn_ak47.glb", Some("models/wpn_ak47_mag.glb")),
        WeaponKind::M4 => ("models/wpn_m4.glb", Some("models/wpn_m4_mag.glb")),
        WeaponKind::Shotgun => ("models/wpn_shotgun.glb", None),
        WeaponKind::Awm => ("models/wpn_awm.glb", Some("models/wpn_awm_mag.glb")),
        WeaponKind::Marten => ("models/wpn_marten.glb", Some("models/wpn_marten_mag.glb")),
        WeaponKind::Ump9 => ("models/wpn_ump9.glb", Some("models/wpn_ump9_mag.glb")),
    };
    GunLook { model, magazine }
}

/// The grip the shooting hand makes on `kind`.
pub fn right_grip(kind: WeaponKind) -> Grip {
    if kind.class() == WeaponClass::Pistol {
        Grip::Pistol
    } else {
        Grip::Gripping
    }
}

/// Where `kind` sits relative to the right hand bone, in metres (the hand bone's frame scaled
/// back to metres by the socket).
pub fn gun_in_hand(kind: WeaponKind) -> Transform {
    let pose = fp_rig::gun_in_hand(weapon_hold::hold(kind).right_hand.pose(), right_grip(kind));
    Transform {
        translation: Vec3::new(pose.position.x, pose.position.y, pose.position.z),
        rotation: Quat::from_array(pose.rotation.to_array()),
        scale: Vec3::ONE,
    }
}

/// Spawns every gun under one socket. The socket hangs from the aim pivot on the camera until
/// the soldier's right hand is there to hold it. Runs after `spawn_player`.
pub fn spawn_weapons(
    mut commands: Commands,
    assets: Res<AssetServer>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    camera: Single<Entity, With<PlayerCamera>>,
) {
    // The shotgun's "magazine" is one shell, carried from the pouch and pushed into the port.
    let shell = (
        Mesh3d(meshes.add(Cylinder::new(SHELL_RADIUS, SHELL_LENGTH))),
        MeshMaterial3d(materials.add(StandardMaterial {
            base_color: Color::srgb(0.55, 0.06, 0.05),
            perceptual_roughness: 0.6,
            ..default()
        })),
    );
    let start = weapon_hold::hold(WeaponKind::M1911).rest;
    let pivot = commands
        .spawn((
            WeaponPivot,
            Transform::from_xyz(start.x, start.y, start.z),
            Visibility::default(),
        ))
        .id();
    commands.entity(*camera).add_child(pivot);
    let socket = commands
        .spawn((WeaponSocket, Transform::default(), Visibility::default()))
        .with_children(|socket| {
            for kind in WeaponKind::ALL {
                let look = gun_look(kind);
                let scene = SceneRoot(assets.load(GltfAssetLabel::Scene(0).from_asset(look.model)));
                socket.spawn((GunModel(kind), scene, Transform::default(), Visibility::Hidden));
                // The magazine is its own model, seated in the gun until a reload.
                if let Some(path) = look.magazine {
                    socket.spawn((
                        MagazineModel(kind),
                        SceneRoot(assets.load(GltfAssetLabel::Scene(0).from_asset(path))),
                        Transform::default(),
                        Visibility::Hidden,
                    ));
                } else {
                    socket.spawn((MagazineModel(kind), Transform::default(), Visibility::Hidden)).with_child((
                        shell.clone(),
                        // Lying along the tube, its tip at the loading port.
                        Transform::from_translation(SHELL_AT_PORT).with_rotation(Quat::from_rotation_x(std::f32::consts::FRAC_PI_2)),
                    ));
                }
            }
        })
        .id();
    commands.entity(pivot).add_child(socket);
}

/// A 12-gauge shell, in metres.
const SHELL_RADIUS: f32 = 0.0105;
const SHELL_LENGTH: f32 = 0.07;
/// Where a shell sits in the shotgun's loading port, in gun space (under the receiver just in
/// front of the trigger guard, where the left hand pushes it up into the tube).
const SHELL_AT_PORT: Vec3 = Vec3::new(0.0, -0.035, -0.12);

/// Once the socket is on the hand bone, puts each gun where the right palm holds it.
pub fn seat_guns_in_hand(
    socket: Option<Single<(), Added<SocketOnHand>>>,
    mut guns: Query<(&GunModel, &mut Transform)>,
) {
    if socket.is_none() {
        return;
    }
    for (gun, mut transform) in &mut guns {
        *transform = gun_in_hand(gun.0);
    }
}

/// Keys 1-8 pick a gun, 0 empty hands, R reloads, the left mouse button fires
/// and holding the right one looks down the sights.
/// Then the bodycam springs run and the pivot and camera roll follow them.
pub fn drive_weapons(
    time: Res<Time>,
    keys: Res<ButtonInput<KeyCode>>,
    mouse: Res<ButtonInput<MouseButton>>,
    window: Single<&Window, With<PrimaryWindow>>,
    mut was_grabbed: Local<bool>,
    mut noise: ResMut<NoiseBus>,
    mut gun_sounds: EventWriter<GunSound>,
    mut trigger_was_down: Local<bool>,
    mut was_raised: Local<f32>,
    sway_config: Res<SwayConfigRes>,
    breathing: Res<crate::water_fx::Breathing>,
    mut player: Single<&mut Player>,
    mut pivot: Single<&mut Transform, (With<WeaponPivot>, Without<PlayerCamera>)>,
    mut camera: Single<
        (&mut Transform, &mut Projection),
        (With<PlayerCamera>, Without<WeaponPivot>),
    >,
) {
    let _span = crate::perf::span("drive_weapons");
    let dt = time.delta_secs().min(MAX_STEP_SECONDS);

    let choices = [
        (KeyCode::Digit1, Held::Gun(WeaponKind::M1911)),
        (KeyCode::Digit2, Held::Gun(WeaponKind::Glock19)),
        (KeyCode::Digit3, Held::Gun(WeaponKind::Ak47)),
        (KeyCode::Digit4, Held::Gun(WeaponKind::M4)),
        (KeyCode::Digit5, Held::Gun(WeaponKind::Shotgun)),
        (KeyCode::Digit6, Held::Gun(WeaponKind::Awm)),
        (KeyCode::Digit7, Held::Gun(WeaponKind::Marten)),
        (KeyCode::Digit8, Held::Gun(WeaponKind::Ump9)),
        (KeyCode::Digit0, Held::Hands),
    ];
    for (key, held) in choices {
        if keys.just_pressed(key) {
            player.armory.select(held);
        }
    }
    if keys.just_pressed(KeyCode::KeyR) {
        if player.armory.start_reload() {
            if let Held::Gun(kind) = player.armory.equipped() {
                gun_sounds.write(GunSound::Reload(kind));
            }
        }
    }

    // The click that grabs the mouse must not also fire.
    let grabbed = window.cursor_options.grab_mode != CursorGrabMode::None;
    // The gun is tucked against the chest while sprinting, so it cannot fire.
    let tucked = player.bodycam.sprint_blend() > MAX_SPRINT_BLEND_TO_FIRE;
    // Nor does it with the head under water.
    let trigger = mouse.pressed(MouseButton::Left) && grabbed && *was_grabbed && !tucked && !breathing.head_under;
    *was_grabbed = grabbed;

    let shot = player.armory.update(trigger, dt);
    // An empty gun clicks once per pull of the trigger, not while it is held, and not mid-reload or mid-switch.
    let pulled = trigger && !*trigger_was_down;
    *trigger_was_down = trigger;
    if pulled && shot.is_none() && player.armory.rounds() == 0 && player.armory.can_aim() {
        if let zs_core::Held::Gun(kind) = player.armory.equipped() {
            gun_sounds.write(GunSound::Dry(kind));
        }
    }
    if let Some(shot) = shot {
        gun_sounds.write(GunSound::Shot(shot.kind));
        noise.0.push(Noise {
            position: player.body.position,
            radius: shot.noise_radius,
        });
        player.body.yaw += shot.view_drift;
        player.pitch = (player.pitch + shot.view_climb).min(PITCH_LIMIT);
        // The shot also knocks the sights off the middle, a little more for a harder kick.
        let lateral_kick = shot.twist * (SIGHT_KICK_BASE + shot.kick * SIGHT_KICK_PER_KICK);
        player
            .sights
            .apply_recoil_impulse(lateral_kick, shot.kick * SIGHT_LIFT_PER_KICK);
    }

    // Holding the right mouse button brings the sights up, when the gun allows it.
    let aim_wanted =
        mouse.pressed(MouseButton::Right) && grabbed && !tucked && player.armory.can_aim();
    let (weight, sprint_pose, aim_seconds, aim_fov, sway_scale) = match player.armory.equipped() {
        Held::Gun(kind) => {
            let spec = kind.spec();
            (
                spec.weight,
                spec.sprint,
                spec.aim_seconds,
                spec.aim_fov_degrees,
                spec.class.sway_scale(),
            )
        }
        Held::Hands => (1.0, SprintPose::default(), 0.2, FIELD_OF_VIEW_DEGREES, 1.0),
    };
    let was_aimed = player.aim.blend();
    let aim = player.aim.update(aim_wanted, aim_seconds, dt);

    // The sights sway on their own, apart from the camera. Where they are is a share of the
    // half-width of the screen from the middle, so it is the same at any resolution; the
    // camera follows once they pass the threshold in `SwayConfig`.
    let viewport = Viewport::new(
        player
            .aim
            .fov_degrees(FIELD_OF_VIEW_DEGREES, aim_fov)
            .to_radians(),
        window.width() / window.height().max(1.0),
    );
    let yaw = player.body.yaw;
    let velocity = player.body.velocity;
    // Sideways speed, right positive: the part of the velocity along the player's right.
    let strafe_speed = if player.body.is_grounded() {
        velocity.x * yaw.cos() - velocity.y * yaw.sin()
    } else {
        0.0
    };
    let turn_rate = player.look_rate.x;
    let sight = player.sights.update(
        SightInput {
            aim,
            strafe_speed,
            turn_rate,
        },
        &sway_config.0.scaled(sway_scale),
        &viewport,
        dt,
    );
    // The camera turns after the sights once they stray past the threshold.
    player.body.yaw += sight.camera_yaw;
    player.sight = sight;

    let speed = if player.body.is_grounded() {
        player.body.speed()
    } else {
        0.0
    };
    let input = BodycamInput {
        speed,
        stride_cycle: player.body.stride_cycle(),
        grounded: player.body.is_grounded(),
        look: player.look_rate,
        weight,
        sprint_pose,
        aim,
        shot,
        sway: sway_scale,
    };
    let raise = player.armory.raise();
    player.gun_cycle.update(shot, dt);
    let before = player.reload_shown;
    let mut handling = BodycamPose::default();
    if let Held::Gun(kind) = player.armory.equipped() {
        let empty = player.armory.rounds() == 0;
        let wanted = reload_for(kind, empty, player.armory.missing(), player.armory.reload_progress());
        let reload = player.reload_blend.update(wanted, dt);
        player.reload_shown = player.gun_cycle.over(kind, empty, reload);
        handling = gun_action::handling(kind, raise, player.reload_shown);
        if shot.is_none() {
            let knock = gun_action::knock(before, player.reload_shown);
            player.bodycam.nudge(knock);
        }
    } else {
        player.reload_shown = player.reload_blend.update(ReloadMotion::IDLE, dt);
    }
    // The weight of the gun arriving: it dips as it comes up to the ready, and rocks a hair as
    // the sights stop in front of the eye.
    if *was_raised < 1.0 && raise >= 1.0 {
        player.bodycam.nudge(-DRAW_SETTLE * weight);
    }
    if was_aimed < 1.0 && aim >= 1.0 {
        player.bodycam.nudge(AIM_SETTLE * weight);
    }
    *was_raised = raise;
    let pose = player.bodycam.update(input, dt) + handling;

    if let Held::Gun(kind) = player.armory.equipped() {
        // Hip to sights: the whole gun (and the hands that follow it) slides until the sight
        // line runs straight ahead of the eye; the ready hold slides to the sprint carry.
        let held = weapon_hold::pivot(
            kind,
            &pose,
            player.bodycam.sprint_blend(),
            aim,
            weapon_hold::ready_room(player.pitch, player.stance_mix.prone),
        );
        pivot.translation = Vec3::new(held.position.x, held.position.y, held.position.z);
        pivot.rotation = Quat::from_array(held.rotation.to_array());
        // The sway turns the gun about the eye, so the sights (and the scope with them) move
        // across the screen by exactly the percentage the sway holds. Right is positive
        // there and a turn to the left is positive here, hence the minus.
        let sway_turn = Quat::from_euler(
            EulerRot::YXZ,
            viewport.yaw_of_percent(-sight.lateral_percent * aim),
            viewport.pitch_of_percent(sight.vertical_percent * aim),
            0.0,
        );
        pivot.translation = sway_turn * pivot.translation;
        pivot.rotation = sway_turn * pivot.rotation;
    }
    let (camera_transform, projection) = &mut *camera;
    // `drive_player` set the camera rotation this frame; lean it a little more.
    camera_transform.rotation *= Quat::from_rotation_z(pose.camera_roll);
    // Looking down the sights zooms in a little.
    if let Projection::Perspective(perspective) = &mut **projection {
        perspective.fov = player
            .aim
            .fov_degrees(FIELD_OF_VIEW_DEGREES, aim_fov)
            .to_radians();
    }
}

/// The extra camera that sees what the scope sees.
#[derive(Component)]
pub struct ScopeCamera;

/// The round lens on the scope, with its reticle. It shows the scope camera's picture.
#[derive(Component)]
pub struct ScopeLens;

/// Side of the square picture the scope camera draws, in pixels.
const SCOPE_PICTURE_PIXELS: u32 = 512;
/// Where the lens sits in the sniper rifle's gun space (the eyepiece end of the scope).
///
/// Traced from the model: the scope tube's rings all share this axis, 3.5 mm left of the
/// gun's middle line, and the eyepiece opening is 16.3 mm in radius.
const SCOPE_LENS_CENTER: Vec3 = Vec3::new(-0.0035, 0.1079, 0.0125);
const SCOPE_LENS_RADIUS: f32 = 0.0163;
/// Sight kick when firing, in percent of the half-width per second: a base amount plus this
/// much for every unit of the gun's kick, times the shot's random twist (-1 to 1).
const SIGHT_KICK_BASE: f32 = 35.0;
const SIGHT_KICK_PER_KICK: f32 = 60.0;
/// Upward sight kick per unit of the gun's kick, in percent of the half-height per second.
const SIGHT_LIFT_PER_KICK: f32 = 25.0;
/// How thick the reticle lines are, in metres.
const RETICLE_THICKNESS: f32 = 0.0003;
/// The scope camera sees nothing closer than this, which keeps the gun and
/// hands (all nearer than a metre to the eye) out of the lens picture.
const SCOPE_NEAR_METERS: f32 = 1.5;

/// Spawns the scope: a camera on the player's head that draws into a texture,
/// and a round lens on the gun that shows the texture, with a fine cross over it.
pub fn spawn_scope(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut images: ResMut<Assets<Image>>,
    camera: Single<Entity, With<PlayerCamera>>,
    guns: Query<(Entity, &GunModel)>,
) {
    let Some((sniper, _)) = guns.iter().find(|(_, gun)| gun.0 == WeaponKind::Awm) else {
        return;
    };
    let size = Extent3d {
        width: SCOPE_PICTURE_PIXELS,
        height: SCOPE_PICTURE_PIXELS,
        ..default()
    };
    let mut picture = Image::new_fill(
        size,
        TextureDimension::D2,
        &[0, 0, 0, 255],
        TextureFormat::Bgra8UnormSrgb,
        RenderAssetUsages::default(),
    );
    // These flags let the camera draw into the image.
    picture.texture_descriptor.usage =
        TextureUsages::TEXTURE_BINDING | TextureUsages::COPY_DST | TextureUsages::RENDER_ATTACHMENT;
    let picture = images.add(picture);

    let scope_fov = WeaponKind::Awm
        .spec()
        .scope_fov_degrees
        .unwrap_or(FIELD_OF_VIEW_DEGREES);
    commands.entity(*camera).with_children(|head| {
        head.spawn((
            ScopeCamera,
            Camera3d::default(),
            Camera {
                target: picture.clone().into(),
                // Draw before the main camera, and only while the scope is up.
                order: -1,
                is_active: false,
                ..default()
            },
            Projection::Perspective(PerspectiveProjection {
                fov: scope_fov.to_radians(),
                near: SCOPE_NEAR_METERS,
                ..default()
            }),
            Transform::IDENTITY,
        ));
    });

    let lens_material = materials.add(StandardMaterial {
        base_color_texture: Some(picture),
        unlit: true,
        ..default()
    });
    let line_material = materials.add(StandardMaterial {
        base_color: Color::BLACK,
        unlit: true,
        ..default()
    });
    let diameter = SCOPE_LENS_RADIUS * 2.0;
    let across = meshes.add(Rectangle::new(diameter, RETICLE_THICKNESS));
    let down = meshes.add(Rectangle::new(RETICLE_THICKNESS, diameter));
    // The lens is part of the rifle, in its own space.
    commands.entity(sniper).with_children(|gun| {
        gun.spawn((
            ScopeLens,
            Mesh3d(meshes.add(Circle::new(SCOPE_LENS_RADIUS))),
            MeshMaterial3d(lens_material),
            Transform::from_translation(SCOPE_LENS_CENTER),
            Visibility::Hidden,
        ))
        .with_children(|lens| {
            for mesh in [across, down] {
                lens.spawn((
                    Mesh3d(mesh),
                    MeshMaterial3d(line_material.clone()),
                    // A hair in front of the picture.
                    Transform::from_xyz(0.0, 0.0, 0.0003),
                ));
            }
        });
    });
}

/// Runs the scope camera only while a scoped gun is being aimed, and shows the lens with that gun.
pub fn update_scope(
    player: Single<&Player>,
    pivot: Single<&Transform, (With<WeaponPivot>, Without<ScopeCamera>)>,
    mut scope: Single<(&mut Camera, &mut Transform), (With<ScopeCamera>, Without<WeaponPivot>)>,
    mut lens: Single<&mut Visibility, With<ScopeLens>>,
) {
    let (camera, scope_transform) = &mut *scope;
    // The scope looks where the gun points, swaying and recoil included, so the crosshairs
    // sweep across the target instead of staying on the middle pixel.
    scope_transform.rotation = pivot.rotation;
    let scoped_gun = matches!(
        player.armory.equipped(),
        Held::Gun(kind) if kind.class().scoped()
    );
    lens.set_if_neq(if scoped_gun {
        Visibility::Inherited
    } else {
        Visibility::Hidden
    });
    // No point drawing a second view while the sights are down.
    let wanted = scoped_gun && player.aim.blend() > 0.02;
    if camera.is_active != wanted {
        camera.is_active = wanted;
    }
}

/// Works out where a shot would go: along the gun's own forward from the eye, not along the
/// camera's. While aiming, that is where the swaying sights point, so wherever the reticle is,
/// that is where the shot must land. Read [`SightRay`] from whatever fires; there is nothing
/// to hit yet in the test room, so this is the hook for the future bullets.
pub fn update_sight_ray(
    mut sight: ResMut<SightRay>,
    player: Single<&Player>,
    camera: Single<&GlobalTransform, With<PlayerCamera>>,
    pivot: Single<&GlobalTransform, With<WeaponPivot>>,
) {
    let _span = crate::perf::span("update_sight_ray");
    sight.0 = match player.armory.equipped() {
        Held::Gun(_) => {
            let (_, rotation, _) = pivot.to_scale_rotation_translation();
            Dir3::new(rotation * Vec3::NEG_Z)
                .ok()
                .map(|direction| Ray3d::new(camera.translation(), direction))
        }
        Held::Hands => None,
    };
}

/// Shows only the gun in hand.
pub fn update_gun_visibility(
    player: Single<&Player>,
    driving: Res<crate::vehicles::Driving>,
    mut guns: Query<(&GunModel, &mut Visibility)>,
) {
    for (gun, mut visibility) in &mut guns {
        // Put away at the wheel.
        let shown = driving.car.is_none() && player.armory.equipped() == Held::Gun(gun.0);
        visibility.set_if_neq(if shown {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        });
    }
}

/// A moving part of a gun: its own node in the gun's model, named `part_...`.
#[derive(Component)]
pub struct GunPart {
    kind: WeaponKind,
    trigger: bool,
    /// Where the node's parent is in the gun's space.
    parent: m3::Pose,
}

fn pose_to_transform(pose: m3::Pose) -> Transform {
    Transform {
        translation: Vec3::new(pose.position.x, pose.position.y, pose.position.z),
        rotation: Quat::from_array(pose.rotation.to_array()),
        scale: Vec3::ONE,
    }
}

/// Finds the moving parts of each gun as its model loads.
pub fn bind_gun_parts(
    mut commands: Commands,
    named: Query<(Entity, &Name), Added<Name>>,
    parents: Query<&ChildOf>,
    transforms: Query<&Transform>,
    guns: Query<&GunModel>,
) {
    for (entity, name) in &named {
        if !name.starts_with("part_") {
            continue;
        }
        let mut parent = m3::Pose::IDENTITY;
        for above in parents.iter_ancestors(entity) {
            if let Ok(gun) = guns.get(above) {
                commands.entity(entity).insert(GunPart {
                    kind: gun.0,
                    trigger: name.as_str() == "part_trigger",
                    parent,
                });
                break;
            }
            if let Ok(at) = transforms.get(above) {
                let (r, t) = (at.rotation.to_array(), at.translation);
                parent = m3::Pose::new(m3::Quat::from_array(r), m3::Vec3::new(t.x, t.y, t.z)) * parent;
            }
        }
    }
}

/// Cycles the slide, bolt or pump of the gun in hand and pulls its trigger. While the right hand
/// is away working the bolt, holds the gun where it was instead of letting it follow the hand.
pub fn work_gun(
    player: Single<&Player>,
    rig: Single<&SoldierRig>,
    on_hand: Option<Single<(), With<SocketOnHand>>>,
    mut guns: Query<(&GunModel, &mut Transform), Without<GunPart>>,
    mut parts: Query<(&GunPart, &mut Transform), Without<GunModel>>,
) {
    let Held::Gun(equipped) = player.armory.equipped() else {
        return;
    };
    if on_hand.is_some() {
        for (gun, mut transform) in &mut guns {
            if gun.0 == equipped {
                transform.set_if_neq(rig.gun_off_hand.map_or_else(|| gun_in_hand(equipped), pose_to_transform));
            }
        }
    }
    for (part, mut transform) in &mut parts {
        if part.kind != equipped {
            continue;
        }
        let moved = if part.trigger {
            m3::Pose::new(m3::Quat::IDENTITY, m3::Vec3::new(0.0, 0.0, player.gun_cycle.trigger(equipped)))
        } else {
            gun_action::bolt_pose(equipped, player.reload_shown)
        };
        transform.set_if_neq(pose_to_transform(part.parent.inverse() * moved * part.parent));
    }
}

/// Shows the magazine of the gun in hand and moves it through the reload: pulled out with the
/// left hand, let go (a copy drops to the ground), then a fresh one carried from the chest
/// pouch in the left palm and seated. Off the gun's own path it follows the posed left hand,
/// so the palm holds it all the way.
pub fn update_magazines(
    mut commands: Commands,
    player: Single<&Player>,
    rig: Single<&SoldierRig>,
    on_hand: Option<Single<(), With<SocketOnHand>>>,
    mut was_dropped: Local<bool>,
    mut magazines: Query<(&MagazineModel, Option<&SceneRoot>, &GlobalTransform, &mut Transform, &mut Visibility)>,
) {
    let reload = player.reload_shown;
    let Held::Gun(equipped) = player.armory.equipped() else {
        for (_, _, _, _, mut visibility) in &mut magazines {
            visibility.set_if_neq(Visibility::Hidden);
        }
        *was_dropped = false;
        return;
    };
    let dropping = reload.dropped && !*was_dropped;
    *was_dropped = reload.dropped;
    let seated = on_hand.is_some();
    for (magazine, scene, global, mut transform, mut visibility) in &mut magazines {
        let kind = magazine.0;
        if kind != equipped {
            visibility.set_if_neq(Visibility::Hidden);
            continue;
        }
        // A shell (no model of its own) is never dropped and is only seen in the hand.
        let shell = scene.is_none();
        if let (true, Some(scene)) = (dropping, scene) {
            // The spent one falls from where it is now.
            let (scale, rotation, translation) = global.to_scale_rotation_translation();
            commands.spawn((
                DroppedMagazine {
                    velocity: rotation * Vec3::new(0.0, -0.6, 0.0),
                    spin: Vec3::new(2.5, 0.0, 1.5),
                    resting: false,
                    seconds: 0.0,
                },
                scene.clone(),
                Transform { translation, rotation, scale },
            ));
        }
        let shown = if shell { reload.fresh } else { reload.magazine_shown() };
        visibility.set_if_neq(if shown {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        });
        let hold = weapon_hold::hold(kind);
        let gun_seat = rig.gun_off_hand.unwrap_or_else(|| fp_rig::gun_in_hand(hold.right_hand.pose(), right_grip(kind)));
        let gun = if seated { pose_to_transform(gun_seat) } else { Transform::default() };
        let mut in_gun = pose_to_transform(gun_action::magazine_pose(kind, reload.pull));
        if reload.carried_off_gun() {
            if let (true, Some(posed)) = (seated, rig.posed.as_ref()) {
                // Gun and left palm from the posed skeleton, both in the player's frame.
                let hand_bone = posed[soldier::ARMS[1][3]];
                let gun_body = hand_bone * gun_seat;
                let palm = posed[soldier::ARMS[0][3]] * fp_rig::hand_in_palm(Grip::Gripping, 0).inverse();
                let carried = gun_body.inverse() * palm * gun_action::magazine_in_palm(kind);
                in_gun = pose_to_transform(carried);
            }
        }
        *transform = gun * in_gun;
    }
}

/// Spent magazines fall, tumble, land on whatever is under them and are cleared away later.
pub fn drop_magazines(
    mut commands: Commands,
    time: Res<Time>,
    arena: Res<crate::shared::ArenaRes>,
    mut dropped: Query<(Entity, &mut DroppedMagazine, &mut Transform)>,
) {
    let dt = time.delta_secs().min(MAX_STEP_SECONDS);
    for (entity, mut magazine, mut transform) in &mut dropped {
        magazine.seconds += dt;
        if magazine.seconds > DROPPED_MAGAZINE_SECONDS {
            commands.entity(entity).despawn();
            continue;
        }
        if magazine.resting {
            continue;
        }
        magazine.velocity.y -= 9.81 * dt;
        transform.translation += magazine.velocity * dt;
        let spin = magazine.spin * dt;
        transform.rotation = Quat::from_euler(EulerRot::XYZ, spin.x, spin.y, spin.z) * transform.rotation;
        let at = zs_core::Vec2::new(transform.translation.x, transform.translation.z);
        let floor = arena.0.surface_below(at, transform.translation.y + 0.05);
        if transform.translation.y <= floor {
            transform.translation.y = floor;
            // Lies flat on its side.
            let (yaw, _, _) = transform.rotation.to_euler(EulerRot::YXZ);
            transform.rotation = Quat::from_rotation_y(yaw) * Quat::from_rotation_z(std::f32::consts::FRAC_PI_2);
            magazine.resting = true;
        }
    }
}

/// Converts a mouse turn this frame into a turn rate, for the bodycam.
pub fn turn_rate(turned: Ground, dt: f32) -> Ground {
    if dt > 0.0 {
        turned * (1.0 / dt)
    } else {
        Ground::ZERO
    }
}
