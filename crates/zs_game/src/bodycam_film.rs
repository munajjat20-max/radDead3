//! The bodycam look: dark chunky grain, scanlines and dark corners over the whole picture.
//! F turns it off and on.

use bevy::audio::Volume;
use bevy::prelude::*;
use bevy::render::render_resource::{AsBindGroup, ShaderRef};
use bevy::ui::{MaterialNode, UiMaterial, UiMaterialPlugin};

use crate::daynight::Clock;

/// New grain this many times a second, like a camera's frame rate.
const FILM_FPS: f32 = 24.0;
/// How strong the effect is, from 0 to 1.
const STRENGTH: f32 = 1.0;
/// Share of the film's white (the bar and the light specks) left at night: over a dark picture the
/// daytime amount is a grey veil.
const NIGHT_WHITE: f32 = 0.12;

/// The shader's uniform (see `assets/shaders/bodycam_film.wgsl`).
#[derive(Asset, TypePath, AsBindGroup, Debug, Clone)]
pub struct FilmMaterial {
    #[uniform(0)]
    params: Vec4,
}

impl UiMaterial for FilmMaterial {
    fn fragment_shader() -> ShaderRef {
        "shaders/bodycam_film.wgsl".into()
    }
}

#[derive(Component)]
struct Film;

pub struct BodycamFilmPlugin;

impl Plugin for BodycamFilmPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(UiMaterialPlugin::<FilmMaterial>::default())
            .add_systems(Startup, spawn_film)
            .add_systems(Update, (advance_film, toggle_film));
    }
}

fn spawn_film(mut commands: Commands, mut materials: ResMut<Assets<FilmMaterial>>) {
    commands.spawn((
        Film,
        Node {
            position_type: PositionType::Absolute,
            width: Val::Percent(100.0),
            height: Val::Percent(100.0),
            ..default()
        },
        MaterialNode(materials.add(FilmMaterial {
            params: Vec4::new(0.0, STRENGTH, 1.0, 0.0),
        })),
        // Under the red damage edges, the buttons and the text.
        GlobalZIndex(-2),
    ));
}

/// Steps the grain's clock, only when the film moves on a frame.
fn advance_film(
    time: Res<Time>,
    film: Single<&MaterialNode<FilmMaterial>, With<Film>>,
    mut materials: ResMut<Assets<FilmMaterial>>,
    clock: Res<Clock>,
    breathing: Res<crate::water_fx::Breathing>,
    mut last: Local<f32>,
) {
    let frame = (time.elapsed_secs() * FILM_FPS).floor();
    if frame == *last {
        return;
    }
    *last = frame;
    if let Some(material) = materials.get_mut(&film.0) {
        material.params.x = (frame % 2400.0) / FILM_FPS;
        // No light specks under water: over the murk they look like rain.
        material.params.z = if breathing.head_under { 0.0 } else { NIGHT_WHITE.lerp(1.0, clock.daylight()) };
    }
}

fn toggle_film(
    mut commands: Commands,
    assets: Res<AssetServer>,
    keys: Res<ButtonInput<KeyCode>>,
    mut film: Single<&mut Visibility, With<Film>>,
) {
    if keys.just_pressed(KeyCode::KeyF) {
        **film = if **film == Visibility::Hidden {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
        commands.spawn((
            AudioPlayer::new(assets.load("audio/player/bodycam_beep_record.ogg")),
            PlaybackSettings::DESPAWN.with_volume(Volume::Linear(0.45)),
        ));
    }
}
