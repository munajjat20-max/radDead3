//! Films the game's motion for checking it with nobody at the controls (desktop only).
//!
//! `RADDEAD_ANIM=reload:3,fire:6` plays each action with the gun on that number key (3 if none
//! is given) and saves every frame at 30 frames a second of game time, however slowly they are
//! drawn, as `RADDEAD_ANIM_OUT/<action>_<gun>/000.png`. An action with `@out` after it is seen
//! from beside the soldier. `RADDEAD_ROOM=1` uses the small test room, which draws faster.
//!
//! `RADDEAD_ANIM=zombie-<kind>-<action>` films a zombie from its side instead, about 4 m away,
//! as `<action>/000.png`, and writes where its joints and the floor under them were in every
//! frame to `<action>/joints.csv`, with what each foot was meant to do. The kind is a name from `Archetype::ALL`; the actions are in
//! [`ZOMBIE_ACTIONS`]. `:n` after it picks the n-th of the eight styles of idling, walking and
//! running, or the swing an attack begins with. `RADDEAD_ANIM_AT=x,z,degrees` says where it stands and which way it faces (0 north,
//! 90 west), to film it on a slope of the island.
//! Does nothing in a normal game.

use std::fmt::Write as _;
use std::path::PathBuf;
use std::time::Duration;

use bevy::input::InputSystem;
use bevy::prelude::*;
use bevy::render::view::RenderLayers;
use bevy::render::view::screenshot::{Screenshot, save_to_disk};
use bevy::time::TimeUpdateStrategy;
use bevy::window::{CursorGrabMode, PrimaryWindow};
use zs_core::attack::{AttackStyle, style_for};
use zs_core::hit::{Part, Zone};
use zs_core::skeleton::Side;
use zs_core::math::{forward, right};
use zs_core::{Archetype, Hit, Motion, Noise, PlayerBody, Variant, Vec2 as Ground, ZombieState, style_of};

use crate::player::{Player, PlayerCamera, SHADOW_ONLY_LAYER, SoldierBones};
use crate::player_health::PlayerHealthRes;
use crate::settings::Screen;
use crate::shared::{ArenaRes, ZombieConfigRes};
use crate::zombies::{CapsRes, HitSkeleton, ZombieBrain, ZombieVariant};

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
    /// The zombie filmed and what it does, for a `zombie-<kind>-<action>` take.
    zombie: Option<ZombieTake>,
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
                let style = text.split_once(':').and_then(|(_, n)| n.parse().ok());
                Take { action: action.into(), gun: gun.parse().unwrap_or(3).min(8), outside, zombie: zombie_take(action, style) }
            })
            .collect();
        let folder = std::env::var_os("RADDEAD_ANIM_OUT").map_or_else(|| "anim_frames".into(), PathBuf::from);
        app.insert_resource(Film { folder, takes, take: 0, frame: 0, ready: false })
            .insert_resource(TimeUpdateStrategy::ManualDuration(FRAME))
            .add_systems(Startup, set_up)
            .add_systems(PreUpdate, (film.run_if(not(on_zombie)), film_zombie.run_if(on_zombie)).after(InputSystem))
            .add_systems(PostUpdate, place_camera.run_if(not(on_zombie)).before(TransformSystem::TransformPropagate))
            .add_systems(PostUpdate, place_zombie_camera.run_if(on_zombie).before(TransformSystem::TransformPropagate))
            .add_systems(Last, log_joints.run_if(on_zombie));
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

// --- zombies ----------------------------------------------------------------------------------

/// What a filmed zombie can do. `hit-*` is one pistol round from the front, `reel` a harder one;
/// `fall` and `getup` go over backward, and forward with `-front`.
pub const ZOMBIE_ACTIONS: [&str; 18] = [
    "idle", "walk", "run", "turn", "stop", "attack", "hit-head", "hit-chest", "hit-belly", "hit-arm", "hit-leg", "reel",
    "fall", "fall-front", "getup", "getup-front", "death", "scream",
];
/// Seconds from a filmed knockdown to the get-up: the fall and the lie after a 1.5 m/s shove.
const DOWN_FRAMES: usize = 90;
/// Where a zombie is filmed in the test room, and the way it faces: along the empty north half.
const ROOM_STAGE: (Ground, f32) = (Ground::new(-14.0, -10.0), -std::f32::consts::FRAC_PI_2);
/// Frames to wait for a zombie of the wanted kind to turn up before giving up.
const CASTING_FRAMES: usize = 3000;

#[derive(Clone, PartialEq, Debug)]
struct ZombieTake {
    kind: Archetype,
    action: &'static str,
    style: Option<usize>,
}

