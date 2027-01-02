//! What only the crawler, screamer, bloater and riot zombie do. The rules are in `zs_core`
//! (`crawl`, `special`); this file shows them: it poses the crawler's bones, lands its grabs,
//! sounds the screamer's call and wakes the others, bursts bloaters and rings the riot armour.

use bevy::prelude::*;
use zs_core::attack::swing_at;
use zs_core::crawl::{BONES, CrawlBody, CrawlInput, GUT_BONES, GUT_POINTS, STRANDS, finger_turn, grab_lands, leg_spot};
use zs_core::hit::Part;
use zs_core::special::blast_player;
use zs_core::variation::CRAWLER_ONELEG_BODY;
use zs_core::zombie::FALL_SECONDS;
use zs_core::{Archetype, Arena, Side, Vec2 as Ground, ZombieState};

use crate::blood::Splash;
use crate::fx::{Burst, ROAD_LIFT, Stuff};
use crate::player::Player;
use crate::player_health::PlayerHealthRes;
use crate::settings::playing;
use crate::shared::{ArenaRes, MAX_STEP_SECONDS};
use crate::vehicles::Driving;
use crate::zombie_motion::{self, OwnPose};
use crate::zombies::{self, HitSkeleton, RagdollBody, ZombieBrain, ZombieVariant};

/// Health one grab at the leg takes off the player.
const GRAB_DAMAGE: f32 = 9.0;
/// How much of its distance a scream keeps: at 0.15, forty metres off sounds like six.
const SCREAM_CARRIES: f32 = 0.15;
const BURST_CARRIES: f32 = 0.4;

pub struct SpecialZombiesPlugin;

impl Plugin for SpecialZombiesPlugin {
    fn build(&self, app: &mut App) {
        app.add_event::<ArmourHit>()
            .add_systems(Startup, load_sounds)
            .add_systems(
                Update,
                (dress, bind, (crawl, scream, burst, ring_armour).chain().after(zombies::place_zombies).before(zombies::attach_animation).before(crate::fx::throw_pieces))
                    .run_if(playing),
            )
            .add_systems(
                PostUpdate,
                (pose_crawlers, pose_spiders, pose_hand_walkers, pose_upright)
                    .after(zombie_motion::pose)
                    .before(TransformSystem::TransformPropagate),
            );
    }
}

/// The riot zombie's armour stopped a round here.
#[derive(Event, Clone, Copy)]
pub struct ArmourHit(pub Vec3);

#[derive(Resource)]
struct Sounds {
    scream: [Handle<AudioSource>; 2],
    burst: [Handle<AudioSource>; 2],
    clank: [Handle<AudioSource>; 3],
    fall: Handle<AudioSource>,
}

fn load_sounds(mut commands: Commands, assets: Res<AssetServer>) {
    let clip = |name: String| assets.load(format!("audio/zombie_special/{name}.ogg"));
    commands.insert_resource(Sounds {
        scream: [1, 2].map(|n| clip(format!("scream_{n:02}"))),
        burst: [1, 2].map(|n| clip(format!("bloater_burst_{n:02}"))),
        clank: [1, 2, 3].map(|n| clip(format!("armour_clank_{n:02}"))),
        fall: clip("armour_fall".into()),
    });
}

fn heard(clip: &Handle<AudioSource>, at: Vec3, carries: f32, speed: f32) -> impl Bundle {
    (
        AudioPlayer::new(clip.clone()),
        PlaybackSettings::DESPAWN
            .with_spatial(true)
            .with_spatial_scale(bevy::audio::SpatialScale::new(carries))
            .with_speed(speed),
        Transform::from_translation(at),
    )
}

/// On a crawler: its body (`zs_core::crawl`) and the bones that show it. It has no ragdoll and
/// plays no clip; everything it does is worked out here.
#[derive(Component)]
pub struct Crawler {
    pub body: CrawlBody,
    bones: Option<CrawlerBones>,
    /// Seconds into its attack last frame.
    attacking: f32,
    /// True for `CRAWLER_ONELEG_BODY`: left leg bones carry guts, right leg stays intact and drags.
    one_leg: bool,
}

struct CrawlerBones {
    turned: [Entity; BONES.len()],
    guts: [[Entity; GUT_POINTS]; STRANDS],
}

/// Mixamo bone handles shared by procedural special rigs (`SpiderCrawler` and `HandWalker`).
struct ProcRigBones {
    hips: Entity,
    spine: Entity,
    spine1: Entity,
    spine2: Entity,
    neck: Entity,
    head: Entity,
    left_arm: Entity,
    left_fore: Entity,
    left_hand: Entity,
    right_arm: Entity,
    right_fore: Entity,
    right_hand: Entity,
    left_up_leg: Entity,
    left_leg: Entity,
    left_foot: Entity,
    right_up_leg: Entity,
    right_leg: Entity,
    right_foot: Entity,
}

impl ProcRigBones {
    fn find_all(find: &impl Fn(&str) -> Option<Entity>) -> Option<Self> {
        Some(Self {
            hips: find("Hips")?,
            spine: find("Spine")?,
            spine1: find("Spine1")?,
            spine2: find("Spine2")?,
            neck: find("Neck")?,
            head: find("Head")?,
            left_arm: find("LeftArm")?,
            left_fore: find("LeftForeArm")?,
            left_hand: find("LeftHand")?,
            right_arm: find("RightArm")?,
            right_fore: find("RightForeArm")?,
            right_hand: find("RightHand")?,
            left_up_leg: find("LeftUpLeg")?,
            left_leg: find("LeftLeg")?,
            left_foot: find("LeftFoot")?,
            right_up_leg: find("RightUpLeg")?,
            right_leg: find("RightLeg")?,
            right_foot: find("RightFoot")?,
        })
    }
}

/// Four-legged arachnid crawler driven procedurally (replaces clip animation and ragdoll).
#[derive(Component)]
pub struct SpiderCrawler {
    phase: f32,
    dead_for: f32,
    seed: u32,
    bones: Option<ProcRigBones>,
}

