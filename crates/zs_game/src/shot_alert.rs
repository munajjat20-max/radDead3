//! What a shot does to the zombies around it.
//!
//! A zombie that is shot while not yet after the player is *confused*: it heads toward where
//! the shot came from (`Zombie::take_hit`) but does not know where the player is. Every other
//! zombie within earshot that is not after the player follows the shot one and searches around
//! it. If a confused or following zombie then sees a muzzle flash within 15 m, it goes after the
//! player.

use std::collections::HashMap;

use bevy::prelude::*;
use zs_core::{Vec2 as Ground, ZombieState};

use crate::player::Player;
use crate::shared::{ArenaRes, GunSound, MAX_STEP_SECONDS, ZombieConfigRes};
use crate::weapons::drive_weapons;
use crate::zombies::{ZombieBrain, think_zombies};

/// How far a shot is heard by the other zombies, in metres.
const HEARING_RANGE: f32 = 25.0;
/// Seconds a zombie keeps following a shot one after the last shot that reached it.
const FOLLOW_SECONDS: f32 = 20.0;

/// Put on a zombie for the frame a bullet hit it.
#[derive(Component)]
pub struct JustShot;

/// This zombie is following another one that was shot.
#[derive(Component)]
struct Follows {
    leader: Entity,
    left: f32,
}

pub struct ShotAlertPlugin;

impl Plugin for ShotAlertPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            Update,
            (alert_nearby, follow_leader, notice_flash)
                .chain()
                .after(think_zombies)
                .after(drive_weapons),
        );
    }
}

fn after_player(brain: &ZombieBrain) -> bool {
    matches!(brain.0.state, ZombieState::Chase | ZombieState::Attack)
}

/// Tells the zombies in earshot to follow one that was just shot and is not after the player.
fn alert_nearby(
    mut commands: Commands,
    shot: Query<Entity, With<JustShot>>,
    mut zombies: Query<(Entity, &ZombieBrain, Option<&mut Follows>)>,
) {
    for leader in &shot {
        commands.entity(leader).remove::<JustShot>();
        let Ok((_, lead, _)) = zombies.get(leader) else {
            continue;
        };
        if lead.0.is_dead() || after_player(lead) {
            continue;
        }
        let at = lead.0.position;
        for (entity, brain, follows) in &mut zombies {
            if entity == leader
                || brain.0.is_dead()
                || after_player(brain)
                || brain.0.position.distance(at) > HEARING_RANGE
            {
                continue;
            }
            match follows {
                Some(mut follows) => {
                    follows.leader = leader;
                    follows.left = FOLLOW_SECONDS;
                }
                None => {
                    commands.entity(entity).insert(Follows {
                        leader,
                        left: FOLLOW_SECONDS,
                    });
                }
            }
        }
    }
}

/// Keeps followers walking to where their leader is, until it is out of the picture.
fn follow_leader(
    mut commands: Commands,
    time: Res<Time>,
    mut zombies: Query<(Entity, &mut ZombieBrain, Option<&mut Follows>)>,
) {
    let dt = time.delta_secs().min(MAX_STEP_SECONDS);
    // Where each zombie is, and whether it is no longer worth following.
    let leaders: HashMap<Entity, (Ground, bool)> = zombies
        .iter()
        .map(|(entity, brain, _)| {
            (
                entity,
                (brain.0.position, brain.0.is_dead() || after_player(brain)),
            )
        })
        .collect();
    for (entity, mut brain, follows) in &mut zombies {
        let Some(mut follows) = follows else {
            continue;
        };
        follows.left -= dt;
        let leader = leaders.get(&follows.leader).filter(|(_, gone)| !gone);
        let Some(&(at, _)) = leader.filter(|_| follows.left > 0.0) else {
            commands.entity(entity).remove::<Follows>();
            continue;
        };
        if brain.0.is_dead() || after_player(&brain) {
            commands.entity(entity).remove::<Follows>();
            continue;
        }
        brain.0.follow(at);
    }
}

/// Every shot fired is a muzzle flash that confused zombies may see.
fn notice_flash(
    mut shots: EventReader<GunSound>,
    config: Res<ZombieConfigRes>,
    arena: Res<ArenaRes>,
    player: Single<&Player>,
    mut zombies: Query<&mut ZombieBrain>,
) {
    let fired = shots
        .read()
        .filter(|sound| matches!(sound, GunSound::Shot(_)))
        .count()
        > 0;
    if !fired {
        return;
    }
    for mut brain in &mut zombies {
        brain.0.see_muzzle_flash_at(player.body.position, player.body.height(), &config.0, &arena.0);
    }
}
