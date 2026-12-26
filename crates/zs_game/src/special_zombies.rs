//! What only the crawler, screamer, bloater and riot zombie do. The rules are in `zs_core`
//! (`crawl`, `special`); this file shows them: it poses the crawler's bones, lands its grabs,
//! sounds the screamer's call and wakes the others, bursts bloaters and rings the riot armour.

use bevy::prelude::*;
use zs_core::attack::swing_at;
use zs_core::crawl::{BONES, CrawlBody, CrawlInput, GUT_BONES, GUT_POINTS, STRANDS, finger_turn, grab_lands, leg_spot};
use zs_core::hit::Part;
use zs_core::special::blast_player;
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
                (pose_crawlers, pose_upright)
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
}

struct CrawlerBones {
    turned: [Entity; BONES.len()],
    guts: [[Entity; GUT_POINTS]; STRANDS],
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
        if variant.0.archetype != Archetype::Crawler {
            continue;
        }
        let floor = |at| drawn_floor(&arena.0, at);
        let body = CrawlBody::new(brain.0.position, brain.0.yaw, variant.0.scale, variant.0.attack_seed, &floor);
        // Without a `RagdollBody` the systems that pose a standing zombie pass it by.
        commands
            .entity(zombie)
            .remove::<RagdollBody>()
            .insert((OwnPose, Crawler { body, bones: None, attacking: 0.0 }));
    }
}

/// Finds the bones once the model is there.
fn bind(
    mut commands: Commands,
    mut new: Query<(Entity, &ZombieVariant, &mut HitSkeleton, Option<&mut Crawler>), Added<HitSkeleton>>,
    children: Query<&Children>,
    names: Query<&Name>,
    players: Query<(), With<AnimationPlayer>>,
    mut transforms: Query<&mut Transform>,
) {
    for (zombie, variant, mut skeleton, crawler) in &mut new {
        let find = |bone: &str| {
            children.iter_descendants(zombie).find(|e| {
                names.get(*e).is_ok_and(|n| n.as_str().strip_prefix("mixamorig:") == Some(bone))
            })
        };
        if let Some(mut crawler) = crawler {
            // Its leg bones carry guts, which stop no bullet.
            skeleton.0.retain(|part| !matches!(part.part, Part::Thigh | Part::Calf | Part::Foot));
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

fn pose_crawlers(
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
