//! The sound of the place: birds, crickets, night wind, the sea, rain and the odd crow, wolf or
//! thunder clap. `audio.rs` keeps the plain wind and the room hum; this adds the rest.
//!
//! The time of day (`daynight.rs`) picks the layers: birds sing in daylight, crickets and the
//! night wind take over after sunset, and wolves howl only at night; crows call at any hour.
//!
//! Every loop has an indoor version that is muffled, and one is blended to the other when the
//! player walks through a door. The sea is only heard near the shore (map mode only, since the
//! test room has no coast). Rain and thunder follow the weather (`zs_core::weather`).

use bevy::audio::Volume;
use bevy::prelude::*;
use zs_core::Rng;

use crate::daynight::Clock;
use crate::player::Player;
use crate::settings;
use crate::shared::{ArenaRes, Interiors};
use crate::weather::Skies;

/// How fast the indoor and outdoor versions trade places, per second.
const INDOOR_FADE: f32 = 2.5;
/// How fast a loop fades towards its target, per second.
const LAYER_FADE: f32 = 0.5;
/// Seconds between looking at the coast: it takes a few dozen height samples.
const COAST_EVERY: f32 = 0.5;

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Birds,
    Crickets,
    NightWind,
    Ocean,
    Rain,
    RoofRain,
    HorrorDrone,
}

/// One looping clip, heard indoors or outdoors.
#[derive(Component)]
struct Layer {
    kind: Kind,
    indoor: bool,
    /// Full volume of this loop.
    loudness: f32,
    /// Where it is now, 0 to 1 of `loudness`.
    level: f32,
}

/// (kind, file, heard indoors, loudness)
const LAYERS: [(Kind, &str, bool, f32); 12] = [
    (Kind::Birds, "audio/ambience/birds.ogg", false, 0.16),
    (Kind::Birds, "audio/ambience/birds_indoor.ogg", true, 0.12),
    (Kind::Crickets, "audio/ambience/crickets_night.ogg", false, 0.30),
    (Kind::Crickets, "audio/ambience/crickets_night_indoor.ogg", true, 0.22),
    (Kind::NightWind, "audio/ambience/night_wind.ogg", false, 0.26),
    (Kind::NightWind, "audio/ambience/night_wind_indoor.ogg", true, 0.22),
    (Kind::Ocean, "audio/ambience/ocean_waves.ogg", false, 0.50),
    (Kind::Ocean, "audio/ambience/ocean_waves_indoor.ogg", true, 0.30),
    (Kind::Rain, "audio/ambience/rain.ogg", false, 0.50),
    (Kind::Rain, "audio/ambience/rain_indoor.ogg", true, 0.40),
    (Kind::RoofRain, "audio/ambience/rain_on_roof.ogg", true, 0.45),
    (Kind::HorrorDrone, "audio/ambience/horror_tension_drone.ogg", false, 0.20),
];

/// (file outdoors, file indoors, loudness) of the sounds that come now and then.
const CROW: (&str, &str, f32) = ("audio/ambience/crow_night.ogg", "audio/ambience/crow_night_indoor.ogg", 0.5);
const WOLF: (&str, &str, f32) = ("audio/ambience/wolf_howl.ogg", "audio/ambience/wolf_howl_indoor.ogg", 0.45);
const THUNDER: (&str, &str, f32) = ("audio/ambience/thunder.ogg", "audio/ambience/thunder_indoor.ogg", 0.8);
const DREAD_STING: (&str, f32) = ("audio/ambience/night_dread_sting.ogg", 0.38);

/// Seconds between occurrences, (shortest, longest).
const CROW_GAP: (f32, f32) = (40.0, 110.0);
const WOLF_GAP: (f32, f32) = (90.0, 240.0);
const DREAD_GAP: (f32, f32) = (120.0, 260.0);
#[derive(Resource)]
struct Sky {
    rng: Rng,
    /// How much of a sound gets through the walls: 0 outdoors, 1 deep inside.
    inside: f32,
    rain: f32,
    crow_in: f32,
    wolf_in: f32,
    dread_in: f32,
    coast: f32,
    coast_in: f32,
}

impl Sky {
    fn unit(&mut self) -> f32 {
        self.rng.next_u32() as f32 / u32::MAX as f32
    }

    fn between(&mut self, (low, high): (f32, f32)) -> f32 {
        low + (high - low) * self.unit()
    }
}

pub struct AmbiencePlugin;

impl Plugin for AmbiencePlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, start_layers)
            .add_systems(Update, (move_sky, fade_layers, play_now_and_then).chain().run_if(settings::playing));
    }
}

