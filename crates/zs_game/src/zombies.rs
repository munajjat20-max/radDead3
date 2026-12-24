//! Zombie bodies on screen, driven by the brains in `zs_core`.
//!
//! Each zombie is one of ten bodies from the Polyart pack (five men, five
//! women). The pack has a single walk clip, so the rest comes from code:
//!
//! * the clip's speed follows how fast the zombie really moves, and every
//!   zombie starts at a different point in it;
//! * a personality (lean, head tilt, arm height, limp) is added on top of the
//!   clip, and every bone is held inside its joint limit (`zs_core::skeleton`);
//! * every zombie has one of eight styles of idling, walking and running, and one of
//!   eight swings per attack, laid over the clip as joint turns (`zs_core::motion`);
//! * a knockdown turns the body into a ragdoll that falls, flops and gets back up;
//! * the material is tinted a little differently per zombie.

use std::f32::consts::{FRAC_PI_2, PI};
use std::time::Duration;

use bevy::animation::animate_targets;
use bevy::prelude::*;
use bevy::pbr::NotShadowCaster;
use bevy::render::primitives::Aabb;
use bevy::transform::TransformSystem;
use zs_core::attack::{attack_offset, swing_at};
use zs_core::hit::{Part, reaction_offset, root_flinch};
use zs_core::math::forward;
use zs_core::population::{Caps, Refill, crowd_for, next_kind};
use zs_core::skeleton::{Side, bone_of, limit, personality_offset};
use zs_core::variation::{CRAWLER_BODY, SPECIAL_BODY, TOTAL_BODIES};
use zs_core::{
    Archetype, AttackMix, BoneId, Held, MotionMix, Posture, Ragdoll, Rng, Stimuli, Variant, Vec2 as Ground,
    Zombie, ZombieState, Zone, crowd,
};

use crate::player::Player;
use crate::shared::{
    ArenaRes, CrowdConfigRes, JointShaping, MAX_STEP_SECONDS, NavRes, NoiseBus, ZombieConfigRes,
};

/// The ten bodies, in the order `Variant::body` picks them.
const BODY_FILES: [&str; 10] = [
    "models/zombies/zombie_male_a.glb",
    "models/zombies/zombie_male_b.glb",
    "models/zombies/zombie_male_c.glb",
    "models/zombies/zombie_male_d.glb",
    "models/zombies/zombie_male_e.glb",
    "models/zombies/zombie_female_a.glb",
    "models/zombies/zombie_female_b.glb",
    "models/zombies/zombie_female_c.glb",
    "models/zombies/zombie_female_d.glb",
    "models/zombies/zombie_female_e.glb",
];

/// The berserker's body: a lean low-poly zombie with its own skeleton and baked clips.
const BERSERKER_FILE: &str = "models/zombies/zombie_berserker.glb";
/// Which clips of that file are played (their order in the file).
const CLIP_WALK: usize = 0;
const CLIP_RUN: usize = 2;
const CLIP_IDLE: usize = 3;
const CLIP_ATTACK: usize = 14;
const CLIP_HURT_RIGHT: usize = 7;
const CLIP_HURT_LEFT: usize = 8;
const CLIP_HURT: usize = 9;
const CLIP_HURT_HEAD: usize = 11;
/// Every one of these clips but the walk and run is this long, in seconds.
const BERSERKER_CLIP_SECONDS: f32 = 1.67;
/// The attack clip's arms reach furthest half way through; a blow lands a little earlier in a
/// swing (`zs_core::attack::blow_lands`), so the clip runs this far ahead of it.
const BERSERKER_STRIKE_LEAD: f32 = 0.05;
/// How much the berserker's model is scaled, on top of the rolled size. The file is about
/// 1.6 m tall as it comes, so 1.0 is right; change it if it looks too big or small.
const BERSERKER_MODEL_SCALE: f32 = 1.0;
/// Ground speeds, in m/s, that the walk and run clips were made for: how fast the planted foot
/// slides back in them, measured in Blender.
const BERSERKER_WALK_CLIP_SPEED: f32 = 0.54;
const BERSERKER_RUN_CLIP_SPEED: f32 = 2.83;
/// Above this ground speed it runs instead of walking.
const BERSERKER_RUN_FROM: f32 = 1.2;
/// How long one clip takes to fade into the next.
const BERSERKER_FADE: Duration = Duration::from_millis(180);

/// How much `body`'s model is scaled before the rolled size.
fn model_scale(body: usize) -> f32 {
    if body == SPECIAL_BODY {
        BERSERKER_MODEL_SCALE
    } else {
        1.0
    }
}

/// The bodies of the kinds that have their own, from `CRAWLER_BODY` up.
const OWN_BODY_FILES: [&str; 4] = [
    "models/zombies/zombie_crawler.glb",
    "models/zombies/zombie_screamer.glb",
    "models/zombies/zombie_bloater.glb",
    "models/zombies/zombie_riot.glb",
];

/// The file that holds `body`.
fn body_file(body: usize) -> &'static str {
    let own = body.checked_sub(CRAWLER_BODY).and_then(|own| OWN_BODY_FILES.get(own));
    BODY_FILES.get(body).or(own).copied().unwrap_or(BERSERKER_FILE)
}

/// Where the test zombies start: x, z, yaw and kind. A mix, so a sprinter can run over a walker.
const SPAWNS: [(f32, f32, f32, Archetype); 8] = [
    (-15.0, -8.0, 0.0, Archetype::Walker),
    (9.75, -9.0, 0.0, Archetype::Sprinter),
    (-12.0, -15.0, 0.0, Archetype::Brute),
    (-9.0, -9.0, 0.0, Archetype::Limper),
    (-17.0, -13.0, 0.0, Archetype::Walker),
    (-6.0, -16.0, 0.0, Archetype::Sprinter),
    // Nearly blind, hears far: a thrown bottle draws it from across the room.
    (6.0, 14.0, 0.0, Archetype::Listener),
    // Inside the house (see `house.rs`), facing the doorway.
    (10.5, 16.5, 3.14, Archetype::Walker),
];

/// Seed for the zombie rolls, so the same room always has the same zombies.
const SEED: u32 = 2026;
/// How much of the walk clip is looped, in seconds. The legs move for the first 5.83 s
/// and then hold still to the end of the file, so the loop stops where they stop.
const CLIP_LOOP_SECONDS: f32 = 5.83;
/// The ground speed, in m/s, that the walk clip was made for.
///
/// Measured from the clip: while a foot is on the floor it slides back at about
/// 2.3 m/s. Zombies move at this speed times the clip speed, so the feet stay put.
pub const CLIP_GROUND_SPEED: f32 = 2.3;
/// Clip speed while a zombie stands still: the legs hold, the sway comes from the offsets.
const IDLE_CLIP_SPEED: f32 = 0.0;
/// Zombie joints are looser than a person's, by this factor.
const JOINT_LOOSENESS: f32 = 1.4;

/// The brain of one zombie.
#[derive(Component)]
pub struct ZombieBrain(pub Zombie);

