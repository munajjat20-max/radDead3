//! Sounds `audio.rs` does not play: zombie footsteps, crawler drag, player footsteps, and vitals.

use std::collections::HashMap;

use bevy::audio::Volume;
use bevy::prelude::*;
use zs_core::{Archetype, Rng, ZombieState};

use crate::heart_monitor::Heart;
use crate::player::Player;
use crate::player_health::PlayerHealthRes;
use crate::settings::Settings;
use crate::shared::{Interiors, MAX_STEP_SECONDS, PlayerStep};
use crate::zombies::{ZombieBrain, ZombieVariant};

/// Footsteps on a loop, heard from a zombie that is walking toward something or running.
const FOOTSTEPS: &str = "audio/zombie_female/zombie_footsteps.ogg";
/// A crawler hauling itself over the ground.
const DRAG: &str = "audio/zombie_special/crawl_drag.ogg";
const CONCRETE_STEPS: [&str; 2] = [
    "audio/player/player_step_concrete_01.ogg",
    "audio/player/player_step_concrete_02.ogg",
];
const DIRT_STEPS: [&str; 2] = [
    "audio/player/player_step_dirt_01.ogg",
    "audio/player/player_step_dirt_02.ogg",
];
const HEARTBEAT_LOOP: &str = "audio/player/player_heartbeat_low_hp.ogg";
const BREATH_LOOP: &str = "audio/player/player_breath_heavy.ogg";
const CHASE_STEP_VOLUME: f32 = 0.55;
const CREEP_STEP_VOLUME: f32 = 0.25;
const LOW_HP_HEARTBEAT_BELOW: f32 = 0.4;

#[derive(Component)]
pub struct LowHealthHeartbeat;

#[derive(Component)]
pub struct HeavyBreathing;

#[derive(Resource)]
pub struct ExtraSfx {
    footsteps: Handle<AudioSource>,
    drag: Handle<AudioSource>,
    concrete_steps: [Handle<AudioSource>; 2],
    dirt_steps: [Handle<AudioSource>; 2],
    rng: Rng,
    step_index: usize,
}

pub fn load_extra_sounds(mut commands: Commands, assets: Res<AssetServer>) {
    commands.insert_resource(ExtraSfx {
        footsteps: assets.load(FOOTSTEPS),
        drag: assets.load(DRAG),
        concrete_steps: CONCRETE_STEPS.map(|p| assets.load(p)),
        dirt_steps: DIRT_STEPS.map(|p| assets.load(p)),
        rng: Rng::new(0xF007_57E9),
        step_index: 0,
    });
    commands.spawn((
        LowHealthHeartbeat,
        AudioPlayer::new(assets.load(HEARTBEAT_LOOP)),
        PlaybackSettings::LOOP.with_volume(Volume::Linear(0.0)),
    ));
    commands.spawn((
        HeavyBreathing,
        AudioPlayer::new(assets.load(BREATH_LOOP)),
        PlaybackSettings::LOOP.with_volume(Volume::Linear(0.0)),
    ));
}

/// Plays one dry-land boot footstep each time the player completes a stride, switching between
/// concrete indoors and dirt outdoors.
pub fn player_footsteps(
    mut commands: Commands,
    mut events: EventReader<PlayerStep>,
    interiors: Res<Interiors>,
    player: Single<&Player>,
    mut sfx: ResMut<ExtraSfx>,
) {
    let indoors = interiors.contains(player.body.position);
    for step in events.read() {
        let idx = sfx.step_index % 2;
        sfx.step_index = sfx.step_index.wrapping_add(1);
        let clip = if indoors {
            sfx.concrete_steps[idx].clone()
        } else {
            sfx.dirt_steps[idx].clone()
        };
        let base = if step.sprint { 0.42 } else { 0.28 };
        let vol = base * step.quiet * (1.0 + sfx.rng.signed() * 0.08);
        let speed = 1.0 + sfx.rng.signed() * 0.05;
        commands.spawn((
            AudioPlayer::new(clip),
            PlaybackSettings::DESPAWN
                .with_volume(Volume::Linear(vol))
                .with_speed(speed),
        ));
    }
}

