//! Scripted screenshots for checking the game with nobody at the controls (desktop only).
//!
//! `RADDEAD_SHOTS=<folder>` plays a script: every gun from the eyes at the hip, aimed, looking
//! down, fired and through its reload, plus the soldier seen from outside, saving a PNG each.
//! `RADDEAD_TOUR=<csv of name,x,z>` then flies over each place in the file and looks down its
//! street. Neither is set in a normal game. `RADDEAD_KINDS=crawler:4,riot:15` with `RADDEAD_EYES` also
//! stands a zombie of each kind that many metres in front of the eyes at every place, a picture each.

use std::path::PathBuf;

use bevy::input::InputSystem;
use bevy::prelude::*;
use bevy::render::view::RenderLayers;
use bevy::render::view::screenshot::{Screenshot, save_to_disk};
use bevy::window::{CursorGrabMode, PrimaryWindow};
use zs_core::hit::Part;
use zs_core::{Archetype, WeaponKind, ZombieState};

use crate::player::{HandRig, Player, PlayerCamera, SHADOW_ONLY_LAYER, SoldierBones, SoldierRig};
use crate::weapons::GunModel;
use crate::player_health::PlayerHealthRes;
use crate::settings::Screen;
use crate::shared::{ArenaRes, SightRay};
use crate::zombies::{CapsRes, HitSkeleton, ZombieBrain, ZombieVariant};

/// Seconds between a step that moves things and the picture, for springs and easing to settle.
const SETTLE: f32 = 1.2;

#[derive(Clone)]
enum Step {
    Key(KeyCode),
    Mouse(MouseButton, bool),
    Pitch(f32),
    Wait(f32),
    /// Waits until the reload is this far through.
    Reload(f32),
    /// Looks at the soldier from this offset (player space: right, up, back), or back through the eyes.
    Outside(Option<Vec3>),
    /// Moves the player to a place and looks at it from above (true) or down the street (false).
    Place(String, Vec2, bool),
    Shot(String),
    /// Stands the player at a place at an hour of the day and looks out through the eyes (yaw, pitch in radians).
    Eyes(Vec2, f32, f32, f32),
    /// Brings the nearest zombie 8 m in front of the player and fires at it for a few seconds.
    ShootZombie,
    /// Sends every zombie off until one of this kind turns up, and stands it this far in front.
    Stand(Archetype, f32),
    /// Aims at this part of the zombie in front and holds the trigger or not.
    Fire(Part, bool),
    Exit,
}

#[derive(Resource)]
struct Script {
    folder: PathBuf,
    steps: Vec<Step>,
    at: usize,
    waited: f32,
    released: Vec<KeyCode>,
    /// Seconds spent waiting for a zombie to shoot at.
    zombie_wait: f32,
    view: Option<View>,
}

/// The camera that looks at the soldier from outside, head included.
#[derive(Component)]
struct ShotCamera;

pub struct ShotsPlugin;

impl Plugin for ShotsPlugin {
    fn build(&self, app: &mut App) {
        let Some(folder) = std::env::var_os("RADDEAD_SHOTS") else {
            return;
        };
        let mut steps = if std::env::var_os("RADDEAD_ZOMBIE_TEST").is_some() {
            vec![
                Step::Key(KeyCode::Digit4),
                Step::Wait(2.0),
                Step::ShootZombie,
                Step::Shot("zombie_shot".into()),
            ]
        } else {
            Vec::new()
        };
        if let Some(tour) = std::env::var_os("RADDEAD_EYES") {
            steps.extend(eye_steps(&std::fs::read_to_string(tour).unwrap_or_default()));
        } else {
            steps.extend(weapon_steps());
        }
        if let Some(tour) = std::env::var_os("RADDEAD_TOUR") {
            steps.extend(tour_steps(&std::fs::read_to_string(tour).unwrap_or_default()));
        }
        steps.extend([Step::Wait(1.0), Step::Exit]);
        let folder = PathBuf::from(folder);
        let _ = std::fs::create_dir_all(&folder);
        app.insert_resource(Script {
            folder,
            steps,
            at: 0,
            waited: 0.0,
            released: Vec::new(),
            zombie_wait: 0.0,
            view: None,
        })
        .add_systems(Startup, spawn_camera)
        .add_systems(Update, ui_on_player_camera)
        .add_systems(PreUpdate, (log_rig, run_script).chain().after(InputSystem))
        .add_systems(Update, log_zombie_shots)
        .add_systems(PostUpdate, light_outside_views)
        .add_systems(PostUpdate, place_outside_camera.before(TransformSystem::TransformPropagate));
    }
}