/// The lamp over a zombie's head, coloured by its state.
#[derive(Component)]
pub struct ZombieLook {
    lamp: Entity,
}

/// Number shown on the debug text.
#[derive(Component)]
pub struct ZombieNumber(pub usize);

/// What this zombie rolled: body, size, lean, limp and so on.
#[derive(Component)]
pub struct ZombieVariant(pub Variant);

/// The child that holds the model. It is what tips over when the zombie falls.
#[derive(Component)]
pub struct ZombieModel;

/// How far into its attack pose a zombie is, from 0 to 1.
#[derive(Component, Default)]
pub struct AttackBlend(AttackMix);

/// Which movements a zombie is making and how far through its stride it is. `None` until its
/// first frame.
#[derive(Component, Default)]
pub struct MotionState(Option<MotionMix>);

/// A zombie that has been knocked over, while it lies there and gets back up.
#[derive(Component, Default)]
pub struct RagdollBody {
    sim: Option<Ragdoll>,
    /// How much of the pose is the ragdoll's: 1 while down and getting up, fading to 0 at the end.
    weight: f32,
    /// How far through getting up it is, from 0 to 1; `None` while it is down or standing.
    rising: Option<f32>,
}

/// One part of a zombie's body that a bullet can hit: the stretch between two bones.
pub struct HitCapsule {
    pub a: Entity,
    pub b: Entity,
    pub part: Part,
    pub side: Side,
}

/// On the zombie: every part of its body a bullet can hit, built from the bones.
#[derive(Component)]
pub struct HitSkeleton(pub Vec<HitCapsule>);

/// Joins a walker's bones into hit parts.
///
/// All ten bodies share one Mixamo-named skeleton (`tools/build_zombies.py`), so the bones are
/// found by name. Each part's thickness comes from `zs_core::hit::part_radii`.
fn build_hit_skeleton(
    animator: Entity,
    children: &Query<&Children>,
    names: &Query<&Name>,
) -> Vec<HitCapsule> {
    let find = |bone: String| {
        children.iter_descendants(animator).find(|&e| {
            names
                .get(e)
                .is_ok_and(|n| n.as_str().strip_prefix("mixamorig:") == Some(bone.as_str()))
        })
    };
    let mut parts = Vec::new();
    let mut join = |a: String, b: String, part: Part, side: Side| {
        if let (Some(a), Some(b)) = (find(a), find(b)) {
            parts.push(HitCapsule { a, b, part, side });
        }
    };
    for (a, b, part) in [
        ("Hips", "Spine", Part::Hips),
        ("Spine", "Spine2", Part::Belly),
        ("Spine2", "Neck", Part::Chest),
        ("Neck", "Head", Part::Neck),
        ("Head", "HeadTop_End", Part::Head),
    ] {
        join(a.into(), b.into(), part, Side::Centre);
    }
    for (tag, side) in [("Left", Side::Left), ("Right", Side::Right)] {
        for (a, b, part) in [
            ("Shoulder", "Arm", Part::Shoulder),
            ("Arm", "ForeArm", Part::UpperArm),
            ("ForeArm", "Hand", Part::Forearm),
            ("Hand", "HandMiddle1", Part::Hand),
            ("UpLeg", "Leg", Part::Thigh),
            ("Leg", "Foot", Part::Calf),
            ("Foot", "ToeBase", Part::Foot),
        ] {
            join(format!("{tag}{a}"), format!("{tag}{b}"), part, side);
        }
    }
    parts
}

/// Joins the berserker's bones into hit parts. Its rig is not the walkers', so the bones are found
/// by name anywhere under the animated model. The head is a ball round the head bone.
fn build_berserker_hit_skeleton(
    animator: Entity,
    children: &Query<&Children>,
    names: &Query<&Name>,
) -> Vec<HitCapsule> {
    let find = |bone: &str| {
        children.iter_descendants(animator).find(|&e| {
            names
                .get(e)
                .is_ok_and(|n| n.as_str().strip_suffix("_Armature") == Some(bone))
        })
    };
    let mut parts = Vec::new();
    let mut join = |a: &str, b: &str, part: Part, side: Side| {
        if let (Some(a), Some(b)) = (find(a), find(b)) {
            parts.push(HitCapsule { a, b, part, side });
        }
    };
    join("hips", "spine", Part::Hips, Side::Centre);
    join("spine", "ribs", Part::Belly, Side::Centre);
    join("ribs", "neck", Part::Chest, Side::Centre);
    join("neck", "head", Part::Neck, Side::Centre);
    join("head", "head", Part::Head, Side::Centre);
    for (tag, side) in [("L", Side::Left), ("R", Side::Right)] {
        let bone = |name: &str| format!("{name}.{tag}");
        join(&bone("shoulder"), &bone("upper_arm"), Part::Shoulder, side);
        join(&bone("upper_arm"), &bone("forearm"), Part::UpperArm, side);
        join(&bone("forearm"), &bone("hand"), Part::Forearm, side);
        join(&bone("hand"), &bone("palm.01"), Part::Hand, side);
        join(&bone("thigh"), &bone("shin"), Part::Thigh, side);
        join(&bone("shin"), &bone("foot"), Part::Calf, side);
        join(&bone("foot"), &bone("toe"), Part::Foot, side);
    }
    parts
}

/// On the entity that plays the clip: which zombie it belongs to.
#[derive(Component)]
pub struct ZombieAnimator {
    root: Entity,
    /// The clip speed now, eased toward the speed the zombie's walk asks for.
    rate: f32,
    node: AnimationNodeIndex,
}

/// On a bone entity: what joint it is and the pose it started in.
#[derive(Component)]
pub struct JointShape {
    root: Entity,
    bone: BoneId,
    /// The bone's rotation in the file, relative to its parent.
    rest: Quat,
    /// The bone's parent's rotation in the file, relative to the model.
    parent_world: Quat,
    /// What the animation gave last frame, and what was written back.
    last_in: Quat,
    last_out: Quat,
}

/// The berserker's clips in one graph, and the node of each.
#[derive(Resource)]
pub struct BerserkerClips {
    graph: Handle<AnimationGraph>,
    idle: AnimationNodeIndex,
    walk: AnimationNodeIndex,
    run: AnimationNodeIndex,
    attack: AnimationNodeIndex,
    /// Flinches: hit on the left, on the right, in the body, in the head.
    hurt: [AnimationNodeIndex; 4],
}

/// What a berserker's clip is showing.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Stance {
    Idle,
    Walk,
    Run,
    Attack,
    /// Reeling from a hit, with which of `BerserkerClips::hurt`.
    Hurt(usize),
}

/// On the entity that plays a berserker's clips: which zombie it belongs to and what it is showing.
#[derive(Component)]
pub struct BerserkerAnimator {
    root: Entity,
    stance: Stance,
}

/// One animation graph per body, because the clip finds bones by name and each body names them differently.
#[derive(Resource)]
pub struct ZombieAnimations(Vec<(Handle<AnimationGraph>, AnimationNodeIndex)>);

