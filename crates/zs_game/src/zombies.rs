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

mod spawning;

pub use spawning::*;

use std::f32::consts::{FRAC_PI_2, PI};
use std::time::Duration;

use bevy::animation::animate_targets;
use bevy::prelude::*;
use bevy::pbr::NotShadowCaster;
use bevy::render::primitives::Aabb;
use bevy::transform::TransformSystem;
use zs_core::attack::attack_offset;
use zs_core::hit::{Part, reaction_offset, root_flinch};
use zs_core::math::forward;
use zs_core::population::{Caps, Refill, crowd_for, next_kind};
use zs_core::skeleton::{Side, bone_of, limit, personality_offset};
use zs_core::variation::{CRAWLER_BODY, CRAWLER_ONELEG_BODY, KNUCKLE_BODY, SPIDER_BODY, TOTAL_BODIES};
use zs_core::{
    Archetype, AttackMix, BoneId, Held, MotionMix, Posture, Ragdoll, Rng, Stimuli, Variant, Vec2 as Ground,
    Zombie, ZombieState, crowd,
};

use crate::player::Player;
use crate::shared::{
    ArenaRes, CrowdConfigRes, JointShaping, MAX_STEP_SECONDS, NavRes, NoiseBus, ZombieConfigRes,
};

/// Every body, in the order of `Archetype::bodies` (37 total: 22 regular + 15 special).
const BODY_FILES: [&str; TOTAL_BODIES] = [
    // Walkers (0..8)
    "models/zombies/zombie_walker_male_a.glb",
    "models/zombies/zombie_walker_male_b.glb",
    "models/zombies/zombie_walker_male_c.glb",
    "models/zombies/zombie_walker_male_d.glb",
    "models/zombies/zombie_walker_female_a.glb",
    "models/zombies/zombie_walker_female_b.glb",
    "models/zombies/zombie_walker_female_c.glb",
    "models/zombies/zombie_walker_female_d.glb",
    // Sprinters (8..12)
    "models/zombies/zombie_sprinter_male.glb",
    "models/zombies/zombie_sprinter_male_b.glb",
    "models/zombies/zombie_sprinter_female.glb",
    "models/zombies/zombie_sprinter_female_b.glb",
    // Limpers (12..16)
    "models/zombies/zombie_limper_male.glb",
    "models/zombies/zombie_limper_male_b.glb",
    "models/zombies/zombie_limper_female.glb",
    "models/zombies/zombie_limper_female_b.glb",
    // Listeners (16..19)
    "models/zombies/zombie_listener_male.glb",
    "models/zombies/zombie_listener_male_b.glb",
    "models/zombies/zombie_listener_female.glb",
    // Brutes (19..22)
    "models/zombies/zombie_brute_male.glb",
    "models/zombies/zombie_brute_male_b.glb",
    "models/zombies/zombie_brute_female.glb",
    // Specials (22..37)
    "models/zombies/zombie_berserker.glb",
    "models/zombies/zombie_crawler.glb",
    "models/zombies/zombie_crawler_oneleg.glb",
    "models/zombies/zombie_screamer.glb",
    "models/zombies/zombie_bloater.glb",
    "models/zombies/zombie_riot.glb",
    "models/zombies/zombie_stalker.glb",
    "models/zombies/zombie_spitter.glb",
    "models/zombies/zombie_hazmat.glb",
    "models/zombies/zombie_spider.glb",
    "models/zombies/zombie_knuckle.glb",
    "models/zombies/zombie_leaper.glb",
    "models/zombies/zombie_juggernaut.glb",
    "models/zombies/zombie_cinder.glb",
    "models/zombies/zombie_maw.glb",
];

/// The file that holds `body`.
fn body_file(body: usize) -> &'static str {
    BODY_FILES[body]
}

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

/// Joins a zombie's bones into hit parts.
///
/// All bodies share one Mixamo-named skeleton (`tools/build_zombies.py`), so the bones are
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

/// One animation graph per body, so each body drives its own idle clip independently.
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

/// At most this many zombies plan a route in one frame. Each plans every half second, so at 30
/// frames a second there is a turn for all of them, and a shot that wakes the whole crowd is
/// spread over a few frames.
const ROUTES_PER_FRAME: usize = 4;

