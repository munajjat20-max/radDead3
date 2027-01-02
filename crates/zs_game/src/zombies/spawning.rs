//! Which zombies there are: the first ones, new ones out of sight, and letting go of far ones.

use super::*;
use crate::map::DRY_LAND;
use crate::shared::Interiors;
use zs_core::{Arena, NavGrid};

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

/// Spawns the test zombies, each with its own body and personality.
pub fn spawn_zombies(
    mut commands: Commands,
    assets: Res<AssetServer>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut graphs: ResMut<Assets<AnimationGraph>>,
) {
    let animations = (0..TOTAL_BODIES)
        .map(|body| {
            let clip = assets.load(GltfAssetLabel::Animation(0).from_asset(body_file(body)));
            let (graph, node) = AnimationGraph::from_clip(clip);
            (graphs.add(graph), node)
        })
        .collect();
    commands.insert_resource(ZombieAnimations(animations));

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
    let lamp_height = match variant.body {
        CRAWLER_BODY | CRAWLER_ONELEG_BODY => 0.6,
        SPIDER_BODY => 0.75,
        KNUCKLE_BODY => 1.45,
        _ => 2.15,
    };
    let lamp = commands
        .spawn((
            Mesh3d(lamps.ball.clone()),
            MeshMaterial3d(lamps.colour(ZombieState::Idle)),
            Transform::from_xyz(0.0, lamp_height * variant.scale, 0.0),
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
                    .with_scale(Vec3::splat(variant.scale)),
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
    if let Some((live, _)) = *crate::perf::LOAD {
        (caps.0.max_alive, caps.0.respawn_delay) = (live, 0.0);
    }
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
    let spot = if crate::perf::LOAD.is_some() {
        let mut rand = || spawner.rng.next_u32() as f32 / u32::MAX as f32;
        let (ahead, side) = (forward(player.body.yaw), forward(player.body.yaw - FRAC_PI_2));
        let at = you + ahead * (4.0 + 16.0 * rand()) + side * (12.0 * (rand() - 0.5));
        nav.0.is_free(at).then_some((at.x, at.y, player.body.yaw + PI, Archetype::Walker))
    } else if crate::map::is_on() {
        let live_positions: Vec<Ground> = zombies.iter().map(|b| b.0.position).collect();
        let settlement_center = crate::destruction::settlement_center(&arena.0);
        let rng = &mut spawner.rng;
        let rand = || rng.next_u32() as f32 / u32::MAX as f32;
        hidden_spot(
            &arena.0,
            &nav.0,
            &rooms,
            you,
            forward(player.body.yaw),
            &live_positions,
            settlement_center,
            rand,
        )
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

/// A free dry spot for a new zombie that the player cannot see appear: 20 to 90 m from `you`
/// and behind a wall, well behind their back, or far out of their central view (`facing` is the
/// way they look). Mostly outdoors so zombies roam the streets; inside a building about 15% of
/// the time when one is in reach. `rand` gives numbers from 0 up to 1.
fn hidden_spot(
    arena: &Arena,
    nav: &NavGrid,
    rooms: &Interiors,
    you: Ground,
    facing: Ground,
    live_positions: &[Ground],
    settlement_center: Ground,
    mut rand: impl FnMut() -> f32,
) -> Option<(f32, f32, f32)> {
    let near: Vec<Ground> = rooms
        .0
        .iter()
        .map(|room| room.center())
        .filter(|c| (20.0..90.0).contains(&c.distance(you)))
        .collect();
    let indoors = !near.is_empty() && rand() < 0.15;
    (0..24).find_map(|_| {
        let at = if indoors {
            let room = near[(rand() * near.len() as f32) as usize % near.len()];
            room + Ground::new(rand() - 0.5, rand() - 0.5) * 3.0
        } else {
            let angle = rand() * std::f32::consts::TAU;
            you + Ground::new(angle.cos(), angle.sin()) * (20.0 + 70.0 * rand())
        };
        let away = at - you;
        let dist = away.length();
        let dot = away.normalized_or_zero().dot(facing);
        let unseen = !arena.sight_clear(you, at)
            || (dist > 22.0 && dot < -0.2)
            || (dist > 45.0 && dot < 0.55);
        let clear_of_others = live_positions.iter().all(|p| p.distance(at) >= 2.5);
        let outside_settlement =
            at.distance(settlement_center) >= crate::destruction::SETTLEMENT_SAFE_RADIUS;
        let fine = unseen
            && clear_of_others
            && outside_settlement
            && arena.ground(at) > DRY_LAND
            && arena.is_walkable(at, 0.45)
            && nav.is_free(at);
        // Facing the player, so it starts out looking their way.
        fine.then(|| (at.x, at.y, (you - at).x.atan2(-(you - at).y)))
    })
}