/// Colour of a zombie's lamp in each state, so the brain is readable at a glance.
fn state_color(state: ZombieState) -> Color {
    match state {
        ZombieState::Idle => Color::srgb(0.35, 0.45, 0.35),
        ZombieState::Suspicious => Color::srgb(0.85, 0.80, 0.20),
        ZombieState::Investigate => Color::srgb(0.90, 0.50, 0.15),
        ZombieState::Chase => Color::srgb(0.85, 0.15, 0.12),
        ZombieState::Search => Color::srgb(0.55, 0.30, 0.75),
        ZombieState::Attack => Color::srgb(0.50, 0.00, 0.00),
    }
}

/// The lamp's ball and its material for each state, shared by every zombie so they draw as one.
#[derive(Resource, Clone)]
pub struct Lamps {
    ball: Handle<Mesh>,
    colours: Vec<(ZombieState, Handle<StandardMaterial>)>,
}

impl Lamps {
    fn new(meshes: &mut Assets<Mesh>, materials: &mut Assets<StandardMaterial>) -> Self {
        let states = [
            ZombieState::Idle,
            ZombieState::Suspicious,
            ZombieState::Investigate,
            ZombieState::Chase,
            ZombieState::Search,
            ZombieState::Attack,
        ];
        Self {
            ball: meshes.add(Sphere::new(0.07).mesh().ico(2).expect("a small ball")),
            colours: states
                .map(|state| {
                    (state, materials.add(StandardMaterial { base_color: state_color(state), unlit: true, ..default() }))
                })
                .into(),
        }
    }

    fn colour(&self, state: ZombieState) -> Handle<StandardMaterial> {
        self.colours.iter().find(|(s, _)| *s == state).map(|(_, m)| m.clone()).unwrap_or_default()
    }
}

/// Spawns the test zombies, each with its own body and personality.
pub fn spawn_zombies(
    mut commands: Commands,
    assets: Res<AssetServer>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut graphs: ResMut<Assets<AnimationGraph>>,
) {
    // One for every body; the berserker's own clips are below.
    let animations = (0..TOTAL_BODIES)
        .map(|body| {
            let clip = assets.load(GltfAssetLabel::Animation(0).from_asset(body_file(body)));
            let (graph, node) = AnimationGraph::from_clip(clip);
            (graphs.add(graph), node)
        })
        .collect();
    commands.insert_resource(ZombieAnimations(animations));

    let mut graph = AnimationGraph::new();
    let root = graph.root;
    let mut clip = |index: usize| {
        let handle = assets.load(GltfAssetLabel::Animation(index).from_asset(BERSERKER_FILE));
        graph.add_clip(handle, 1.0, root)
    };
    let (idle, walk, run, attack) = (
        clip(CLIP_IDLE),
        clip(CLIP_WALK),
        clip(CLIP_RUN),
        clip(CLIP_ATTACK),
    );
    let hurt = [CLIP_HURT_LEFT, CLIP_HURT_RIGHT, CLIP_HURT, CLIP_HURT_HEAD].map(clip);
    commands.insert_resource(BerserkerClips {
        graph: graphs.add(graph),
        idle,
        walk,
        run,
        attack,
        hurt,
    });

    let lamps = Lamps::new(&mut meshes, &mut materials);
    let mut rng = Rng::new(SEED);
    // map: the island has no test spots; `refill_zombies` brings them in around the player.
    let spawns: &[_] = if crate::map::is_on() { &[] } else { &SPAWNS };
    for (index, &(x, z, yaw, kind)) in spawns.iter().enumerate() {
        let variant = Variant::roll(kind, &mut rng);
        spawn_zombie(
            &mut commands,
            &assets,
            &lamps,
            variant,
            (x, z, yaw),
            index + 1,
        );
    }
    // Keep every body loaded for good. Without a handle held here, the file is unloaded when the
    // last zombie wearing it goes, and the next one that spawns has to read and build it again.
    let models: Vec<Handle<Scene>> = (0..TOTAL_BODIES)
        .map(|body| assets.load(GltfAssetLabel::Scene(0).from_asset(body_file(body))))
        .collect();
    commands.insert_resource(ZombieSpawner {
        _models: models,
        rng,
        next_number: SPAWNS.len() + 1,
        refill: Refill::default(),
    });
    commands.insert_resource(lamps);
}

/// Makes one zombie of the rolled `variant` standing at `(x, z)` and facing `yaw`.
fn spawn_zombie(
    commands: &mut Commands,
    assets: &AssetServer,
    lamps: &Lamps,
    variant: Variant,
    (x, z, yaw): (f32, f32, f32),
    number: usize,
) {
    let lamp = commands
        .spawn((
            Mesh3d(lamps.ball.clone()),
            MeshMaterial3d(lamps.colour(ZombieState::Idle)),
            Transform::from_xyz(0.0, if variant.body == CRAWLER_BODY { 0.6 } else { 2.15 } * variant.scale, 0.0),
            NotShadowCaster,
        ))
        .id();
    let zombie = Zombie::of(&variant, Ground::new(x, z), yaw);
    commands
        .spawn((
            ZombieBrain(zombie),
            ZombieVariant(variant),
            AttackBlend::default(),
            MotionState::default(),
            RagdollBody::default(),
            ZombieLook { lamp },
            ZombieNumber(number),
            Transform::from_xyz(x, 0.0, z).with_rotation(Quat::from_rotation_y(yaw)),
            Visibility::default(),
        ))
        .with_children(|parent| {
            // The models face +z; yaw 0 in the game faces -z, so turn them half a circle.
            parent.spawn((
                ZombieModel,
                SceneRoot(
                    assets.load(GltfAssetLabel::Scene(0).from_asset(body_file(variant.body))),
                ),
                Transform::from_rotation(Quat::from_rotation_y(PI))
                    .with_scale(Vec3::splat(variant.scale * model_scale(variant.body))),
            ));
        })
        .add_child(lamp);
}

/// What it takes to make more zombies later.
#[derive(Resource)]
pub struct ZombieSpawner {
    _models: Vec<Handle<Scene>>,
    rng: Rng,
    next_number: usize,
    refill: Refill,
}

/// How many zombies and corpses there may be (see `zs_core::population`).
#[derive(Resource)]
pub struct CapsRes(pub Caps);

impl Default for CapsRes {
    fn default() -> Self {
        // A body is a full skinned model drawn in every shadow pass, which a phone feels quickly.
        let max_corpses = if cfg!(target_os = "android") {
            3
        } else {
            Caps::default().max_corpses
        };
        // map: how many live is set by the place (`size_crowd`); they arrive a few a second.
        let island = if crate::map::is_on() {
            Caps {
                despawn_distance: 100.0,
                respawn_distance: 20.0,
                respawn_delay: 0.2,
                ..Caps::default()
            }
        } else {
            Caps::default()
        };
        Self(Caps { max_corpses, ..island })
    }
}

