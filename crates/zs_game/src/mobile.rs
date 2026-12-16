//! Lighter drawing on phones. Bevy's defaults (four shadow cascades on 2048-pixel maps)
//! suit a desktop graphics card but are too heavy for a phone GPU, so Android gets cheaper ones.
//! Desktop is left as it is.

use bevy::pbr::{CascadeShadowConfig, CascadeShadowConfigBuilder, DirectionalLightShadowMap};
use bevy::prelude::*;
use bevy::render::view::NoIndirectDrawing;

/// Side of the sun's shadow map in pixels (the desktop default is 2048).
const SHADOW_MAP_SIZE: usize = 1024;
/// How far from the camera the sun's shadows reach, in metres, and where the first of two
/// cascades ends. Past this the ground simply has no shadow.
const SHADOW_DISTANCE: f32 = 30.0;
const FIRST_CASCADE_END: f32 = 6.0;

pub struct MobileQualityPlugin;

impl Plugin for MobileQualityPlugin {
    fn build(&self, app: &mut App) {
        if cfg!(target_os = "android") {
            app.insert_resource(DirectionalLightShadowMap {
                size: SHADOW_MAP_SIZE,
            })
            .add_systems(Update, (lighten_sun, plain_drawing));
        }
    }
}

/// Two shadow cascades over a shorter distance instead of four over a long one.
fn lighten_sun(mut suns: Query<&mut CascadeShadowConfig, Added<DirectionalLight>>) {
    for mut config in &mut suns {
        *config = CascadeShadowConfigBuilder {
            num_cascades: 2,
            maximum_distance: SHADOW_DISTANCE,
            first_cascade_far_bound: FIRST_CASCADE_END,
            ..default()
        }
        .build();
    }
}

/// Turns off Bevy's GPU-driven drawing on the camera. Some phone drivers draw meshes wrong with
/// it (meshes that stretch into streaks, or vanish and come back). It must be set when the
/// camera first appears.
fn plain_drawing(mut commands: Commands, cameras: Query<Entity, Added<Camera3d>>) {
    for camera in &cameras {
        commands.entity(camera).insert(NoIndirectDrawing);
    }
}
