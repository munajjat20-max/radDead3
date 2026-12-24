//! Films the game's motion for checking it with nobody at the controls (desktop only).
//!
//! `RADDEAD_ANIM=reload:3,fire:6` plays each action with the gun on that number key (3 if none
//! is given) and saves every frame at 30 frames a second of game time, however slowly they are
//! drawn, as `RADDEAD_ANIM_OUT/<action>_<gun>/000.png`. An action with `@out` after it is seen
//! from beside the soldier. `RADDEAD_ROOM=1` uses the small test room, which draws faster.
//! Does nothing in a normal game.

use std::path::PathBuf;
use std::time::Duration;

use bevy::input::InputSystem;
use bevy::prelude::*;
use bevy::render::view::RenderLayers;
use bevy::render::view::screenshot::{Screenshot, save_to_disk};
use bevy::time::TimeUpdateStrategy;
use bevy::window::{CursorGrabMode, PrimaryWindow};

use crate::player::{Player, PlayerCamera, SHADOW_ONLY_LAYER, SoldierBones};
use crate::player_health::PlayerHealthRes;
use crate::settings::Screen;
use crate::zombies::ZombieBrain;

const FRAME: Duration = Duration::from_nanos(33_333_333);
/// Frames for the gun to come up and the springs to rest before filming.
const SETTLE_FRAMES: usize = 60;
const GUN_KEYS: [KeyCode; 9] = [
    KeyCode::Digit0,
    KeyCode::Digit1,
    KeyCode::Digit2,
    KeyCode::Digit3,
    KeyCode::Digit4,
    KeyCode::Digit5,
    KeyCode::Digit6,
    KeyCode::Digit7,
    KeyCode::Digit8,
];

struct Take {
    action: String,
    gun: usize,
    outside: bool,
}

#[derive(Resource)]
struct Film {
    folder: PathBuf,
    takes: Vec<Take>,
    take: usize,
    /// Frames into the take, counted from the start of settling.
    frame: usize,
    ready: bool,
}

#[derive(Component)]
struct FilmCamera;

pub struct AnimShotsPlugin;

impl Plugin for AnimShotsPlugin {
    fn build(&self, app: &mut App) {
        let Ok(actions) = std::env::var("RADDEAD_ANIM") else {
            return;
        };
        let takes = actions
            .split(',')
            .map(|text| {
                let (text, outside) = text.strip_suffix("@out").map_or((text, false), |t| (t, true));
                let (action, gun) = text.split_once(':').unwrap_or((text, "3"));
                Take { action: action.into(), gun: gun.parse().unwrap_or(3).min(8), outside }
            })
            .collect();
        let folder = std::env::var_os("RADDEAD_ANIM_OUT").map_or_else(|| "anim_frames".into(), PathBuf::from);
        app.insert_resource(Film { folder, takes, take: 0, frame: 0, ready: false })
            .insert_resource(TimeUpdateStrategy::ManualDuration(FRAME))
            .add_systems(Startup, set_up)
            .add_systems(PreUpdate, film.after(InputSystem))
            .add_systems(PostUpdate, place_camera.before(TransformSystem::TransformPropagate));
    }
}

fn set_up(mut commands: Commands, mut window: Single<&mut Window, With<PrimaryWindow>>) {
    window.resolution.set(640.0, 360.0);
    commands.spawn((
        FilmCamera,
        Camera3d::default(),
        Camera { order: 5, is_active: false, ..default() },
        RenderLayers::from_layers(&[0, SHADOW_ONLY_LAYER]),
        Transform::default(),
    ));
}

/// How many frames an action is filmed for.
fn length(action: &str) -> usize {
    match action {
        "reload" | "empty" => 110,
        "sprint" | "walk" | "throw" | "zombie" => 60,
        _ => 45,
    }
}

