//! The heart monitor in the corner of the screen, in place of a health bar.
//!
//! Full health is a calm green trace, half is yellow and quicker, a fifth or less is red, fast
//! and uneven, and death is a flat line. `zs_core::health::pulse` gives the numbers; the trace
//! itself is drawn by `assets/shaders/heart_monitor.wgsl`.

use bevy::prelude::*;
use bevy::render::render_resource::{AsBindGroup, ShaderRef};
use bevy::ui::{MaterialNode, UiMaterial, UiMaterialPlugin};
use zs_core::health::pulse;

use crate::player_health::PlayerHealthRes;
use crate::shared::MAX_STEP_SECONDS;

/// Seconds the sweep takes to cross the monitor.
const SWEEP_SECONDS: f32 = 2.4;
/// How fast the monitor follows health, per second. Slows the jump when a hit lands.
const FOLLOW_RATE: f32 = 4.0;

/// The heart as the monitor and the screen edges see it.
#[derive(Resource)]
pub struct Heart {
    /// Beats since the start (it only counts up).
    pub phase: f32,
    /// Beats per minute now, eased.
    pub bpm: f32,
    /// Health as shown, eased.
    shown: f32,
}

impl Default for Heart {
    fn default() -> Self {
        Self {
            phase: 8.0,
            bpm: 60.0,
            shown: 1.0,
        }
    }
}

/// The shader's uniforms (see the `.wgsl` file).
#[derive(Asset, TypePath, AsBindGroup, Debug, Clone)]
pub struct MonitorMaterial {
    #[uniform(0)]
    sweep: Vec4,
    #[uniform(1)]
    tint: Vec4,
    #[uniform(2)]
    state: Vec4,
}

impl UiMaterial for MonitorMaterial {
    fn fragment_shader() -> ShaderRef {
        "shaders/heart_monitor.wgsl".into()
    }
}

pub struct HeartMonitorPlugin;

impl Plugin for HeartMonitorPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(UiMaterialPlugin::<MonitorMaterial>::default())
            .init_resource::<Heart>()
            .add_systems(Startup, spawn_monitor)
            .add_systems(
                Update,
                (advance_heart, update_monitor, update_number).chain(),
            );
    }
}

/// The health figure next to the monitor.
#[derive(Component)]
struct HealthNumber;

fn spawn_monitor(mut commands: Commands, mut materials: ResMut<Assets<MonitorMaterial>>) {
    commands
        .spawn(Node {
            position_type: PositionType::Absolute,
            left: Val::Px(276.0),
            bottom: Val::Px(18.0),
            width: Val::Px(84.0),
            height: Val::Px(66.0),
            justify_content: JustifyContent::Center,
            align_items: AlignItems::Center,
            ..default()
        })
        .with_child((
            HealthNumber,
            Text::new("100"),
            TextFont {
                font_size: 34.0,
                ..default()
            },
            TextColor(Color::WHITE),
        ));
    commands.spawn((
        Node {
            position_type: PositionType::Absolute,
            left: Val::Px(18.0),
            bottom: Val::Px(18.0),
            width: Val::Px(250.0),
            height: Val::Px(66.0),
            ..default()
        },
        MaterialNode(materials.add(MonitorMaterial {
            sweep: Vec4::ZERO,
            tint: Vec4::ONE,
            state: Vec4::ZERO,
        })),
    ));
}

/// Lets the heart beat: eases toward the health it should show and counts the beats.
pub fn advance_heart(time: Res<Time>, health: Res<PlayerHealthRes>, mut heart: ResMut<Heart>) {
    let dt = time.delta_secs().min(MAX_STEP_SECONDS);
    let ease = 1.0 - (-FOLLOW_RATE * dt).exp();
    let fraction = health.0.fraction();
    heart.shown += (fraction - heart.shown) * ease;
    let target = if health.0.is_dead() {
        0.0
    } else {
        pulse(heart.shown).bpm
    };
    heart.bpm += (target - heart.bpm) * ease;
    heart.phase += heart.bpm / 60.0 * dt;
}

fn update_monitor(
    time: Res<Time>,
    heart: Res<Heart>,
    health: Res<PlayerHealthRes>,
    node: Single<&MaterialNode<MonitorMaterial>>,
    mut materials: ResMut<Assets<MonitorMaterial>>,
) {
    let Some(material) = materials.get_mut(&node.0) else {
        return;
    };
    let dead = health.0.is_dead();
    let look = pulse(if dead { 0.0 } else { heart.shown });
    let head = (time.elapsed_secs() / SWEEP_SECONDS).fract();
    let height = 1.0 + 0.35 * health.0.flash();
    material.sweep = Vec4::new(heart.phase, head, heart.bpm / 60.0 * SWEEP_SECONDS, height);
    material.tint = Vec4::new(look.colour[0], look.colour[1], look.colour[2], 1.0);
    material.state = Vec4::new(
        look.irregular,
        health.0.flash(),
        if dead { 1.0 } else { 0.0 },
        0.0,
    );
}

/// The figure takes the monitor's colour and swells with each beat.
fn update_number(
    heart: Res<Heart>,
    health: Res<PlayerHealthRes>,
    mut number: Single<(&mut Text, &mut Transform, &mut TextColor), With<HealthNumber>>,
) {
    let look = pulse(if health.0.is_dead() { 0.0 } else { heart.shown });
    let spike = (-((heart.phase.fract() - 0.33) / 0.07).powi(2)).exp();
    let (text, transform, colour) = &mut *number;
    let figure = format!("{}", health.0.current().ceil() as i32);
    if text.0 != figure {
        text.0 = figure;
    }
    // Swell by scaling the node. Changing the font size every frame made the text system build a
    // new glyph texture for each size it saw, thousands of them, until the phone ran out of memory.
    transform.scale = Vec3::splat(1.0 + 0.2 * spike);
    colour.0 = Color::srgb(look.colour[0], look.colour[1], look.colour[2]);
}