/// Most zombies alive at once, however big the city.
const MOST_ZOMBIES: usize = if cfg!(target_os = "android") { 48 } else { 64 };
/// Buildings this near the player set how many zombies there are, in metres.
const PLACE_RADIUS: f32 = 150.0;

/// Sets the zombie cap from the buildings around the player: few in the wilds, a crowd in town.
pub fn size_crowd(
    mut caps: ResMut<CapsRes>,
    player: Single<&Player>,
    mut places: Local<Vec<(Ground, u32)>>,
) {
    let _span = crate::perf::span("size_crowd");
    if !crate::map::is_on() {
        return;
    }
    if places.is_empty() {
        *places = crate::map::places();
    }
    let you = player.body.position;
    let weight = places
        .iter()
        .filter(|(at, _)| at.distance(you) < PLACE_RADIUS)
        .map(|(_, weight)| weight)
        .sum();
    caps.0.max_alive = crowd_for(weight, MOST_ZOMBIES);
}

/// Zombies well behind the camera are not drawn. Culling is off for their skinned meshes (see
/// below), so without this a whole crowd is skinned and drawn while you look the other way.
pub fn hide_unseen(
    camera: Single<&GlobalTransform, With<crate::player::PlayerCamera>>,
    mut zombies: Query<(&Transform, &mut Visibility), With<ZombieBrain>>,
) {
    let _span = crate::perf::span("hide_unseen");
    let eye = camera.translation();
    let ahead = camera.forward().as_vec3();
    for (place, mut visibility) in &mut zombies {
        let away = place.translation - eye;
        let behind = away.length() > 12.0 && away.normalize_or_zero().dot(ahead) < -0.2;
        visibility.set_if_neq(if behind { Visibility::Hidden } else { Visibility::Inherited });
    }
}

/// Brings in a new zombie, out of the player's sight and far away, when too few are alive.
/// It shows up at one of the starting spots, as a random kind.
pub fn refill_zombies(
    mut commands: Commands,
    time: Res<Time>,
    assets: Res<AssetServer>,
    lamps: Res<Lamps>,
    caps: Res<CapsRes>,
    arena: Res<ArenaRes>,
    nav: Res<NavRes>,
    rooms: Res<crate::shared::Interiors>,
    player: Single<&Player>,
    mut spawner: ResMut<ZombieSpawner>,
    zombies: Query<&ZombieBrain>,
) {
    let _span = crate::perf::span("refill_zombies");
    let dt = time.delta_secs().min(MAX_STEP_SECONDS);
    let alive = zombies.iter().filter(|brain| !brain.0.is_dead()).count();
    if !spawner.refill.tick(dt, alive, &caps.0) {
        return;
    }
    let you = player.body.position;
    let start = spawner.rng.next_u32() as usize;
    // map: on the island a new zombie comes out of sight on the ground around the player.
    let spot = if crate::map::is_on() {
        let rng = &mut spawner.rng;
        let rand = || rng.next_u32() as f32 / u32::MAX as f32;
        crate::map::hidden_spot(&arena.0, &nav.0, &rooms, you, forward(player.body.yaw), rand)
            .map(|(x, z, yaw)| (x, z, yaw, Archetype::Walker))
    } else {
        (0..SPAWNS.len())
            .map(|offset| SPAWNS[(start + offset) % SPAWNS.len()])
            .find(|&(x, z, ..)| {
                let at = Ground::new(x, z);
                // Not on top of one that is already there.
                caps.0
                    .can_spawn_at(you.distance(at), arena.0.sight_clear(you, at))
                    && zombies
                        .iter()
                        .all(|brain| brain.0.is_dead() || brain.0.position.distance(at) > 2.0)
            })
    };
    let Some((x, z, yaw, _)) = spot else {
        return;
    };
    // A rare kind that is already here in number gives way to another.
    let here = |kind| zombies.iter().filter(|b| !b.0.is_dead() && b.0.kind() == kind).count();
    let kind = next_kind(&mut spawner.rng, here);
    let variant = Variant::roll(kind, &mut spawner.rng);
    let number = spawner.next_number;
    spawner.next_number += 1;
    spawn_zombie(
        &mut commands,
        &assets,
        &lamps,
        variant,
        (x, z, yaw),
        number,
    );
}

/// Lets go of zombies that are far away, out of sight and not after the player.
pub fn remove_far_zombies(
    mut commands: Commands,
    caps: Res<CapsRes>,
    arena: Res<ArenaRes>,
    player: Single<&Player>,
    zombies: Query<(Entity, &ZombieBrain)>,
) {
    let _span = crate::perf::span("remove_far_zombies");
    let you = player.body.position;
    for (entity, brain) in &zombies {
        if brain.0.is_dead() {
            continue;
        }
        let at = brain.0.position;
        let distance = you.distance(at);
        // The look for walls in between is the dear part, so it comes last.
        if caps.0.should_remove(distance, brain.0.state, false)
            && caps.0.should_remove(distance, brain.0.state, arena.0.sight_clear(you, at))
        {
            commands.entity(entity).despawn();
        }
    }
}

/// At most this many zombies plan a route in one frame. Each plans every half second, so at 30
/// frames a second there is a turn for all of them, and a shot that wakes the whole crowd is
/// spread over a few frames.
const ROUTES_PER_FRAME: usize = 4;

/// Runs every zombie brain once.
pub fn think_zombies(
    time: Res<Time>,
    arena: Res<ArenaRes>,
    nav: Res<NavRes>,
    config: Res<ZombieConfigRes>,
    mut noise: ResMut<NoiseBus>,
    player: Single<&Player>,
    mut zombies: Query<&mut ZombieBrain>,
) {
    let _span = crate::perf::span("think_zombies");
    let dt = time.delta_secs().min(MAX_STEP_SECONDS);
    let noises = std::mem::take(&mut noise.0);
    let stimuli = Stimuli {
        player: player.body.position,
        noises: &noises,
    };
    // Crouching and lying down make you harder to see.
    let mut config = config.0;
    config.sight_range *= player.stance.visibility();
    let mut routes = 0;
    for mut brain in &mut zombies {
        brain.0.allow_route(routes < ROUTES_PER_FRAME);
        brain.0.think(stimuli, &config, &arena.0, &nav.0, dt);
        routes += usize::from(brain.0.routed());
    }
}

/// Keeps zombies from standing inside each other and knocks over whoever is hit hard enough.
pub fn crowd_zombies(
    arena: Res<ArenaRes>,
    config: Res<ZombieConfigRes>,
    crowd_config: Res<CrowdConfigRes>,
    mut zombies: Query<&mut ZombieBrain>,
) {
    let _span = crate::perf::span("crowd_zombies");
    let mut group: Vec<Zombie> = zombies.iter().map(|brain| brain.0.clone()).collect();
    crowd::step(&mut group, &config.0, &crowd_config.0, &arena.0);
    for (mut brain, zombie) in zombies.iter_mut().zip(group) {
        if brain.0 != zombie {
            brain.0 = zombie;
        }
    }
}