impl SpiderCrawler {
    fn new(seed: u32) -> Self {
        Self {
            phase: (seed & 0xff) as f32 / 255.0 * std::f32::consts::TAU,
            dead_for: 0.0,
            seed,
            bones: None,
        }
    }
}

/// Giant-hand knuckle-walker with intact legs trailing off the ground behind its hips.
#[derive(Component)]
pub struct HandWalker {
    phase: f32,
    dead_for: f32,
    seed: u32,
    bones: Option<ProcRigBones>,
}

impl HandWalker {
    fn new(seed: u32) -> Self {
        Self {
            phase: (seed & 0xff) as f32 / 255.0 * std::f32::consts::TAU,
            dead_for: 0.0,
            seed,
            bones: None,
        }
    }
}

/// The bones the other three move on top of the shared walk.
#[derive(Component)]
struct Upright {
    kind: Archetype,
    /// Hips, spine, chest, neck, head, jaw.
    trunk: [Entity; 6],
    /// Left then right: upper arm, forearm, thigh.
    limbs: [[Entity; 3]; 2],
    /// Eased shares: into its scream, on its feet, into an attack. And how far its belly swings
    /// to its left.
    scream: f32,
    upright: f32,
    fight: f32,
    sway: f32,
    calls: u32,
    voice: Option<Entity>,
    fell: Option<f32>,
}

/// The floor as it is drawn: a road lies a little over the land it crosses.
pub fn drawn_floor(arena: &Arena, at: Ground) -> f32 {
    let (floor, land) = (arena.floor_at(at), arena.ground(at));
    if floor > land + 1e-3 || !crate::map::is_on() || !crate::grass::paved(at) {
        return floor;
    }
    // As `surface` in `tools/rebuild_roads.py`.
    [(0.5, 0.0), (-0.5, 0.0), (0.0, 0.5), (0.0, -0.5)]
        .into_iter()
        .fold(land, |top, (x, z)| top.max(arena.ground(at + Ground::new(x, z))))
        + ROAD_LIFT
}

fn dress(mut commands: Commands, arena: Res<ArenaRes>, new: Query<(Entity, &ZombieBrain, &ZombieVariant), Added<ZombieVariant>>) {
    for (zombie, brain, variant) in &new {
        match variant.0.archetype {
            Archetype::Crawler => {
                let floor = |at| drawn_floor(&arena.0, at);
                let body = CrawlBody::new(brain.0.position, brain.0.yaw, variant.0.scale, variant.0.attack_seed, &floor);
                let one_leg = variant.0.body == CRAWLER_ONELEG_BODY;
                // Without a `RagdollBody` the systems that pose a standing zombie pass it by.
                commands
                    .entity(zombie)
                    .remove::<RagdollBody>()
                    .insert((OwnPose, Crawler { body, bones: None, attacking: 0.0, one_leg }));
            }
            Archetype::Spider => {
                commands
                    .entity(zombie)
                    .remove::<RagdollBody>()
                    .insert((OwnPose, SpiderCrawler::new(variant.0.attack_seed)));
            }
            Archetype::Knuckle => {
                commands
                    .entity(zombie)
                    .remove::<RagdollBody>()
                    .insert((OwnPose, HandWalker::new(variant.0.attack_seed)));
            }
            _ => {}
        }
    }
}

/// Finds the bones once the model is there.
fn bind(
    mut commands: Commands,
    mut new: Query<
        (
            Entity,
            &ZombieVariant,
            &mut HitSkeleton,
            Option<&mut Crawler>,
            Option<&mut SpiderCrawler>,
            Option<&mut HandWalker>,
        ),
        Added<HitSkeleton>,
    >,
    children: Query<&Children>,
    names: Query<&Name>,
    players: Query<(), With<AnimationPlayer>>,
    mut transforms: Query<&mut Transform>,
) {
    for (zombie, variant, mut skeleton, crawler, spider, hand_walker) in &mut new {
        let find = |bone: &str| {
            children.iter_descendants(zombie).find(|e| {
                names.get(*e).is_ok_and(|n| n.as_str().strip_prefix("mixamorig:") == Some(bone))
            })
        };
        if let Some(mut crawler) = crawler {
            // Waist-torn crawlers have no legs (both carry guts). On the 1-legged crawler, only the
            // left leg carries guts; the intact right leg keeps its hit capsules.
            let one_leg = crawler.one_leg;
            skeleton.0.retain(|part| {
                if !matches!(part.part, Part::Thigh | Part::Calf | Part::Foot) {
                    return true;
                }
                one_leg && part.side == Side::Right
            });
            for bone in children.iter_descendants(zombie) {
                if players.contains(bone) {
                    commands.entity(bone).remove::<AnimationPlayer>();
                }
                let Some(name) = names.get(bone).ok().and_then(|n| n.as_str().strip_prefix("mixamorig:")) else {
                    continue;
                };
                let side = if name.starts_with("Left") { Side::Left } else { Side::Right };
                let joint = name.chars().last().and_then(|c| c.to_digit(10));
                if let Ok(mut transform) = transforms.get_mut(bone) {
                    transform.rotation = match joint {
                        Some(joint) if name.contains("Hand") => quat(finger_turn(side, joint as usize)),
                        _ => Quat::IDENTITY,
                    };
                }
            }
            let turned = BONES.map(find);
            let guts = ["Left", "Right"].map(|side| GUT_BONES.map(|bone| find(&format!("{side}{bone}"))));
            if turned.iter().chain(guts.iter().flatten()).all(Option::is_some) {
                crawler.bones = Some(CrawlerBones {
                    turned: turned.map(Option::unwrap),
                    guts: guts.map(|strand| strand.map(Option::unwrap)),
                });
            } else {
                error!("the crawler's model lacks bones");
            }
            continue;
        }
        if let Some(mut spider) = spider {
            strip_anim_and_reset_bones(&mut commands, zombie, &children, &names, &players, &mut transforms, false);
            match ProcRigBones::find_all(&find) {
                Some(bones) => spider.bones = Some(bones),
                None => error!("the spider's model lacks bones"),
            }
            continue;
        }
        if let Some(mut hand_walker) = hand_walker {
            strip_anim_and_reset_bones(&mut commands, zombie, &children, &names, &players, &mut transforms, true);
            match ProcRigBones::find_all(&find) {
                Some(bones) => hand_walker.bones = Some(bones),
                None => error!("the knuckle's model lacks bones"),
            }
            continue;
        }
        let kind = variant.0.archetype;
        if !matches!(kind, Archetype::Screamer | Archetype::Bloater | Archetype::Riot) {
            continue;
        }
        let trunk = ["Hips", "Spine", "Spine2", "Neck", "Head", "Jaw"].map(find);
        let limbs = ["Left", "Right"].map(|side| ["Arm", "ForeArm", "UpLeg"].map(|bone| find(&format!("{side}{bone}"))));
        if trunk.iter().chain(limbs.iter().flatten()).any(Option::is_none) {
            error!("the {kind:?}'s model lacks bones");
            continue;
        }
        commands.entity(zombie).insert(Upright {
            kind,
            trunk: trunk.map(Option::unwrap),
            limbs: limbs.map(|side| side.map(Option::unwrap)),
            scream: 0.0,
            upright: 1.0,
            fight: 0.0,
            sway: 0.0,
            calls: 0,
            voice: None,
            fell: None,
        });
    }
}