fn weapon_steps() -> Vec<Step> {
    use Step::*;
    let keys = [
        KeyCode::Digit1,
        KeyCode::Digit2,
        KeyCode::Digit3,
        KeyCode::Digit4,
        KeyCode::Digit5,
        KeyCode::Digit6,
        KeyCode::Digit7,
        KeyCode::Digit8,
    ];
    let mut steps = vec![Wait(4.0), Shot("00_hands".into()), Outside(Some(Vec3::new(0.0, 2.5, -5.0))), Wait(0.3), Shot("00_body_far".into()), Outside(Some(Vec3::new(4.0, 2.0, 1.0))), Wait(0.3), Shot("00_body_far_side".into()), Outside(Some(Vec3::new(0.0, 1.3, -2.2))), Wait(0.3), Shot("00_body_front".into()), Outside(Some(Vec3::new(2.0, 1.2, 0.2))), Wait(0.3), Shot("00_body_side".into()), Outside(None)];
    // RADDEAD_GUNS=34 limits the script to those guns (by their keys).
    let only = std::env::var("RADDEAD_GUNS").unwrap_or_default();
    for (i, (kind, key)) in WeaponKind::ALL.iter().zip(keys).enumerate() {
        let n = i + 1;
        if !only.is_empty() && !only.contains(&n.to_string()) {
            continue;
        }
        let name = format!("{n}_{kind:?}").to_lowercase();
        steps.extend([
            Key(key),
            Wait(SETTLE + 0.8),
            Shot(format!("{name}_a_hip")),
            Outside(Some(Vec3::new(1.4, 1.5, -1.2))),
            Wait(0.3),
            Shot(format!("{name}_b_outside")),
            Outside(Some(Vec3::new(-1.0, 1.6, -0.9))),
            Wait(0.3),
            Shot(format!("{name}_c_outside_left")),
            Outside(None),
            Mouse(MouseButton::Right, true),
            Wait(SETTLE),
            Shot(format!("{name}_d_aimed")),
            Mouse(MouseButton::Right, false),
            Pitch(-0.9),
            Wait(SETTLE),
            Shot(format!("{name}_e_look_down")),
            Pitch(0.0),
            Mouse(MouseButton::Left, true),
            Wait(0.3),
            Mouse(MouseButton::Left, false),
            Wait(0.6),
            Key(KeyCode::KeyR),
        ]);
        for (i, part) in [0.12, 0.25, 0.38, 0.5, 0.62, 0.75, 0.88].into_iter().enumerate() {
            steps.extend([Reload(part), Shot(format!("{name}_f_reload_{i}"))]);
            if i == 2 {
                // Seen from outside too, while the hand is at the pouch.
                steps.extend([
                    Outside(Some(Vec3::new(1.3, 1.4, -1.3))),
                    Shot(format!("{name}_g_reload_outside")),
                    Outside(None),
                ]);
            }
        }
        steps.push(Wait(2.5));
    }
    steps.extend([
        Key(KeyCode::Digit4),
        Key(KeyCode::KeyC),
        Wait(SETTLE + 1.0),
        Shot("9_crouch".into()),
        Outside(Some(Vec3::new(1.6, 1.0, -1.4))),
        Wait(0.3),
        Shot("9_crouch_outside".into()),
        Outside(None),
        Key(KeyCode::KeyZ),
        Wait(SETTLE + 1.0),
        Shot("9_prone".into()),
        Outside(Some(Vec3::new(1.6, 0.8, -1.0))),
        Wait(0.3),
        Shot("9_prone_outside".into()),
        Outside(None),
        Key(KeyCode::KeyZ),
        Wait(SETTLE),
    ]);
    steps
}

