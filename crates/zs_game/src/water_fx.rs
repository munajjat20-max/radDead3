//! Water: splashes with their sound, holding the breath, and how it looks with the eyes under.
//! The rules (depth, swimming, air) are in `zs_core::water` and `zs_core::movement`.

use bevy::audio::Volume;
use bevy::pbr::{NotShadowCaster, NotShadowReceiver};
use bevy::prelude::*;
use zs_core::health::pulse;
use zs_core::water::{Breath, WaterConfig};
use zs_core::{Arena, Rng, Vec2 as Ground};

use crate::player::{Player, PlayerCamera};
use crate::player_health::PlayerHealthRes;
use crate::settings::Settings;
use crate::shared::{ArenaRes, MAX_STEP_SECONDS};
use crate::vehicles::Driving;
use crate::zombies::ZombieBrain;

/// Something broke the surface at `at`. `size` is how big, in metres: a foot 0.2, a bullet 0.5,
/// a body 1.
#[derive(Event, Clone, Copy)]
pub struct Splash {
    pub at: Vec3,
    pub size: f32,
}

impl Splash {
    pub const FOOT: f32 = 0.2;
    pub const SHOT: f32 = 0.5;
    pub const BODY: f32 = 1.0;

    /// The splash of a thing flying from `from` to `to`, if it goes into water on the way, and
    /// how far along that is (0 to 1).
    pub fn between(arena: &Arena, from: Vec3, to: Vec3, size: f32) -> Option<(f32, Self)> {
        let t = arena.water_entry(Ground::new(from.x, from.z), Ground::new(to.x, to.z), from.y, to.y)?;
        Some((t, Self { at: from.lerp(to, t), size }))
    }
}

/// Most drops and rings at once.
const MAX_PIECES: usize = 90;
/// Splash sounds started in one frame at most.
const MAX_SOUNDS: usize = 3;
/// Splashes farther than this from the player are not drawn or heard, in metres.
const RANGE: f32 = 60.0;
/// Seconds between two steps of a wading zombie, and how near it must be to splash.
const ZOMBIE_STEP: f32 = 0.55;
const ZOMBIE_RANGE: f32 = 25.0;
/// Seconds between two drowning pains: a red flash every frame would be a red screen.
const PAIN_EVERY: f32 = 0.5;
/// Colour over the view with the eyes under water; the fog (`daynight.rs`) does most of it.
const MURK: Color = Color::srgba(0.03, 0.06, 0.03, 0.3);

/// The player's breath, and whether the eyes are under water this frame.
#[derive(Resource)]
pub struct Breathing {
    breath: Breath,
    pub head_under: bool,
    /// Health lost since the last pain.
    hurt: f32,
    since_pain: f32,
}

impl Default for Breathing {
    fn default() -> Self {
        Self { breath: Breath::new(&WaterConfig::default()), head_under: false, hurt: 0.0, since_pain: 0.0 }
    }
}

#[derive(Component)]
struct Drop {
    velocity: Vec3,
    surface: f32,
}

#[derive(Component)]
struct Ring {
    age: f32,
    size: f32,
}

#[derive(Component)]
struct Murk;
#[derive(Component)]
struct AirBox;
#[derive(Component)]
struct AirBar;
#[derive(Component)]
struct AirText;

#[derive(Resource)]
struct WaterAssets {
    drop: Handle<Mesh>,
    ring: Handle<Mesh>,
    /// Fresh to faded: a ring goes through them as it spreads.
    foam: [Handle<StandardMaterial>; 3],
    step: Vec<Handle<AudioSource>>,
    shot: Vec<Handle<AudioSource>>,
    splash: Vec<Handle<AudioSource>>,
}

pub struct WaterFxPlugin;

impl Plugin for WaterFxPlugin {
    fn build(&self, app: &mut App) {
        app.add_event::<Splash>()
            .init_resource::<Breathing>()
            .add_systems(Startup, (load, spawn_overlay))
            .add_systems(
                Update,
                ((breathe, show_breath).chain().after(crate::player::drive_player), wading_zombies, splash, fly)
                    .run_if(crate::settings::playing),
            );
    }
}

