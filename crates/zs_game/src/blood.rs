//! Blood on the floor: a few splatters where a zombie is hit and a pool where it dies.
//!
//! Each stain is a flat dark-red disc stretched a little and turned at random. They stay for
//! a while, shrink away at the end, and there are never more than `MAX_STAINS` at once (the
//! oldest go first), so a long fight does not slow the game.


use bevy::pbr::{NotShadowCaster, NotShadowReceiver};
use bevy::prelude::*;
use zs_core::Rng;

use crate::shared::{MAX_STEP_SECONDS, ZombieShot};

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
    blood: Handle<StandardMaterial>,
}

pub struct BloodPlugin;

impl Plugin for BloodPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, load_blood)
            .add_systems(Update, (splatter, age_stains).chain());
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
        blood: materials.add(StandardMaterial {
            base_color: Color::srgb(0.22, 0.01, 0.01),
            unlit: true,
            ..default()
        }),
    });
}

/// Puts a splatter on the floor under every bullet that hits a zombie, and a pool when it kills.
fn splatter(
    mut commands: Commands,
    assets: Res<BloodAssets>,
    mut shots: EventReader<ZombieShot>,
    mut rng: Local<Option<Rng>>,
) {
    let rng = rng.get_or_insert_with(|| Rng::new(0xB100D));
    let mut unit = move || rng.signed() * 0.5 + 0.5;
    for shot in shots.read() {
        let (count, reach, smallest, biggest, life) = if shot.killed {
            (5, 0.35, 0.25, 0.55, POOL_SECONDS)
        } else {
            (3, 1.1, 0.08, 0.2, SPLATTER_SECONDS)
        };
        for stain in 0..count {
            let angle = unit() * std::f32::consts::TAU;
            let away = unit() * reach;
            let width = smallest + unit() * (biggest - smallest);
            let size = Vec2::new(width, width * (0.6 + unit() * 0.9));
            // Every stain sits at its own tiny height so two never flicker against each other.
            let height = 0.004 + stain as f32 * 0.003 + unit() * 0.001;
            commands.spawn((
                Stain { age: 0.0, life, size },
                // A flat stain a few millimetres off the floor: a shadow from it flickers.
                NotShadowCaster,
                NotShadowReceiver,
                Mesh3d(assets.disc.clone()),
                MeshMaterial3d(assets.blood.clone()),
                Transform {
                    translation: Vec3::new(
                        shot.at.x + angle.cos() * away,
                        height,
                        shot.at.z + angle.sin() * away,
                    ),
                    rotation: Quat::from_rotation_y(unit() * std::f32::consts::TAU),
                    scale: Vec3::new(size.x, 0.004, size.y),
                },
            ));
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
