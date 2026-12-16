//! The flashlight: L (or the LIGHT button on the touch screen) turns it on and off.

use bevy::prelude::*;

use crate::player::PlayerCamera;

/// Brightness in lumens, the same as the first RadDead build.
const POWER: f32 = 4_000_000.0;
/// The click of the switch, in `assets/audio/player/`.
const CLICK: &str = "audio/player/flashlight_click.ogg";
/// How far the beam reaches, in metres.
const RANGE: f32 = 45.0;

#[derive(Component)]
struct Flashlight;

pub struct FlashlightPlugin;

impl Plugin for FlashlightPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Update, (attach_flashlight, toggle_flashlight));
    }
}

/// A warm cone that rides on the camera. It starts off, and casts no shadows so a phone can run it.
fn attach_flashlight(mut commands: Commands, cameras: Query<Entity, Added<PlayerCamera>>) {
    for camera in &cameras {
        commands.entity(camera).with_child((
            Flashlight,
            SpotLight {
                intensity: POWER,
                range: RANGE,
                color: Color::srgb(1.0, 0.93, 0.75),
                shadows_enabled: false,
                inner_angle: 0.25,
                outer_angle: 0.6,
                ..default()
            },
            Transform::from_xyz(0.1, -0.08, 0.0),
            Visibility::Hidden,
        ));
    }
}

fn toggle_flashlight(
    mut commands: Commands,
    assets: Res<AssetServer>,
    keys: Res<ButtonInput<KeyCode>>,
    mut light: Single<&mut Visibility, With<Flashlight>>,
) {
    if keys.just_pressed(KeyCode::KeyL) {
        commands.spawn((AudioPlayer::new(assets.load(CLICK)), PlaybackSettings::DESPAWN));
        **light = if **light == Visibility::Hidden {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
    }
}