/// Reads `zombie-<kind>-<action>`.
fn zombie_take(text: &str, style: Option<usize>) -> Option<ZombieTake> {
    let (kind, action) = text.strip_prefix("zombie-")?.split_once('-')?;
    let kind = Archetype::ALL.into_iter().find(|k| format!("{k:?}").eq_ignore_ascii_case(kind));
    let action = ZOMBIE_ACTIONS.into_iter().find(|a| *a == action);
    let (Some(kind), Some(action)) = (kind, action) else {
        panic!("RADDEAD_ANIM: no such take {text:?}; kinds {:?}, actions {ZOMBIE_ACTIONS:?}", Archetype::ALL);
    };
    Some(ZombieTake { kind, action, style })
}

fn on_zombie(film: Res<Film>) -> bool {
    film.takes.get(film.take).is_some_and(|take| take.zombie.is_some())
}

/// Frames before filming, and frames filmed.
fn zombie_length(action: &str) -> (usize, usize) {
    let custom = std::env::var("RADDEAD_ANIM_FRAMES")
        .ok()
        .and_then(|s| s.parse::<usize>().ok());
    let (settle, default_len) = match action {
        "getup" | "getup-front" => (20 + DOWN_FRAMES - 5, 85),
        "walk" | "idle" | "attack" => (SETTLE_FRAMES, 90),
        // Breath, scream and the end of it.
        "scream" => (SETTLE_FRAMES, 95),
        "fall" | "fall-front" | "death" => (SETTLE_FRAMES, 75),
        _ => (SETTLE_FRAMES, 60),
    };
    (settle, custom.unwrap_or(default_len))
}

/// Where the zombie starts and the way it faces.
fn stage(player: &Player) -> (Ground, f32) {
    let numbers: Vec<f32> = std::env::var("RADDEAD_ANIM_AT")
        .iter()
        .flat_map(|text| text.split(','))
        .filter_map(|n| n.trim().parse().ok())
        .collect();
    match numbers[..] {
        [x, z] => (Ground::new(x, z), 0.0),
        [x, z, degrees] => (Ground::new(x, z), degrees.to_radians()),
        _ if crate::map::is_on() => (player.body.position, 0.0),
        _ => ROOM_STAGE,
    }
}

/// Which zombie is being filmed, and where it was put.
#[derive(Default)]
struct Cast {
    star: Option<Entity>,
    start: Ground,
    yaw: f32,
    waited: usize,
}

