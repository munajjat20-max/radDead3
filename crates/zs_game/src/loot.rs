//! Streams deterministic loot pickups around the player, renders them with shared low-poly
//! meshes and flashlight-readable PBR roughness, and handles minimalist bodycam `[E]` pickup.

use std::collections::{HashMap, HashSet};
use std::f32::consts::FRAC_PI_2;

use bevy::pbr::NotShadowCaster;
use bevy::prelude::*;
use zs_core::Held;
use zs_core::loot::{ItemKind, LootWorld, PoseMode, cell_coords, cell_key};

use crate::loot_assets::{LootAssets, load_loot_assets};
use crate::map;
use crate::player::{Player, PlayerCamera};
use crate::player_health::{PlayerHealthRes, alive};
use crate::settings::playing;
use crate::shared::ArenaRes;
use crate::vehicles::on_foot;

/// Packed loot anchor table generated at compile time by `build.rs`.
static LOOT_BYTES: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/loot_anchors.bin"));

/// Activate 64 m cells whose centre is within this horizontal distance.
const SPAWN_RADIUS: f32 = 56.0;
/// Hysteresis despawn radius so cells do not thrash across borders.
const DESPAWN_RADIUS: f32 = 72.0;
/// Pickup reach in metres.
const PICKUP_DIST: f32 = 2.6;
/// Minimum look-cone dot product (~20° forgiveness for touch/bodycam sway).
const PICKUP_MIN_DOT: f32 = 0.94;
/// How long the pickup feedback line stays on screen.
const OSD_FLASH_SECONDS: f32 = 1.2;

#[derive(Resource)]
pub struct LootWorldRes(pub LootWorld);

/// Runtime loot anchors emitted outside `loot_anchors.bin` (e.g. procedurally zoned buildings,
/// ruins, and crash scenes). Merged once at startup before loot streaming begins.
#[derive(Resource, Default)]
pub struct ExtraLootAnchors(pub Vec<zs_core::loot::LootAnchor>);

/// Whether a lootable item is currently inside the player's pickup reach cone.
#[derive(Resource, Default)]
pub struct LootInReach(pub bool);

#[derive(Component)]
struct LootEntity {
    anchor_idx: u32,
}

#[derive(Component)]
struct LootPromptText;

#[derive(Component)]
struct LootFeedText;

#[derive(Resource, Default)]
struct LootStreamState {
    active_cells: HashMap<u32, Vec<Entity>>,
    flash_text: String,
    flash_left: f32,
}

pub struct LootPlugin;

impl Plugin for LootPlugin {
    fn build(&self, app: &mut App) {
        let world = if map::is_on() {
            LootWorld::from_bytes(LOOT_BYTES, 0x1007_5EED).unwrap_or_else(LootWorld::empty)
        } else {
            LootWorld::empty()
        };
        app.insert_resource(LootWorldRes(world))
            .init_resource::<ExtraLootAnchors>()
            .init_resource::<LootInReach>()
            .init_resource::<LootStreamState>()
            .add_systems(Startup, (merge_extra_loot, load_loot_assets, spawn_prompt_ui))
            .add_systems(
                Update,
                (stream_loot_cells, interact_and_prompt)
                    .chain()
                    .run_if(playing.and(alive).and(on_foot)),
            );
    }
}

fn merge_extra_loot(mut loot: ResMut<LootWorldRes>, mut extra: ResMut<ExtraLootAnchors>) {
    let batch = std::mem::take(&mut extra.0);
    if batch.is_empty() {
        return;
    }
    let added = batch.len();
    loot.0.append_anchors(batch);
    info!(
        "Merged {added} extra loot anchors (total: {})",
        loot.0.table().anchors.len()
    );
}

fn spawn_prompt_ui(mut commands: Commands) {
    commands.spawn((
        LootPromptText,
        Text::new(""),
        TextFont {
            font_size: 16.0,
            ..default()
        },
        TextColor(Color::srgba(0.92, 0.94, 0.90, 0.82)),
        Node {
            position_type: PositionType::Absolute,
            bottom: Val::Percent(22.0),
            left: Val::Percent(50.0),
            margin: UiRect::left(Val::Px(-90.0)),
            ..default()
        },
    ));
    commands.spawn((
        LootFeedText,
        Text::new(""),
        TextFont {
            font_size: 15.0,
            ..default()
        },
        TextColor(Color::srgba(0.82, 0.92, 0.78, 0.78)),
        Node {
            position_type: PositionType::Absolute,
            bottom: Val::Percent(18.0),
            left: Val::Percent(50.0),
            margin: UiRect::left(Val::Px(-90.0)),
            ..default()
        },
    ));
}

