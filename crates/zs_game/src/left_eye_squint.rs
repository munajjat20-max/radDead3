//! A faint dark crescent over the left of the screen while aiming, like squinting the left eye.
//!
//! When the sights come up there is a 1 in 10 chance (`LeftEyeSquintConfig::trigger_chance`) that
//! the effect plays; the roll is made once per aim. It fades in and out over `fade_seconds`.
//! The crescent is drawn by `assets/shaders/left_eye_squint.wgsl` on a full-screen UI node that
//! sits under the HUD. F1 forces the effect on every aim (to test the look), F1 again restores
//! the normal chance.

use std::time::{SystemTime, UNIX_EPOCH};

use bevy::prelude::*;
use bevy::render::render_resource::{AsBindGroup, ShaderRef};
use bevy::ui::{MaterialNode, UiMaterial, UiMaterialPlugin};
use zs_core::Rng;

use crate::player::Player;
use crate::shared::MAX_STEP_SECONDS;

/// Tuning for the squint.
#[derive(Resource)]
pub struct LeftEyeSquintConfig {
    /// Chance, from 0 to 1, that an aim squints.
    pub trigger_chance: f32,
    /// Seconds to fade in or out.
    pub fade_seconds: f32,
    /// How dark the corners get, from 0 to 1.
    pub max_opacity: f32,
    /// Higher values keep the shade to the far left and make its edge steeper.
    pub shape_falloff_power: f32,
    /// How far across the screen the shade reaches at mid height and at the corners.
    pub edge_mid: f32,
    pub edge_corner: f32,
    /// Width of the soft edge, as a share of the screen width.
    pub feather: f32,
    /// F1 sets this: squint on every aim.
    pub always: bool,
}

impl Default for LeftEyeSquintConfig {
    fn default() -> Self {
        Self {
            trigger_chance: 0.10,
            fade_seconds: 0.15,
            max_opacity: 0.85,
            shape_falloff_power: 0.9,
            edge_mid: 0.24,
            edge_corner: 0.58,
            feather: 0.16,
            always: false,
        }
    }
}

/// The shader's two uniforms (see the `.wgsl` file).
#[derive(Asset, TypePath, AsBindGroup, Debug, Clone)]
pub struct SquintMaterial {
    #[uniform(0)]
    params: Vec4,
    #[uniform(1)]
    shape: Vec4,
}

impl UiMaterial for SquintMaterial {
    fn fragment_shader() -> ShaderRef {
        "shaders/left_eye_squint.wgsl".into()
    }
}

pub struct LeftEyeSquintPlugin;

impl Plugin for LeftEyeSquintPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(UiMaterialPlugin::<SquintMaterial>::default())
            .init_resource::<LeftEyeSquintConfig>()
            .add_systems(Startup, spawn_squint)
            .add_systems(Update, update_squint);
    }
}

fn spawn_squint(mut commands: Commands, mut materials: ResMut<Assets<SquintMaterial>>) {
    commands.spawn((
        Node {
            position_type: PositionType::Absolute,
            width: Val::Percent(100.0),
            height: Val::Percent(100.0),
            ..default()
        },
        MaterialNode(materials.add(SquintMaterial {
            params: Vec4::ZERO,
            shape: Vec4::ZERO,
        })),
        // Under the HUD, over the 3D view.
        GlobalZIndex(-1),
        Visibility::Hidden,
    ));
}

/// Rolls when the sights come up, eases the shade in and out, and feeds the shader.
fn update_squint(
    time: Res<Time>,
    keys: Res<ButtonInput<KeyCode>>,
    mut config: ResMut<LeftEyeSquintConfig>,
    player: Single<&Player>,
    mut node: Single<(&MaterialNode<SquintMaterial>, &mut Visibility)>,
    mut materials: ResMut<Assets<SquintMaterial>>,
    mut aiming_before: Local<bool>,
    mut squinting: Local<bool>,
    mut amount: Local<f32>,
    mut rng: Local<Option<Rng>>,
) {
    if keys.just_pressed(KeyCode::F1) {
        config.always = !config.always;
        info!("left eye squint test mode: {}", if config.always { "ON (every aim)" } else { "off (1 in 10)" });
    }
    let dt = time.delta_secs().min(MAX_STEP_SECONDS);
    let rng = rng.get_or_insert_with(|| {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(1, |d| d.subsec_nanos());
        Rng::new(nanos | 1)
    });

    let aiming = player.aim.blend() > 0.05;
    if aiming && !*aiming_before {
        let roll = (rng.signed() + 1.0) * 0.5;
        *squinting = config.always || roll < config.trigger_chance;
    }
    *aiming_before = aiming;

    let target = if aiming && *squinting { 1.0 } else { 0.0 };
    let step = dt / config.fade_seconds.max(0.01);
    *amount += (target - *amount).clamp(-step, step);

    let (handle, visibility) = &mut *node;
    visibility.set_if_neq(if *amount > 0.001 {
        Visibility::Inherited
    } else {
        Visibility::Hidden
    });
    if let Some(material) = materials.get_mut(&handle.0) {
        // Ease the fade so it does not start or stop with a kink.
        let eased = *amount * *amount * (3.0 - 2.0 * *amount);
        material.params = Vec4::new(
            eased * config.max_opacity,
            config.shape_falloff_power,
            config.edge_mid,
            config.edge_corner,
        );
        material.shape = Vec4::new(config.feather, 0.0, 0.0, 0.0);
    }
}