/// `RADDEAD_EYES=<csv of name,x,z,yaw,pitch,hour hour hour>`: what a player standing there sees, in the
/// game's own light, fog and film. Degrees; yaw 0 looks north, 90 west.
fn eye_steps(csv: &str) -> Vec<Step> {
    let mut steps = vec![Step::Wait(5.0)];
    let kinds: Vec<(Archetype, f32)> = std::env::var("RADDEAD_KINDS")
        .iter()
        .flat_map(|text| text.split(','))
        .filter_map(|part| {
            let (name, metres) = part.split_once(':')?;
            let kind = Archetype::ALL.into_iter().find(|k| format!("{k:?}").eq_ignore_ascii_case(name.trim()))?;
            Some((kind, metres.trim().parse().ok()?))
        })
        .collect();
    for line in csv.lines() {
        let parts: Vec<&str> = line.split(',').map(str::trim).collect();
        let [name, x, z, yaw, pitch, hours] = parts[..] else { continue };
        let (Ok(x), Ok(z), Ok(yaw), Ok(pitch)) = (x.parse::<f32>(), z.parse::<f32>(), yaw.parse::<f32>(), pitch.parse::<f32>()) else {
            continue;
        };
        for (i, hour) in hours.split_whitespace().filter_map(|h| h.parse::<f32>().ok()).enumerate() {
            steps.extend([
                Step::Eyes(Vec2::new(x, z), yaw.to_radians(), pitch.to_radians(), hour),
                Step::Wait(if i == 0 { 5.0 } else { 0.8 }),
                Step::Shot(format!("eyes_{name}_{hour:04.1}")),
            ]);
            for (kind, metres) in &kinds {
                let shot = format!("eyes_{name}_{hour:04.1}_{kind:?}_{metres:02}").to_lowercase();
                steps.extend([Step::Stand(*kind, *metres), Step::Shot(shot.clone())]);
                // `RADDEAD_FIRE`: three rounds at its chest, then at its thigh, filmed as they land.
                if std::env::var_os("RADDEAD_FIRE").is_some() {
                    for (part, round) in [Part::Chest, Part::Thigh].into_iter().flat_map(|part| (1..=3).map(move |n| (part, n))) {
                        steps.push(Step::Stand(*kind, *metres));
                        steps.extend((0..40).map(|_| Step::Fire(part, false)));
                        steps.extend([Step::Fire(part, true), Step::Mouse(MouseButton::Left, false)]);
                        for n in 0..12 {
                            steps.push(Step::Shot(format!("{shot}_{part:?}{round}_{n:02}").to_lowercase()));
                        }
                    }
                }
            }
        }
    }
    steps
}

fn tour_steps(csv: &str) -> Vec<Step> {
    let mut steps = Vec::new();
    for line in csv.lines() {
        let parts: Vec<&str> = line.split(',').map(str::trim).collect();
        let [name, x, z] = parts[..] else { continue };
        let (Ok(x), Ok(z)) = (x.parse::<f32>(), z.parse::<f32>()) else {
            continue;
        };
        let at = Vec2::new(x, z);
        steps.extend([
            Step::Place(name.into(), at, true),
            Step::Wait(4.0),
            Step::Shot(format!("tour_{name}_a_above")),
            Step::Place(name.into(), at, false),
            Step::Wait(1.0),
            Step::Shot(format!("tour_{name}_b_street")),
        ]);
    }
    steps.push(Step::Outside(None));
    steps
}

/// The HUD and film stay on the eyes' camera, so the outside camera shows the plain scene.
fn ui_on_player_camera(mut commands: Commands, cameras: Query<Entity, (With<PlayerCamera>, Without<IsDefaultUiCamera>)>) {
    for camera in &cameras {
        commands.entity(camera).insert(IsDefaultUiCamera);
    }
}

fn spawn_camera(mut commands: Commands) {
    commands.spawn((
        ShotCamera,
        Camera3d::default(),
        Camera {
            order: 5,
            is_active: false,
            ..default()
        },
        RenderLayers::from_layers(&[0, SHADOW_ONLY_LAYER]),
        Transform::default(),
    ));
}