/// Films one zombie. The game brings zombies in by itself (`refill_zombies`); everyone who is not
/// the wanted kind is sent off until one of that kind turns up, so a new kind needs nothing here.
#[allow(clippy::too_many_arguments)]
fn film_zombie(
    mut commands: Commands,
    mut film: ResMut<Film>,
    mut cast: Local<Cast>,
    mut screen: ResMut<Screen>,
    mut player: Single<&mut Player>,
    mut health: ResMut<PlayerHealthRes>,
    mut caps: ResMut<CapsRes>,
    mut config: ResMut<ZombieConfigRes>,
    mut clock: ResMut<crate::daynight::Clock>,
    mut camera: Single<&mut Camera, With<FilmCamera>>,
    mut zombies: Query<(Entity, &mut ZombieBrain, &mut ZombieVariant, Has<HitSkeleton>)>,
) {
    *screen = Screen::Playing;
    *health = PlayerHealthRes::default();
    camera.is_active = true;
    clock.hour = 12.0;
    caps.0.respawn_delay = 0.0;
    caps.0.despawn_distance = f32::INFINITY;
    // It stands where it is put instead of wandering off.
    config.0.roam_speed = 0.0;
    let Some(take) = film.takes[film.take].zombie.clone() else {
        return;
    };
    for (entity, _, variant, _) in &zombies {
        if cast.star.is_none() && variant.0.archetype == take.kind {
            cast.star = Some(entity);
            (cast.start, cast.yaw) = stage(&player);
        } else if cast.star != Some(entity) {
            commands.entity(entity).despawn();
        }
    }
    if cast.star.is_some() {
        // No one new walks into the take.
        caps.0.respawn_delay = f32::INFINITY;
    }
    let gone = cast.star.is_some_and(|star| zombies.get(star).is_err());
    let f = film.frame.saturating_sub(SETTLE_FRAMES);
    // A bloater is gone once it bursts: film what is left of it.
    if gone && take.action == "death" && (5..zombie_length("death").1).contains(&f) {
        film.frame += 1;
        let file = zombie_folder(&film.folder, &take).join(format!("{f:03}.png"));
        commands.spawn(Screenshot::primary_window()).observe(save_to_disk(file));
        return;
    }
    let Some((star, mut brain, mut variant, ready)) = cast.star.and_then(|star| zombies.get_mut(star).ok()) else {
        if gone && take.action == "death" && film.frame > SETTLE_FRAMES {
            film.take += 1;
            film.frame = 0;
        }
        cast.star = None;
        cast.waited += 1;
        assert!(cast.waited < CASTING_FRAMES, "no {:?} came to be filmed", take.kind);
        return;
    };
    if !ready {
        return;
    }
    cast.waited = 0;
    let frame = film.frame;
    film.frame += 1;
    let (ahead, start) = (forward(cast.yaw), cast.start);
    let hunting = matches!(take.action, "run" | "attack" | "scream");
    if frame == 0 {
        // Behind its back, or in its way when it is meant to come.
        let away = match take.action {
            // As far off as this kind can see: one that hears better than it sees must be near.
            "run" => 13.0 * take.kind.sight(),
            // Where it starts to swing.
            "attack" => 1.3,
            "scream" => 9.0,
            _ => -5.0,
        };
        let look = if hunting { cast.yaw + std::f32::consts::PI } else { cast.yaw };
        player.body = PlayerBody::new(start + ahead * away, look);
        player.pitch = 0.0;
        brain.0.position = start;
        brain.0.yaw = cast.yaw;
        if let Some(style) = take.style {
            if std::env::var_os("RADDEAD_ANIM_HUNCHED").is_some() {
                variant.0.carriage = zs_core::variation::Carriage::Hunched;
            }
            wear_style(&mut variant.0, style, take.action == "attack");
        }
    }
    let (settle, length) = zombie_length(take.action);
    let from_front = Hit { zone: Zone::Chest, damage: 26.0, impact: 1.0, direction: ahead * -1.0, shooter: start + ahead * 8.0 };
    let f = frame.checked_sub(settle);
    let zone = match take.action {
        "hit-head" => Some(Zone::Head),
        "hit-chest" | "reel" => Some(Zone::Chest),
        "hit-belly" => Some(Zone::Belly),
        "hit-arm" => Some(Zone::ArmLeft),
        "hit-leg" => Some(Zone::LegLeft),
        _ => None,
    };
    match take.action {
        "walk" | "stop" if frame == 1 => {
            let calling = Noise { position: start + ahead * 12.0, radius: 200.0 };
            brain.0.lure(&calling, &config.0, &zs_core::Arena::new(1.0e4, Vec::new()));
        }
        "stop" if f == Some(20) => brain.0.state = ZombieState::Idle,
        // Set off just before the take, so the first steps are in it.
        "run" | "attack" | "scream" if frame + 5 < settle => {
            brain.0.awareness = 0.0;
            brain.0.state = ZombieState::Idle;
        }
        "run" | "attack" | "scream" => brain.0.awareness = 1.0,
        "turn" if f.is_some_and(|f| (5..35).contains(&f)) => brain.0.yaw += 2.0 * FRAME.as_secs_f32(),
        "fall" if f == Some(5) => brain.0.knock_down(ahead * -1.0, 1.5),
        "fall-front" if f == Some(5) => brain.0.knock_down(ahead, 1.5),
        "getup" if frame == 20 => brain.0.knock_down(ahead * -1.0, 1.5),
        "getup-front" if frame == 20 => brain.0.knock_down(ahead, 1.5),
        "death" if f == Some(5) => {
            brain.0.take_hit(Hit { damage: 1.0e4, impact: 1.3, ..from_front });
        }
        _ => {}
    }
    if let (Some(zone), Some(5)) = (zone, f) {
        let impact = if take.action == "reel" { 2.4 } else { from_front.impact };
        brain.0.take_hit(Hit { zone, impact, ..from_front });
    }
    let Some(f) = f else {
        return;
    };
    let folder = zombie_folder(&film.folder, &take);
    if f == 0 {
        let _ = std::fs::create_dir_all(&folder);
        info!("filming {:?} {} with {:?}", take.kind, take.action, variant.0);
    }
    if f < length {
        commands
            .spawn(Screenshot::primary_window())
            .observe(save_to_disk(folder.join(format!("{f:03}.png"))));
    } else {
        // A frame late, or the last picture would be of an empty stage.
        commands.entity(star).despawn();
        cast.star = None;
        film.take += 1;
        film.frame = 0;
        // Out of sight of the places where new zombies come in, for the next one.
        if !crate::map::is_on() {
            player.body = PlayerBody::new(Ground::new(0.0, 15.0), 0.0);
        } else {
            player.body = PlayerBody::new(start, 0.0);
        }
    }
}

/// Gives it the `style`-th way of idling, walking and running, or of `striking`.
fn wear_style(variant: &mut Variant, style: usize, striking: bool) {
    let mut worn = *variant;
    for seed in 0..500_000 {
        worn.attack_seed = seed;
        let wears = if striking {
            Some(&style_for(&worn, 0)) == AttackStyle::ALL.get(style)
        } else {
            Motion::ALL.into_iter().all(|motion| style_of(&worn, motion) == style)
        };
        if wears {
            variant.attack_seed = seed;
            return;
        }
    }
}

