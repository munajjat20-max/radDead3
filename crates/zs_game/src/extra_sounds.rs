//! Sounds `audio.rs` does not play: zombie footsteps and the drag of a crawler.

use std::collections::HashMap;

use bevy::audio::Volume;
use bevy::prelude::*;
use zs_core::{Archetype, ZombieState};

use crate::zombies::{ZombieBrain, ZombieVariant};

/// Footsteps on a loop, heard from a zombie that is walking toward something or running.
const FOOTSTEPS: &str = "audio/zombie_female/zombie_footsteps.ogg";
/// A crawler hauling itself over the ground.
const DRAG: &str = "audio/zombie_special/crawl_drag.ogg";
const CHASE_STEP_VOLUME: f32 = 0.55;
const CREEP_STEP_VOLUME: f32 = 0.25;

#[derive(Resource)]
pub struct ExtraSfx {
    footsteps: Handle<AudioSource>,
    drag: Handle<AudioSource>,
}

pub fn load_extra_sounds(mut commands: Commands, assets: Res<AssetServer>) {
    commands.insert_resource(ExtraSfx {
        footsteps: assets.load(FOOTSTEPS),
        drag: assets.load(DRAG),
    });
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
