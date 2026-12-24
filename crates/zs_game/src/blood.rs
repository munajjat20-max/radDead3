//! Blood on the floor: a few splatters where a zombie is hit and a pool where it dies,
//! and the trail a crawler drags behind it.
//!
//! Each stain is a flat dark-red disc stretched a little and turned at random. They stay for
//! a while, shrink away at the end, and there are never more than `MAX_STAINS` at once (the
//! oldest go first), so a long fight does not slow the game.


use std::collections::HashMap;

use bevy::pbr::{NotShadowCaster, NotShadowReceiver};
use bevy::prelude::*;
use bevy::render::mesh::{Indices, PrimitiveTopology};
use bevy::render::render_asset::RenderAssetUsages;
use zs_core::{Rng, Vec2 as Ground};

use crate::shared::{ArenaRes, MAX_STEP_SECONDS, ZombieShot};
use crate::special_zombies::{Crawler, drawn_floor};
use crate::zombies::ZombieBrain;

/// Most stains on the floor at once.
#[cfg(target_os = "android")]
const MAX_STAINS: usize = 40;
#[cfg(not(target_os = "android"))]
const MAX_STAINS: usize = 120;
/// Seconds a splatter lasts, and a pool.
const SPLATTER_SECONDS: f32 = 40.0;
const POOL_SECONDS: f32 = 90.0;
/// The last seconds of a stain's life, spent shrinking away.
const SHRINK_SECONDS: f32 = 6.0;

/// Most smears of all the crawlers' trails at once, the metres between two and how long one lasts.
const MAX_SMEARS: usize = if cfg!(target_os = "android") { 60 } else { 160 };
const SMEAR_EVERY: f32 = 0.34;
const SMEAR_SECONDS: f32 = 22.0;
/// Steps in which a smear fades away; each is a material every smear shares.
const FADES: usize = 8;

/// One smear of a trail, with its age in seconds.
#[derive(Component)]
struct Smear(f32);

#[derive(Component)]
struct Stain {
    age: f32,
    life: f32,
    /// Width and length on the floor, in metres.
    size: Vec2,
}

#[derive(Resource)]
struct BloodAssets {
    disc: Handle<Mesh>,
    blots: [Handle<Mesh>; 3],
    blood: Handle<StandardMaterial>,
    smears: [Handle<StandardMaterial>; FADES],
}

pub struct BloodPlugin;

impl Plugin for BloodPlugin {
    fn build(&self, app: &mut App) {
        app.add_event::<Splash>()
            .add_systems(Startup, load_blood)
            .add_systems(Update, ((splatter, age_stains).chain(), (drag_trails, fade_smears).chain().run_if(crate::settings::playing)));
    }
}

fn load_blood(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    commands.insert_resource(BloodAssets {
        // A flat box, not a disc: the disc's fan of long thin triangles smeared into lines on the phone.
        disc: meshes.add(Cuboid::new(1.0, 1.0, 1.0)),
        blots: std::array::from_fn(|n| meshes.add(blot(n as u32))),
        blood: materials.add(StandardMaterial {
            base_color: Color::srgb(0.22, 0.01, 0.01),
            unlit: true,
            ..default()
        }),
        smears: std::array::from_fn(|i| {
            materials.add(StandardMaterial {
                base_color: Color::srgba(0.17, 0.008, 0.008, 0.85 * (1.0 - i as f32 / FADES as f32)),
                unlit: true,
                alpha_mode: AlphaMode::Blend,
                ..default()
            })
        }),
    });
}

/// A ragged flat blot about 1 m wide: eleven fat triangles, not the thin ones that smeared.
fn blot(seed: u32) -> Mesh {
    let mut rng = Rng::new(0xB107 + seed);
    let rim: Vec<Vec3> = (0..11)
        .map(|i| {
            let angle = i as f32 / 11.0 * std::f32::consts::TAU;
            let out = 0.44 + 0.17 * rng.signed();
            Vec3::new(angle.sin() * out, 0.0, angle.cos() * out)
        })
        .collect();
    let corners: Vec<Vec3> = (0..11).flat_map(|i| [Vec3::ZERO, rim[i], rim[(i + 1) % 11]]).collect();
    Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD)
        // Laid out like the box, so no shader has to be built at the first burst.
        .with_inserted_indices(Indices::U32((0..corners.len() as u32).collect()))
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, vec![[0.0, 0.0]; corners.len()])
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, vec![Vec3::Y; corners.len()])
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, corners)
}

/// A whole body's blood over the floor around here: a bloater burst.
#[derive(Event)]
pub struct Splash(pub Vec3);