/// Test key: T throws every zombie away from the player, to see the fall and the get-up.
pub fn knock_over_on_key(
    keys: Res<ButtonInput<KeyCode>>,
    player: Single<&Player>,
    mut zombies: Query<&mut ZombieBrain>,
) {
    if !keys.just_pressed(KeyCode::KeyT) {
        return;
    }
    for mut brain in &mut zombies {
        let away = brain.0.position - player.body.position;
        brain.0.knock_down(away, 1.5);
    }
}

/// Test key: J turns the joint limits and personality on or off, to compare with the plain clip.
pub fn toggle_joint_shaping(keys: Res<ButtonInput<KeyCode>>, mut shaping: ResMut<JointShaping>) {
    if keys.just_pressed(KeyCode::KeyJ) {
        shaping.0 = !shaping.0;
    }
}

/// Seconds a dead zombie stays on the floor before it is removed.
#[cfg(target_os = "android")]
const CORPSE_SECONDS: f32 = 12.0;
#[cfg(not(target_os = "android"))]
const CORPSE_SECONDS: f32 = 30.0;
/// The last seconds of a corpse's life, spent sinking into the floor as it rots away.
const ROT_SECONDS: f32 = 8.0;
/// How far a corpse has sunk by the time it is removed, in metres.
const ROT_DEPTH: f32 = 0.6;
/// Side of the square "chunks" the world is cut into, in metres. A corpse goes when the player
/// is no longer in the chunk it died in. (The test room has no real chunks yet.)
const CHUNK_SIZE: f32 = 16.0;

/// How long a zombie has been dead and which chunk it died in.
#[derive(Component)]
pub struct Corpse {
    age: f32,
    chunk: (i32, i32),
    /// The player has stood in this chunk since the zombie died.
    seen: bool,
}

impl Corpse {
    /// How far below the floor the corpse is, in metres.
    fn sunk(&self) -> f32 {
        let rotting = (self.age - (CORPSE_SECONDS - ROT_SECONDS)) / ROT_SECONDS;
        rotting.clamp(0.0, 1.0) * ROT_DEPTH
    }
}

fn chunk_of(at: Ground) -> (i32, i32) {
    (
        (at.x / CHUNK_SIZE).floor() as i32,
        (at.y / CHUNK_SIZE).floor() as i32,
    )
}

/// Removes a corpse after 30 seconds. Once the player has left the chunk it lay in, it starts
/// sinking at once.
pub fn clean_corpses(
    mut commands: Commands,
    time: Res<Time>,
    player: Single<&Player>,
    caps: Res<CapsRes>,
    fresh: Query<(Entity, &ZombieBrain), Without<Corpse>>,
    mut corpses: Query<(Entity, &mut Corpse)>,
) {
    for (entity, brain) in &fresh {
        if brain.0.is_dead() {
            commands.entity(entity).insert(Corpse {
                age: 0.0,
                chunk: chunk_of(brain.0.position),
                seen: false,
            });
        }
    }
    let here = chunk_of(player.body.position);
    for (entity, mut corpse) in &mut corpses {
        corpse.age += time.delta_secs();
        if corpse.chunk == here {
            corpse.seen = true;
        } else if corpse.seen {
            // The player walked away: start rotting now instead of popping out of sight.
            corpse.age = corpse.age.max(CORPSE_SECONDS - ROT_SECONDS);
        }
        if corpse.age >= CORPSE_SECONDS {
            commands.entity(entity).despawn();
        }
    }
    // Too many bodies on the floor: the oldest ones that are not sinking yet start to.
    let mut oldest: Vec<(f32, Entity)> = corpses
        .iter()
        .filter(|(_, corpse)| corpse.age < CORPSE_SECONDS - ROT_SECONDS)
        .map(|(entity, corpse)| (corpse.age, entity))
        .collect();
    oldest.sort_by(|a, b| b.0.total_cmp(&a.0));
    for (_, entity) in oldest
        .into_iter()
        .take(caps.0.corpses_to_hurry(corpses.iter().count()))
    {
        if let Ok((_, mut corpse)) = corpses.get_mut(entity) {
            corpse.age = CORPSE_SECONDS - ROT_SECONDS;
        }
    }
}

/// Moves each zombie's body to where its brain says it is.
pub fn place_zombies(
    arena: Res<ArenaRes>,
    mut zombies: Query<(&ZombieBrain, &mut Transform, Option<&Corpse>)>,
) {
    let _span = crate::perf::span("place_zombies");
    for (brain, mut transform, corpse) in &mut zombies {
        let at = brain.0.position;
        let sunk = corpse.map_or(0.0, Corpse::sunk);
        // Stand on the land, or on a floor or step built on it (0 in the test room).
        transform.translation = Vec3::new(at.x, arena.0.floor_at(at) - sunk, at.y);
        transform.rotation = Quat::from_rotation_y(brain.0.yaw);
    }
}

/// From this far away a walker wears its light body, and from a little nearer its full one again
/// (metres).
const FAR_BODY: f32 = 14.0;
const NEAR_BODY: f32 = 12.0;
/// A ball this big round a point this high holds the whole zombie however it stands or lies.
const BODY_REACH: f32 = 2.3;
const BODY_MIDDLE: f32 = 1.0;

/// On a zombie's skinned mesh: the full body and the light one (`tools/make_zombie_lods.py`).
#[derive(Component)]
pub struct BodyMeshes {
    root: Entity,
    full: Handle<Mesh>,
    far: Option<Handle<Mesh>>,
}

/// Gives the skinned zombie meshes bounds that fit, and looks up their light copies.
///
/// Bevy tests a skinned mesh against the box of its unposed shape, which sits where the mesh
/// entity is and not where the bones carry the body, so zombies in plain view were dropped
/// (through the scope most of all). A box with room for any pose is right for the eyes, the scope
/// and the shadow maps; switching the test off instead drew every zombie into all of them.
pub fn fit_zombie_bounds(
    mut commands: Commands,
    assets: Res<AssetServer>,
    new: Query<(Entity, &Mesh3d, &GlobalTransform), (Added<Mesh3d>, Without<BodyMeshes>)>,
    parents: Query<&ChildOf>,
    models: Query<(&GlobalTransform, &ChildOf), With<ZombieModel>>,
) {
    let _span = crate::perf::span("fit_zombie_bounds");
    for (entity, mesh, place) in &new {
        let Some((model, root)) = parents.iter_ancestors(entity).find_map(|above| models.get(above).ok()) else {
            continue;
        };
        // From the model's frame to the mesh's: that much never changes, however the model tips.
        let to_mesh = place.affine().inverse() * model.affine();
        let centre = to_mesh.transform_point3(Vec3::Y * BODY_MIDDLE);
        let reach = Vec3::splat(BODY_REACH * to_mesh.to_scale_rotation_translation().0.max_element());
        let far = assets.get_path(&mesh.0).and_then(|path| {
            let part = path.label()?.strip_prefix("Mesh0/")?;
            let known = BODY_FILES.iter().chain(&OWN_BODY_FILES).any(|file| path.path() == std::path::Path::new(file));
            known.then(|| assets.load(path.clone_owned().with_label(format!("Mesh1/{part}"))))
        });
        commands.entity(entity).insert((
            Aabb { center: centre.into(), half_extents: reach.into() },
            BodyMeshes { root: root.parent(), full: mesh.0.clone(), far },
        ));
    }
}

