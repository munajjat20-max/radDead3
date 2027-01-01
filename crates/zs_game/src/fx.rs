//! What flies off when something is hit: brick chips, glass shards, torn flesh and blood, dust
//! and sparks. They tumble, fall, bounce or stick on the floor, and shrink away. Breaking brick
//! and glass are heard too (`assets/audio/impacts`).

use bevy::audio::Volume;
use bevy::pbr::{NotShadowCaster, NotShadowReceiver};
use bevy::prelude::*;
use zs_core::{Arena, Rng, Vec2 as Ground};

use crate::settings::Settings;
use crate::shared::{ArenaRes, MAX_STEP_SECONDS};

/// Most pieces in the air or on the floor at once.
#[cfg(target_os = "android")]
const MAX_PIECES: usize = 96;
#[cfg(not(target_os = "android"))]
const MAX_PIECES: usize = 160;
/// The last share of a piece's life, spent shrinking away.
const SHRINK: f32 = 0.25;
/// The road surface lies this far over the land (`LIFT` in `tools/rebuild_roads.py`).
/// shortcut: added everywhere on bare land, so off the road pieces rest this much high; ask the
/// road mesh if that ever shows.
pub const ROAD_LIFT: f32 = 0.06;
/// Break sounds started in one frame at most.
const MAX_SOUNDS: usize = 3;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Stuff {
    Brick,
    Glass,
    Flesh,
    Blood,
    Dust,
    Spark,
    /// A big lump of a body that burst, and the red mist it leaves in the air.
    Gib,
    Mist,
}

/// How one kind of piece behaves.
struct Kind {
    /// Width, height and length in metres, before the random size.
    size: Vec3,
    /// Seconds it lasts, from..to.
    life: (f32, f32),
    /// Share of gravity it feels.
    fall: f32,
    /// Speed lost per second, as a share.
    drag: f32,
    /// Share of the fall it bounces back with; 0 sticks where it lands.
    bounce: f32,
}

fn kind(stuff: Stuff) -> Kind {
    let (size, life, fall, drag, bounce) = match stuff {
        Stuff::Brick => (Vec3::new(0.04, 0.028, 0.034), (1.6, 3.5), 1.0, 0.3, 0.3),
        Stuff::Glass => (Vec3::new(0.055, 0.01, 0.08), (2.0, 4.0), 1.0, 0.4, 0.25),
        Stuff::Flesh => (Vec3::new(0.045, 0.03, 0.055), (1.8, 3.5), 1.0, 0.5, 0.0),
        Stuff::Blood => (Vec3::new(0.012, 0.012, 0.03), (0.4, 1.0), 1.0, 1.2, 0.0),
        Stuff::Dust => (Vec3::splat(0.07), (0.5, 1.1), -0.04, 3.0, 0.0),
        Stuff::Spark => (Vec3::new(0.008, 0.008, 0.04), (0.12, 0.3), 0.6, 1.0, 0.4),
        Stuff::Gib => (Vec3::new(0.14, 0.10, 0.17), (2.5, 4.0), 1.0, 0.4, 0.0),
        Stuff::Mist => (Vec3::splat(0.30), (0.35, 0.75), 0.05, 3.5, 0.0),
    };
    Kind { size, life, fall, drag, bounce }
}

/// Throw `count` pieces from `at`, leaning along `along`, at about `speed` m/s.
#[derive(Event, Clone, Copy)]
pub struct Burst {
    stuff: Stuff,
    at: Vec3,
    along: Vec3,
    count: usize,
    speed: f32,
    /// Pieces start anywhere this near to `at`.
    spread: f32,
}

impl Burst {
    pub fn new(stuff: Stuff, at: Vec3, along: Vec3, count: usize, speed: f32) -> Self {
        Self { stuff, at, along, count, speed, spread: 0.0 }
    }

    pub fn spread(self, spread: f32) -> Self {
        Self { spread, ..self }
    }
}

#[derive(Component, Clone, Copy)]
pub(crate) struct Piece {
    stuff: Stuff,
    velocity: Vec3,
    /// Turning, in radians per second.
    spin: Vec3,
    age: f32,
    life: f32,
    size: Vec3,
    /// How high the floor is under where it was thrown from.
    floor: f32,
}

/// What something small comes to rest on, below `height`.
pub fn rest_height(arena: &Arena, at: Ground, height: f32) -> f32 {
    let top = arena.surface_below(at, height.max(arena.ground(at) + 0.05));
    if top <= arena.ground(at) { top + ROAD_LIFT } else { top }
}

/// Moves a piece one step: it slows, falls, and bounces or stays on the floor.
fn step(piece: &mut Piece, at: &mut Vec3, dt: f32) {
    let kind = kind(piece.stuff);
    piece.age += dt;
    piece.velocity *= (1.0 - kind.drag * dt).max(0.0);
    piece.velocity.y -= 9.8 * kind.fall * dt;
    *at += piece.velocity * dt;
    let rest = piece.floor + piece.size.y * 0.5;
    if at.y <= rest {
        at.y = rest;
        if kind.bounce > 0.0 && piece.velocity.y < -0.8 {
            piece.velocity.y *= -kind.bounce;
            piece.velocity.x *= 0.5;
            piece.velocity.z *= 0.5;
            piece.spin *= 0.5;
        } else {
            piece.velocity = Vec3::ZERO;
            piece.spin = Vec3::ZERO;
        }
    }
}

