//! The player's health: what zombies take off it, the red edges, and the death screen.
//!
//! A zombie in its attack state swings every `attack::swing_seconds`; the blow lands once per
//! swing, after the wind-up you can see, and only if you are still within reach. At zero health
//! the controls stop and a death screen waits for Enter. H heals to full (a test key).

use std::collections::HashMap;

use bevy::prelude::*;
use bevy::render::render_resource::{AsBindGroup, ShaderRef};
use bevy::ui::{MaterialNode, UiMaterial, UiMaterialPlugin};
use zs_core::attack::{Blows, swing_damage};
use zs_core::{Archetype, PlayerBody, PlayerHealth, Vec2 as Ground, ZombieState};
use zs_core::zombie::Posture;

use crate::heart_monitor::{Heart, advance_heart};
use crate::player::Player;
use crate::shared::{ArenaRes, ZombieConfigRes};
use crate::zombies::{ZombieBrain, ZombieVariant};

/// Where the player starts; the same spot `spawn_player` uses.
const START: Ground = Ground::new(0.0, 15.0);
/// A blow still reaches this far past the zombie's normal attack range, in metres.
const REACH_SLACK: f32 = 0.3;
/// Nor can it reach someone this much higher or lower: on a bridge over the river, or upstairs.
const REACH_HEIGHT: f32 = 2.0;
/// Below this share of health the edges stay red.
const LOW_HEALTH: f32 = 0.4;

/// The player's health.
#[derive(Resource, Default)]
pub struct PlayerHealthRes(pub PlayerHealth);

/// Run condition: the player is still alive.
pub fn alive(health: Res<PlayerHealthRes>) -> bool {
    !health.0.is_dead()
}

/// The shader's uniform (see `assets/shaders/damage_edges.wgsl`).
#[derive(Asset, TypePath, AsBindGroup, Debug, Clone)]
pub struct DamageMaterial {
    #[uniform(0)]
    params: Vec4,
}

impl UiMaterial for DamageMaterial {
    fn fragment_shader() -> ShaderRef {
        "shaders/damage_edges.wgsl".into()
    }
}

#[derive(Component)]
struct DeathScreen;

pub struct PlayerHealthPlugin;

impl Plugin for PlayerHealthPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(UiMaterialPlugin::<DamageMaterial>::default())
            .init_resource::<PlayerHealthRes>()
            .add_systems(Startup, spawn_overlays)
            .add_systems(
                Update,
                (
                    zombies_strike.after(crate::zombies::think_zombies),
                    update_overlays.after(advance_heart),
                    respawn_or_heal,
                ),
            );
    }
}

fn spawn_overlays(mut commands: Commands, mut materials: ResMut<Assets<DamageMaterial>>) {
    commands.spawn((
        Node {
            position_type: PositionType::Absolute,
            width: Val::Percent(100.0),
            height: Val::Percent(100.0),
            ..default()
        },
        MaterialNode(materials.add(DamageMaterial { params: Vec4::ZERO })),
        GlobalZIndex(-1),
        Visibility::Hidden,
    ));
    commands
        .spawn((
            DeathScreen,
            Node {
                position_type: PositionType::Absolute,
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                ..default()
            },
            BackgroundColor(Color::srgba(0.0, 0.0, 0.0, 0.6)),
            GlobalZIndex(5),
            Visibility::Hidden,
        ))
        .with_children(|parent| {
            parent.spawn((
                Text::new("YOU DIED\n\nPress Enter to respawn"),
                TextFont {
                    font_size: 40.0,
                    ..default()
                },
                TextColor(Color::srgb(0.75, 0.08, 0.06)),
                TextLayout::new_with_justify(JustifyText::Center),
            ));
        });
}

/// Lands each zombie's blows on the player.
fn zombies_strike(
    config: Res<ZombieConfigRes>,
    arena: Res<ArenaRes>,
    mut health: ResMut<PlayerHealthRes>,
    player: Single<&Player>,
    zombies: Query<(Entity, &ZombieBrain, &ZombieVariant)>,
    driving: Res<crate::vehicles::Driving>,
    mut clocks: Local<HashMap<Entity, Blows>>,
) {
    clocks.retain(|entity, _| zombies.contains(*entity));
    // A car, van or pickup keeps them out.
    if driving.covered() {
        clocks.clear();
        return;
    }
    for (entity, brain, variant) in &zombies {
        let zombie = &brain.0;
        // A crawler's grab lands when its hand does (`special_zombies.rs`).
        let swinging = zombie.state == ZombieState::Attack
            && zombie.kind() != Archetype::Crawler
            && !zombie.is_dead()
            && !zombie.is_reeling()
            && matches!(zombie.posture(), Posture::Upright);
        if !swinging {
            clocks.remove(&entity);
            continue;
        }
        let gap = zombie.position.distance(player.body.position);
        let reach = config.0.attack_range + REACH_SLACK;
        // Asked every frame, near or far: it keeps the time of the swing.
        let touched = clocks.entry(entity).or_default().land(&variant.0, zombie.state_time(), gap);
        if touched && gap <= reach && (arena.0.floor_at(zombie.position) - player.body.height()).abs() < REACH_HEIGHT {
            health
                .0
                .take(swing_damage(&variant.0), zombie.position - player.body.position);
        }
    }
}

/// Fades the flash and feeds the edges and the death screen.
fn update_overlays(
    time: Res<Time>,
    mut health: ResMut<PlayerHealthRes>,
    heart: Res<Heart>,
    player: Single<&Player>,
    mut edges: Single<(&MaterialNode<DamageMaterial>, &mut Visibility), Without<DeathScreen>>,
    mut death: Single<&mut Visibility, With<DeathScreen>>,
    mut materials: ResMut<Assets<DamageMaterial>>,
) {
    health.0.tick(time.delta_secs());
    let dead = health.0.is_dead();
    death.set_if_neq(if dead {
        Visibility::Inherited
    } else {
        Visibility::Hidden
    });

    let low = ((LOW_HEALTH - health.0.fraction()) / LOW_HEALTH).clamp(0.0, 1.0);
    // The red beats with the monitor: brightest at the spike of each beat.
    let into_beat = heart.phase.fract();
    let pulse = 0.65 + 0.35 * (-((into_beat - 0.33) / 0.07).powi(2)).exp();
    let low = if dead { 1.0 } else { low * pulse };
    let flash = health.0.flash();

    let yaw = player.body.yaw;
    let from = health.0.last_attacker();
    // Screen direction of the attacker: right, and down (a zombie ahead is up the screen).
    let right = from.x * yaw.cos() - from.y * yaw.sin();
    let ahead = -from.x * yaw.sin() - from.y * yaw.cos();

    let (handle, visibility) = &mut *edges;
    visibility.set_if_neq(if flash > 0.001 || low > 0.001 {
        Visibility::Inherited
    } else {
        Visibility::Hidden
    });
    if let Some(material) = materials.get_mut(&handle.0) {
        material.params = Vec4::new(flash, low, right, -ahead);
    }
}

/// Enter brings the player back after dying; H heals to full.
fn respawn_or_heal(
    keys: Res<ButtonInput<KeyCode>>,
    mut health: ResMut<PlayerHealthRes>,
    mut player: Single<&mut Player>,
) {
    if health.0.is_dead() && keys.just_pressed(KeyCode::Enter) {
        player.body = PlayerBody::new(START, 0.0);
        player.pitch = 0.0;
        health.0.reset();
    } else if keys.just_pressed(KeyCode::KeyH) {
        health.0.heal(100.0);
    }
}
