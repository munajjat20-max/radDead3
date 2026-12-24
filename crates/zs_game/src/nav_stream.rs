//! Keeps the zombies' route grid on the ground around the player while they cross the island.
//!
//! The grid covers a square of `map::NAV_HALF` either side of its centre. When the player walks
//! 48 m from the centre a new one is built on a worker thread and swapped in when ready, so the
//! frame never waits. Map mode only; the test room has one fixed grid.

use bevy::{
    prelude::*,
    tasks::{block_on, futures_lite::future, AsyncComputeTaskPool, Task},
};
use zs_core::NavGrid;

use crate::player::Player;
use crate::shared::{ArenaRes, NavRes};
use crate::{map, NAV_CLEARANCE};

/// How far the player may drift from the grid's centre before it is rebuilt around them. The
/// grid reaches `NAV_HALF` (128 m), so at worst they stand 80 m inside its edge.
const RECENTRE_DISTANCE: f32 = 48.0;

pub struct NavStreamPlugin;

impl Plugin for NavStreamPlugin {
    fn build(&self, app: &mut App) {
        if map::is_on() {
            app.add_systems(Update, stream_nav);
        }
    }
}

fn stream_nav(
    arena: Res<ArenaRes>,
    player: Single<&Player>,
    mut nav: ResMut<NavRes>,
    mut job: Local<Option<Task<NavGrid>>>,
) {
    let _span = crate::perf::span("stream_nav");
    if let Some(task) = job.as_mut() {
        if let Some(grid) = block_on(future::poll_once(task)) {
            nav.0 = grid.into();
            *job = None;
        }
        return;
    }
    let at = player.body.position;
    if at.distance(nav.0.centre()) > RECENTRE_DISTANCE {
        let (arena, old) = (arena.0.clone(), nav.0.clone());
        *job = Some(AsyncComputeTaskPool::get().spawn(async move { old.moved_to(&arena, at, NAV_CLEARANCE) }));
    }
}