fn load(
    mut commands: Commands,
    assets: Res<AssetServer>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let foam = [0.3, 0.17, 0.07].map(|alpha| {
        materials.add(StandardMaterial {
            base_color: Color::srgba(0.72, 0.8, 0.8, alpha),
            perceptual_roughness: 0.35,
            alpha_mode: AlphaMode::Blend,
            ..default()
        })
    });
    let sounds = |name: &str| (1..=3).map(|n| assets.load(format!("audio/water/{name}_{n:02}.ogg"))).collect();
    commands.insert_resource(WaterAssets {
        drop: meshes.add(Sphere::new(0.5).mesh().ico(0).expect("a coarse ball")),
        ring: meshes.add(Annulus::new(0.93, 1.0).mesh().resolution(32).build().rotated_by(Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2))),
        foam,
        step: sounds("water_step"),
        shot: sounds("water_shot"),
        splash: sounds("water_splash"),
    });
}

/// The murk over the view and, above the heart monitor, the air that is left.
fn spawn_overlay(mut commands: Commands) {
    commands.spawn((
        Murk,
        Node { position_type: PositionType::Absolute, width: Val::Percent(100.0), height: Val::Percent(100.0), ..default() },
        BackgroundColor(MURK),
        GlobalZIndex(-2),
        Visibility::Hidden,
    ));
    commands
        .spawn((
            AirBox,
            Node {
                position_type: PositionType::Absolute,
                left: Val::Px(18.0),
                bottom: Val::Px(92.0),
                width: Val::Px(250.0),
                height: Val::Px(22.0),
                ..default()
            },
            BackgroundColor(Color::srgba(0.0, 0.0, 0.0, 0.45)),
            Visibility::Hidden,
        ))
        .with_children(|parent| {
            parent.spawn((
                AirBar,
                Node { position_type: PositionType::Absolute, height: Val::Percent(100.0), ..default() },
                BackgroundColor(Color::NONE),
            ));
            parent.spawn((
                AirText,
                Text::default(),
                TextFont { font_size: 15.0, ..default() },
                TextColor(Color::WHITE),
                Node { position_type: PositionType::Absolute, left: Val::Px(8.0), top: Val::Px(2.0), ..default() },
            ));
        });
}

/// Uses up the air while the eyes are under, and then the health.
pub fn breathe(
    time: Res<Time>,
    arena: Res<ArenaRes>,
    driving: Res<Driving>,
    player: Single<&Player>,
    camera: Single<&Transform, With<PlayerCamera>>,
    mut breathing: ResMut<Breathing>,
    mut health: ResMut<PlayerHealthRes>,
    mut was_dead: Local<bool>,
) {
    // Back from the dead with full lungs.
    if std::mem::replace(&mut *was_dead, health.0.is_dead()) && !health.0.is_dead() {
        *breathing = Breathing::default();
    }
    let dt = time.delta_secs().min(MAX_STEP_SECONDS);
    let under = driving.car.is_none() && player.body.water(&arena.0, camera.translation.y).head_under;
    breathing.head_under = under;
    breathing.since_pain += dt;
    let lost = breathing.breath.update(under, &WaterConfig::default(), dt);
    breathing.hurt = if lost > 0.0 { breathing.hurt + lost } else { 0.0 };
    if breathing.hurt > 0.0 && breathing.since_pain >= PAIN_EVERY {
        health.0.take(breathing.hurt, Ground::ZERO);
        breathing.hurt = 0.0;
        breathing.since_pain = 0.0;
    }
}

fn show_breath(
    breathing: Res<Breathing>,
    mut murk: Single<&mut Visibility, (With<Murk>, Without<AirBox>)>,
    mut air_box: Single<&mut Visibility, With<AirBox>>,
    mut bar: Single<(&mut Node, &mut BackgroundColor), With<AirBar>>,
    mut text: Single<&mut Text, With<AirText>>,
) {
    let shown = |yes| if yes { Visibility::Inherited } else { Visibility::Hidden };
    murk.set_if_neq(shown(breathing.head_under));
    let (air, full) = (breathing.breath.air(), WaterConfig::default().air_seconds);
    air_box.set_if_neq(shown(air < full));
    if air >= full {
        return;
    }
    // The heart monitor's colours: green, then yellow, then red.
    let [r, g, b] = pulse(air / full).colour;
    bar.0.width = Val::Percent(air / full * 100.0);
    bar.1.0 = Color::srgba(r, g, b, 0.55);
    let figure = format!("AIR {}", air.ceil() as i32);
    if text.0 != figure {
        text.0 = figure;
    }
}