/// Puts a splatter on the floor under every bullet that hits a zombie, a pool when it kills,
/// and a wide mess where one burst.
fn splatter(
    mut commands: Commands,
    assets: Res<BloodAssets>,
    arena: Res<ArenaRes>,
    mut shots: EventReader<ZombieShot>,
    mut splashes: EventReader<Splash>,
    mut rng: Local<Option<Rng>>,
) {
    let rng = rng.get_or_insert_with(|| Rng::new(0xB100D));
    let mut unit = move || rng.signed() * 0.5 + 0.5;
    let pools = splashes.read().map(|splash| (splash.0, (26, 1.7, 0.12, 0.6, POOL_SECONDS), true));
    let shots = shots.read().map(|shot| {
        (shot.at, if shot.killed { (5, 0.35, 0.25, 0.55, POOL_SECONDS) } else { (3, 1.1, 0.08, 0.2, SPLATTER_SECONDS) }, false)
    });
    for (place, (count, reach, smallest, biggest, life), ragged) in pools.chain(shots) {
        for stain in 0..count {
            let angle = unit() * std::f32::consts::TAU;
            let away = unit() * reach;
            let width = smallest + unit() * (biggest - smallest);
            let size = Vec2::new(width, width * (0.6 + unit() * 0.9));
            // Every stain sits at its own tiny height so two never flicker against each other.
            let at = Ground::new(place.x + angle.cos() * away, place.z + angle.sin() * away);
            let height = drawn_floor(&arena.0, at) + 0.004 + stain as f32 * 0.003 + unit() * 0.001;
            commands.spawn((
                Stain { age: 0.0, life, size },
                // A flat stain a few millimetres off the floor: a shadow from it flickers.
                NotShadowCaster,
                NotShadowReceiver,
                Mesh3d(if ragged { &assets.blots[stain % 3] } else { &assets.disc }.clone()),
                MeshMaterial3d(assets.blood.clone()),
                Transform {
                    translation: Vec3::new(
                        at.x,
                        height,
                        at.y,
                    ),
                    rotation: Quat::from_rotation_y(unit() * std::f32::consts::TAU),
                    scale: Vec3::new(size.x, 0.004, size.y),
                },
            ));
        }
    }
}

/// Leaves a smear behind every crawler for each [`SMEAR_EVERY`] metres it drags itself, lying with
/// the ground. None in water.
fn drag_trails(
    mut commands: Commands,
    assets: Res<BloodAssets>,
    arena: Res<ArenaRes>,
    crawlers: Query<(Entity, &ZombieBrain, &Crawler)>,
    mut last: Local<HashMap<Entity, Ground>>,
    mut count: Local<u32>,
) {
    last.retain(|entity, _| crawlers.contains(*entity));
    for (entity, brain, crawler) in &crawlers {
        if brain.0.is_dead() {
            continue;
        }
        let strands = crawler.body.guts();
        let tail = (strands[0][2] + strands[1][2]) * 0.5;
        let at = Ground::new(tail.x, tail.z);
        let from = *last.entry(entity).or_insert(at);
        let way = at - from;
        if way.length() < SMEAR_EVERY {
            continue;
        }
        last.insert(entity, at);
        // It was put somewhere else, not dragged there.
        if way.length() > 3.0 * SMEAR_EVERY {
            continue;
        }
        let middle = (at + from) * 0.5;
        if arena.0.water_depth(middle, arena.0.floor_at(middle)) > 0.0 {
            continue;
        }
        let point = |p: Ground| Vec3::new(p.x, drawn_floor(&arena.0, p), p.y);
        let side = Ground::new(-way.y, way.x).normalized_or_zero() * 0.15;
        let along = (point(at) - point(from)).normalize_or(Vec3::Z);
        let across = (point(middle + side) - point(middle - side)).normalize_or(Vec3::X);
        let up = across.cross(along).normalize_or(Vec3::Y);
        let up = if up.y < 0.0 { -up } else { up };
        *count = count.wrapping_add(1);
        // Never two of a height, so overlapping ends do not flicker; never two of a width.
        let height = 0.005 + (*count % 7) as f32 * 0.0012;
        let width = 0.13 + 0.05 * (*count as f32 * 2.4).sin();
        commands.spawn((
            Smear(0.0),
            NotShadowCaster,
            Mesh3d(assets.disc.clone()),
            MeshMaterial3d(assets.smears[0].clone()),
            Transform::from_translation(point(middle) + up * height)
                .looking_to(along, up)
                .with_scale(Vec3::new(width, 0.002, way.length() * 1.15)),
        ));
    }
}

/// Fades the trails, oldest first, and keeps them under their cap.
fn fade_smears(
    mut commands: Commands,
    time: Res<Time>,
    assets: Res<BloodAssets>,
    mut smears: Query<(Entity, &mut Smear, &mut MeshMaterial3d<StandardMaterial>)>,
) {
    let dt = time.delta_secs().min(MAX_STEP_SECONDS);
    // Over the cap everything ages faster, so the oldest are gone soon and none pops away.
    let hurry = (smears.iter().len() as f32 / MAX_SMEARS as f32).max(1.0).powi(8);
    for (entity, mut smear, mut material) in &mut smears {
        smear.0 += dt * hurry;
        let step = (smear.0 / SMEAR_SECONDS * FADES as f32) as usize;
        match assets.smears.get(step) {
            Some(look) => {
                material.set_if_neq(MeshMaterial3d(look.clone()));
            }
            None => commands.entity(entity).despawn(),
        }
    }
}

/// Ages the stains, shrinks the old ones away and keeps their number under the cap.
fn age_stains(
    mut commands: Commands,
    time: Res<Time>,
    mut stains: Query<(Entity, &mut Stain, &mut Transform)>,
) {
    let dt = time.delta_secs().min(MAX_STEP_SECONDS);
    for (entity, mut stain, mut transform) in &mut stains {
        stain.age += dt;
        let left = stain.life - stain.age;
        if left <= 0.0 {
            commands.entity(entity).despawn();
            continue;
        }
        let k = (left / SHRINK_SECONDS).min(1.0);
        transform.scale = Vec3::new(stain.size.x * k, 0.004, stain.size.y * k);
    }
    let too_many = stains.iter().count().saturating_sub(MAX_STAINS);
    if too_many > 0 {
        let mut oldest: Vec<(f32, Entity)> = stains.iter().map(|(e, s, _)| (s.age, e)).collect();
        oldest.sort_by(|a, b| b.0.total_cmp(&a.0));
        for (_, entity) in oldest.into_iter().take(too_many) {
            commands.entity(entity).despawn();
        }
    }
}