/// Dresses zombies further off in their light bodies. Through a scope they are near again.
pub fn swap_far_bodies(
    player: Single<&Player>,
    zombies: Query<&ZombieBrain>,
    mut bodies: Query<(&BodyMeshes, &mut Mesh3d)>,
) {
    let scoped = player.aim.blend() > 0.02
        && matches!(player.armory.equipped(), Held::Gun(kind) if kind.class().scoped());
    for (body, mut mesh) in &mut bodies {
        let (Some(far), Ok(brain)) = (&body.far, zombies.get(body.root)) else {
            continue;
        };
        let distance = brain.0.position.distance(player.body.position);
        let limit = if mesh.0 == *far { NEAR_BODY } else { FAR_BODY };
        let wanted = if distance > limit && !scoped { far } else { &body.full };
        if mesh.0 != *wanted {
            mesh.0 = wanted.clone();
        }
    }
}

/// Starts the walk clip on every new zombie model and records its bones' rest poses.
pub fn attach_animation(
    mut commands: Commands,
    animations: Option<Res<ZombieAnimations>>,
    berserker: Option<Res<BerserkerClips>>,
    mut players: Query<(Entity, &mut AnimationPlayer), Added<AnimationPlayer>>,
    parents: Query<&ChildOf>,
    children: Query<&Children>,
    variants: Query<&ZombieVariant>,
    names: Query<&Name>,
    transforms: Query<&Transform>,
    scene_roots: Query<(), With<SceneRoot>>,
) {
    let _span = crate::perf::span("attach_animation");
    let Some(animations) = animations else {
        return;
    };
    for (entity, mut player) in &mut players {
        let Some(root) = parents
            .iter_ancestors(entity)
            .find(|ancestor| variants.contains(*ancestor))
        else {
            continue;
        };
        let Ok(variant) = variants.get(root) else {
            continue;
        };
        if variant.0.body == SPECIAL_BODY {
            // The berserker plays its own clips and is not posed bone by bone.
            let Some(clips) = &berserker else {
                continue;
            };
            let mut transitions = AnimationTransitions::new();
            transitions
                .play(&mut player, clips.idle, Duration::ZERO)
                .seek_to(variant.0.phase)
                .repeat();
            commands.entity(entity).insert((
                AnimationGraphHandle(clips.graph.clone()),
                transitions,
                BerserkerAnimator {
                    root,
                    stance: Stance::Idle,
                },
            ));
            commands
                .entity(root)
                .insert(HitSkeleton(build_berserker_hit_skeleton(
                    entity, &children, &names,
                )));
            continue;
        }
        let (graph, node) = &animations.0[variant.0.body];
        let mut transitions = AnimationTransitions::new();
        transitions
            .play(&mut player, *node, Duration::ZERO)
            .repeat()
            .seek_to(variant.0.phase * CLIP_LOOP_SECONDS)
            .set_speed(IDLE_CLIP_SPEED);
        commands.entity(entity).insert((
            AnimationGraphHandle(graph.clone()),
            transitions,
            ZombieAnimator {
                root,
                rate: IDLE_CLIP_SPEED,
                node: *node,
            },
        ));

        for bone_entity in children.iter_descendants(entity) {
            let Ok(name) = names.get(bone_entity) else {
                continue;
            };
            let Some(bone) = bone_of(name.as_str()) else {
                continue;
            };
            let Ok(transform) = transforms.get(bone_entity) else {
                continue;
            };
            // Multiply the rest rotations from the model's root down to this bone's parent.
            let mut chain = Vec::new();
            for ancestor in parents.iter_ancestors(bone_entity) {
                if scene_roots.contains(ancestor) {
                    break;
                }
                if let Ok(above) = transforms.get(ancestor) {
                    chain.push(above.rotation);
                }
            }
            let parent_world = chain
                .iter()
                .rev()
                .fold(Quat::IDENTITY, |world, rotation| world * *rotation);
            commands.entity(bone_entity).insert(JointShape {
                root,
                bone,
                rest: transform.rotation,
                parent_world,
                last_in: transform.rotation,
                last_out: transform.rotation,
            });
        }
        commands
            .entity(root)
            .insert(HitSkeleton(build_hit_skeleton(entity, &children, &names)));
    }
}

/// Sets how fast the walk clip plays: with the zombie's real speed, and frozen while it is down.
///
/// The speed eases toward its target so a zombie that starts or stops does not snap.
pub fn drive_animation(
    time: Res<Time>,
    zombies: Query<(&ZombieBrain, &ZombieVariant)>,
    mut players: Query<(&mut ZombieAnimator, &mut AnimationPlayer)>,
) {
    let ease = 1.0 - (-10.0 * time.delta_secs()).exp();
    for (mut animator, mut player) in &mut players {
        let Ok((brain, variant)) = zombies.get(animator.root) else {
            continue;
        };
        let target = match brain.0.posture() {
            Posture::Upright => variant
                .0
                .playback_speed(brain.0.velocity.length(), CLIP_GROUND_SPEED)
                .max(IDLE_CLIP_SPEED),
            Posture::Falling | Posture::Down => 0.0,
            Posture::GettingUp => IDLE_CLIP_SPEED,
        };
        // A reeling zombie's stride stutters with the blow.
        let target = if brain.0.is_reeling() {
            target * 0.25
        } else {
            target
        };
        animator.rate += (target - animator.rate) * ease;
        // Loop only the part of the clip where the legs move, and tell the joint offsets
        // where in the stride the feet are, so they stay in step with the clip.
        if let Some(active) = player.animation_mut(animator.node) {
            // Set the speed outright: `adjust_speeds` multiplies it every frame, which let
            // the clip slow itself to a standstill.
            active.set_speed(animator.rate);
            let mut at = active.seek_time();
            if at >= CLIP_LOOP_SECONDS {
                at %= CLIP_LOOP_SECONDS;
                active.seek_to(at);
            }
        }
    }
}