fn vec3(v: zs_core::Vec3) -> Vec3 {
    Vec3::from_array(v.to_array())
}

fn quat(q: zs_core::Quat) -> Quat {
    Quat::from_array(q.to_array())
}

/// Drags every crawler along and lands its grabs.
fn crawl(
    time: Res<Time>,
    arena: Res<ArenaRes>,
    driving: Res<Driving>,
    mut health: ResMut<PlayerHealthRes>,
    player: Single<(&Player, &Transform)>,
    mut crawlers: Query<(&ZombieBrain, &ZombieVariant, &mut Crawler)>,
) {
    let dt = time.delta_secs().min(MAX_STEP_SECONDS);
    let (you, feet) = (player.0.body.position, player.1.translation.y);
    for (brain, variant, mut crawler) in &mut crawlers {
        let zombie = &brain.0;
        let grabbing = zombie.state == ZombieState::Attack && !zombie.is_dead() && !zombie.is_reeling();
        let now = if grabbing { zombie.state_time() } else { 0.0 };
        let leg = leg_spot(zombie.position, you, feet);
        let input = CrawlInput {
            position: zombie.position,
            yaw: zombie.yaw,
            velocity: zombie.velocity,
            grab: grabbing.then_some((now, leg)),
            reactions: zombie.reactions(),
            dead: zombie.is_dead().then(|| zombie.fall_direction()),
            carriage: variant.0.carriage,
        };
        let floor = |at| drawn_floor(&arena.0, at);
        crawler.body.step(&input, &floor, dt);
        let before = if now < crawler.attacking { 0.0 } else { crawler.attacking };
        // Only if the hand really closed on the leg, and no car keeps it off.
        if grabbing && grab_lands(before, now) && crawler.body.has_hold_of(leg) && !driving.covered() {
            health.0.take(GRAB_DAMAGE, zombie.position - you);
        }
        crawler.attacking = now;
    }
}

fn strip_anim_and_reset_bones(
    commands: &mut Commands,
    zombie: Entity,
    children: &Query<&Children>,
    names: &Query<&Name>,
    players: &Query<(), With<AnimationPlayer>>,
    transforms: &mut Query<&mut Transform>,
    curl_hands: bool,
) {
    for bone in children.iter_descendants(zombie) {
        if players.contains(bone) {
            commands.entity(bone).remove::<AnimationPlayer>();
        }
        let Some(name) = names.get(bone).ok().and_then(|n| n.as_str().strip_prefix("mixamorig:")) else {
            continue;
        };
        let side = if name.starts_with("Left") { Side::Left } else { Side::Right };
        let joint = name.chars().last().and_then(|c| c.to_digit(10));
        if let Ok(mut transform) = transforms.get_mut(bone) {
            transform.rotation = match joint {
                Some(joint) if curl_hands && name.contains("Hand") => quat(finger_turn(side, joint as usize)),
                _ => Quat::IDENTITY,
            };
        }
    }
}

/// Points a Mixamo limb bone (whose rest axis points along `-Y`) toward `target_dir` in model space.
fn aim_limb(parent_world: Quat, target_dir: Vec3) -> Quat {
    let local_dir = (parent_world.inverse() * target_dir.normalize_or(Vec3::NEG_Y))
        .normalize_or(Vec3::NEG_Y);
    Quat::from_rotation_arc(Vec3::NEG_Y, local_dir)
}