fn zombie_folder(root: &std::path::Path, take: &ZombieTake) -> PathBuf {
    let style = take.style.map_or(String::new(), |n| format!("_{n}"));
    root.join(format!("zombie-{:?}-{}{style}", take.kind, take.action).to_lowercase())
}

/// Beside the zombie, 4 m off, moving along with it but never turning.
fn place_zombie_camera(
    film: Res<Film>,
    arena: Res<ArenaRes>,
    mut side: Local<Option<(usize, Ground)>>,
    zombie: Query<&Transform, (With<ZombieBrain>, With<HitSkeleton>, Without<FilmCamera>)>,
    mut camera: Single<&mut Transform, With<FilmCamera>>,
    mut ambient: ResMut<AmbientLight>,
) {
    ambient.brightness = 1200.0;
    let Some(zombie) = zombie.iter().next() else {
        return;
    };
    if film.frame < 3 || side.is_none_or(|(take, _)| take != film.take) {
        *side = Some((film.take, right(zombie.rotation.to_euler(EulerRot::YXZ).0) * -1.0));
    }
    let Some((_, side)) = *side else {
        return;
    };
    let at = zombie.translation;
    // `RADDEAD_ANIM_FROM`: degrees round from its side; 90 is behind it.
    let round = std::env::var("RADDEAD_ANIM_FROM").ok().and_then(|n| n.parse::<f32>().ok()).unwrap_or(0.0).to_radians();
    let from = Ground::new(at.x, at.z) + (side * round.cos() + Ground::new(side.y, -side.x) * round.sin()) * 4.0;
    // Never under a hill.
    let height = (at.y + 1.2).max(arena.0.floor_at(from) + 0.4);
    **camera = Transform::from_xyz(from.x, height, from.y).looking_at(at + Vec3::Y * 0.9, Vec3::Y);
}

/// Writes down every joint of the filmed zombie in the world, once the frame is posed.
fn log_joints(
    film: Res<Film>,
    arena: Res<ArenaRes>,
    zombie: Query<(&HitSkeleton, &ZombieBrain, Option<&crate::zombie_motion::ZombieMotion>)>,
    places: Query<&GlobalTransform>,
    mut table: Local<String>,
) {
    let Some(take) = film.takes.get(film.take).and_then(|take| take.zombie.as_ref()) else {
        return;
    };
    let (settle, length) = zombie_length(take.action);
    // `film_zombie` has already counted this frame.
    let Some(f) = film.frame.checked_sub(settle + 1) else {
        return;
    };
    let Ok((skeleton, brain, motion)) = zombie.single() else {
        return;
    };
    if f == 0 {
        *table = "frame,joint,x,y,z,floor,zombie_x,zombie_z,yaw,foot\n".into();
    }
    for limb in &skeleton.0 {
        let ends = [(limb.a, "a"), (limb.b, "b")];
        for (entity, end) in ends {
            // The far end of one part is the near end of the next, but for the last ones.
            if end == "b" && !matches!(limb.part, Part::Foot | Part::Hand | Part::Head) {
                continue;
            }
            let Ok(place) = places.get(entity) else { continue };
            let at = place.translation();
            let floor = arena.0.floor_at(Ground::new(at.x, at.z));
            let goals = motion.and_then(|m| m.figure.goals()).filter(|_| limb.part == Part::Foot);
            let foot = goals.map_or("", |goals| match goals[usize::from(limb.side == Side::Right)] {
                goal if goal.planted => "planted",
                goal if goal.dragged => "dragged",
                _ => "lifted",
            });
            let _ = writeln!(
                *table,
                "{f},{:?}{:?}{end},{:.4},{:.4},{:.4},{floor:.4},{:.4},{:.4},{:.4},{foot}",
                limb.part, limb.side, at.x, at.y, at.z, brain.0.position.x, brain.0.position.y, brain.0.yaw
            );
        }
    }
    if f + 1 == length {
        let _ = std::fs::write(zombie_folder(&film.folder, take).join("joints.csv"), table.as_str());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_take_names_any_kind_and_action() {
        for kind in Archetype::ALL {
            for action in ZOMBIE_ACTIONS {
                let text = format!("zombie-{kind:?}-{action}").to_lowercase();
                assert_eq!(zombie_take(&text, Some(2)), Some(ZombieTake { kind, action, style: Some(2) }));
            }
        }
        assert_eq!(zombie_take("reload", None), None);
        assert_eq!(zombie_take("zombie", None), None, "the old take of the whole crowd");
    }
}
