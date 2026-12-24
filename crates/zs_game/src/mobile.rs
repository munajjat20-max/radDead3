//! How heavy the picture is, by the quality setting, and what phones always need.
//!
//! The 3D view is drawn into a picture of its own, smaller than the screen, and laid under the
//! film, the buttons and the text, which stay sharp. The look is low-res anyway, and the cost of a
//! pixel (lit ground, shadows, fog) is most of what a phone's graphics chip does. Bevy's own
//! defaults (four shadow cascades on 2048-pixel maps) suit a desktop graphics card, so Android
//! gets cheaper ones at every quality.

use std::time::{Duration, Instant};

use bevy::image::BevyDefault;
use bevy::pbr::{CascadeShadowConfig, CascadeShadowConfigBuilder, DirectionalLightShadowMap};
use bevy::prelude::*;
use bevy::render::camera::RenderTarget;
use bevy::render::render_asset::RenderAssetUsages;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat, TextureUsages};
use bevy::render::view::{NoIndirectDrawing, RenderLayers};
use bevy::window::PrimaryWindow;

use crate::player::PlayerCamera;
use crate::settings::{Quality, Settings};

const PHONE: bool = cfg!(target_os = "android");
/// Side of the sun's shadow map in pixels on a phone (the desktop default is 2048).
const SHADOW_MAP_SIZE: usize = 1024;

struct Look {
    /// Width and height of the 3D picture, as a share of the screen's.
    scale: f32,
    /// Four samples per pixel at the edges of things, or one.
    smooth_edges: bool,
    /// On a phone: how far the sun's shadows reach in metres, and how many cascades they use.
    /// Past this the ground simply has no shadow.
    shadows: (f32, usize),
    /// On a phone: frames a second at most. Its screen asks for 120, which only makes it hot, and
    /// a hot phone slows down.
    fps: Option<f32>,
}

fn look(quality: Quality) -> Look {
    match quality {
        Quality::Low => Look { scale: 0.5, smooth_edges: false, shadows: (15.0, 1), fps: Some(60.0) },
        Quality::Medium => Look { scale: 0.7, smooth_edges: true, shadows: (30.0, 2), fps: Some(60.0) },
        Quality::High => Look { scale: 1.0, smooth_edges: true, shadows: (30.0, 2), fps: None },
    }
}

/// The picture the 3D view is drawn into.
#[derive(Resource)]
struct Picture(Handle<Image>);

pub struct MobileQualityPlugin;

impl Plugin for MobileQualityPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, spawn_picture)
            .add_systems(Update, (draw_into_picture, fit_picture, smooth_edges));
        if PHONE {
            app.insert_resource(DirectionalLightShadowMap { size: SHADOW_MAP_SIZE })
                .add_systems(Update, (lighten_sun, plain_drawing))
                .add_systems(Last, pace_frames);
        }
    }
}

/// The picture on the screen, and the camera that puts it there with everything 2D over it.
fn spawn_picture(mut commands: Commands, mut images: ResMut<Assets<Image>>) {
    let small = Extent3d { width: 16, height: 16, ..default() };
    let mut image =
        Image::new_uninit(small, TextureDimension::D2, TextureFormat::bevy_default(), RenderAssetUsages::default());
    image.texture_descriptor.usage |= TextureUsages::RENDER_ATTACHMENT;
    let image = images.add(image);
    // It draws only 2D, but Bevy looks for meshes in every camera's view, and gives every camera
    // shadow cascades of its own. A speck of view far up in the sky finds nothing to add to them.
    let speck = OrthographicProjection { near: 0.0, far: 0.01, scale: 1e-5, ..OrthographicProjection::default_2d() };
    let screen = commands
        .spawn((
            Camera2d,
            Camera { order: 1, ..default() },
            Msaa::Off,
            Projection::Orthographic(speck),
            Transform::from_xyz(0.0, 1.0e6, 0.0),
            RenderLayers::none(),
        ))
        .id();
    // The screenshot script (`shots.rs`) puts the 2D things on the eyes' camera instead.
    if std::env::var_os("RADDEAD_SHOTS").is_none() {
        commands.entity(screen).insert(IsDefaultUiCamera);
    }
    commands.spawn((
        ImageNode::new(image.clone()),
        Node {
            position_type: PositionType::Absolute,
            width: Val::Percent(100.0),
            height: Val::Percent(100.0),
            ..default()
        },
        UiTargetCamera(screen),
        GlobalZIndex(i32::MIN),
    ));
    commands.insert_resource(Picture(image));
}

fn draw_into_picture(picture: Res<Picture>, mut cameras: Query<&mut Camera, Added<PlayerCamera>>) {
    for mut camera in &mut cameras {
        camera.target = RenderTarget::Image(picture.0.clone().into());
    }
}

/// Keeps the picture the right size for the screen and the quality.
fn fit_picture(
    settings: Res<Settings>,
    picture: Res<Picture>,
    window: Single<&Window, With<PrimaryWindow>>,
    mut images: ResMut<Assets<Image>>,
) {
    let size = (window.physical_size().as_vec2() * look(settings.quality).scale).round().as_uvec2().max(UVec2::ONE);
    let size = Extent3d { width: size.x, height: size.y, ..default() };
    // `get_mut` alone makes the renderer build the texture again.
    if images.get(&picture.0).is_some_and(|image| image.texture_descriptor.size != size)
        && let Some(image) = images.get_mut(&picture.0)
    {
        image.texture_descriptor.size = size;
    }
}

fn smooth_edges(settings: Res<Settings>, mut cameras: Query<&mut Msaa, With<Camera3d>>) {
    let wanted = if look(settings.quality).smooth_edges { Msaa::Sample4 } else { Msaa::Off };
    for mut msaa in &mut cameras {
        msaa.set_if_neq(wanted);
    }
}

/// One or two shadow cascades over a shorter distance instead of four over a long one.
fn lighten_sun(settings: Res<Settings>, mut suns: Query<&mut CascadeShadowConfig>, mut last: Local<Option<Quality>>) {
    if *last == Some(settings.quality) || suns.is_empty() {
        return;
    }
    *last = Some(settings.quality);
    let (distance, cascades) = look(settings.quality).shadows;
    for mut config in &mut suns {
        *config = CascadeShadowConfigBuilder {
            num_cascades: cascades,
            maximum_distance: distance,
            first_cascade_far_bound: distance / 5.0,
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

/// Waits out the rest of the frame when the phone is quicker than the cap.
fn pace_frames(settings: Res<Settings>, mut next: Local<Option<Instant>>) {
    let Some(fps) = look(settings.quality).fps else {
        return;
    };
    let now = Instant::now();
    let due = next.unwrap_or(now);
    std::thread::sleep(due.saturating_duration_since(now));
    // A late frame starts the count afresh, so it is not followed by a rush to catch up.
    *next = Some(due.max(now) + Duration::from_secs_f32(1.0 / fps));
}
