//! Bullets and what they do: muzzle flash, tracers, hits on zombies and on the room.
//!
//! A shot starts at the gun's muzzle, not at the eye, and flies along the gun's own forward
//! (tilted just enough to cross the sight line at `ZERO_METERS`, the way a rifle is zeroed).
//! Each frame the bullet's step is swept against the zombies' bodies and the room, so even the
//! sniper rifle's 900 m/s cannot skip over a zombie. What a hit does is decided in `zs_core`
//! (`Zombie::take_shot`); this file only finds the hit; `fx.rs` throws the blood, chips and glass.

use std::f32::consts::{FRAC_PI_2, PI};

use bevy::asset::RenderAssetUsages;
use bevy::pbr::NotShadowCaster;
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use zs_core::hit::{Hit, Zone, falloff, part_radii, segment_vs_body, segment_vs_capsule};
use zs_core::throwable::Kind;
use zs_core::{Rng, Vec2 as Ground, WeaponClass, WeaponKind};

use crate::fx::{Burst, Stuff};
use crate::player::Player;
use crate::throwables::Thing;
use crate::shared::{
    ArenaRes, GunSound, MAX_STEP_SECONDS, SightRay, SurfaceShot, ZombieShot,
};
use crate::water_fx::Splash;
use crate::special_zombies::ArmourHit;
use crate::weapons::WeaponPivot;
use crate::zombies::{HitSkeleton, ZombieBrain, ZombieVariant};

/// Distance at which the bullet's path crosses the sight line, in metres.
const ZERO_METERS: f32 = 30.0;
/// A bullet that has flown this far is gone, in metres.
const MAX_RANGE: f32 = 250.0;
/// Longest streak a tracer draws, in metres.
const TRACER_LENGTH: f32 = 3.0;
/// Seconds the muzzle flash stays lit.
const FLASH_SECONDS: f32 = 0.06;
/// Maximum simultaneous muzzle smoke puffs (kept low for Android fill-rate).
#[cfg(target_os = "android")]
const MAX_SMOKE_PUFFS: usize = 36;
#[cfg(not(target_os = "android"))]
const MAX_SMOKE_PUFFS: usize = 64;
/// How near a bullet must pass the middle of a thrown brick or bottle to break it, in metres.
const THING_RADIUS: f32 = 0.13;

/// Where the barrel ends, in the gun's own space (found from each model's furthest forward vertices).
pub fn muzzle_point(kind: WeaponKind) -> Vec3 {
    match kind {
        WeaponKind::M1911 => Vec3::new(0.0001, 0.0565, -0.1775),
        WeaponKind::Glock19 => Vec3::new(-0.0002, 0.0519, -0.1481),
        WeaponKind::Ak47 => Vec3::new(-0.006, 0.058, -0.5339),
        WeaponKind::M4 => Vec3::new(0.0, 0.0699, -0.615),
        WeaponKind::Shotgun => Vec3::new(0.0005, 0.0189, -0.75),
        WeaponKind::Awm => Vec3::new(-0.0037, 0.0072, -0.955),
        WeaponKind::Marten => Vec3::new(0.0, 0.0800, -0.3925),
        WeaponKind::Ump9 => Vec3::new(0.0, 0.0835, -0.4144),
    }
}

/// How big the muzzle flash is, relative to a rifle's.
fn flash_size(kind: WeaponKind) -> f32 {
    match kind {
        WeaponKind::M1911 | WeaponKind::Glock19 => 0.7,
        WeaponKind::Marten | WeaponKind::Ump9 => 0.6,
        WeaponKind::Ak47 | WeaponKind::M4 => 1.0,
        WeaponKind::Shotgun => 1.5,
        WeaponKind::Awm => 1.8,
    }
}

/// A bullet in flight.
#[derive(Component)]
pub struct Bullet {
    /// Where the front of the bullet is.
    head: Vec3,
    velocity: Vec3,
    /// Metres flown so far.
    travelled: f32,
    damage: f32,
    impact: f32,
    /// What fired it: armour stops some rounds.
    class: WeaponClass,
    effective_range: f32,
    /// Where the shooter stood, so a zombie that is hit knows where to look.
    shooter: Ground,
}

