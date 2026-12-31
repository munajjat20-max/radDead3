//! Throwing a brick (G) or a bottle (B) to pull zombies away from you.
//!
//! G or B takes the thing out into your right hand (the gun is put away). While it is in hand a
//! line shows where a throw would land. Left click throws: the arm draws back, flings forward and
//! lets go. The same key again, or a number key, puts it away.
//!
//! The flight, the arm's motion and the noise are `zs_core::throwable`. The landing noise is
//! heard by every zombie (`NoiseBus`) and also pulls any zombie that has not noticed you over to
//! the spot (`Zombie::lure`). A bottle shatters where it lands; a brick lies there for ten
//! seconds. Either can be shot apart. Their shapes are built in `props.rs`.

use std::f32::consts::FRAC_PI_2;

use bevy::prelude::*;
use bevy::window::{CursorGrabMode, PrimaryWindow};
use zs_core::throwable::{Kind, RELEASE_AT, RELOADED_AT, THROW_SECONDS, Thrown, throw_pose};
use zs_core::{Grip, Hand, Held, Noise};

use crate::fx::{self, Burst, Stuff};
use crate::player::{EYE_HEIGHT, HandHold, HandRig, Player};
use crate::props::{self, BRICK_REST, ThrowAssets};
use crate::water_fx::Splash;
use crate::shared::{ArenaRes, MAX_STEP_SECONDS, NoiseBus, SurfaceShot, ZombieConfigRes};
use crate::zombies::ZombieBrain;

/// Seconds before another throw can start.
const COOLDOWN: f32 = 0.9;
/// The throw leaves a little above where you look, so it arcs down onto the spot.
const LIFT: f32 = 0.12;
/// Where it leaves the hand, below the eye, in metres.
const HAND_DROP: f32 = 0.25;
/// Seconds a thing lies on the floor after landing, and how long it shrinks away at the end.
const REST_SECONDS: f32 = 10.0;
const SHRINK_SECONDS: f32 = 0.6;

/// How far the right hand comes up and forward when it holds something, as (right, up,
/// forward-negative) in the camera's space. Tune these if the item sits badly in the view.
const HOLD_OFFSET: Vec3 = Vec3::new(-0.03, 0.1, -0.1);
/// Seconds to bring the hand up.
const RAISE_SECONDS: f32 = 0.25;
/// Where the item sits in the hand, in the hand's own space (fingers toward -z, thumb up, the
/// palm facing -x): against the palm, a brick lying along the fingers, a bottle upright.
fn in_hand(kind: Kind) -> Transform {
    let turn = match kind {
        Kind::Brick => Quat::from_rotation_x(FRAC_PI_2) * Quat::from_rotation_z(FRAC_PI_2),
        Kind::Bottle => Quat::IDENTITY,
    };
    Transform::from_xyz(-0.055, 0.0, -0.045).with_rotation(turn)
}

/// A throw in the air.
#[derive(Component)]
pub struct Flying(Thrown);

/// A thrown thing out in the world, which a bullet can break.
#[derive(Component)]
pub struct Thing(pub Kind);

/// A thing lying where it landed.
#[derive(Component)]
pub struct Resting {
    left: f32,
}

/// What is in the player's hand, if a brick or a bottle is, and how the throw is going.
#[derive(Resource, Default)]
pub struct Holding {
    kind: Option<Kind>,
    /// What it is about to be: the hand first goes down with the old thing.
    wanted: Option<Kind>,
    item: Option<Entity>,
    /// 0 with the hand down, 1 with the hand fully up.
    raise: f32,
    /// Seconds into the throw, if one is under way.
    swing: Option<f32>,
    /// The thing has already left the hand in this throw.
    released: bool,
    cooldown: f32,
}

/// Landing noises waiting for `lure_zombies`.
#[derive(Resource, Default)]
pub struct LureBus(pub Vec<Noise>);