fn stream_loot_cells(
    mut commands: Commands,
    player: Single<&Player>,
    loot: Res<LootWorldRes>,
    assets: Res<LootAssets>,
    mut state: ResMut<LootStreamState>,
) {
    let p = player.body.position;
    let (pcx, pcz) = cell_coords(p.x, p.y);
    let spawn_span = (SPAWN_RADIUS / zs_core::loot::CELL_SIZE).ceil() as i32;
    let despawn_sq = DESPAWN_RADIUS * DESPAWN_RADIUS;
    let spawn_sq = SPAWN_RADIUS * SPAWN_RADIUS;

    let mut wanted = HashSet::new();
    for cx in (pcx - spawn_span)..=(pcx + spawn_span) {
        for cz in (pcz - spawn_span)..=(pcz + spawn_span) {
            let center_x = (cx as f32 + 0.5) * zs_core::loot::CELL_SIZE;
            let center_z = (cz as f32 + 0.5) * zs_core::loot::CELL_SIZE;
            let dx = center_x - p.x;
            let dz = center_z - p.y;
            if dx * dx + dz * dz <= spawn_sq {
                wanted.insert((cx, cz, cell_key(cx, cz)));
            }
        }
    }

    // Despawn cells beyond the hysteresis band.
    let active_keys: Vec<u32> = state.active_cells.keys().copied().collect();
    for key in active_keys {
        let bx = (key >> 16) as i32 - 32768;
        let bz = (key & 0xFFFF) as i32 - 32768;
        let center_x = (bx as f32 + 0.5) * zs_core::loot::CELL_SIZE;
        let center_z = (bz as f32 + 0.5) * zs_core::loot::CELL_SIZE;
        let dx = center_x - p.x;
        let dz = center_z - p.y;
        if dx * dx + dz * dz > despawn_sq
            && let Some(entities) = state.active_cells.remove(&key)
        {
            for e in entities {
                commands.entity(e).despawn();
            }
        }
    }

    // Spawn newly entered cells.
    for (cx, cz, key) in wanted {
        if state.active_cells.contains_key(&key) {
            continue;
        }
        let Some((start, slice)) = loot.0.table().cell_anchors(cx, cz) else {
            state.active_cells.insert(key, Vec::new());
            continue;
        };
        let mut spawned = Vec::with_capacity(slice.len());
        for (offset, anchor) in slice.iter().enumerate() {
            let idx = start + offset;
            if loot.0.is_looted(idx) {
                continue;
            }
            let item = loot.0.roll(idx);
            if item == ItemKind::Empty {
                continue;
            }
            let y_off = LootAssets::rest_offset(item);
            let rot = match anchor.pose() {
                PoseMode::Upright => Quat::from_rotation_y(anchor.yaw()),
                PoseMode::FlatOnSide => {
                    Quat::from_rotation_y(anchor.yaw()) * Quat::from_rotation_x(FRAC_PI_2 * 0.12)
                }
                PoseMode::Leaning => {
                    Quat::from_rotation_y(anchor.yaw()) * Quat::from_rotation_z(0.28)
                }
            };
            let tf = Transform::from_translation(Vec3::new(anchor.x, anchor.y + y_off, anchor.z))
                .with_rotation(rot);
            if let Some(entity) = assets.spawn_loot_entity(&mut commands, item, tf) {
                commands.entity(entity).insert((
                    LootEntity {
                        anchor_idx: idx as u32,
                    },
                    NotShadowCaster,
                ));
                spawned.push(entity);
            }
        }
        state.active_cells.insert(key, spawned);
    }
}

fn interact_and_prompt(
    mut commands: Commands,
    time: Res<Time>,
    keys: Res<ButtonInput<KeyCode>>,
    arena: Res<ArenaRes>,
    mut loot: ResMut<LootWorldRes>,
    mut in_reach: ResMut<LootInReach>,
    mut player: Single<&mut Player>,
    mut health: ResMut<PlayerHealthRes>,
    cam: Single<&GlobalTransform, With<PlayerCamera>>,
    mut state: ResMut<LootStreamState>,
    loot_entities: Query<(Entity, &LootEntity)>,
    mut prompt: Single<&mut Text, (With<LootPromptText>, Without<LootFeedText>)>,
    mut feed: Single<&mut Text, (With<LootFeedText>, Without<LootPromptText>)>,
) {
    if state.flash_left > 0.0 {
        state.flash_left = (state.flash_left - time.delta_secs()).max(0.0);
        feed.0 = state.flash_text.clone();
    } else if !feed.0.is_empty() {
        feed.0.clear();
    }

    let eye = cam.translation();
    let forward = cam.forward().as_vec3();
    let eye_core = zs_core::Vec3::new(eye.x, eye.y, eye.z);
    let dir_core = zs_core::Vec3::new(forward.x, forward.y, forward.z);

    let Some(candidate) =
        loot.0
            .find_pickup_target(&arena.0, eye_core, dir_core, PICKUP_DIST, PICKUP_MIN_DOT)
    else {
        in_reach.0 = false;
        if !prompt.0.is_empty() {
            prompt.0.clear();
        }
        return;
    };

    in_reach.0 = true;
    prompt.0 = format!("[E] {}", candidate.item.label());

    if !keys.just_pressed(KeyCode::KeyE) {
        return;
    }
    if !loot.0.mark_looted(candidate.anchor_idx as usize) {
        return;
    }
    for (entity, marker) in &loot_entities {
        if marker.anchor_idx == candidate.anchor_idx {
            commands.entity(entity).despawn();
            break;
        }
    }

    state.flash_text = match candidate.item {
        ItemKind::Bandage => {
            health.0.heal(25.0);
            "+25 HP  BANDAGE".to_string()
        }
        ItemKind::Medkit => {
            health.0.heal(60.0);
            "+60 HP  MEDKIT".to_string()
        }
        ItemKind::Water => {
            health.0.heal(15.0);
            "+15 HP  WATER".to_string()
        }
        ItemKind::CannedFood => {
            health.0.heal(15.0);
            "+15 HP  FOOD".to_string()
        }
        ItemKind::Ammo(class) => {
            let added = player.armory.refill_class(class, candidate.item.ammo_amount());
            format!("+{added}  {}", candidate.item.label())
        }
        ItemKind::Weapon(class) => {
            let kind = ItemKind::default_weapon(class);
            player.armory.refill_class(class, kind.spec().magazine_size);
            player.armory.select(Held::Gun(kind));
            format!("EQUIPPED  {}", candidate.item.label())
        }
        other => format!("+1  {}", other.label()),
    };
    state.flash_left = OSD_FLASH_SECONDS;
    prompt.0.clear();
}
