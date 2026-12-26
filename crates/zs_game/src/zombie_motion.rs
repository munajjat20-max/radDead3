//! Shows the poses of `zs_core::zombie_pose` on the zombie models.
//!
//! Every zombie carries one [`ZombieMotion`]: a `Figure` that knows its whole pose, and the bones
//! it is written to. One system runs it, after the clips and before the transforms spread, so
//! planted feet, swings, flinches, falls and get-ups are what the tests in `zs_core` measured. The
//! clips are left with what has no pose there: the fingers, the toes and the jaw.
//!
//! A kind that poses itself carries [`OwnPose`] and is left alone.

use std::f32::consts::PI;

use bevy::animation::animate_targets;
use bevy::math::Affine3A;
use bevy::prelude::*;
use bevy::transform::TransformSystem;
use zs_core::motion::{MotionMix, out_of_step};
use zs_core::zombie_pose::{BONES, Doing, Figure, HIPS, WALKER};
use zs_core::{Held, Vec2 as Ground};

use crate::player::Player;
use crate::settings::{self, Screen};
use crate::shared::{ArenaRes, JointShaping, MAX_STEP_SECONDS};
use crate::zombies::{
    self, AttackBlend, HitSkeleton, JointShape, MotionState, RagdollBody, ZombieBrain, ZombieModel, ZombieVariant,
};

/// Beyond this many metres nobody sees a foot slide, so the legs take the plain stride. The scope
/// brings every zombie near.
const NEAR: f32 = 26.0;

/// On a zombie: its bones are posed by its own code, not by this module.
#[derive(Component)]
pub struct OwnPose;

/// One posed bone of a model.
struct Bone {
    entity: Entity,
    /// The nearest posed bone above it.
    above: Option<usize>,
    /// Its turn at rest in the model's frame, and the inverse of its parent's.
    rest: Quat,
    from_parent: Quat,
    /// From the model's frame to its parent's, for a bone that is placed and not only turned.
    place: Option<Affine3A>,
}

/// On a zombie: its body, and the bones that show it.
#[derive(Component)]
pub struct ZombieMotion {
    pub figure: Figure,
    model: Entity,
    /// A bone the model does not have is `None`.
    bones: [Option<Bone>; BONES],
}

/// Which posed bone a node of a model is.
fn index_of(name: &str) -> Option<usize> {
    let name = name.strip_prefix("mixamorig:")?;
    WALKER.bones.iter().position(|bone| bone.name == name)
}

/// Takes over every new zombie whose bones are there. Runs right after `zombies::attach_animation`,
/// while the bones still rest.
fn attach(
    mut commands: Commands,
    new: Query<(Entity, &ZombieBrain, &ZombieVariant, &Children), (Added<HitSkeleton>, Without<OwnPose>)>,
    models: Query<(), With<ZombieModel>>,
    children: Query<&Children>,
    parents: Query<&ChildOf>,
    nodes: Query<(&Name, &Transform)>,
    shaped: Query<(), With<JointShape>>,
) {
    for (root, brain, variant, below) in &new {
        let Some(model) = below.iter().find(|&child| models.contains(child)) else {
            continue;
        };
        let mut bones: [Option<Bone>; BONES] = std::array::from_fn(|_| None);
        for entity in children.iter_descendants(model) {
            if shaped.contains(entity) {
                commands.entity(entity).remove::<JointShape>();
            }
            let Some((name, own)) = nodes.get(entity).ok() else {
                continue;
            };
            let Some(index) = index_of(name.as_str()) else {
                continue;
            };
            let mut above = None;
            let (mut place, mut turn) = (Affine3A::IDENTITY, Quat::IDENTITY);
            for ancestor in parents.iter_ancestors(entity).take_while(|&a| a != model) {
                let Ok((name, node)) = nodes.get(ancestor) else {
                    continue;
                };
                above = above.or_else(|| index_of(name.as_str()));
                place = node.compute_affine() * place;
                turn = node.rotation * turn;
            }
            bones[index] = Some(Bone {
                entity,
                above,
                rest: turn * own.rotation,
                from_parent: turn.inverse(),
                place: (index == HIPS || above.is_none()).then(|| place.inverse()),
            });
            let at: Vec3 = place.transform_point3(own.translation);
            let known = WALKER.bones[index].at.to_array();
            if at.distance(Vec3::from_array(known)) > 0.06 {
                warn!("{name} rests at {at}, not at {known:?}: the skeleton in zs_core::zombie_pose is out of date");
            }
        }
        commands
            .entity(root)
            .insert(ZombieMotion { figure: Figure::new(&variant.0, brain.0.yaw), model, bones })
            // What `zombies` poses the other kinds with.
            .remove::<(AttackBlend, MotionState, RagdollBody)>();
    }
}