const NUMBER_KEYS: [KeyCode; 9] = [
    KeyCode::Digit0,
    KeyCode::Digit1,
    KeyCode::Digit2,
    KeyCode::Digit3,
    KeyCode::Digit4,
    KeyCode::Digit5,
    KeyCode::Digit6,
    KeyCode::Digit7,
    KeyCode::Digit8,
];

/// The throw the player would make right now, originating from their actual right hand (or a
/// right-shoulder fallback if the hand rig is not yet bound).
fn throw_from(player: &Player, kind: Kind, hand_world: Option<Vec3>) -> Thrown {
    let forward_v = Vec3::new(-player.body.yaw.sin(), 0.0, -player.body.yaw.cos());
    let right_v = Vec3::new(player.body.yaw.cos(), 0.0, -player.body.yaw.sin());
    let origin = hand_world.unwrap_or_else(|| {
        Vec3::new(
            player.body.position.x,
            player.body.height() + EYE_HEIGHT - HAND_DROP * 0.65,
            player.body.position.y,
        ) + right_v * 0.24
            + forward_v * 0.22
    });
    Thrown::new(
        kind,
        zs_core::Vec2::new(origin.x, origin.z),
        origin.y,
        player.body.yaw,
        player.pitch + LIFT,
    )
}

/// G or B takes a brick or a bottle out (or puts it away); left click starts a throw.
pub fn hold_and_throw(
    mut commands: Commands,
    time: Res<Time>,
    keys: Res<ButtonInput<KeyCode>>,
    mouse: Res<ButtonInput<MouseButton>>,
    window: Single<&Window, With<PrimaryWindow>>,
    assets: Res<ThrowAssets>,
    mut holding: ResMut<Holding>,
    rigs: Query<(Entity, &HandRig)>,
    mut player: Single<&mut Player>,
) {
    let dt = time.delta_secs().min(MAX_STEP_SECONDS);
    holding.cooldown = (holding.cooldown - dt).max(0.0);

    let pressed = if keys.just_pressed(KeyCode::KeyG) {
        Some(Kind::Brick)
    } else if keys.just_pressed(KeyCode::KeyB) {
        Some(Kind::Bottle)
    } else {
        None
    };
    if NUMBER_KEYS.iter().any(|key| keys.just_pressed(*key)) {
        holding.wanted = None;
    } else if pressed.is_some() {
        // The same key again puts it away.
        holding.wanted = pressed.filter(|_| holding.wanted != pressed);
        if holding.wanted.is_some() {
            player.armory.select(Held::Hands);
        }
    }

    // The hand comes up once the gun is away, and goes down before what it holds changes.
    let up = holding.kind.is_some() && holding.kind == holding.wanted && player.armory.equipped() == Held::Hands;
    let step = dt / RAISE_SECONDS;
    holding.raise = (holding.raise + if up { step } else { -step }).clamp(0.0, 1.0);
    let hands_free = player.armory.equipped() == Held::Hands;
    if holding.kind != holding.wanted && (holding.raise <= 0.0 || !hands_free) {
        if let Some(item) = holding.item.take() {
            commands.entity(item).try_despawn();
        }
        holding.kind = None;
        holding.swing = None;
    }
    let hand = rigs.iter().find(|(_, rig)| rig.0 == Hand::Right);
    if let (None, Some(kind), true, Some((hand, _))) = (holding.kind, holding.wanted, hands_free && holding.raise <= 0.0, hand) {
        let item = props::spawn_item(
            &mut commands,
            &assets,
            kind,
            in_hand(kind),
        );
        commands.entity(hand).add_child(item);
        holding.kind = Some(kind);
        holding.item = Some(item);
    }
    if !up {
        return;
    }

    let grabbed = window.cursor_options.grab_mode != CursorGrabMode::None;
    if holding.swing.is_none()
        && holding.cooldown <= 0.0
        && mouse.just_pressed(MouseButton::Left)
        && grabbed
    {
        holding.swing = Some(0.0);
        holding.released = false;
        holding.cooldown = COOLDOWN;
    }
}