/// Fades in the low-health heartbeat and heavy breathing loops as health drops or after sprinting.
pub fn player_vitals_audio(
    time: Res<Time>,
    health: Res<PlayerHealthRes>,
    heart: Res<Heart>,
    player: Single<&Player>,
    driving: Res<crate::vehicles::Driving>,
    settings: Res<Settings>,
    mut heartbeat: Query<&mut AudioSink, (With<LowHealthHeartbeat>, Without<HeavyBreathing>)>,
    mut breathing: Query<&mut AudioSink, (With<HeavyBreathing>, Without<LowHealthHeartbeat>)>,
    mut heart_level: Local<f32>,
    mut exertion: Local<f32>,
) {
    let dt = time.delta_secs().min(MAX_STEP_SECONDS);
    let master = settings.master * settings.effects;
    let frac = health.0.fraction();
    let dead = health.0.is_dead();

    let heart_target = if dead || frac >= LOW_HP_HEARTBEAT_BELOW {
        0.0
    } else {
        ((LOW_HP_HEARTBEAT_BELOW - frac) / LOW_HP_HEARTBEAT_BELOW).clamp(0.0, 1.0) * 0.65
    };
    let h_step = 1.8 * dt;
    *heart_level += (heart_target - *heart_level).clamp(-h_step, h_step);
    let beat_speed = (heart.bpm / 86.0).clamp(0.85, 1.45);
    for mut sink in &mut heartbeat {
        sink.set_volume(Volume::Linear(*heart_level * master));
        sink.set_speed(beat_speed);
    }

    if dead {
        *exertion = 0.0;
    } else if driving.car.is_none() && player.body.speed() > 3.2 {
        *exertion = (*exertion + 0.28 * dt).min(1.0);
    } else {
        let floor = if frac < 0.35 { 0.55 } else { 0.0 };
        *exertion = (*exertion - 0.16 * dt).max(floor);
    }
    let breath_level = ((*exertion - 0.25) / 0.75).clamp(0.0, 1.0) * 0.38;
    for mut sink in &mut breathing {
        sink.set_volume(Volume::Linear(breath_level * master));
    }
}

/// A looping footstep sound on each zombie that is walking to a spot or running: louder in
/// a chase. It goes when the zombie stops, falls or dies.
pub fn zombie_footsteps(
    mut commands: Commands,
    sfx: Res<ExtraSfx>,
    zombies: Query<(Entity, &ZombieBrain, &ZombieVariant)>,
    mut playing: Local<HashMap<Entity, (Entity, bool)>>,
) {
    playing.retain(|zombie, _| zombies.contains(*zombie));
    for (zombie, brain, variant) in &zombies {
        let state = brain.0.state;
        let moving = !brain.0.is_dead() && !brain.0.is_down();
        let chasing = moving && state == ZombieState::Chase;
        let creeping = moving && state == ZombieState::Investigate;
        let current = playing.get(&zombie).copied();
        if let Some((sound, was_chasing)) = current {
            if (chasing || creeping) && was_chasing == chasing {
                continue;
            }
            commands.entity(sound).try_despawn();
            playing.remove(&zombie);
        }
        if !(chasing || creeping) {
            continue;
        }
        let volume = if chasing { CHASE_STEP_VOLUME } else { CREEP_STEP_VOLUME };
        let crawls = brain.0.kind() == Archetype::Crawler;
        let clip = if crawls { &sfx.drag } else { &sfx.footsteps };
        let sound = commands
            .spawn((
                AudioPlayer::new(clip.clone()),
                PlaybackSettings::LOOP
                    .with_spatial(true)
                    .with_volume(Volume::Linear(volume))
                    .with_speed(variant.0.speed.clamp(0.7, 1.4) * if chasing { 1.0 } else { 0.75 }),
                Transform::from_xyz(0.0, 0.1, 0.0),
            ))
            .id();
        commands.entity(zombie).add_child(sound);
        playing.insert(zombie, (sound, chasing));
    }
}
