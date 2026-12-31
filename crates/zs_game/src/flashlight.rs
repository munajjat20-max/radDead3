//! The flashlight: L (or the LIGHT button on the touch screen) turns it on and off.

use bevy::pbr::NotShadowCaster;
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

/// Whether the weapon flashlight beam is currently switched on.
#[derive(Resource, Default)]
pub struct FlashlightOn(pub bool);

pub struct FlashlightPlugin;

impl Plugin for FlashlightPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(FlashlightOn(std::env::var_os("RADDEAD_LIGHT").is_some()))
            .add_systems(Update, (attach_flashlight, toggle_flashlight, let_light_through_glass));
    }
}

/// Window panes cast no shadow: daylight comes in through them and the torch shines out.
fn let_light_through_glass(
    mut commands: Commands,
    materials: Res<Assets<StandardMaterial>>,
    new: Query<(Entity, &MeshMaterial3d<StandardMaterial>), Added<MeshMaterial3d<StandardMaterial>>>,
) {
    for (entity, material) in &new {
        if materials.get(&material.0).is_some_and(|m| m.alpha_mode == AlphaMode::Blend) {
            commands.entity(entity).try_insert(NotShadowCaster);
        }
    }
}

/// A warm cone that rides on the camera. It starts off (on with `RADDEAD_LIGHT`, for pictures on
/// a desktop; a phone has no environment variables). It casts shadows, so walls stop the beam
/// and window panes (see above) let it through.
fn attach_flashlight(mut commands: Commands, cameras: Query<Entity, Added<PlayerCamera>>) {
    let lit = std::env::var_os("RADDEAD_LIGHT").is_some();
    for camera in &cameras {
        commands.entity(camera).with_child((
            Flashlight,
            SpotLight {
                intensity: POWER,
                range: RANGE,
                color: Color::srgb(1.0, 0.93, 0.75),
                shadows_enabled: true,
                inner_angle: 0.25,
                outer_angle: 0.6,
                ..default()
            },
            // At the eye, so the shadows of your own hands and gun stay hidden behind them.
            Transform::default(),
            if lit { Visibility::Inherited } else { Visibility::Hidden },
        ));
    }
}

fn toggle_flashlight(
    mut commands: Commands,
    assets: Res<AssetServer>,
    keys: Res<ButtonInput<KeyCode>>,
    driving: Res<crate::vehicles::Driving>,
    mut light: Single<&mut Visibility, With<Flashlight>>,
    mut on: ResMut<FlashlightOn>,
) {
    // While driving, L / touch LIGHT cycles the vehicle's headlights instead.
    if driving.car.is_none() && keys.just_pressed(KeyCode::KeyL) {
        commands.spawn((AudioPlayer::new(assets.load(CLICK)), PlaybackSettings::DESPAWN));
        let next = **light == Visibility::Hidden;
        on.0 = next;
        **light = if next {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
    }
}