#[allow(clippy::too_many_arguments)]
fn film(
    mut commands: Commands,
    mut film: ResMut<Film>,
    mut keys: ResMut<ButtonInput<KeyCode>>,
    mut mouse: ResMut<ButtonInput<MouseButton>>,
    mut screen: ResMut<Screen>,
    mut window: Single<&mut Window, With<PrimaryWindow>>,
    mut player: Single<&mut Player>,
    mut health: ResMut<PlayerHealthRes>,
    bodies: Query<(), With<SoldierBones>>,
    mut camera: Single<&mut Camera, With<FilmCamera>>,
    mut zombies: Query<&mut ZombieBrain>,
    mut exit: EventWriter<AppExit>,
) {
    *screen = Screen::Playing;
    window.cursor_options.grab_mode = CursorGrabMode::Confined;
    *health = PlayerHealthRes::default();
    if !film.ready {
        film.ready = !bodies.is_empty();
        return;
    }
    let Some(take) = film.takes.get(film.take) else {
        exit.write(AppExit::Success);
        return;
    };
    let (action, gun, outside) = (take.action.clone(), take.gun, take.outside);
    camera.is_active = outside;
    let frame = film.frame;
    film.frame += 1;
    keys.release_all();
    let at = frame.checked_sub(SETTLE_FRAMES);
    let mut hold = |button: MouseButton, down: bool| if down { mouse.press(button) } else { mouse.release(button) };
    if frame == 0 {
        hold(MouseButton::Left, false);
        hold(MouseButton::Right, false);
        player.body.position = zs_core::Vec2::new(0.0, 15.0) * f32::from(!crate::map::is_on()) + player.body.position * f32::from(crate::map::is_on());
        player.body.yaw = 0.0;
        player.pitch = 0.0;
    }
    if frame == 1 {
        keys.press(GUN_KEYS[gun]);
    }
    // Out of the way, unless they are what is filmed.
    for (i, mut zombie) in zombies.iter_mut().enumerate() {
        if action != "zombie" {
            zombie.0.position = zs_core::Vec2::new(-18.0, -18.0 + i as f32);
        } else if frame == SETTLE_FRAMES - 20 {
            zombie.0.position = player.body.position + zs_core::Vec2::new(i as f32 * 1.3 - 4.0, -9.0);
            zombie.0.yaw = std::f32::consts::PI;
        }
    }
    // Something has to be missing from the magazine before it can be changed.
    if action == "reload" && frame == SETTLE_FRAMES - 25 {
        hold(MouseButton::Left, true);
    } else if action == "reload" && frame == SETTLE_FRAMES - 23 {
        hold(MouseButton::Left, false);
    }
    if action == "empty" && at.is_none_or(|f| f == 0) && frame > 25 {
        // Fires until the gun is dry; the take starts then.
        hold(MouseButton::Left, player.armory.rounds() > 0 && frame % 2 == 0);
        if player.armory.rounds() > 0 {
            film.frame = film.frame.min(SETTLE_FRAMES - 10);
        }
    }
    let Some(f) = at else {
        return;
    };
    match action.as_str() {
        "reload" | "empty" if f == 5 => keys.press(KeyCode::KeyR),
        "fire" => hold(MouseButton::Left, (5..7).contains(&f)),
        "auto" => hold(MouseButton::Left, (5..25).contains(&f)),
        "aim" => hold(MouseButton::Right, (5..25).contains(&f)),
        "aimfire" => {
            hold(MouseButton::Right, true);
            hold(MouseButton::Left, (18..20).contains(&f));
        }
        "swap" if f == 5 => keys.press(GUN_KEYS[if gun == 1 { 3 } else { 1 }]),
        "sprint" if (3..40).contains(&f) => {
            keys.press(KeyCode::KeyW);
            keys.press(KeyCode::ShiftLeft);
        }
        "walk" if (3..45).contains(&f) => keys.press(KeyCode::KeyW),
        "crouch" if f == 5 || f == 25 => keys.press(KeyCode::KeyC),
        "prone" if f == 5 || f == 25 => keys.press(KeyCode::KeyZ),
        "jump" if f == 5 => keys.press(KeyCode::Space),
        "throw" => {
            if f == 5 {
                keys.press(KeyCode::KeyG);
            }
            hold(MouseButton::Left, f == 28);
        }
        "turn" => player.body.yaw += if (5..15).contains(&f) { 0.10 } else { 0.0 },
        "look" => player.pitch = -1.1,
        _ => {}
    }
    let folder = film.folder.join(format!("{action}_{gun}{}", if outside { "_out" } else { "" }));
    if f == 0 {
        let _ = std::fs::create_dir_all(&folder);
    }
    commands
        .spawn(Screenshot::primary_window())
        .observe(save_to_disk(folder.join(format!("{f:03}.png"))));
    if f + 1 >= length(&action) {
        film.take += 1;
        film.frame = 0;
    }
}

fn place_camera(
    player: Single<&Transform, (With<Player>, Without<FilmCamera>, Without<PlayerCamera>)>,
    mut camera: Single<&mut Transform, With<FilmCamera>>,
) {
    let at = player.translation;
    let from = at + player.rotation * Vec3::new(2.0, 1.3, -1.6);
    **camera = Transform::from_translation(from).looking_at(at + Vec3::Y * 1.0, Vec3::Y);
}