/// Runs the throw: at the moment the arm lets go the thing flies, the hand comes back empty and
/// then the next one appears in it.
pub fn advance_throw(
    mut commands: Commands,
    time: Res<Time>,
    assets: Res<ThrowAssets>,
    mut holding: ResMut<Holding>,
    player: Single<&Player>,
    rigs: Query<(&HandRig, &GlobalTransform)>,
    mut visibility: Query<&mut Visibility>,
) {
    let (Some(kind), Some(seconds)) = (holding.kind, holding.swing) else {
        return;
    };
    let progress = (seconds + time.delta_secs().min(MAX_STEP_SECONDS)) / THROW_SECONDS;
    holding.swing = Some(progress * THROW_SECONDS);
    let item = holding.item.and_then(|item| visibility.get_mut(item).ok());
    if progress >= RELEASE_AT && !holding.released {
        holding.released = true;
        let hand_pos = rigs
            .iter()
            .find(|(rig, _)| rig.0 == Hand::Right)
            .map(|(_, gt)| gt.translation());
        let thrown = throw_from(&player, kind, hand_pos);
        let at = Transform::from_xyz(thrown.position.x, thrown.height, thrown.position.y);
        let flying = commands.spawn((Flying(thrown), Thing(kind), at, Visibility::default())).id();
        let shape = props::spawn_item(&mut commands, &assets, kind, Transform::IDENTITY);
        commands.entity(flying).add_child(shape);
    }
    if let Some(mut item) = item {
        // Gone from the hand from the release until the hand is out of view.
        let empty = (RELEASE_AT..RELOADED_AT).contains(&progress);
        item.set_if_neq(if empty { Visibility::Hidden } else { Visibility::Inherited });
    }
    if progress >= 1.0 {
        holding.swing = None;
    }
}

/// Places the right hand: brought up while it holds something, and through the throw's motion.
/// Runs after `animate_hands`, which puts the hands at rest every frame.
pub fn pose_hands(holding: Res<Holding>, mut hands: Query<(&HandRig, &mut Transform, &mut HandHold)>) {
    if holding.raise <= 0.0 {
        return;
    }
    for (rig, mut transform, mut hold) in &mut hands {
        if rig.0 != Hand::Right {
            continue;
        }
        // Closed round it, and open from the moment it is let go until the next one.
        let empty = holding.swing.is_some_and(|s| (RELEASE_AT..RELOADED_AT).contains(&(s / THROW_SECONDS)));
        hold.grip = if empty { Grip::Relaxed } else { Grip::Gripping };
        let eased = holding.raise * holding.raise * (3.0 - 2.0 * holding.raise);
        transform.translation += HOLD_OFFSET * eased;
        if let Some(seconds) = holding.swing {
            let pose = throw_pose(seconds / THROW_SECONDS);
            transform.translation += Vec3::from_array(pose.offset);
            transform.rotation *= Quat::from_rotation_x(pose.tilt);
        }
    }
}

/// While something is in hand, a line shows where a throw would go and a ring where it lands.
pub fn show_landing(
    holding: Res<Holding>,
    arena: Res<ArenaRes>,
    player: Single<&Player>,
    rigs: Query<(&HandRig, &GlobalTransform)>,
    mut gizmos: Gizmos,
) {
    let (Some(kind), None, true) = (holding.kind, holding.swing, holding.raise >= 1.0) else {
        return;
    };
    let hand_pos = rigs
        .iter()
        .find(|(rig, _)| rig.0 == Hand::Right)
        .map(|(_, gt)| gt.translation());
    let points = throw_from(&player, kind, hand_pos).preview(&arena.0, 0.04, 250);
    let world = |(at, height): (zs_core::Vec2, f32)| Vec3::new(at.x, height, at.y);
    let line = Color::srgba(1.0, 0.95, 0.6, 0.8);
    gizmos.linestrip(points.iter().copied().map(world), line);
    let Some(&last) = points.last() else {
        return;
    };
    let landing = world(last) + Vec3::Y * 0.02;
    let flat = Quat::from_rotation_x(-FRAC_PI_2);
    gizmos.circle(Isometry3d::new(landing, flat), 0.45, line);
    gizmos.circle(Isometry3d::new(landing, flat), 0.15, line);
}