fn start_layers(mut commands: Commands, assets: Res<AssetServer>) {
    let mut rng = Rng::new(0xA1B1_E7CE);
    let mut sky = Sky {
        rng: Rng::new(rng.next_u32()),
        inside: 0.0,
        rain: 0.0,
        crow_in: 0.0,
        wolf_in: 0.0,
        dread_in: 0.0,
        coast: 0.0,
        coast_in: 0.0,
    };
    sky.crow_in = sky.between(CROW_GAP);
    sky.wolf_in = sky.between(WOLF_GAP);
    sky.dread_in = sky.between(DREAD_GAP);
    commands.insert_resource(sky);
    for (kind, path, indoor, loudness) in LAYERS {
        commands.spawn((
            Layer { kind, indoor, loudness, level: 0.0 },
            AudioPlayer::new(assets.load(path)),
            PlaybackSettings::LOOP.with_volume(Volume::Linear(0.0)),
        ));
    }
}

/// Moves the weather, the indoor blend and the coast reading on.
fn move_sky(
    time: Res<Time>,
    interiors: Res<Interiors>,
    arena: Res<ArenaRes>,
    player: Single<&Player>,
    weather: Res<Skies>,
    mut sky: ResMut<Sky>,
) {
    let dt = time.delta_secs();
    let at = player.body.position;
    let target = if interiors.contains(at) { 1.0 } else { 0.0 };
    let step = INDOOR_FADE * dt;
    sky.inside += (target - sky.inside).clamp(-step, step);

    sky.rain = weather.rain;

    sky.coast_in -= dt;
    if sky.coast_in <= 0.0 {
        sky.coast_in = COAST_EVERY;
        sky.coast = if crate::map::is_on() { crate::map::sea_near(&arena.0, at) } else { 0.0 };
    }
}

fn fade_layers(
    time: Res<Time>,
    sky: Res<Sky>,
    clock: Res<Clock>,
    settings: Res<settings::Settings>,
    mut layers: Query<(&mut Layer, &mut AudioSink)>,
) {
    let dt = time.delta_secs();
    let day = clock.daylight();
    let night = 1.0 - day;
    let master = settings.master * settings.effects;
    for (mut layer, mut sink) in &mut layers {
        let want = match layer.kind {
            // Birdsong thins out as the rain sets in, crickets keep going under it.
            Kind::Birds => day * (1.0 - sky.rain),
            Kind::Crickets => night * (1.0 - 0.6 * sky.rain),
            Kind::NightWind => (0.25 + 0.75 * night) * (0.6 + 0.4 * sky.rain),
            Kind::Ocean => sky.coast,
            Kind::Rain => sky.rain,
            Kind::RoofRain => sky.rain,
            Kind::HorrorDrone => (0.20 + 0.80 * night).max(sky.inside * 0.70),
        };
        let step = LAYER_FADE * dt;
        layer.level += (want - layer.level).clamp(-step, step);
        let mix = if layer.kind == Kind::HorrorDrone {
            1.0
        } else if layer.indoor {
            sky.inside
        } else {
            1.0 - sky.inside
        };
        sink.set_volume(Volume::Linear(layer.level * mix * layer.loudness * master));
    }
}

/// A crow, a wolf, and thunder while it rains.
fn play_now_and_then(
    mut commands: Commands,
    time: Res<Time>,
    assets: Res<AssetServer>,
    settings: Res<settings::Settings>,
    clock: Res<Clock>,
    weather: Res<Skies>,
    mut sky: ResMut<Sky>,
) {
    let dt = time.delta_secs();
    sky.crow_in -= dt;
    sky.wolf_in -= dt;
    sky.dread_in -= dt;
    let master = settings.master * settings.effects;
    let indoors = sky.inside > 0.5;
    let play = |commands: &mut Commands, (out, inside, loudness): (&str, &str, f32)| {
        commands.spawn((
            AudioPlayer::new(assets.load(if indoors { inside } else { out }.to_string())),
            PlaybackSettings::DESPAWN.with_volume(Volume::Linear(loudness * master)),
        ));
    };
    if sky.crow_in <= 0.0 {
        sky.crow_in = sky.between(CROW_GAP);
        // Not in the rain.
        if sky.rain < 0.3 {
            play(&mut commands, CROW);
        }
    }
    if sky.wolf_in <= 0.0 {
        sky.wolf_in = sky.between(WOLF_GAP);
        // Only after dark.
        if clock.daylight() < 0.3 {
            play(&mut commands, WOLF);
        }
    }
    if sky.dread_in <= 0.0 {
        sky.dread_in = sky.between(DREAD_GAP);
        if indoors || clock.daylight() < 0.35 {
            commands.spawn((
                AudioPlayer::new(assets.load(DREAD_STING.0)),
                PlaybackSettings::DESPAWN.with_volume(Volume::Linear(DREAD_STING.1 * master)),
            ));
        }
    }
    // A moment after each flash of lightning.
    if weather.thunder {
        play(&mut commands, THUNDER);
    }
}