/// Picks the clip a berserker shows and how fast it plays: idle, walk, run or attack, with the
/// feet kept in step with the real ground speed. A zombie that is falling or down holds its pose.
pub fn drive_berserker(
    clips: Option<Res<BerserkerClips>>,
    zombies: Query<(&ZombieBrain, &ZombieVariant)>,
    mut players: Query<(
        &mut BerserkerAnimator,
        &mut AnimationPlayer,
        &mut AnimationTransitions,
    )>,
) {
    let Some(clips) = clips else {
        return;
    };
    for (mut animator, mut player, mut transitions) in &mut players {
        let Ok((brain, variant)) = zombies.get(animator.root) else {
            continue;
        };
        let zombie = &brain.0;
        // A bigger body covers more ground with the same clip.
        let speed = zombie.velocity.length() / variant.0.scale;
        let upright = zombie.posture() == Posture::Upright;
        let want = if !upright {
            animator.stance
        } else if let (true, Some(hit)) = (zombie.is_reeling(), zombie.reactions().last()) {
            Stance::Hurt(match (hit.zone, hit.zone.side()) {
                (Zone::Head, _) => 3,
                (_, Side::Left) => 0,
                (_, Side::Right) => 1,
                _ => 2,
            })
        } else if zombie.state == ZombieState::Attack {
            Stance::Attack
        } else if speed > BERSERKER_RUN_FROM {
            Stance::Run
        } else if speed > 0.15 {
            Stance::Walk
        } else {
            Stance::Idle
        };
        let node_of = |stance: Stance| match stance {
            Stance::Idle => clips.idle,
            Stance::Walk => clips.walk,
            Stance::Run => clips.run,
            Stance::Attack => clips.attack,
            Stance::Hurt(which) => clips.hurt[which],
        };
        if want != animator.stance {
            transitions
                .play(&mut player, node_of(want), BERSERKER_FADE)
                .repeat();
            animator.stance = want;
        }
        let rate = match animator.stance {
            Stance::Walk => speed / BERSERKER_WALK_CLIP_SPEED,
            Stance::Run => speed / BERSERKER_RUN_CLIP_SPEED,
            Stance::Idle | Stance::Attack | Stance::Hurt(_) => 1.0,
        };
        let rate = if upright { rate.clamp(0.0, 2.5) } else { 0.0 };
        if let Some(active) = player.animation_mut(node_of(animator.stance)) {
            active.set_speed(rate);
            if animator.stance == Stance::Attack && upright {
                // Held to the swing's own clock, so the arms arrive when the blow does.
                let (_, phase) = swing_at(&variant.0, zombie.state_time());
                active.seek_to((phase + BERSERKER_STRIKE_LEAD).fract() * BERSERKER_CLIP_SECONDS);
            }
        }
    }
}

/// Eases each zombie in and out of its attack pose.
pub fn update_attack_blend(time: Res<Time>, mut zombies: Query<(&ZombieBrain, &mut AttackBlend)>) {
    let dt = time.delta_secs().min(MAX_STEP_SECONDS);
    for (brain, mut blend) in &mut zombies {
        let attacking = brain.0.state == ZombieState::Attack && !brain.0.is_down();
        blend.0.update(attacking.then(|| brain.0.state_time()), dt);
    }
}

/// Works out which movement each zombie is making and how far through its stride it is.
pub fn update_motion(
    time: Res<Time>,
    mut zombies: Query<(&ZombieBrain, &ZombieVariant, &mut MotionState)>,
) {
    let dt = time.delta_secs().min(MAX_STEP_SECONDS);
    for (brain, variant, mut motion) in &mut zombies {
        let zombie = &brain.0;
        let ahead = zombie.velocity.dot(forward(zombie.yaw));
        motion
            .0
            .get_or_insert_with(|| MotionMix::new(&variant.0, zombie.yaw))
            .update(&variant.0, zombie.state, (ahead, zombie.velocity.length()), zombie.yaw, dt);
    }
}

/// Starts a ragdoll when a zombie is knocked over, steps it while it lies there, and
/// fades it out as the zombie gets up.
pub fn drive_ragdoll(
    time: Res<Time>,
    mut zombies: Query<(&ZombieBrain, &ZombieVariant, &mut RagdollBody)>,
) {
    let _span = crate::perf::span("drive_ragdoll");
    let dt = time.delta_secs().min(MAX_STEP_SECONDS);
    for (brain, variant, mut body) in &mut zombies {
        let zombie = &brain.0;
        match zombie.posture() {
            Posture::Upright => {
                body.sim = None;
                body.weight = 0.0;
                body.rising = None;
            }
            Posture::Falling | Posture::Down => {
                if body.sim.is_none() {
                    let away = zombie.fall_direction();
                    // From the world to the zombie's frame, then to the model's, which
                    // faces the other way (half a circle about the vertical).
                    let local = Quat::from_rotation_y(-zombie.yaw) * Vec3::new(away.x, 0.0, away.y);
                    body.sim = Some(Ragdoll::new(
                        variant.0.scale,
                        [-local.x, -local.z],
                        zombie.shove_speed().max(1.0),
                        variant.0.scale.to_bits() ^ zombie.yaw.to_bits(),
                    ));
                }
                body.rising = None;
                if let Some(sim) = body.sim.as_mut() {
                    sim.step(dt);
                }
                body.weight = 1.0;
            }
            Posture::GettingUp => {
                // Push up from the floor (see `Ragdoll::get_up`), then hand over to the
                // clip over the last stretch.
                let progress = zombie.posture_progress().clamp(0.0, 1.0);
                let hand_over = ((progress - 0.85) / 0.15).clamp(0.0, 1.0);
                body.rising = body.sim.is_some().then_some(progress);
                body.weight = if body.sim.is_some() {
                    1.0 - hand_over * hand_over * (3.0 - 2.0 * hand_over)
                } else {
                    0.0
                };
            }
        }
    }
}

/// Puts the model where the ragdoll says, or tips it over and back up when there is none.
pub fn pose_zombies(
    zombies: Query<(&ZombieBrain, &ZombieVariant, &RagdollBody)>,
    mut models: Query<(&ChildOf, &mut Transform), With<ZombieModel>>,
) {
    for (parent, mut transform) in &mut models {
        let Ok((brain, variant, body)) = zombies.get(parent.parent()) else {
            continue;
        };
        if let Some(sim) = body.sim.as_ref().filter(|_| body.weight > 0.0) {
            let (turn, shift) = match body.rising {
                Some(progress) => sim.get_up_root(progress, variant.0.scale),
                None => sim.root(variant.0.scale),
            };
            let turn = Quat::from_xyzw(turn[0], turn[1], turn[2], turn[3]);
            let shift = Vec3::new(shift[0], shift[1], shift[2]);
            let face = Quat::from_rotation_y(PI);
            transform.rotation = face * turn;
            transform.translation = face * shift;
            continue;
        }
        let zombie = &brain.0;
        let progress = zombie.posture_progress();
        let lying = match zombie.posture() {
            Posture::Upright => 0.0,
            Posture::Falling => progress * progress,
            Posture::Down => 1.0,
            Posture::GettingUp => 1.0 - progress * progress * (3.0 - 2.0 * progress),
        };
        // Hit from behind, it goes face first; hit from the front, it goes onto its back.
        let toward_front = zombie.fall_direction().dot(forward(zombie.yaw)) > 0.0;
        let side = if toward_front { 1.0 } else { -1.0 };
        let angle = lying * FRAC_PI_2 * side;
        // A bullet knocks the whole body about its feet, on top of what the bones do.
        let flinch = root_flinch(zombie.yaw, zombie.reactions());
        let shove =
            Quat::from_rotation_y(-zombie.yaw) * Vec3::new(flinch.shove.x, 0.0, flinch.shove.y);
        transform.rotation = Quat::from_rotation_y(PI)
            * Quat::from_rotation_x(angle + flinch.pitch)
            * Quat::from_rotation_z(flinch.roll);
        // The model turns about its feet, so lift it by the thickness of the body.
        transform.translation =
            Vec3::new(0.0, 0.14 * lying, 0.0) + (shove - Vec3::Y * flinch.drop) * variant.0.scale;
    }
}