/// Flies every throw one step. Where one lands it makes its noise and lies there.
pub fn fly_thrown(
    mut commands: Commands,
    time: Res<Time>,
    arena: Res<ArenaRes>,
    mut noise: ResMut<NoiseBus>,
    mut lures: ResMut<LureBus>,
    mut landings: EventWriter<SurfaceShot>,
    mut bursts: EventWriter<Burst>,
    mut splashes: EventWriter<Splash>,
    mut flying: Query<(Entity, &mut Flying, &mut Transform)>,
) {
    let dt = time.delta_secs().min(MAX_STEP_SECONDS);
    for (entity, mut flying, mut transform) in &mut flying {
        let before = Vec3::new(flying.0.position.x, flying.0.height, flying.0.position.y);
        let landed = flying.0.step(dt, &arena.0);
        let after = Vec3::new(flying.0.position.x, flying.0.height, flying.0.position.y);
        if let Some((_, splash)) = Splash::between(&arena.0, before, after, Splash::SHOT) {
            splashes.write(splash);
        }
        if let Some(landed) = landed {
            let height = flying.0.height;
            // On the bed of the river nothing cracks, breaks or raises dust.
            let sunk = flying.0.is_under_water(&arena.0);
            if !sunk {
                landings.write(SurfaceShot {
                    at: Vec3::new(landed.position.x, height, landed.position.y),
                    floor: true,
                });
            }
            noise.0.push(landed);
            lures.0.push(landed);
            let spot = Vec3::new(landed.position.x, height, landed.position.y);
            if flying.0.kind == Kind::Bottle && !sunk {
                bursts.write(Burst::new(Stuff::Glass, spot + Vec3::Y * 0.05, Vec3::Y, 30, 2.6));
                commands.entity(entity).despawn();
            } else {
                // The brick lies flat, with a few chips knocked off it.
                if !sunk {
                    bursts.write(Burst::new(Stuff::Brick, spot + Vec3::Y * 0.05, Vec3::Y, 5, 1.2));
                    bursts.write(Burst::new(Stuff::Dust, spot + Vec3::Y * 0.05, Vec3::Y, 4, 0.6));
                }
                let floor = fx::rest_height(&arena.0, landed.position, height + 0.05);
                transform.translation = Vec3::new(spot.x, floor + BRICK_REST, spot.z);
                transform.rotation = Quat::from_rotation_y(landed.position.x * 7.0 + landed.position.y * 3.0);
                commands.entity(entity).remove::<Flying>().insert(Resting { left: REST_SECONDS });
            }
            continue;
        }
        let at = flying.0.position;
        transform.translation = Vec3::new(at.x, flying.0.height, at.y);
        transform.rotate_local_x(9.0 * dt);
    }
}

/// Removes a thing ten seconds after it landed, shrinking it away at the end.
pub fn clear_resting(
    mut commands: Commands,
    time: Res<Time>,
    mut resting: Query<(Entity, &mut Resting, &mut Transform)>,
) {
    let dt = time.delta_secs().min(MAX_STEP_SECONDS);
    for (entity, mut resting, mut transform) in &mut resting {
        resting.left -= dt;
        if resting.left <= 0.0 {
            commands.entity(entity).despawn();
        } else {
            transform.scale = Vec3::splat((resting.left / SHRINK_SECONDS).min(1.0));
        }
    }
}

/// Every zombie that has not noticed the player goes to where a throw landed.
pub fn lure_zombies(
    mut lures: ResMut<LureBus>,
    config: Res<ZombieConfigRes>,
    arena: Res<ArenaRes>,
    mut zombies: Query<&mut ZombieBrain>,
) {
    for noise in std::mem::take(&mut lures.0) {
        for mut brain in &mut zombies {
            brain.0.lure(&noise, &config.0, &arena.0);
        }
    }
}
