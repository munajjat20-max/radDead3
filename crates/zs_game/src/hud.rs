//! On-screen text: the bodycam REC stamp, plus debug text with controls, ammo and what each zombie is thinking.

use bevy::diagnostic::{DiagnosticsStore, FrameTimeDiagnosticsPlugin};
use bevy::prelude::*;

use zs_core::Held;

use crate::player::Player;
use crate::player_health::PlayerHealthRes;
use crate::touch::{LookScale, TouchShown};
use crate::zombies::{ZombieBrain, ZombieNumber};

/// Marks the debug text.
#[derive(Component)]
pub struct Hud;

/// Marks the bodycam REC stamp.
#[derive(Component)]
pub struct RecStamp;

/// Spawns the empty debug text and the REC stamp.
pub fn spawn_hud(mut commands: Commands) {
    commands.spawn((
        RecStamp,
        Text::new(""),
        TextFont {
            font_size: 18.0,
            ..default()
        },
        TextColor(Color::srgb(0.9, 0.15, 0.12)),
        Node {
            position_type: PositionType::Absolute,
            top: Val::Px(10.0),
            right: Val::Px(14.0),
            ..default()
        },
    ));
    commands.spawn((
        Hud,
        Text::new(""),
        TextFont {
            font_size: 16.0,
            ..default()
        },
        TextColor(Color::WHITE),
        Visibility::Hidden,
        Node {
            position_type: PositionType::Absolute,
            top: Val::Px(52.0),
            left: Val::Px(8.0),
            ..default()
        },
    ));
}

/// Seconds between rewrites of the debug text.
const HUD_SECONDS: f32 = 0.1;

/// Rewrites the debug text a few times a second.
pub fn update_hud(
    time: Res<Time<Real>>,
    diagnostics: Res<DiagnosticsStore>,
    mut since_update: Local<f32>,
    mut text: Single<&mut Text, With<Hud>>,
    player: Single<&Player>,
    health: Res<PlayerHealthRes>,
    touch: Res<TouchShown>,
    look: Res<LookScale>,
    zombies: Query<(&ZombieNumber, &ZombieBrain)>,
    entities: Query<Entity>,
    meshes: Res<Assets<Mesh>>,
    materials: Res<Assets<StandardMaterial>>,
    images: Res<Assets<Image>>,
) {
    // Laying out this much text is not free, and nobody reads it faster than a few times a second.
    *since_update += time.delta_secs();
    if *since_update < HUD_SECONDS && !text.0.is_empty() {
        return;
    }
    *since_update = 0.0;
    let fps = diagnostics
        .get(&FrameTimeDiagnosticsPlugin::FPS)
        .and_then(|fps| fps.smoothed())
        .unwrap_or(0.0);
    let mut lines = if touch.0 {
        // On a phone the screen is small, so only what the thumbs cannot show.
        vec![
            format!(
                "{fps:.0} fps  {} ent  look {:.1}",
                entities.iter().count(),
                look.0
            ),
            ammo_line(&player),
            // Memory debug: if the phone slows down, see which number keeps climbing.
            format!(
                "ram {} MB  meshes {}  materials {}  images {}",
                resident_megabytes(),
                meshes.len(),
                materials.len(),
                images.len()
            ),
            format!("health {:.0}/100", health.0.current()),
        ]
    } else {
        desktop_lines(&player, &health)
    };
    let mut brains: Vec<_> = zombies.iter().collect();
    let zombie_count = brains.len();
    brains.sort_by_key(|(number, _)| number.0);
    // The phone's left thumb sits where the zombie list would be, so it shows only a count.
    if touch.0 {
        brains.clear();
        lines.push(format!("zombies {}", zombie_count));
    }
    for (number, brain) in brains {
        lines.push(format!(
            "Z{}  {:?}  {:?}  awareness {:.2}{}",
            number.0,
            brain.0.state,
            brain.0.posture(),
            brain.0.awareness,
            if brain.0.is_confused() {
                "  confused"
            } else {
                ""
            }
        ));
    }
    if !touch.0 {
        lines.insert(0, format!("{fps:.0} fps"));
    }
    text.0 = lines.join("\n");
}

/// The full debug text with the keyboard controls.
fn desktop_lines(player: &Player, health: &PlayerHealthRes) -> Vec<String> {
    vec![
        "RadDead test room".to_string(),
        "Click to look around, Esc to release the mouse".to_string(),
        "WASD move, Shift sprint, Space jump (landings are loud)".to_string(),
        "1-8 guns, 0 empty hands, R reload, left click fire (shots are loud), hold right click to aim".to_string(),
        String::new(),
        format!(
            "speed {:.2} m/s   height {:.2} m   at x {:.1}  z {:.1}",
            player.body.speed(),
            player.body.height(),
            player.body.position.x,
            player.body.position.y
        ),
        ammo_line(player),
        format!("health {:.0}/100   (H heals)", health.0.current()),
        "zombie lamps: green idle, yellow suspicious, orange investigating,".to_string(),
        "red chasing, purple searching, dark red attacking".to_string(),
        "T knocks every zombie over, J turns joint limits and personality on or off".to_string(),
        String::new(),
    ]
}

/// Shows the gun in hand, its rounds, and reload progress.
fn ammo_line(player: &Player) -> String {
    match player.armory.equipped() {
        Held::Hands => "empty hands".to_string(),
        Held::Gun(kind) => {
            let spec = kind.spec();
            let reload = if player.armory.is_reloading() {
                format!(
                    "   reloading {:.0}%",
                    player.armory.reload_progress() * 100.0
                )
            } else {
                String::new()
            };
            format!(
                "{}   {}/{}{reload}",
                spec.name,
                player.armory.rounds(),
                spec.magazine_size
            )
        }
    }
}

/// Draws the bodycam stamp: a red REC, the time since the game started, and the build.
pub fn update_rec_stamp(time: Res<Time>, mut text: Single<&mut Text, With<RecStamp>>) {
    let total = time.elapsed_secs() as u32;
    let stamp = format!(
        "REC {:02}:{:02}:{:02}\nRADDEAD v{}",
        total / 3600,
        total / 60 % 60,
        total % 60,
        env!("CARGO_PKG_VERSION")
    );
    // It only changes once a second; rewriting it every frame would lay the text out every frame.
    if text.0 != stamp {
        text.0 = stamp;
    }
}

/// This app's resident memory in megabytes (Linux and Android only; 0 elsewhere).
pub fn resident_megabytes() -> u64 {
    let pages: u64 = std::fs::read_to_string("/proc/self/statm")
        .ok()
        .and_then(|text| text.split_whitespace().nth(1)?.parse().ok())
        .unwrap_or(0);
    pages * 4096 / 1_048_576
}