/// Moves every body on by a frame and writes its pose to the model.
pub fn pose(
    time: Res<Time>,
    screen: Res<Screen>,
    shaping: Res<JointShaping>,
    arena: Res<ArenaRes>,
    player: Single<&Player>,
    mut zombies: Query<(Entity, &ZombieBrain, &ZombieVariant, &Visibility, &mut ZombieMotion)>,
    mut transforms: Query<&mut Transform>,
    mut frame: Local<u32>,
) {
    let _span = crate::perf::span("zombie_motion");
    if !shaping.0 {
        return;
    }
    *frame = frame.wrapping_add(1);
    // A menu stops the game, but the clips still write their bones: the pose is shown over them.
    let dt = if settings::playing(screen) { time.delta_secs().min(MAX_STEP_SECONDS) } else { 0.0 };
    let scoped = player.aim.blend() > 0.02 && matches!(player.armory.equipped(), Held::Gun(kind) if kind.class().scoped());
    let strides: Vec<_> = zombies.iter().map(|(_, brain, variant, _, motion)| (brain.0.position, motion.figure.motion.cycle, MotionMix::tempo(&variant.0))).collect();
    for ((entity, brain, variant, visibility, mut motion), hurry) in zombies.iter_mut().zip(out_of_step(&strides)) {
        let motion = &mut *motion;
        let at = brain.0.position;
        let z_feet = brain.0.feet;
        let doing = Doing { water: arena.0.water_depth(at, z_feet), ..Doing::from(&brain.0) };
        motion.figure.motion.hurry(hurry, dt);
        if *visibility == Visibility::Hidden {
            motion.figure.update_unseen(&doing, &variant.0, dt);
            continue;
        }
        let near = scoped || brain.0.position.distance(player.body.position) < NEAR;
        // Task 8: beyond 26 m, update bone poses every second frame (when not scoped).
        if !near && (*frame + (entity.index() & 1)) & 1 == 1 {
            continue;
        }
        let step_dt = if near { dt } else { (dt * 2.0).min(MAX_STEP_SECONDS * 2.0) };
        let floor = |at: Ground| arena.0.top_under(at, z_feet);
        motion.figure.update(&doing, &variant.0, &floor, near, step_dt);
        let Some(shape) = motion.figure.shape() else {
            continue;
        };
        let globals = shape.globals().map(|bone| (Quat::from_array(bone.rotation.to_array()), Vec3::from_array(bone.position.to_array())));
        let limbs = brain.0.limbs();
        for (i, (bone, (turn, at))) in motion.bones.iter().zip(globals).enumerate() {
            let Some(bone) = bone else {
                continue;
            };
            let Ok(mut transform) = transforms.get_mut(bone.entity) else {
                continue;
            };
            let above = bone.above.map_or(Quat::IDENTITY, |p| globals[p].0.inverse());
            transform.rotation = (bone.from_parent * above * turn * bone.rest).normalize();
            transform.scale = if limbs.is_bone_hidden(WALKER.bones[i].name) {
                Vec3::ZERO
            } else {
                Vec3::ONE
            };
            if let Some(place) = &bone.place {
                transform.translation = place.transform_point3(at);
            }
        }
        if let Ok(mut model) = transforms.get_mut(motion.model) {
            // The body eases over a step that `place_zombies` takes at once.
            let lag = motion.figure.height().map_or(0.0, |height| height - floor(brain.0.position));
            model.rotation = Quat::from_rotation_y(PI);
            model.translation = Vec3::Y * lag;
        }
    }
}

pub struct ZombieMotionPlugin;

impl Plugin for ZombieMotionPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Update, attach.after(zombies::attach_animation))
            .add_systems(PostUpdate, pose.after(animate_targets).before(TransformSystem::TransformPropagate));
    }
}