/// How big a piece is drawn: it shrinks at the end of its life, and dust swells as it goes.
fn scale(piece: &Piece) -> Vec3 {
    let left = 1.0 - piece.age / piece.life;
    let cloud = matches!(piece.stuff, Stuff::Dust | Stuff::Mist);
    let swell = if cloud { 1.0 + piece.age * 3.0 } else { 1.0 };
    let shrink = if cloud { left } else { left / SHRINK };
    piece.size * swell * shrink.clamp(0.0, 1.0)
}

type Look = (Handle<Mesh>, Handle<StandardMaterial>);

#[derive(Resource)]
pub(crate) struct FxAssets {
    brick: [Look; 2],
    glass: Look,
    flesh: [Look; 2],
    blood: Look,
    dust: Look,
    mist: Look,
    spark: Look,
    brick_sounds: Vec<Handle<AudioSource>>,
    glass_sounds: Vec<Handle<AudioSource>>,
}

pub struct FxPlugin;

impl Plugin for FxPlugin {
    fn build(&self, app: &mut App) {
        app.add_event::<Burst>()
            .add_systems(Startup, load)
            .add_systems(Update, (fly, throw_pieces, break_sounds));
    }
}

fn load(
    mut commands: Commands,
    assets: Res<AssetServer>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    // Unit shapes; each piece is stretched to its own size.
    let block = meshes.add(Cuboid::new(1.0, 1.0, 1.0));
    let shard = meshes.add(Tetrahedron::new(
        Vec3::new(0.0, 0.5, -0.5),
        Vec3::new(0.5, -0.3, 0.2),
        Vec3::new(-0.45, -0.2, 0.05),
        Vec3::new(0.05, -0.1, 0.55),
    ));
    let lump = meshes.add(Sphere::new(0.6).mesh().ico(0).expect("a coarse ball"));
    let mut solid = |color: Color, roughness: f32| {
        materials.add(StandardMaterial { base_color: color, perceptual_roughness: roughness, ..default() })
    };
    let clay = solid(Color::srgb(0.55, 0.24, 0.16), 0.95);
    let burnt = solid(Color::srgb(0.38, 0.16, 0.12), 0.95);
    let meat = solid(Color::srgb(0.36, 0.03, 0.03), 0.35);
    let gristle = solid(Color::srgb(0.55, 0.32, 0.26), 0.5);
    let blood = solid(Color::srgb(0.3, 0.005, 0.005), 0.2);
    let glass = materials.add(StandardMaterial {
        base_color: Color::srgba(0.72, 0.95, 0.85, 0.6),
        // A faint glow, so shards still glint in the dark.
        emissive: LinearRgba::rgb(0.03, 0.06, 0.05),
        perceptual_roughness: 0.05,
        reflectance: 1.0,
        alpha_mode: AlphaMode::Blend,
        double_sided: true,
        cull_mode: None,
        ..default()
    });
    let dust = materials.add(StandardMaterial {
        base_color: Color::srgba(0.55, 0.5, 0.45, 0.28),
        perceptual_roughness: 1.0,
        alpha_mode: AlphaMode::Blend,
        ..default()
    });
    let mist = materials.add(StandardMaterial {
        base_color: Color::srgba(0.24, 0.01, 0.015, 0.32),
        perceptual_roughness: 1.0,
        alpha_mode: AlphaMode::Blend,
        ..default()
    });
    let spark = materials.add(StandardMaterial {
        base_color: Color::srgb(1.0, 0.8, 0.3),
        unlit: true,
        alpha_mode: AlphaMode::Add,
        ..default()
    });
    let sounds = |name: &str| {
        (1..=3).map(|n| assets.load(format!("audio/impacts/{name}_{n:02}.ogg"))).collect()
    };
    commands.insert_resource(FxAssets {
        brick: [(block.clone(), clay), (shard.clone(), burnt)],
        glass: (shard, glass),
        flesh: [(lump.clone(), meat), (lump.clone(), gristle)],
        blood: (block.clone(), blood),
        dust: (lump.clone(), dust),
        mist: (lump, mist),
        spark: (block, spark),
        brick_sounds: sounds("brick_break"),
        glass_sounds: sounds("glass_break"),
    });
}