fn smoothstep01(x: f32) -> f32 {
    let t = x.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Procedural low-profile 4-legged arachnid skitter gait for `Archetype::Spider`.
fn pose_spiders(
    time: Res<Time>,
    arena: Res<ArenaRes>,
    mut spiders: Query<(&mut SpiderCrawler, &ZombieBrain, &ZombieVariant, &Visibility)>,
    mut transforms: Query<&mut Transform>,
) {
    let dt = time.delta_secs().min(MAX_STEP_SECONDS);
    let now = time.elapsed_secs();
    for (mut spider, brain, variant, visibility) in &mut spiders {
        let zombie = &brain.0;
        let dead = zombie.is_dead();
        if dead {
            spider.dead_for += dt;
        } else {
            spider.dead_for = 0.0;
        }
        let speed = if dead { 0.0 } else { zombie.velocity.length().max(0.0) };
        let moving = (speed / 0.6).clamp(0.0, 1.0);
        spider.phase += speed * dt * 5.2 + (1.0 - moving) * dt * 1.4;
        let Some(bones) = spider.bones.as_ref().filter(|_| *visibility != Visibility::Hidden) else {
            continue;
        };

        let death = smoothstep01(spider.dead_for / 0.45);
        let attacking = !dead && zombie.state == ZombieState::Attack;
        let atk_phase = if attacking { zombie.state_time() * 14.0 } else { 0.0 };
        let lunge = if attacking { atk_phase.sin().max(0.0) } else { 0.0 };
        let breath = (now * 3.1 + (spider.seed & 0xff) as f32 * 0.05).sin() * (1.0 - death);
        let p = spider.phase;

        let at = zombie.position;
        let lift = (drawn_floor(&arena.0, at) - arena.0.floor_at(at)) / variant.0.scale;
        let hip_y = 0.44 * (1.0 - death) + 0.14 * death + 0.018 * (p * 2.0).sin() * moving + 0.01 * breath;

        // Horizontal arachnid spine pitched ~1.35 rad forward; settles flatter when dead.
        let body_pitch = 1.35 * (1.0 - death) + 1.50 * death + 0.06 * lunge;
        let body_roll = (0.10 * p.sin() * moving) * (1.0 - death);
        let body_yaw = (0.08 * (p * 0.5).cos() * moving) * (1.0 - death);
        let hips_rot = Quat::from_euler(EulerRot::XYZ, body_pitch, body_yaw, body_roll);
        let spine_rot = Quat::from_rotation_x(0.04 * (1.0 - death) + 0.03 * breath);
        let spine1_rot = Quat::from_rotation_x(0.03 * (1.0 - death));
        let spine2_rot = Quat::from_rotation_x(-0.04 * (1.0 - death) + 0.08 * lunge);
        let chest_world = hips_rot * spine_rot * spine1_rot * spine2_rot;

        // Crane neck and head upward (-1.05 rad total) so the spider glares forward along +Z.
        let twitch = (now * 9.5 + (spider.seed as f32) * 0.13).sin() * 0.06 * (1.0 - death);
        let neck_rot = Quat::from_euler(EulerRot::XYZ, -0.50 * (1.0 - death) + 0.25 * lunge, twitch, 0.0);
        let head_rot = Quat::from_euler(EulerRot::XYZ, -0.55 * (1.0 - death) - 0.15 * lunge, -twitch * 0.8, 0.06 * p.cos() * moving * (1.0 - death));

        // Diagonal 4-legged skitter: LeftArm/RightUpLeg pair against RightArm/LeftUpLeg.
        let fl = p.sin() * moving;
        let fl_lift = p.cos().max(0.0) * moving;
        let fr = (p + std::f32::consts::PI).sin() * moving;
        let fr_lift = (p + std::f32::consts::PI).cos().max(0.0) * moving;
        let rl = (p + std::f32::consts::PI + 0.18).sin() * moving;
        let rl_lift = (p + std::f32::consts::PI + 0.18).cos().max(0.0) * moving;
        let rr = (p + 0.18).sin() * moving;
        let rr_lift = (p + 0.18).cos().max(0.0) * moving;

        // Front spider legs (arms): splayed outward ±0.85..1.0 rad with sharply bent spider elbows.
        let arm_pose = |side: f32, swing: f32, lift_leg: f32, strike: f32| {
            let femur_dir = if dead {
                Vec3::new(side * 0.92, -0.18, 0.34).lerp(Vec3::new(side * 0.96, -0.05, 0.25), death)
            } else {
                Vec3::new(
                    side * (0.86 + 0.08 * lift_leg),
                    0.26 + 0.28 * lift_leg + 0.30 * strike,
                    0.42 + 0.48 * swing + 0.55 * strike,
                )
            };
            let tibia_dir = if dead {
                Vec3::new(side * 0.40, -0.88, 0.22).lerp(Vec3::new(side * 0.85, -0.35, 0.38), death)
            } else {
                Vec3::new(
                    side * (0.30 + 0.08 * strike),
                    -0.94 + 0.24 * lift_leg + 0.35 * strike,
                    0.24 + 0.32 * swing + 0.55 * strike,
                )
            };
            let upper = aim_limb(chest_world, femur_dir);
            let upper_world = chest_world * upper;
            let fore = aim_limb(upper_world, tibia_dir);
            let hand = Quat::from_rotation_x(-0.35 * (1.0 - death));
            (upper, fore, hand)
        };
        let (l_arm, l_fore, l_hand) = arm_pose(1.0, fl, fl_lift, lunge);
        let (r_arm, r_fore, r_hand) = arm_pose(-1.0, fr, fr_lift, lunge * (0.85 + 0.15 * atk_phase.cos()));

        // Rear spider legs (legs): splayed wide ±0.85..0.95 rad with high bent knees dropping to floor.
        let leg_pose = |side: f32, swing: f32, lift_leg: f32| {
            let thigh_dir = if dead {
                Vec3::new(side * 0.88, -0.15, -0.44).lerp(Vec3::new(side * 0.94, -0.05, -0.32), death)
            } else {
                Vec3::new(
                    side * (0.86 + 0.08 * lift_leg),
                    0.22 + 0.24 * lift_leg,
                    -0.38 + 0.46 * swing,
                )
            };
            let shin_dir = if dead {
                Vec3::new(side * 0.36, -0.90, -0.22).lerp(Vec3::new(side * 0.84, -0.35, -0.40), death)
            } else {
                Vec3::new(
                    side * 0.28,
                    -0.96 + 0.20 * lift_leg,
                    -0.16 + 0.28 * swing,
                )
            };
            let up_leg = aim_limb(hips_rot, thigh_dir);
            let up_world = hips_rot * up_leg;
            let leg = aim_limb(up_world, shin_dir);
            let foot = Quat::from_rotation_x(0.45 * (1.0 - death));
            (up_leg, leg, foot)
        };
        let (l_up_leg, l_leg, l_foot) = leg_pose(1.0, rl, rl_lift);
        let (r_up_leg, r_leg, r_foot) = leg_pose(-1.0, rr, rr_lift);

        if let Ok(mut hips) = transforms.get_mut(bones.hips) {
            hips.translation = Vec3::new(0.0, hip_y + lift, 0.04 * lunge);
            hips.rotation = hips_rot;
        }
        for (bone, rot) in [
            (bones.spine, spine_rot),
            (bones.spine1, spine1_rot),
            (bones.spine2, spine2_rot),
            (bones.neck, neck_rot),
            (bones.head, head_rot),
            (bones.left_arm, l_arm),
            (bones.left_fore, l_fore),
            (bones.left_hand, l_hand),
            (bones.right_arm, r_arm),
            (bones.right_fore, r_fore),
            (bones.right_hand, r_hand),
            (bones.left_up_leg, l_up_leg),
            (bones.left_leg, l_leg),
            (bones.left_foot, l_foot),
            (bones.right_up_leg, r_up_leg),
            (bones.right_leg, r_leg),
            (bones.right_foot, r_foot),
        ] {
            if let Ok(mut t) = transforms.get_mut(bone) {
                t.rotation = rot;
            }
        }
    }
}

/// Procedural gorilla/inverted hand-walking gait for `Archetype::Knuckle`.
/// Both massive arms bear all weight and stride beneath the shoulders while BOTH intact legs
/// are lifted clear of the floor and trail/dangle rhythmically behind the hips.
fn pose_hand_walkers(
    time: Res<Time>,
    arena: Res<ArenaRes>,
    mut walkers: Query<(&mut HandWalker, &ZombieBrain, &ZombieVariant, &Visibility)>,
    mut transforms: Query<&mut Transform>,
) {
    let dt = time.delta_secs().min(MAX_STEP_SECONDS);
    let now = time.elapsed_secs();
    for (mut walker, brain, variant, visibility) in &mut walkers {
        let zombie = &brain.0;
        let dead = zombie.is_dead();
        if dead {
            walker.dead_for += dt;
        } else {
            walker.dead_for = 0.0;
        }
        let speed = if dead { 0.0 } else { zombie.velocity.length().max(0.0) };
        let moving = (speed / 0.5).clamp(0.0, 1.0);
        walker.phase += speed * dt * 2.6 + (1.0 - moving) * dt * 0.85;
        let Some(bones) = walker.bones.as_ref().filter(|_| *visibility != Visibility::Hidden) else {
            continue;
        };

        let death = smoothstep01(walker.dead_for / 0.55);
        let attacking = !dead && zombie.state == ZombieState::Attack;
        let atk_t = if attacking { zombie.state_time() * 5.6 } else { 0.0 };
        let smash_wind = if attacking { (atk_t.sin()).max(0.0) } else { 0.0 };
        let smash_slam = if attacking { (-atk_t.sin()).max(0.0) } else { 0.0 };
        let breath = (now * 2.2 + (walker.seed & 0xff) as f32 * 0.07).sin() * (1.0 - death);
        let p = walker.phase;

        let at = zombie.position;
        let lift = (drawn_floor(&arena.0, at) - arena.0.floor_at(at)) / variant.0.scale;
        let hip_y = 0.62 * (1.0 - death)
            + 0.18 * death
            + (0.04 * (p * 2.0).sin().abs() * moving + 0.015 * breath) * (1.0 - death);

        // Steeply pitched torso (~1.18 rad) so shoulders hang directly above the giant striding hands.
        let body_pitch = 1.18 * (1.0 - death) + 1.50 * death - 0.34 * smash_wind + 0.22 * smash_slam;
        let body_roll = (0.18 * p.sin() * moving) * (1.0 - death);
        let body_yaw = (-0.12 * p.sin() * moving) * (1.0 - death);
        let hips_rot = Quat::from_euler(EulerRot::XYZ, body_pitch, body_yaw, body_roll);
        let spine_rot = Quat::from_euler(EulerRot::XYZ, 0.06 * (1.0 - death), 0.06 * p.sin() * moving, 0.0);
        let spine1_rot = Quat::from_rotation_x(0.05 * (1.0 - death));
        let spine2_rot = Quat::from_euler(EulerRot::XYZ, -0.06 * (1.0 - death) - 0.12 * smash_wind, 0.08 * p.sin() * moving, -0.08 * p.sin() * moving);
        let chest_world = hips_rot * spine_rot * spine1_rot * spine2_rot;

        let neck_rot = Quat::from_rotation_x(-0.48 * (1.0 - death));
        let head_rot = Quat::from_euler(EulerRot::XYZ, -0.52 * (1.0 - death) + 0.10 * smash_slam, 0.08 * p.cos() * moving * (1.0 - death), 0.0);

        // Both massive arms reach straight down beneath the shoulders and stride powerfully forward/back.
        let arm_stride = |side: f32, phase_offset: f32, smash_weight: f32| {
            let s = (p + phase_offset).sin() * moving;
            let l = (p + phase_offset).cos().max(0.0) * moving;
            let upper_dir = if dead {
                Vec3::new(side * 0.55, -0.32, 0.76).lerp(Vec3::new(side * 0.80, -0.08, 0.58), death)
            } else if attacking {
                Vec3::new(
                    side * (0.28 + 0.14 * smash_wind),
                    -0.35 + 1.25 * smash_wind * smash_weight - 0.45 * smash_slam,
                    0.55 - 0.18 * smash_wind + 0.42 * smash_slam,
                )
            } else {
                Vec3::new(
                    side * (0.24 + 0.06 * l),
                    -0.90 + 0.18 * l,
                    0.34 * s,
                )
            };
            let fore_dir = if dead {
                Vec3::new(side * 0.35, -0.20, 0.90).lerp(Vec3::new(side * 0.65, -0.05, 0.75), death)
            } else if attacking {
                Vec3::new(
                    side * 0.22,
                    -0.55 + 1.15 * smash_wind * smash_weight - 0.40 * smash_slam,
                    0.72 + 0.28 * smash_slam,
                )
            } else {
                Vec3::new(
                    side * 0.16,
                    -0.95 + 0.12 * l,
                    0.18 + 0.32 * s,
                )
            };
            let upper = aim_limb(chest_world, upper_dir);
            let upper_world = chest_world * upper;
            let fore = aim_limb(upper_world, fore_dir);
            let hand = Quat::from_rotation_x(-0.32 * (1.0 - death));
            (upper, fore, hand)
        };
        let (l_arm, l_fore, l_hand) = arm_stride(1.0, 0.0, 1.0);
        let (r_arm, r_fore, r_hand) = arm_stride(-1.0, std::f32::consts::PI, 0.85);

        // BOTH intact legs are lifted off the floor, trailing backward (-0.45 rad) with bent knees
        // (0.95 rad) and swaying/kicking out-of-phase with the heavy hand strides.
        let trail_leg = |side: f32, phase_offset: f32| {
            let kick = (p + phase_offset).sin() * (0.4 + 0.6 * moving) * (1.0 - death);
            let sway = (p + phase_offset + 0.7).cos() * (0.25 + 0.75 * moving) * (1.0 - death);
            let up_rot = Quat::from_euler(
                EulerRot::XYZ,
                (-0.45 + 0.24 * kick) * (1.0 - death) - 0.08 * death,
                side * 0.08 * (1.0 - death),
                side * (0.14 + 0.10 * sway) * (1.0 - death),
            );
            let knee_rot = Quat::from_rotation_x(
                (0.95 + 0.26 * sway) * (1.0 - death) + 0.15 * death,
            );
            let foot_rot = Quat::from_rotation_x(0.45 * (1.0 - death) + 0.20 * kick);
            (up_rot, knee_rot, foot_rot)
        };
        let (l_up_leg, l_leg, l_foot) = trail_leg(1.0, std::f32::consts::PI);
        let (r_up_leg, r_leg, r_foot) = trail_leg(-1.0, 0.0);

        if let Ok(mut hips) = transforms.get_mut(bones.hips) {
            hips.translation = Vec3::new(0.0, hip_y + lift, 0.0);
            hips.rotation = hips_rot;
        }
        for (bone, rot) in [
            (bones.spine, spine_rot),
            (bones.spine1, spine1_rot),
            (bones.spine2, spine2_rot),
            (bones.neck, neck_rot),
            (bones.head, head_rot),
            (bones.left_arm, l_arm),
            (bones.left_fore, l_fore),
            (bones.left_hand, l_hand),
            (bones.right_arm, r_arm),
            (bones.right_fore, r_fore),
            (bones.right_hand, r_hand),
            (bones.left_up_leg, l_up_leg),
            (bones.left_leg, l_leg),
            (bones.left_foot, l_foot),
            (bones.right_up_leg, r_up_leg),
            (bones.right_leg, r_leg),
            (bones.right_foot, r_foot),
        ] {
            if let Ok(mut t) = transforms.get_mut(bone) {
                t.rotation = rot;
            }
        }
    }
}

fn pose_crawlers(
    time: Res<Time>,
    arena: Res<ArenaRes>,
    crawlers: Query<(&Crawler, &ZombieBrain, &ZombieVariant, &Visibility)>,
    mut transforms: Query<&mut Transform>,
) {
    for (crawler, brain, variant, visibility) in &crawlers {
        let Some(bones) = crawler.bones.as_ref().filter(|_| *visibility != Visibility::Hidden) else {
            continue;
        };
        let pose = crawler.body.pose();
        for (bone, turn) in bones.turned.iter().zip(pose.turns) {
            if let Ok(mut transform) = transforms.get_mut(*bone) {
                transform.rotation = quat(turn);
            }
        }
        if let Ok(mut hips) = transforms.get_mut(bones.turned[0]) {
            // The model stands on the land; the crawl was worked out on what is drawn.
            let at = brain.0.position;
            let lift = (drawn_floor(&arena.0, at) - arena.0.floor_at(at)) / variant.0.scale;
            hips.translation = vec3(pose.hips) + Vec3::Y * lift;
        }
        if crawler.one_leg {
            // Left leg bones carry the single spilled-guts strand.
            for (bone, (turn, shift)) in bones.guts[0].iter().zip(pose.guts[0]) {
                if let Ok(mut transform) = transforms.get_mut(*bone) {
                    transform.rotation = quat(turn);
                    transform.translation = vec3(shift);
                }
            }
            // Right leg stays intact and drags limp behind the hips (keeping its rest translations).
            let dead = brain.0.is_dead();
            let along_y = (quat(pose.turns[0]) * Vec3::Y).y;
            let level_pitch = along_y.clamp(-0.8, 0.8).asin();
            let moving = if dead { 0.0 } else { (brain.0.velocity.length() / 0.5).clamp(0.0, 1.0) };
            let phase = time.elapsed_secs() * 3.8 + variant.0.phase * std::f32::consts::TAU;
            let haul = phase.sin() * moving;
            let knee_haul = (phase - 0.9).sin() * moving;
            let [up_leg, leg, foot, toe, toe_end] = bones.guts[1];
            let right_turns = [
                (
                    up_leg,
                    Quat::from_rotation_z(-0.08 - 0.06 * haul)
                        * Quat::from_rotation_x(level_pitch - 0.04 + 0.04 * haul)
                        * Quat::from_rotation_y(-0.18),
                ),
                (leg, Quat::from_rotation_x((if dead { 0.08 } else { 0.22 }) + 0.08 * knee_haul)),
                (foot, Quat::from_rotation_x(0.68 - 0.06 * knee_haul) * Quat::from_rotation_y(-0.16)),
                (toe, Quat::from_rotation_x(0.18)),
                (toe_end, Quat::IDENTITY),
            ];
            for (bone, turn) in right_turns {
                if let Ok(mut transform) = transforms.get_mut(bone) {
                    transform.rotation = turn;
                }
            }
        } else {
            for (strand, points) in bones.guts.iter().zip(pose.guts) {
                for (bone, (turn, shift)) in strand.iter().zip(points) {
                    if let Ok(mut transform) = transforms.get_mut(*bone) {
                        transform.rotation = quat(turn);
                        transform.translation = vec3(shift);
                    }
                }
            }
        }
    }
}

/// When a scream leaves a screamer's mouth, every zombie in range comes. Stop the screamer and the
/// sound stops with it.
fn scream(
    mut commands: Commands,
    sounds: Res<Sounds>,
    mut screamers: Query<(Entity, &mut Upright)>,
    mut zombies: Query<(Entity, &mut ZombieBrain)>,
) {
    for (screamer, mut upright) in &mut screamers {
        let Ok((_, brain)) = zombies.get(screamer) else { continue };
        let (scream, at) = (*brain.0.scream(), brain.0.position);
        if !scream.is_loud()
            && let Some(voice) = upright.voice.take()
        {
            commands.entity(voice).try_despawn();
        }
        if scream.calls() == upright.calls {
            continue;
        }
        upright.calls = scream.calls();
        let clip = &sounds.scream[scream.calls() as usize % 2];
        let voice = commands.spawn(heard(clip, Vec3::Y * 1.6, SCREAM_CARRIES, 1.0)).id();
        commands.entity(screamer).add_child(voice);
        upright.voice = Some(voice);
        for (other, mut brain) in &mut zombies {
            if other != screamer {
                brain.0.answer_scream(at);
            }
        }
    }
}

/// Bursts bloaters that have swollen as far as they go.
fn burst(
    mut commands: Commands,
    sounds: Res<Sounds>,
    arena: Res<ArenaRes>,
    driving: Res<Driving>,
    player: Single<&Player>,
    mut health: ResMut<PlayerHealthRes>,
    mut zombies: Query<(Entity, &mut ZombieBrain)>,
    mut bursts: EventWriter<Burst>,
    mut splashes: EventWriter<Splash>,
) {
    let blasts: Vec<(Entity, Ground, f32)> = zombies
        .iter()
        .filter(|(_, brain)| brain.0.has_burst())
        .map(|(entity, brain)| (entity, brain.0.position, brain.0.feet))
        .collect();
    for (n, &(bloater, at, b_feet)) in blasts.iter().enumerate() {
        let belly = Vec3::new(at.x, b_feet + 1.05, at.y);
        // Fills the shape of the body on the very frame it goes. 195 pieces: the phone draws 220.
        for (stuff, count, speed) in [(Stuff::Gib, 6, 3.6), (Stuff::Flesh, 11, 5.0), (Stuff::Blood, 13, 5.0), (Stuff::Mist, 9, 1.6)] {
            for (way, from) in [(Vec3::X, 0.0), (Vec3::NEG_X, 0.3), (Vec3::Z, -0.35), (Vec3::NEG_Z, -0.6), (Vec3::Y, 0.5)] {
                let burst = Burst::new(stuff, belly + way * 0.12 + Vec3::Y * from, (way + Vec3::Y * 0.5).normalize(), count, speed);
                bursts.write(burst.spread(0.26));
            }
        }
        splashes.write(Splash(belly));
        commands.spawn(heard(&sounds.burst[n % 2], belly, BURST_CARRIES, 1.0));
        for (other, mut brain) in &mut zombies {
            if other != bloater && !brain.0.is_dead() {
                brain.0.feel_blast(at, &arena.0);
            }
        }
        let you = player.body.position;
        let harm = blast_player(at.distance(you));
        if harm > 0.0 && !driving.covered() && arena.0.first_obstacle(at, you, b_feet + 1.05, player.body.height() + 1.0).is_none() {
            health.0.take(harm, at - you);
        }
        commands.entity(bloater).try_despawn();
    }
}

/// Clanks when armour stops a round, and once more when it crashes to the floor.
fn ring_armour(
    mut commands: Commands,
    time: Res<Time>,
    sounds: Res<Sounds>,
    mut hits: EventReader<ArmourHit>,
    mut riots: Query<(&ZombieBrain, &Transform, &mut Upright)>,
    mut next: Local<usize>,
) {
    for (brain, place, mut riot) in &mut riots {
        if riot.kind != Archetype::Riot || !brain.0.is_down() {
            riot.fell = None;
            continue;
        }
        let before = riot.fell.unwrap_or(0.0);
        let now = before + time.delta_secs();
        let lands = 0.8 * FALL_SECONDS;
        if before < lands && now >= lands {
            commands.spawn(heard(&sounds.fall, place.translation, 0.6, 1.0));
        }
        riot.fell = Some(now);
    }
    // A shotgun's pellets are one blow.
    for hit in hits.read().take(2) {
        *next += 1;
        commands.spawn(heard(&sounds.clank[*next % 3], hit.0, 0.6, 0.95 + 0.05 * (*next % 3) as f32));
    }
}

/// Lays what only these three do over the shared walk: the scream, the belly's swing and swell,
/// and the riot zombie's raised guard.
///
/// The clip writes every one of these bones afresh each frame, so turning them further is safe.
fn pose_upright(
    time: Res<Time>,
    mut zombies: Query<(&ZombieBrain, &ZombieVariant, &Visibility, &mut Upright)>,
    mut transforms: Query<&mut Transform>,
) {
    let dt = time.delta_secs().min(MAX_STEP_SECONDS);
    for (brain, variant, visibility, mut rig) in &mut zombies {
        let zombie = &brain.0;
        let standing = !zombie.is_down();
        let goal = if standing && zombie.scream().is_on() { 1.0 } else { 0.0 };
        rig.scream += (goal - rig.scream) * (1.0 - (-7.0 * dt).exp());
        // Eased, so nothing snaps when it falls, dies or strikes.
        let near = 1.0 - (-9.0 * dt).exp();
        rig.upright += (f32::from(u8::from(standing)) - rig.upright) * near;
        let fights = standing && zombie.state == ZombieState::Attack;
        rig.fight += (f32::from(u8::from(fights)) - rig.fight) * near;
        let (stand, fight) = (rig.upright, rig.fight);
        if *visibility == Visibility::Hidden {
            continue;
        }
        let [_, spine, chest, neck, head, jaw] = rig.trunk;
        let mut turn = |bone: Entity, pitch: f32, yaw: f32, roll: f32| {
            if let Ok(mut transform) = transforms.get_mut(bone) {
                transform.rotation = Quat::from_euler(EulerRot::XYZ, pitch, yaw, roll) * transform.rotation;
            }
        };
        match rig.kind {
            Archetype::Screamer => {
                let on = rig.scream;
                if on < 0.01 {
                    continue;
                }
                // Draws breath hunched over, then throws itself back.
                let loud = zombie.scream().is_loud();
                let breath = zombie.scream().wind_up();
                let back = if loud { 1.0 } else { (breath * 1.6 - 0.6).max(0.0) };
                let hunch = if loud { 0.0 } else { (breath * std::f32::consts::PI).sin() };
                let shake = if loud { (time.elapsed_secs() * 47.0).sin() * 0.035 } else { 0.0 };
                turn(spine, on * 0.30 * hunch, 0.0, shake);
                turn(chest, on * 0.20 * hunch, shake, 0.0);
                turn(jaw, on * 0.75 * back, 0.0, 0.0);
                // However it was bent, it ends up arched, face to the sky and arms flung out.
                let [left, right] = rig.limbs;
                for (bone, pitch, yaw, roll) in [
                    (spine, -0.42, 0.0, shake),
                    (chest, -0.62, shake, 0.0),
                    (neck, -0.38, 0.0, 0.0),
                    (head, -0.62, shake * 2.0, 0.0),
                    (left[0], 1.75, 0.0, 0.85),
                    (right[0], 1.75, 0.0, -0.85),
                    (left[1], -0.20, 0.0, shake * 2.0),
                    (right[1], -0.20, 0.0, shake * 2.0),
                ] {
                    if let Ok(mut transform) = transforms.get_mut(bone) {
                        let arched = Quat::from_euler(EulerRot::XYZ, pitch, yaw, roll);
                        transform.rotation = transform.rotation.slerp(arched, on * back * 0.9);
                    }
                }
            }
            Archetype::Bloater => {
                let swell = zombie.swell();
                if stand > 0.01 {
                    // The belly swings after the legs, a little late.
                    let [left, right] = rig.limbs.map(|[_, _, thigh]| {
                        transforms.get(thigh).map_or(0.0, |t| t.rotation.to_euler(EulerRot::XYZ).0)
                    });
                    let stride = (left - right).clamp(-1.0, 1.0);
                    rig.sway += (stride - rig.sway) * (1.0 - (-6.0 * dt).exp());
                    // Rears back and drives the belly in with each blow.
                    let (_, phase) = swing_at(&variant.0, zombie.state_time());
                    let belly = -0.30 * fight * (phase * std::f32::consts::TAU).sin();
                    let mut turn = |bone: Entity, pitch: f32, yaw: f32, roll: f32| {
                        if let Ok(mut transform) = transforms.get_mut(bone) {
                            transform.rotation = Quat::from_euler(EulerRot::XYZ, pitch, yaw, roll) * transform.rotation;
                        }
                    };
                    let sway = rig.sway * stand;
                    turn(spine, stand * (-0.36 + belly - 0.15 * swell), 0.10 * stride * stand, 0.16 * sway);
                    turn(chest, stand * (-0.10 - 0.2 * swell), -0.12 * stride * stand, -0.07 * sway);
                    turn(head, stand * (0.20 - 0.6 * swell), 0.0, 0.0);
                    for (side, [arm, ..]) in [1.0, -1.0].into_iter().zip(rig.limbs) {
                        // The arms have to go round it.
                        turn(arm, 0.0, 0.0, side * stand * (0.20 + 0.7 * swell));
                    }
                }
                // Breathing, and at the last stretched to bursting. The chest undoes the scale.
                let tremble = swell * (time.elapsed_secs() * 60.0).sin() * 0.02;
                let size = 1.0 + 0.012 * (time.elapsed_secs() * 1.9 + variant.0.phase * 6.0).sin() + 0.38 * swell * swell + tremble;
                if let Ok(mut transform) = transforms.get_mut(spine) {
                    transform.scale = Vec3::splat(size);
                }
                if let Ok(mut transform) = transforms.get_mut(chest) {
                    transform.scale = Vec3::splat(1.0 / size.powf(0.8));
                }
            }
            Archetype::Riot if stand > 0.01 => {
                // Its plates keep it upright; one forearm up as if it still held a shield, the arms wide
                // of the vest, or they would take the rounds it stops. To strike it bends like any other.
                let guard = stand * (1.0 - fight);
                // From the spine up: turning the hips would drag the planted feet round.
                turn(spine, -0.22 * guard, 0.10 * guard, 0.0);
                turn(chest, -0.24 * guard, 0.0, 0.0);
                turn(neck, -0.12 * guard, -0.05 * guard, 0.0);
                turn(head, -0.08 * guard, -0.05 * guard, 0.0);
                let [[left, left_fore, _], [right, right_fore, _]] = rig.limbs;
                turn(left, -0.35 * guard, 0.0, 0.42 * guard);
                turn(left_fore, -0.95 * guard, 0.15 * guard, 0.0);
                turn(right, 0.25 * guard, 0.0, -0.50 * guard);
                turn(right_fore, 0.10 * guard, 0.0, -0.10 * guard);
            }
            _ => {}
        }
    }
}