/// Where the outside camera is, while it is in use: next to the soldier or over a place.
#[derive(Clone, Copy)]
enum View {
    Soldier(Vec3),
    Fixed(Vec3, Vec3),
}

#[allow(clippy::too_many_arguments)]
fn run_script(
    mut commands: Commands,
    time: Res<Time>,
    mut script: ResMut<Script>,
    mut keys: ResMut<ButtonInput<KeyCode>>,
    mut mouse: ResMut<ButtonInput<MouseButton>>,
    mut screen: ResMut<Screen>,
    mut window: Single<&mut Window, With<PrimaryWindow>>,
    mut player: Single<&mut Player>,
    mut health: ResMut<PlayerHealthRes>,
    arena: Res<ArenaRes>,
    mut camera: Single<&mut Camera, With<ShotCamera>>,
    mut exit: EventWriter<AppExit>,
    you: Single<&Transform, With<Player>>,
    mut zombies: Query<&mut ZombieBrain>,
    kinds: Query<(Entity, &ZombieVariant, Has<HitSkeleton>), With<ZombieBrain>>,
    // Together, for a system may ask for sixteen things at most.
    (mut caps, mut clock, skeletons, places, sight): (
        ResMut<CapsRes>,
        ResMut<crate::daynight::Clock>,
        Query<&HitSkeleton>,
        Query<&GlobalTransform>,
        Res<SightRay>,
    ),
) {
    if *screen != Screen::Playing {
        *screen = Screen::Playing;
    }
    window.cursor_options.grab_mode = CursorGrabMode::Confined;
    *health = PlayerHealthRes::default();
    for key in std::mem::take(&mut script.released) {
        keys.release(key);
    }
    script.waited += time.delta_secs();
    camera.is_active = script.view.is_some();
    let Some(step) = script.steps.get(script.at).cloned() else {
        return;
    };
    let next = match step {
        Step::Key(key) => {
            keys.press(key);
            script.released.push(key);
            true
        }
        Step::Mouse(button, down) => {
            if down {
                mouse.press(button);
            } else {
                mouse.release(button);
            }
            true
        }
        Step::Pitch(pitch) => {
            player.pitch = pitch;
            true
        }
        Step::Wait(seconds) => script.waited >= seconds,
        Step::Reload(part) => player.armory.reload_progress() >= part || script.waited > 8.0,
        Step::Outside(offset) => {
            script.view = offset.map(View::Soldier);
            true
        }
        Step::Place(name, at, above) => {
            // A "spot_" place is looked at from close by, a settlement from high up.
            let reach = if name.starts_with("spot") { 0.15 } else { 1.0 };
            let ground = arena.0.floor_at(zs_core::Vec2::new(at.x, at.y));
            // Out of the street camera's way (it stands where the player's eyes would).
            player.body.position = zs_core::Vec2::new(at.x - 36.0, at.y - 30.0);
            let target = Vec3::new(at.x, ground, at.y);
            script.view = Some(if above {
                View::Fixed(target + Vec3::new(70.0, 60.0, 70.0) * reach, target)
            } else {
                let eye = Vec3::new(at.x - 30.0, arena.0.floor_at(zs_core::Vec2::new(at.x - 30.0, at.y - 30.0)) + 1.7, at.y - 30.0);
                View::Fixed(eye, target + Vec3::Y * 2.0)
            });
            true
        }
        Step::Eyes(at, yaw, pitch, hour) => {
            // A new body, so its first step puts the feet on this ground.
            player.body = zs_core::PlayerBody::new(zs_core::Vec2::new(at.x, at.y), yaw);
            player.pitch = pitch;
            clock.hour = hour;
            true
        }
        Step::Shot(name) => {
            let path = script.folder.join(format!("{name}.png"));
            commands.spawn(Screenshot::primary_window()).observe(save_to_disk(path));
            true
        }
        Step::ShootZombie => {
            let me = zs_core::Vec2::new(you.translation.x, you.translation.z);
            let nearest = zombies
                .iter_mut()
                .filter(|z| !z.0.is_dead())
                .min_by(|a, b| (a.0.position - me).length().total_cmp(&(b.0.position - me).length()));
            let ahead = you.rotation * Vec3::NEG_Z;
            let spot = me + zs_core::Vec2::new(ahead.x, ahead.z).normalized_or_zero() * 8.0;
            match nearest {
                // Wait up to half a minute for the first zombie to be spawned; the shooting
                // time starts once there is one.
                None if script.zombie_wait < 30.0 => {
                    script.zombie_wait += script.waited;
                    script.waited = 0.0;
                    false
                }
                None => {
                    info!("ZOMBIE TEST: no live zombie to shoot");
                    mouse.release(MouseButton::Left);
                    true
                }
                Some(mut zombie) => {
                    if script.waited < 0.5 {
                        zombie.0.position = spot;
                    }
                    player.pitch = -0.08;
                    mouse.press(MouseButton::Left);
                    if script.waited > 4.0 {
                        info!("ZOMBIE TEST: health left {:.1}, dead {}", zombie.0.health, zombie.0.is_dead());
                        mouse.release(MouseButton::Left);
                        true
                    } else {
                        false
                    }
                }
            }
        }
        Step::Stand(kind, metres) => {
            caps.0.respawn_delay = 0.0;
            caps.0.despawn_distance = f32::INFINITY;
            let star = kinds.iter().filter(|(_, variant, _)| variant.0.archetype == kind).max_by_key(|(.., ready)| *ready);
            for (other, ..) in &kinds {
                if star.is_none_or(|(star, ..)| star != other) {
                    commands.entity(other).despawn();
                }
            }
            match star.and_then(|(star, _, ready)| Some((zombies.get_mut(star).ok()?, ready))) {
                Some((mut zombie, true)) => {
                    let (body, ahead) = (&player.body, zs_core::math::forward(player.body.yaw));
                    zombie.0.position = body.position + ahead * metres;
                    // Facing the eyes, a little turned, and not after them.
                    zombie.0.yaw = body.yaw + std::f32::consts::PI + 0.5;
                    zombie.0.velocity = zs_core::Vec2::ZERO;
                    zombie.0.state = ZombieState::Idle;
                    zombie.0.awareness = 0.0;
                    script.waited > 1.5
                }
                _ => {
                    script.waited = 0.0;
                    false
                }
            }
        }
        Step::Fire(part, now) => {
            // The gun points a little aside at the hip: turn until its own sight line is on the part.
            // New zombies keep coming in; the nearest is the one that was stood there.
            if let Some(ray) = sight.0 {
                let ways = skeletons.iter().flat_map(|s| &s.0).filter(|limb| limb.part == part).filter_map(|limb| {
                    let [a, b] = places.get_many([limb.a, limb.b]).ok()?;
                    Some((a.translation() + b.translation()) * 0.5 - ray.origin)
                });
                if let Some(way) = ways.min_by(|a, b| a.length().total_cmp(&b.length())) {
                    let angles = |v: Vec3| ((-v.x).atan2(-v.z), v.y.atan2(v.x.hypot(v.z)));
                    let ((yaw, pitch), (yaw_now, pitch_now)) = (angles(way), angles(*ray.direction));
                    player.body.yaw += 0.4 * zs_core::math::wrap_angle(yaw - yaw_now);
                    player.pitch += 0.4 * (pitch - pitch_now);
                }
            }
            if now {
                mouse.press(MouseButton::Left);
            }
            true
        }
        Step::Exit => {
            exit.write(AppExit::Success);
            false
        }
    };
    if next {
        script.at += 1;
        script.waited = 0.0;
    }
}