/// Gives each zombie's skin a slightly different shade.
pub fn tint_zombies(
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut added: Query<
        (Entity, &mut MeshMaterial3d<StandardMaterial>),
        Added<MeshMaterial3d<StandardMaterial>>,
    >,
    parents: Query<&ChildOf>,
    models: Query<(), With<ZombieModel>>,
    variants: Query<&ZombieVariant>,
) {
    let _span = crate::perf::span("tint_zombies");
    for (entity, mut handle) in &mut added {
        if !parents
            .iter_ancestors(entity)
            .any(|ancestor| models.contains(ancestor))
        {
            continue;
        }
        let Some(root) = parents
            .iter_ancestors(entity)
            .find(|ancestor| variants.contains(*ancestor))
        else {
            continue;
        };
        let Ok(variant) = variants.get(root) else {
            continue;
        };
        let Some(mut material) = materials.get(&handle.0).cloned() else {
            continue;
        };
        let tint = variant.0.tint;
        let colour = material.base_color.to_srgba();
        material.base_color = Color::srgba(
            (colour.red * (1.0 + tint * 0.15)).clamp(0.0, 1.0),
            (colour.green * (1.0 + tint * 0.08)).clamp(0.0, 1.0),
            (colour.blue * (1.0 - tint * 0.12)).clamp(0.0, 1.0),
            colour.alpha,
        );
        handle.0 = materials.add(material);
    }
}

/// Adds each zombie's personality to the clip and holds every bone inside its joint limit.
///
/// Runs after the animation has written the bones and before the transforms spread
/// down the skeleton. Everything is measured in the model's own frame (see
/// `zs_core::skeleton`), so the same limits fit both rigs.
pub fn shape_joints(
    shaping: Res<JointShaping>,
    zombies: Query<(
        &ZombieVariant,
        &ZombieBrain,
        &AttackBlend,
        &MotionState,
        &RagdollBody,
        &Visibility,
    )>,
    mut bones: Query<(&mut JointShape, &mut Transform)>,
) {
    let _span = crate::perf::span("shape_joints");
    if !shaping.0 {
        return;
    }
    for (mut shape, mut transform) in &mut bones {
        let Ok((variant, brain, attack, motion, ragdoll, visibility)) = zombies.get(shape.root) else {
            continue;
        };
        // Behind the camera (`hide_unseen`): nobody sees the pose, and it is made afresh each frame.
        if *visibility == Visibility::Hidden {
            continue;
        }
        let (attack, Some(motion)) = (attack.0, &motion.0) else {
            continue;
        };
        // A bone the clip does not animate keeps what we wrote; start again from what it gave.
        let current = if transform.rotation == shape.last_out {
            shape.last_in
        } else {
            transform.rotation
        };
        let parent = shape.parent_world;
        let turned_in_parent = current * shape.rest.inverse();
        let turned_in_model = parent * turned_in_parent * parent.inverse();
        let (pitch, yaw, roll) = turned_in_model.to_euler(EulerRot::XYZ);
        let mut offset = personality_offset(&variant.0, shape.bone);
        // The movement style fades out as the attack swing fades in.
        let moving = 1.0 - attack.blend;
        for (total, add) in offset.iter_mut().zip(motion.offset(&variant.0, shape.bone)) {
            *total += add * moving;
        }
        if attack.blend > 0.001 {
            let swing = attack_offset(&variant.0, attack.seconds, shape.bone);
            for (total, add) in offset.iter_mut().zip(swing) {
                *total += add * attack.blend;
            }
        }
        let looser = limit(shape.bone).scaled(JOINT_LOOSENESS);
        // The clip's own pose is not clamped (this rig rests bent, so the limits made the
        // legs drag); only what we add on top is.
        let offset = looser.clamp(offset);
        // Every body's own clip walks differently (some barely move their legs), so a moving
        // zombie's legs take the shared cycle instead of the clip's.
        let (mut pitch, mut yaw, mut roll) = (pitch, yaw, roll);
        if let Some((walk, on)) = motion.leg(shape.bone) {
            let on = on * moving;
            pitch += (walk[0] - pitch) * on;
            yaw += (walk[1] - yaw) * on;
            roll += (walk[2] - roll) * on;
        }
        // Flinches from bullets and the lasting droop of wounded limbs.
        let hurt = reaction_offset(
            brain.0.yaw,
            brain.0.reactions(),
            brain.0.wounds(),
            shape.bone,
        );
        let mut angles = [
            pitch + offset[0] + hurt[0],
            yaw + offset[1] + hurt[1],
            roll + offset[2] + hurt[2],
        ];
        if ragdoll.weight > 0.0 {
            // A knocked-over zombie goes limp: the ragdoll's turn replaces the clip's.
            let limp = ragdoll
                .sim
                .as_ref()
                .and_then(|sim| match ragdoll.rising {
                    Some(progress) => sim.get_up(progress, shape.bone),
                    None => sim.joint_delta(shape.bone),
                })
                .map_or([0.0; 3], |q| {
                    let (x, y, z) = Quat::from_xyzw(q[0], q[1], q[2], q[3]).to_euler(EulerRot::XYZ);
                    [x, y, z]
                });
            for (angle, goal) in angles.iter_mut().zip(limp) {
                *angle += (goal - *angle) * ragdoll.weight;
            }
        }
        let [pitch, yaw, roll] = angles;
        let shaped = Quat::from_euler(EulerRot::XYZ, pitch, yaw, roll);
        let written = parent.inverse() * shaped * parent * shape.rest;
        shape.last_in = current;
        shape.last_out = written;
        transform.rotation = written;
    }
}

/// Registers the system that must run between the animation and the transform pass.
pub fn add_joint_shaping(app: &mut App) {
    app.add_systems(
        PostUpdate,
        shape_joints
            .after(animate_targets)
            .before(TransformSystem::TransformPropagate),
    );
}

/// Shows each zombie's state by the colour of its lamp.
pub fn update_zombie_colors(
    zombies: Query<(&ZombieBrain, &ZombieLook)>,
    lamps: Res<Lamps>,
    mut shown: Query<&mut MeshMaterial3d<StandardMaterial>>,
) {
    let _span = crate::perf::span("update_zombie_colors");
    for (brain, look) in &zombies {
        if let Ok(mut material) = shown.get_mut(look.lamp) {
            material.set_if_neq(MeshMaterial3d(lamps.colour(brain.0.state)));
        }
    }
}