/// Zombies near the player splash as they wade.
fn wading_zombies(
    time: Res<Time>,
    arena: Res<ArenaRes>,
    player: Single<&Player>,
    zombies: Query<&ZombieBrain>,
    mut clock: Local<f32>,
    mut splashes: EventWriter<Splash>,
) {
    *clock += time.delta_secs();
    if *clock < ZOMBIE_STEP {
        return;
    }
    *clock = 0.0;
    for brain in &zombies {
        let zombie = &brain.0;
        let at = zombie.position;
        if zombie.is_dead()
            || at.distance(player.body.position) > ZOMBIE_RANGE
            || zombie.velocity.length() < 0.3
            || arena.0.water_depth(at, arena.0.floor_at(at)) < 0.05
        {
            continue;
        }
        if let Some(level) = arena.0.water_level(at) {
            splashes.write(Splash { at: Vec3::new(at.x, level, at.y), size: Splash::FOOT });
        }
    }
}

fn splash(
    mut commands: Commands,
    assets: Res<WaterAssets>,
    settings: Res<Settings>,
    player: Single<&Player>,
    pieces: Query<(), Or<(With<Drop>, With<Ring>)>>,
    mut splashes: EventReader<Splash>,
    mut rng: Local<Option<Rng>>,
) {
    let rng = rng.get_or_insert_with(|| Rng::new(0x3A7E));
    let mut room = MAX_PIECES.saturating_sub(pieces.iter().len());
    let you = player.body.position;
    let near = splashes.read().filter(|s| Ground::new(s.at.x, s.at.z).distance(you) < RANGE);
    for (n, Splash { at, size }) in near.copied().enumerate() {
        if n < MAX_SOUNDS {
            let pool = if size < 0.35 { &assets.step } else if size < 0.75 { &assets.shot } else { &assets.splash };
            let pick = ((rng.signed() * 0.5 + 0.5) * pool.len() as f32) as usize % pool.len();
            commands.spawn((
                AudioPlayer::new(pool[pick].clone()),
                PlaybackSettings::DESPAWN
                    .with_spatial(true)
                    .with_speed(1.0 + rng.signed() * 0.08)
                    .with_volume(Volume::Linear(settings.master * settings.effects * (0.45 + size * 0.5))),
                Transform::from_translation(at),
            ));
        }
        let drops = (6.0 + size * 20.0) as usize;
        if room < drops + 1 {
            continue;
        }
        room -= drops + 1;
        commands.spawn((
            Ring { age: 0.0, size },
            Mesh3d(assets.ring.clone()),
            MeshMaterial3d(assets.foam[0].clone()),
            // Above the waves, or the water would cut the ring to pieces.
            Transform::from_translation(at + Vec3::Y * 0.04).with_scale(Vec3::splat(0.05)),
            NotShadowCaster,
            NotShadowReceiver,
        ));
        for _ in 0..drops {
            let up = (rng.signed() * 0.5 + 0.5) * 1.6 + 1.0;
            let speed = size.sqrt();
            commands.spawn((
                Drop { velocity: Vec3::new(rng.signed() * 0.9, up * 1.4, rng.signed() * 0.9) * speed, surface: at.y },
                Mesh3d(assets.drop.clone()),
                MeshMaterial3d(assets.foam[0].clone()),
                Transform::from_translation(at).with_scale(Vec3::new(1.0, 1.8, 1.0) * (0.014 + 0.012 * size)),
                NotShadowCaster,
                NotShadowReceiver,
            ));
        }
    }
}

fn fly(
    mut commands: Commands,
    time: Res<Time>,
    assets: Res<WaterAssets>,
    mut drops: Query<(Entity, &mut Drop, &mut Transform), Without<Ring>>,
    mut rings: Query<(Entity, &mut Ring, &mut Transform, &mut MeshMaterial3d<StandardMaterial>)>,
) {
    let dt = time.delta_secs().min(MAX_STEP_SECONDS);
    for (entity, mut drop, mut transform) in &mut drops {
        drop.velocity.y -= 9.8 * dt;
        transform.translation += drop.velocity * dt;
        if transform.translation.y < drop.surface {
            commands.entity(entity).despawn();
        }
    }
    for (entity, mut ring, mut transform, mut material) in &mut rings {
        ring.age += dt;
        let life = 0.6 + ring.size * 0.6;
        let along = ring.age / life;
        if along >= 1.0 {
            commands.entity(entity).despawn();
            continue;
        }
        transform.scale = Vec3::new(1.0, 1.0, 1.0) * (0.05 + ring.size * 1.3 * along.sqrt());
        let look = &assets.foam[(along * 3.0) as usize];
        if material.0 != *look {
            material.0 = look.clone();
        }
    }
}
