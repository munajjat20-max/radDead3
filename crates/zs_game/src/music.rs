//! Menu music. The track is a placeholder (a short silence): replace
//! `assets/audio/music/menu_theme.ogg` with the real song, same name, and it plays.

use bevy::audio::{AudioSinkPlayback, Volume};
use bevy::prelude::*;

use crate::settings::{Screen, Settings};

/// The song for the main menu, the pause menu and the settings.
const MENU_TRACK: &str = "audio/music/menu_theme.ogg";
/// How fast the music fades in and out, per second.
const FADE: f32 = 1.5;

/// Marks the music player.
#[derive(Component)]
pub struct Music;

pub struct MusicPlugin;

impl Plugin for MusicPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, start_music)
            .add_systems(Update, update_music);
    }
}

fn start_music(mut commands: Commands, assets: Res<AssetServer>) {
    commands.spawn((
        Music,
        AudioPlayer::new(assets.load(MENU_TRACK)),
        PlaybackSettings::LOOP.with_volume(Volume::Linear(0.0)),
    ));
}

/// Fades the song in on the menus and out while playing. Uses real time: the game's own clock
/// stands still in a menu.
fn update_music(
    time: Res<Time<Real>>,
    screen: Res<Screen>,
    settings: Res<Settings>,
    mut level: Local<f32>,
    mut tracks: Query<&mut AudioSink, With<Music>>,
) {
    let target = if *screen == Screen::Playing { 0.0 } else { 1.0 };
    let step = FADE * time.delta_secs();
    *level += (target - *level).clamp(-step, step);
    for mut sink in &mut tracks {
        sink.set_volume(Volume::Linear(*level * settings.music * settings.master));
    }
}