/// Runs every zombie brain once, feeding live crowd congestion, O(1) FlowField vectors,
/// and O(N) spatial-hash soft steering (separation + overtake side-step) so hordes fan out,
/// flank, and split around obstacles instead of marching in a parade.
#[allow(clippy::too_many_arguments)]
pub fn think_zombies(
    time: Res<Time>,
    arena: Res<ArenaRes>,
    nav: Res<NavRes>,
    config: Res<ZombieConfigRes>,
    mut noise: ResMut<NoiseBus>,
    player: Single<&Player>,
    mut zombies: Query<&mut ZombieBrain>,
    mut flow_cache: Local<Option<(zs_core::FlowField, f32)>>,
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

    // Snapshot zombies once per tick for O(N) soft crowd steering + congestion heat stamping.
    let snapshot: Vec<Zombie> = zombies.iter().map(|b| b.0.clone()).collect();
    let active_positions: Vec<zs_core::Vec2> = snapshot
        .iter()
        .filter(|z| !z.is_dead() && !z.is_down())
        .map(|z| z.position)
        .collect();
    nav.0.stamp_congestion(&active_positions);
    let steers = crowd::compute_steering(&snapshot, &config);

    // Refresh player-centered 2D FlowField when player moves > 1.5 m or every 0.35 s.
    let now = time.elapsed_secs();
    let rebuild_flow = match &*flow_cache {
        Some((field, built_at)) => {
            field.goal().distance(player.body.position) > 1.5 || (now - *built_at) > 0.35
        }
        None => true,
    };
    if rebuild_flow {
        let field = nav
            .0
            .build_flow_field(player.body.position, 42.0, zs_core::nav::WADE_DEPTH);
        *flow_cache = Some((field, now));
    }
    let flow_ref = flow_cache.as_ref().map(|(f, _)| f);

    let mut routes = 0;
    static FAR_TICK: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let tick = FAR_TICK.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    for (i, mut brain) in zombies.iter_mut().enumerate() {
        // Beyond 40 m, think 5 times a second (every 5th frame) instead of every frame.
        let far = brain.0.position.distance(player.body.position) > 40.0;
        let step_dt = if far {
            if (tick as usize + i) % 5 != 0 {
                continue;
            }
            (dt * 5.0).min(0.2)
        } else {
            dt
        };
        brain.0.set_crowd_steering(steers.get(i).copied().unwrap_or(zs_core::Vec2::new(0.0, 0.0)));
        let flow_dir = if brain.0.limbs().crawls() || brain.0.kind() == Archetype::Crawler {
            None
        } else {
            flow_ref.and_then(|f| f.sample(brain.0.position))
        };
        brain.0.set_flow_hint(flow_dir);
        brain.0.allow_route(routes < ROUTES_PER_FRAME);
        brain.0.think_at(stimuli, player.body.height(), &config, &arena.0, &nav.0, step_dt);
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
    _arena: Res<ArenaRes>,
    mut zombies: Query<(&ZombieBrain, &mut Transform, Option<&Corpse>)>,
) {
    let _span = crate::perf::span("place_zombies");
    for (brain, mut transform, corpse) in &mut zombies {
        let at = brain.0.position;
        let sunk = corpse.map_or(0.0, Corpse::sunk);
        // Stand at the height tracked by the brain (supports stairs and upper floors).
        transform.translation = Vec3::new(at.x, brain.0.feet - sunk, at.y);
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
    names: Query<&Name>,
) {
    let _span = crate::perf::span("fit_zombie_bounds");
    for (entity, mesh, place) in &new {
        let Some((model, root)) = parents.iter_ancestors(entity).find_map(|above| models.get(above).ok()) else {
            continue;
        };
        let asset_path = assets.get_path(&mesh.0);
        let is_far_label = asset_path
            .as_ref()
            .is_some_and(|path| path.label().is_some_and(|label| label.starts_with("Mesh1/")));
        let is_far_name = names
            .get(entity)
            .is_ok_and(|n| n.as_str().contains("_far"))
            || parents
                .iter_ancestors(entity)
                .take(2)
                .any(|a| names.get(a).is_ok_and(|n| n.as_str().contains("_far")));
        if is_far_label || is_far_name {
            commands.entity(entity).despawn();
            continue;
        }
        // From the model's frame to the mesh's: that much never changes, however the model tips.
        let to_mesh = place.affine().inverse() * model.affine();
        let centre = to_mesh.transform_point3(Vec3::Y * BODY_MIDDLE);
        let reach = Vec3::splat(BODY_REACH * to_mesh.to_scale_rotation_translation().0.max_element());
        let far = asset_path.and_then(|path| {
            let part = path.label()?.strip_prefix("Mesh0/")?;
            let known = BODY_FILES.iter().any(|file| path.path() == std::path::Path::new(file));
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

/// Compact numeric animation/state code paired with `ZombieNumber` as `(id, anim_code)`.
pub fn anim_code(brain: &ZombieBrain) -> u8 {
    if brain.0.is_dead() {
        8
    } else if brain.0.is_reeling() {
        4
    } else {
        match brain.0.posture() {
            Posture::Falling => 5,
            Posture::Down => 6,
            Posture::GettingUp => 7,
            Posture::Upright => match brain.0.state {
                ZombieState::Idle => 0,
                ZombieState::Investigate => 1,
                ZombieState::Chase => 2,
                ZombieState::Attack => 3,
                ZombieState::Suspicious => 9,
                ZombieState::Search => 10,
            },
        }
    }
}

/// Sets how fast the walk clip plays: with the zombie's real speed, and frozen while it is down.
///
/// The speed eases toward its target so a zombie that starts or stops does not snap.
/// Off-screen zombies (`Visibility::Hidden`) skip animation updates to save CPU/battery.
pub fn drive_animation(
    time: Res<Time>,
    zombies: Query<(&ZombieBrain, &ZombieVariant, &Visibility)>,
    mut players: Query<(&mut ZombieAnimator, &mut AnimationPlayer)>,
) {
    let ease = 1.0 - (-10.0 * time.delta_secs()).exp();
    for (mut animator, mut player) in &mut players {
        let Ok((brain, variant, vis)) = zombies.get(animator.root) else {
            continue;
        };
        if *vis == Visibility::Hidden {
            continue;
        }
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

/// Gives each zombie's skin a slightly different shade while sharing quantized `ZombieRimMaterial`
/// buckets (`4` buckets per base material) so Bevy 0.16 can GPU-instance/batch the zombie horde
/// with shader-based Fresnel rim lighting & 3D ambient probe bounce.
pub fn tint_zombies(
    mut commands: Commands,
    materials: Res<Assets<StandardMaterial>>,
    mut rim_materials: ResMut<Assets<crate::mobile_lighting::ZombieRimMaterial>>,
    mut buckets: Local<
        std::collections::HashMap<
            (AssetId<StandardMaterial>, i8),
            Handle<crate::mobile_lighting::ZombieRimMaterial>,
        >,
    >,
    added: Query<
        (Entity, &MeshMaterial3d<StandardMaterial>),
        Added<MeshMaterial3d<StandardMaterial>>,
    >,
    parents: Query<&ChildOf>,
    models: Query<(), With<ZombieModel>>,
    variants: Query<&ZombieVariant>,
) {
    let _span = crate::perf::span("tint_zombies");
    for (entity, handle) in &added {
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
        // Quantize continuous tint (-1..1) into 4 shared buckets (-1, 0, 1, 2) for GPU instancing.
        let bucket = ((variant.0.tint + 1.0) * 1.99).floor().clamp(0.0, 3.0) as i8 - 1;
        let key = (handle.0.id(), bucket);
        let shared = if let Some(existing) = buckets.get(&key) {
            existing.clone()
        } else {
            let Some(mut base) = materials.get(&handle.0).cloned() else {
                continue;
            };
            let tint = (bucket as f32 - 0.5) * 0.65;
            let colour = base.base_color.to_srgba();
            base.base_color = Color::srgba(
                (colour.red * (1.0 + tint * 0.15)).clamp(0.0, 1.0),
                (colour.green * (1.0 + tint * 0.08)).clamp(0.0, 1.0),
                (colour.blue * (1.0 - tint * 0.12)).clamp(0.0, 1.0),
                colour.alpha,
            );
            let created = rim_materials.add(crate::mobile_lighting::ZombieRimMaterial {
                base,
                extension: crate::mobile_lighting::ZombieRimExt::default(),
            });
            buckets.insert(key, created.clone());
            created
        };
        commands
            .entity(entity)
            .try_remove::<MeshMaterial3d<StandardMaterial>>()
            .try_insert(MeshMaterial3d(shared));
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
