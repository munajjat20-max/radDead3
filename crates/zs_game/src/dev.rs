//! Developer mode: the debug text (`hud.rs`) plus every current setting on screen, for play testing.
//! Switched on in the settings screen.

use bevy::diagnostic::{DiagnosticsStore, FrameTimeDiagnosticsPlugin};
use bevy::prelude::*;
use bevy::window::PrimaryWindow;
use zs_core::Held;

use crate::hud::Hud;
use crate::player::Player;
use crate::settings::{Screen, Setting, Settings};
use crate::shared::{MoveConfigRes, SwayConfigRes};
use crate::touch::LookScale;

/// Seconds between rewrites of the settings text.
const SECONDS: f32 = 0.25;

/// Marks the settings text.
#[derive(Component)]
struct DevSettings;

pub struct DevPlugin;

impl Plugin for DevPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, spawn_text).add_systems(
            Update,
            (show_or_hide, update_text.run_if(crate::settings::developer)),
        );
    }
}

fn spawn_text(mut commands: Commands) {
    commands.spawn((
        DevSettings,
        Text::new(""),
        TextFont {
            font_size: 13.0,
            ..default()
        },
        TextColor(Color::srgb(0.75, 1.0, 0.75)),
        Node {
            position_type: PositionType::Absolute,
            top: Val::Px(52.0),
            right: Val::Px(14.0),
            ..default()
        },
        Visibility::Hidden,
    ));
}

/// The debug text and the settings text only show in developer mode.
fn show_or_hide(
    settings: Res<Settings>,
    mut texts: Query<&mut Visibility, Or<(With<Hud>, With<DevSettings>)>>,
) {
    let wanted = if settings.developer {
        Visibility::Inherited
    } else {
        Visibility::Hidden
    };
    for mut visibility in &mut texts {
        visibility.set_if_neq(wanted);
    }
}

fn update_text(
    time: Res<Time<Real>>,
    diagnostics: Res<DiagnosticsStore>,
    screen: Res<Screen>,
    settings: Res<Settings>,
    look: Res<LookScale>,
    sway: Res<SwayConfigRes>,
    movement: Res<MoveConfigRes>,
    window: Single<&Window, With<PrimaryWindow>>,
    player: Single<&Player>,
    mut since: Local<f32>,
    mut text: Single<&mut Text, With<DevSettings>>,
) {
    *since += time.delta_secs();
    if *since < SECONDS && !text.0.is_empty() {
        return;
    }
    *since = 0.0;
    let frame_ms = diagnostics
        .get(&FrameTimeDiagnosticsPlugin::FRAME_TIME)
        .and_then(|d| d.smoothed())
        .unwrap_or(0.0);
    let (s, m) = (&sway.0, &movement.0);
    let gun_sway = match player.armory.equipped() {
        Held::Gun(kind) => format!("{:.2}", kind.spec().class.sway_scale()),
        Held::Hands => "-".to_string(),
    };
    let rows = [
        "DEVELOPER".to_string(),
        format!(
            "screen {:?}  {}  {:.0}x{:.0}  {frame_ms:.1} ms",
            *screen,
            if cfg!(target_os = "android") {
                "android"
            } else {
                "desktop"
            },
            window.width(),
            window.height()
        ),
        format!(
            "look touch {}  mouse {}",
            Setting::TouchLook.show(&settings, &look),
            Setting::Mouse.show(&settings, &look)
        ),
        format!(
            "touch size {}  visibility {}",
            Setting::TouchSize.show(&settings, &look),
            Setting::TouchVisibility.show(&settings, &look)
        ),
        format!(
            "volume master {}  fx {}  music {}",
            Setting::Master.show(&settings, &look),
            Setting::Effects.show(&settings, &look),
            Setting::Music.show(&settings, &look)
        ),
        format!(
            "sway follow {:.0}% (up {:.0}%)  clamp {:.0}/{:.0}  gun x{gun_sway}",
            s.camera_follow_threshold_percent,
            s.camera_follow_threshold_up_percent,
            s.max_horizontal_clamp_percent,
            s.max_vertical_clamp_percent
        ),
        format!(
            "sway idle {:.1}/{:.1}  strafe {:.1}  spring {:.0}/{:.0}",
            s.idle_horizontal_amplitude_percent,
            s.idle_vertical_amplitude_percent,
            s.strafe_sway_factor_percent,
            s.spring_stiffness,
            s.spring_damping
        ),
        format!(
            "move walk {:.1}  sprint {:.1}  jump {:.1}  gravity {:.1}",
            m.walk_speed, m.sprint_speed, m.jump_speed, m.gravity
        ),
        format!(
            "vault h {:.1} d {:.1} v {:.1}  climb {:.1}",
            m.vault_max_height, m.vault_max_depth, m.vault_speed, m.max_climb
        ),
    ];
    text.0 = rows.join("\n");
}