pub(crate) fn throw_pieces(
    mut commands: Commands,
    fx: Res<FxAssets>,
    arena: Res<ArenaRes>,
    mut bursts: EventReader<Burst>,
    pieces: Query<(), With<Piece>>,
    mut rng: Local<Option<Rng>>,
) {
    let rng = rng.get_or_insert_with(|| Rng::new(0x5A4D));
    let mut room = MAX_PIECES.saturating_sub(pieces.iter().len());
    for burst in bursts.read() {
        let count = burst.count.min(room);
        room -= count;
        let kind = kind(burst.stuff);
        // Just off the surface that was hit.
        let from = burst.at + burst.along * 0.03;
        let floor = rest_height(&arena.0, Ground::new(from.x, from.z), from.y + 0.05);
        for i in 0..count {
            let mut unit = || rng.signed() * 0.5 + 0.5;
            let life = kind.life.0 + (kind.life.1 - kind.life.0) * unit();
            let size = kind.size * (0.5 + unit());
            let speed = burst.speed * (0.35 + unit());
            let scatter = Vec3::new(rng.signed(), rng.signed(), rng.signed()) * 0.8;
            let spin = Vec3::new(rng.signed(), rng.signed(), rng.signed()) * 14.0;
            let velocity = (burst.along + scatter).normalize_or(burst.along) * speed;
            let piece = Piece { stuff: burst.stuff, velocity, spin, age: 0.0, life, size, floor };
            let (mesh, material) = match burst.stuff {
                Stuff::Brick => &fx.brick[i % 2],
                Stuff::Glass => &fx.glass,
                // Mostly meat, now and then something paler.
                Stuff::Flesh | Stuff::Gib => &fx.flesh[usize::from(i % 4 == 3)],
                Stuff::Blood => &fx.blood,
                Stuff::Dust => &fx.dust,
                Stuff::Mist => &fx.mist,
                Stuff::Spark => &fx.spark,
            };
            let turn = Quat::from_scaled_axis(spin);
            let start = from + Vec3::new(rng.signed(), rng.signed(), rng.signed()) * burst.spread;
            commands.spawn((
                piece,
                Mesh3d(mesh.clone()),
                MeshMaterial3d(material.clone()),
                Transform { translation: start, rotation: turn, scale: size },
                NotShadowCaster,
                NotShadowReceiver,
            ));
        }
    }
}

fn fly(
    mut commands: Commands,
    time: Res<Time>,
    arena: Res<ArenaRes>,
    mut pieces: Query<(Entity, &mut Piece, &mut Transform)>,
) {
    let dt = time.delta_secs().min(MAX_STEP_SECONDS);
    for (entity, mut piece, mut transform) in &mut pieces {
        // Re-sample the floor below moving gravity particles so flesh/gibs/blood never float
        // at an old porch/curb/slope elevation after flying horizontally.
        if kind(piece.stuff).fall > 0.0 && piece.velocity.length_squared() > 1e-4 {
            piece.floor = rest_height(
                &arena.0,
                Ground::new(transform.translation.x, transform.translation.z),
                transform.translation.y + 0.08,
            );
        }
        step(&mut piece, &mut transform.translation, dt);
        if piece.age >= piece.life {
            commands.entity(entity).despawn();
            continue;
        }
        transform.rotate(Quat::from_scaled_axis(piece.spin * dt));
        transform.scale = scale(&piece);
    }
}

fn break_sounds(
    mut commands: Commands,
    fx: Res<FxAssets>,
    settings: Res<Settings>,
    mut bursts: EventReader<Burst>,
    mut next: Local<usize>,
) {
    let clips = bursts.read().filter_map(|burst| match burst.stuff {
        Stuff::Brick => Some((&fx.brick_sounds, burst)),
        Stuff::Glass => Some((&fx.glass_sounds, burst)),
        _ => None,
    });
    for (pool, burst) in clips.take(MAX_SOUNDS) {
        *next += 1;
        // A few chips are quieter than a whole thing breaking.
        let loud = (burst.count as f32 / 24.0).clamp(0.4, 1.0);
        commands.spawn((
            AudioPlayer::new(pool[*next % pool.len()].clone()),
            PlaybackSettings::DESPAWN
                .with_spatial(true)
                .with_volume(Volume::Linear(settings.master * settings.effects * loud)),
            Transform::from_translation(burst.at),
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(stuff: Stuff, seconds: f32) -> (Piece, Vec3) {
        let size = kind(stuff).size;
        let velocity = Vec3::new(1.0, 1.0, 0.0);
        let mut piece = Piece { stuff, velocity, spin: Vec3::ONE, age: 0.0, life: 5.0, size, floor: 2.0 };
        let mut at = Vec3::new(0.0, 3.0, 0.0);
        for _ in 0..(seconds * 60.0) as usize {
            step(&mut piece, &mut at, 1.0 / 60.0);
            assert!(at.y >= 2.0, "through the floor");
        }
        (piece, at)
    }

    #[test]
    fn pieces_come_to_rest_on_the_floor_and_dust_does_not() {
        for stuff in [Stuff::Brick, Stuff::Glass, Stuff::Flesh, Stuff::Blood, Stuff::Gib] {
            let (piece, at) = run(stuff, 3.0);
            assert_eq!(piece.velocity, Vec3::ZERO, "{stuff:?}");
            assert!(at.y < 2.1);
        }
        assert!(run(Stuff::Dust, 1.0).1.y > 2.9, "dust hangs");
        assert_eq!(scale(&run(Stuff::Brick, 5.0).0), Vec3::ZERO, "gone at the end");
    }
}