/// The light and the star of a shot at the muzzle. Lit for a few frames, then hidden.
#[derive(Component, Default)]
pub struct MuzzleFlash {
    time_left: f32,
}

/// Builds a soft, irregular wispy smoke alpha texture (not a hard circle/sphere).
fn smoke_wisp_texture() -> Image {
    const SIZE: usize = 64;
    let mut data = Vec::with_capacity(SIZE * SIZE * 4);
    for y in 0..SIZE {
        for x in 0..SIZE {
            let u = (x as f32 / (SIZE - 1) as f32) * 2.0 - 1.0;
            let v = (y as f32 / (SIZE - 1) as f32) * 2.0 - 1.0;
            // Elongated vertical wisp with gentle S-curve curl.
            let curl = (v * 3.1).sin() * 0.22;
            let dx = (u - curl) * 1.45;
            let dy = v * 0.92;
            let r2 = dx * dx + dy * dy;
            let falloff = (1.0 - r2).clamp(0.0, 1.0);
            let n = ((u * 7.3 + v * 5.1).sin() * 0.5 + 0.5)
                * ((v * 11.7 - u * 4.9).cos() * 0.5 + 0.5);
            let alpha = (falloff * falloff * (0.45 + 0.55 * n)).clamp(0.0, 1.0);
            data.extend_from_slice(&[218, 222, 226, (alpha * 255.0) as u8]);
        }
    }
    Image::new(
        Extent3d {
            width: SIZE as u32,
            height: SIZE as u32,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        data,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::default(),
    )
}

/// One drifting, curling muzzle smoke wisp spawned after a gunshot.
#[derive(Component)]
pub struct SmokePuff {
    velocity: Vec3,
    age: f32,
    lifetime: f32,
    start_scale: f32,
    grow_rate: f32,
    base_alpha: f32,
    roll: f32,
    phase: f32,
}

/// The tracer and smoke wisp assets every bullet shares.
#[derive(Resource)]
pub struct HitFx {
    tracer_mesh: Handle<Mesh>,
    tracer: Handle<StandardMaterial>,
    smoke_mesh: Handle<Mesh>,
    smoke_tex: Handle<Image>,
}

/// Builds the tracer and the muzzle flash on the gun.
pub fn spawn_muzzle_flash(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut images: ResMut<Assets<Image>>,
    pivot: Single<Entity, With<WeaponPivot>>,
) {
    commands.insert_resource(HitFx {
        tracer_mesh: meshes.add(Cuboid::new(0.012, 0.012, 1.0)),
        tracer: materials.add(StandardMaterial {
            base_color: Color::srgb(1.0, 0.85, 0.45),
            unlit: true,
            alpha_mode: AlphaMode::Add,
            ..default()
        }),
        smoke_mesh: meshes.add(Rectangle::new(1.0, 1.4)),
        smoke_tex: images.add(smoke_wisp_texture()),
    });

    let glow = materials.add(StandardMaterial {
        base_color: Color::srgb(1.0, 0.78, 0.32),
        unlit: true,
        alpha_mode: AlphaMode::Add,
        double_sided: true,
        cull_mode: None,
        ..default()
    });
    let core = materials.add(StandardMaterial {
        base_color: Color::srgb(1.0, 0.97, 0.8),
        unlit: true,
        alpha_mode: AlphaMode::Add,
        double_sided: true,
        cull_mode: None,
        ..default()
    });
    let star = meshes.add(Rectangle::new(0.22, 0.02));
    let streak = meshes.add(Rectangle::new(0.06, 0.24));
    let disc = meshes.add(Circle::new(0.04));
    commands.entity(*pivot).with_children(|gun| {
        gun.spawn((
            MuzzleFlash::default(),
            Transform::default(),
            Visibility::Hidden,
        ))
        .with_children(|flash| {
            flash.spawn((
                NotShadowCaster,
                Mesh3d(disc),
                MeshMaterial3d(core),
                Transform::from_xyz(0.0, 0.0, -0.01),
            ));
            // A star of spikes facing the shooter.
            for i in 0..3 {
                flash.spawn((
                    NotShadowCaster,
                    Mesh3d(star.clone()),
                    MeshMaterial3d(glow.clone()),
                    Transform::from_xyz(0.0, 0.0, -0.02)
                        .with_rotation(Quat::from_rotation_z(i as f32 * PI / 3.0)),
                ));
            }
            // Two crossed streaks along the barrel, seen from the side.
            for i in 0..2 {
                flash.spawn((
                    NotShadowCaster,
                    Mesh3d(streak.clone()),
                    MeshMaterial3d(glow.clone()),
                    Transform::from_xyz(0.0, 0.0, -0.12).with_rotation(
                        Quat::from_rotation_z(i as f32 * FRAC_PI_2)
                            * Quat::from_rotation_x(FRAC_PI_2),
                    ),
                ));
            }
            flash.spawn((
                PointLight {
                    intensity: 75_000.0,
                    range: 4.5,
                    color: Color::srgb(1.0, 0.7, 0.35),
                    shadows_enabled: false,
                    ..default()
                },
                Transform::from_xyz(0.0, 0.0, -0.08),
            ));
        });
    });
}

fn random(rng: &mut Rng) -> f32 {
    (rng.signed() + 1.0) * 0.5
}

/// Starts a bullet (or the shotgun's pellets) and the muzzle flash for every shot fired.
pub fn fire_bullets(
    mut commands: Commands,
    mut shots: EventReader<GunSound>,
    fx: Option<Res<HitFx>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    sight: Res<SightRay>,
    player: Single<&Player>,
    pivot: Single<&GlobalTransform, With<WeaponPivot>>,
    mut flash: Single<(&mut MuzzleFlash, &mut Transform, &mut Visibility)>,
    smoke_query: Query<(), With<SmokePuff>>,
    mut rng: Local<Option<Rng>>,
) {
    let rng = rng.get_or_insert_with(|| Rng::new(0x5107));
    let Some(fx) = fx else {
        return;
    };
    for event in shots.read() {
        let GunSound::Shot(kind) = *event else {
            continue;
        };
        let spec = kind.spec();
        let muzzle = pivot.transform_point(muzzle_point(kind));
        let Some(ray) = sight.0 else {
            continue;
        };
        // Cross the sight line at the zeroing distance, like a zeroed rifle.
        let target = ray.origin + *ray.direction * ZERO_METERS;
        let aimed = (target - muzzle).normalize_or(*ray.direction);
        let side = aimed.cross(Vec3::Y).normalize_or(Vec3::X);
        let up = side.cross(aimed);
        let spread = spec.spread_degrees.to_radians().tan();
        for _ in 0..spec.pellets.max(1) {
            let radius = random(rng).sqrt() * spread;
            let angle = rng.signed() * PI;
            let direction =
                (aimed + side * (radius * angle.cos()) + up * (radius * angle.sin())).normalize();
            commands.spawn((
                Bullet {
                    head: muzzle,
                    velocity: direction * spec.muzzle_speed,
                    travelled: 0.0,
                    damage: spec.damage,
                    impact: spec.impact,
                    class: kind.class(),
                    effective_range: spec.effective_range,
                    shooter: player.body.position,
                },
                NotShadowCaster,
                Mesh3d(fx.tracer_mesh.clone()),
                MeshMaterial3d(fx.tracer.clone()),
                Transform::from_translation(muzzle).looking_to(direction, Vec3::Y),
            ));
        }
        let (state, transform, visibility) = &mut *flash;
        state.time_left = FLASH_SECONDS;
        let aiming = 1.0 - 0.55 * player.aim.blend();
        transform.translation = muzzle_point(kind);
        transform.rotation = Quat::from_rotation_z(rng.signed() * PI);
        transform.scale = Vec3::splat(flash_size(kind) * aiming * (0.85 + 0.3 * random(rng)));
        **visibility = Visibility::Inherited;

        // Subtle wispy gunsmoke: low opacity, elongated curling billboards flowing upward.
        let mut room = MAX_SMOKE_PUFFS.saturating_sub(smoke_query.iter().count());
        let puffs = if matches!(kind, WeaponKind::Shotgun | WeaponKind::Awm) { 2 } else { 1 };
        let size_mul = flash_size(kind).min(1.3);
        for i in 0..puffs {
            if room == 0 {
                break;
            }
            room -= 1;
            let drift = aimed * (0.22 + 0.30 * random(rng) + i as f32 * 0.10)
                + side * (rng.signed() * 0.10)
                + Vec3::Y * (0.32 + 0.25 * random(rng));
            let base_alpha = 0.07 + 0.04 * random(rng);
            let mat = materials.add(StandardMaterial {
                base_color: Color::srgba(0.76, 0.78, 0.80, base_alpha),
                base_color_texture: Some(fx.smoke_tex.clone()),
                perceptual_roughness: 1.0,
                alpha_mode: AlphaMode::Blend,
                double_sided: true,
                cull_mode: None,
                unlit: false,
                ..default()
            });
            let start_scale = (0.065 + 0.030 * random(rng)) * size_mul;
            commands.spawn((
                SmokePuff {
                    velocity: drift,
                    age: 0.0,
                    lifetime: 0.65 + 0.35 * random(rng),
                    start_scale,
                    grow_rate: (0.18 + 0.10 * random(rng)) * size_mul,
                    base_alpha,
                    roll: rng.signed() * 0.45,
                    phase: random(rng) * std::f32::consts::TAU,
                },
                Mesh3d(fx.smoke_mesh.clone()),
                MeshMaterial3d(mat),
                Transform::from_translation(muzzle + aimed * 0.04)
                    .with_scale(Vec3::new(start_scale * 0.75, start_scale * 1.2, 1.0)),
                NotShadowCaster,
            ));
        }
    }
}

/// Expands, curls upward, faces the camera, and gently fades muzzle smoke wisps.
pub fn animate_smoke(
    mut commands: Commands,
    time: Res<Time>,
    cam: Single<&GlobalTransform, With<crate::player::PlayerCamera>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut puffs: Query<(Entity, &mut SmokePuff, &mut Transform, &MeshMaterial3d<StandardMaterial>)>,
) {
    let dt = time.delta_secs().min(MAX_STEP_SECONDS);
    let eye = cam.translation();
    for (entity, mut puff, mut transform, mat_handle) in &mut puffs {
        puff.age += dt;
        if puff.age >= puff.lifetime {
            commands.entity(entity).despawn();
            continue;
        }
        let t = puff.age / puff.lifetime;
        // Soft thermal rise + gentle sideways curl.
        puff.velocity.y += 0.28 * dt;
        puff.velocity.x += (puff.age * 4.5 + puff.phase).sin() * 0.14 * dt;
        puff.velocity *= (-2.8 * dt).exp();
        transform.translation += puff.velocity * dt;
        transform.look_at(eye, Vec3::Y);
        transform.rotate_local_z(puff.roll + puff.age * 0.35);
        let scale = puff.start_scale + puff.grow_rate * puff.age;
        transform.scale = Vec3::new(scale * 0.85, scale * (1.25 + t * 0.35), 1.0);
        if let Some(mat) = materials.get_mut(&mat_handle.0) {
            let fade = (1.0 - t) * (1.0 - t);
            mat.base_color = Color::srgba(0.76, 0.78, 0.80, puff.base_alpha * fade);
        }
    }
}

/// Hides the muzzle flash when its few frames are up.
pub fn animate_muzzle_flash(
    time: Res<Time>,
    mut flash: Single<(&mut MuzzleFlash, &mut Visibility)>,
) {
    let (state, visibility) = &mut *flash;
    if state.time_left > 0.0 {
        state.time_left -= time.delta_secs();
        if state.time_left <= 0.0 {
            **visibility = Visibility::Hidden;
        }
    }
}

enum Stop {
    Zombie(Entity, Zone, zs_core::BodyPart),
    Floor,
    Wall,
    /// A thrown brick or bottle.
    Thing(Entity, Kind),
}

/// Flies every bullet one step and applies whatever it hits.
pub fn move_bullets(
    mut commands: Commands,
    time: Res<Time>,
    arena: Res<ArenaRes>,
    mut zombie_shots: EventWriter<ZombieShot>,
    mut surface_shots: EventWriter<SurfaceShot>,
    mut bullets: Query<(Entity, &mut Bullet, &mut Transform)>,
    mut zombies: Query<(Entity, &mut ZombieBrain, &ZombieVariant, &HitSkeleton)>,
    bones: Query<&GlobalTransform>,
    things: Query<(Entity, &Thing, &Transform), Without<Bullet>>,
    mut bursts: EventWriter<Burst>,
    mut splashes: EventWriter<Splash>,
    mut armour: EventWriter<ArmourHit>,
) {
    let dt = time.delta_secs().min(MAX_STEP_SECONDS);
    let half = arena.0.half_extent();
    for (entity, mut bullet, mut transform) in &mut bullets {
        let from = bullet.head;
        let step = bullet.velocity * dt;
        let to = from + step;
        let length = step.length();

        // The nearest thing along this step: a zombie, a box, the floor or the outer wall.
        let mut nearest: Option<(f32, Stop)> = None;
        let mut consider = |t: f32, stop: Stop| {
            if nearest.as_ref().is_none_or(|(best, _)| t < *best) {
                nearest = Some((t, stop));
            }
        };
        for (zombie, brain, variant, skeleton) in &zombies {
            // Dead bodies let bullets through; a body on the floor is still hit.
            if brain.0.is_dead() {
                continue;
            }
            let scale = variant.0.scale;
            // Cheap test first: a tall cylinder round the whole body, however it lies. The
            // cylinder stands on the zombie's floor, so shift the step to that height.
            let feet = Vec3::Y * brain.0.feet;
            if segment_vs_body(
                (from - feet).to_array(),
                (to - feet).to_array(),
                brain.0.position,
                2.0 * scale,
                3.0 * scale,
            )
            .is_none()
            {
                continue;
            }
            // Then every part of the skeleton, wherever the animation has put it.
            let radii = part_radii(variant.0.body);
            for part in &skeleton.0 {
                let body_part = zs_core::BodyPart::of(part.part, part.side);
                if brain.0.limbs().is_lost(body_part) {
                    continue;
                }
                let (Ok(a), Ok(b)) = (bones.get(part.a), bones.get(part.b)) else {
                    continue;
                };
                if let Some(t) = segment_vs_capsule(
                    from.to_array(),
                    to.to_array(),
                    a.translation().to_array(),
                    b.translation().to_array(),
                    radii[part.part.index()] * scale,
                ) {
                    consider(t, Stop::Zombie(zombie, part.part.zone(part.side), body_part));
                }
            }
        }
        for (entity, thing, at) in &things {
            let centre = at.translation.to_array();
            if let Some(t) = segment_vs_capsule(from.to_array(), to.to_array(), centre, centre, THING_RADIUS) {
                consider(t, Stop::Thing(entity, thing.0));
            }
        }
        let ground_from = Ground::new(from.x, from.z);
        let ground_to = Ground::new(to.x, to.z);
        // Only what the bullet meets at its own height: it flies over a low wall and under a
        // roof or an upper floor.
        if let Some((t, _)) = arena.0.first_shot_obstacle(ground_from, ground_to, from.y, from.y + step.y) {
            consider(t, Stop::Wall);
        }
        // The land under the bullet, hills included.
        let above_from = from.y - arena.0.ground(ground_from);
        let above_to = to.y - arena.0.ground(ground_to);
        if above_to <= 0.0 && above_from > 0.0 {
            consider(above_from / (above_from - above_to), Stop::Floor);
        }
        if to.x.abs() > half || to.z.abs() > half {
            let t = [(half * step.x.signum() - from.x) / step.x, (half * step.z.signum() - from.z) / step.z]
                .into_iter()
                .filter(|t| t.is_finite() && *t >= 0.0)
                .fold(1.0_f32, f32::min);
            consider(t, Stop::Wall);
        }

        // Glass in the way: a window pane crossed before anything stops the bullet.
        if let Some(t) = arena.0.pane_crossing(ground_from, ground_to, from.y, from.y + step.y)
            && nearest.as_ref().is_none_or(|(stop, _)| t < *stop)
        {
            bursts.write(Burst::new(Stuff::Glass, from + step * t, bullet.velocity.normalize(), 14, 2.2));
        }

        // Into the river, unless something stops it first.
        if let Some((t, splash)) = Splash::between(&arena.0, from, to, Splash::SHOT)
            && nearest.as_ref().is_none_or(|(stop, _)| t < *stop)
        {
            splashes.write(splash);
        }

        match nearest {
            Some((t, Stop::Zombie(zombie, zone, body_part))) => {
                let at = from + step * t;
                let distance = bullet.travelled + length * t;
                if let Ok((_, mut brain, variant, _)) = zombies.get_mut(zombie) {
                    let keep = falloff(distance, bullet.effective_range);
                    let heading = Ground::new(bullet.velocity.x, bullet.velocity.z);
                    let hit = Hit {
                        zone,
                        damage: bullet.damage * keep,
                        impact: bullet.impact * keep,
                        direction: heading.normalized_or_zero(),
                        shooter: bullet.shooter,
                    };
                    let before_limbs = brain.0.limbs().mask();
                    let (report, stopped) = brain.0.take_part_shot(hit, body_part, bullet.class);
                    let severed = brain.0.limbs().mask() != before_limbs;
                    commands.entity(zombie).insert(crate::shot_alert::JustShot);
                    if stopped {
                        // It held: sparks and a clank, no blood.
                        let back = -bullet.velocity.normalize();
                        bursts.write(Burst::new(Stuff::Spark, at, back, 9, 4.0));
                        bursts.write(Burst::new(Stuff::Dust, at, back, 2, 0.8));
                        armour.write(ArmourHit(at));
                        commands.entity(entity).despawn();
                        continue;
                    }
                    zombie_shots.write(ZombieShot {
                        at,
                        zone,
                        killed: report.killed,
                        body: variant.0.body,
                    });
                    let drops = 4 + (report.damage / 8.0) as usize + usize::from(report.killed) * 8;
                    let ahead = bullet.velocity.normalize();
                    // Blood out of the back and a little toward the shooter, with torn flesh.
                    bursts.write(Burst::new(Stuff::Blood, at, ahead, drops, 2.5));
                    bursts.write(Burst::new(Stuff::Blood, at, -ahead, drops / 3, 1.2));
                    let chunks = 2 + usize::from(report.killed) * 5 + usize::from(zone == Zone::Head) * 3;
                    bursts.write(Burst::new(Stuff::Flesh, at, ahead, chunks, 2.0));
                    if severed {
                        bursts.write(Burst::new(Stuff::Blood, at, ahead, 12, 3.0));
                        bursts.write(Burst::new(Stuff::Flesh, at, ahead, 6, 2.6));
                        bursts.write(Burst::new(Stuff::Gib, at, ahead, 2, 2.8));
                    }
                }
                commands.entity(entity).despawn();
            }
            Some((t, stop @ (Stop::Wall | Stop::Floor))) => {
                let at = from + step * t;
                let floor = matches!(stop, Stop::Floor);
                surface_shots.write(SurfaceShot { at, floor });
                let back = -bullet.velocity.normalize();
                if !floor && arena.0.is_brick(Ground::new(at.x, at.z), at.y) {
                    bursts.write(Burst::new(Stuff::Brick, at, back, 9, 2.4));
                } else {
                    bursts.write(Burst::new(Stuff::Spark, at, back, 3, 3.0));
                }
                bursts.write(Burst::new(Stuff::Dust, at, back, 4, 0.8));
                commands.entity(entity).despawn();
            }
            Some((t, Stop::Thing(thing, kind))) => {
                let at = from + step * t;
                let stuff = match kind {
                    Kind::Brick => Stuff::Brick,
                    Kind::Bottle => Stuff::Glass,
                };
                bursts.write(Burst::new(stuff, at, bullet.velocity.normalize(), 24, 2.5));
                commands.entity(thing).try_despawn();
                commands.entity(entity).despawn();
            }
            None => {
                bullet.travelled += length;
                if bullet.travelled > MAX_RANGE {
                    commands.entity(entity).despawn();
                    continue;
                }
                // A short streak trailing the bullet's head.
                bullet.head = to;
                let streak = bullet.travelled.clamp(0.2, TRACER_LENGTH);
                let direction = bullet.velocity.normalize();
                transform.translation = to - direction * (streak * 0.5);
                transform.scale = Vec3::new(1.0, 1.0, streak);
            }
        }
    }
}