fn place_outside_camera(
    script: Res<Script>,
    arena: Res<ArenaRes>,
    player: Single<&Transform, (With<Player>, Without<ShotCamera>)>,
    mut camera: Single<&mut Transform, (With<ShotCamera>, Without<Player>, Without<PlayerCamera>)>,
) {
    let Some(view) = script.view else {
        return;
    };
    let (from, to) = match view {
        View::Soldier(offset) => {
            let at = player.translation;
            // Player space: x right, y up, -z forward (so a negative z stands in front).
            let mut from = at + player.rotation * Vec3::new(offset.x, offset.y, offset.z);
            // Never under a hill.
            from.y = from.y.max(arena.0.floor_at(zs_core::Vec2::new(from.x, from.z)) + 0.5);
            (from, at + Vec3::Y * 1.1)
        }
        View::Fixed(from, to) => (from, to),
    };
    **camera = Transform::from_translation(from).looking_at(to, Vec3::Y);
}

/// Outside views are lit up so the dark-clothed soldier can be judged; the eyes see the game's
/// light (set again every frame by `daynight.rs`).
fn light_outside_views(script: Res<Script>, mut ambient: ResMut<AmbientLight>) {
    if script.view.is_some() {
        ambient.brightness = 1200.0;
    }
}

fn log_zombie_shots(
    mut shots: EventReader<crate::shared::ZombieShot>,
    mut stopped: EventReader<crate::special_zombies::ArmourHit>,
) {
    for hit in stopped.read() {
        info!("ZOMBIE TEST: armour stopped it at {:?}", hit.0);
    }
    for shot in shots.read() {
        info!("ZOMBIE TEST: hit {:?} at {:?} killed {}", shot.zone, shot.at, shot.killed);
    }
}

/// Before each picture: where the solver put the bones against where Bevy drew them, both in
/// player space, so a difference between the two shows up as numbers in the log.
fn log_rig(
    script: Res<Script>,
    arena: Res<ArenaRes>,
    camera: Single<&GlobalTransform, With<PlayerCamera>>,
    player: Single<&GlobalTransform, With<Player>>,
    body: Single<(&SoldierBones, &SoldierRig)>,
    globals: Query<&GlobalTransform>,
    hands: Query<(&HandRig, &GlobalTransform)>,
    guns: Query<(&GunModel, &GlobalTransform, &InheritedVisibility)>,
) {
    let Some(Step::Shot(name)) = script.steps.get(script.at) else {
        return;
    };
    let (bones, rig) = *body;
    let Some(posed) = rig.posed else {
        return;
    };
    let to_player = player.affine().inverse();
    let feet = player.translation();
    let here = zs_core::Vec2::new(feet.x, feet.z);
    let mut lines = vec![format!(
        "RIG {name} feet {feet:?} floor {:.3} ground {:.3} eye {:?}",
        arena.0.floor_at(here),
        arena.0.ground(here),
        camera.translation()
    )];
    for (i, def) in zs_core::soldier_data::BONES.iter().enumerate() {
        if !(i <= 9 || (25..=28).contains(&i) || i == 44 || i == 47) {
            continue;
        }
        let Ok(g) = globals.get(bones.0[i]) else { continue };
        let drawn = to_player * g.affine();
        let (_, rot, pos) = drawn.to_scale_rotation_translation();
        let want = posed[i];
        let want_pos = Vec3::new(want.position.x, want.position.y, want.position.z);
        let want_rot = Quat::from_array(want.rotation.to_array());
        lines.push(format!(
            "  {:<28} drawn ({:+.3},{:+.3},{:+.3}) solved ({:+.3},{:+.3},{:+.3}) off {:.3} m turn {:.1} deg",
            def.name, pos.x, pos.y, pos.z, want_pos.x, want_pos.y, want_pos.z,
            pos.distance(want_pos), rot.angle_between(want_rot).to_degrees()
        ));
    }
    for (hand, g) in &hands {
        let (_, rot, pos) = (to_player * g.affine()).to_scale_rotation_translation();
        lines.push(format!("  goal {:?} at ({:+.3},{:+.3},{:+.3}) fwd {:?}", hand.0, pos.x, pos.y, pos.z, rot * Vec3::NEG_Z));
    }
    for (gun, g, seen) in &guns {
        if seen.get() {
            let (scale, rot, pos) = (to_player * g.affine()).to_scale_rotation_translation();
            lines.push(format!("  gun {:?} at ({:+.3},{:+.3},{:+.3}) barrel {:?} scale {:.3}", gun.0, pos.x, pos.y, pos.z, rot * Vec3::NEG_Z, scale.x));
        }
    }
    info!("{}", lines.join("\n"));
}
