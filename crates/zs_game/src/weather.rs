//! What the weather looks like: the sky with its clouds, sun, moon, stars and lightning, and the
//! rain round the player. The weather itself is `zs_core::weather`; `daynight.rs` dims the light
//! and thickens the fog by it, and `ambience.rs` plays the rain and thunder.
//!
//! On a desktop, `RADDEAD_WEATHER=clear|cloudy|rain|storm` holds one kind of weather.

use bevy::pbr::{MaterialPipeline, MaterialPipelineKey, NotShadowCaster, NotShadowReceiver};
use bevy::prelude::*;
use bevy::render::mesh::MeshVertexBufferLayoutRef;
use bevy::render::render_resource::{AsBindGroup, RenderPipelineDescriptor, ShaderRef, SpecializedMeshPipelineError};
use bevy::render::view::NoFrustumCulling;
use zs_core::{Front, Rng, Vec2 as Ground, Weather};

use crate::daynight::{self, Clock};
use crate::player::PlayerCamera;
use crate::settings;
use crate::terrain::water::WaterMaterial;
use crate::shared::{ArenaRes, Interiors, MAX_STEP_SECONDS};

/// Streaks of rain round the player, fewer on a phone.
#[cfg(target_os = "android")]
const DROPS: usize = 220;
#[cfg(not(target_os = "android"))]
const DROPS: usize = 600;
/// Seconds between pushes of the sky's colours to the shader.
const SKY_SECONDS: f32 = 0.25;
/// Rain falls this far round the camera and from this far above it, in metres.
const REACH: f32 = 14.0;
const ABOVE: f32 = 9.0;
/// Metres per second.
const FALL: f32 = 13.0;

/// The weather right now.
#[derive(Resource, Deref, DerefMut)]
pub struct Skies(pub Weather);

#[derive(Asset, TypePath, AsBindGroup, Debug, Clone)]
pub struct SkyMaterial {
    #[uniform(0)]
    colours: SkyColours,
    /// The ground's soft noise (`tools/nature_ground.py`), for the clouds.
    #[texture(1)]
    #[sampler(2)]
    noise: Handle<Image>,
}

#[derive(bevy::render::render_resource::ShaderType, Debug, Clone, Default)]
pub(crate) struct SkyColours {
    zenith: Vec4,
    horizon: Vec4,
    /// w = how tight it is.
    glow: Vec4,
    sun: Vec4,
    weather: Vec4,
    /// Light falling on level ground, and the sun's or moon's own light (for the water).
    ground: Vec4,
    key: Vec4,
}

impl Material for SkyMaterial {
    fn vertex_shader() -> ShaderRef {
        "shaders/sky.wgsl".into()
    }

    fn fragment_shader() -> ShaderRef {
        "shaders/sky.wgsl".into()
    }

    fn specialize(
        _pipeline: &MaterialPipeline<Self>,
        descriptor: &mut RenderPipelineDescriptor,
        _layout: &MeshVertexBufferLayoutRef,
        _key: MaterialPipelineKey<Self>,
    ) -> Result<(), SpecializedMeshPipelineError> {
        // Seen from inside the ball.
        descriptor.primitive.cull_mode = None;
        Ok(())
    }
}

#[derive(Component)]
struct Dome;

/// One streak of rain.
#[derive(Component)]
struct Drop {
    /// Its number, so only as many show as it rains hard.
    rank: f32,
    /// Under a roof: not drawn until it starts again somewhere else.
    roofed: bool,
}

pub struct WeatherPlugin;

impl Plugin for WeatherPlugin {
    fn build(&self, app: &mut App) {
        let chosen = std::env::var("RADDEAD_WEATHER").ok().and_then(|name| Front::parse(&name));
        let mut weather = Weather::new(chosen.unwrap_or(Front::Cloudy), 0x57A2_11CE);
        weather.held = chosen.is_some();
        app.insert_resource(Skies(weather))
            .add_plugins(MaterialPlugin::<SkyMaterial> {
                prepass_enabled: false,
                shadows_enabled: false,
                ..default()
            })
            .add_systems(Startup, spawn)
            .add_systems(PreUpdate, tick.run_if(settings::playing))
            .add_systems(Update, (paint_sky, (rain_down, hide_sky).after(crate::water_fx::breathe)));
    }
}

fn spawn(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut skies: ResMut<Assets<SkyMaterial>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    assets: Res<AssetServer>,
) {
    let noise = assets.load_with_settings("terrain/ground_noise.png", crate::terrain::tiling);
    commands.spawn((
        Dome,
        Mesh3d(meshes.add(Sphere::new(1.0).mesh().ico(3).expect("a small ball"))),
        MeshMaterial3d(skies.add(SkyMaterial { colours: SkyColours::default(), noise })),
        NoFrustumCulling,
        NotShadowCaster,
    ));
    let streak = meshes.add(Cuboid::new(0.006, 0.45, 0.006));
    let water = materials.add(StandardMaterial {
        base_color: Color::srgba(0.72, 0.78, 0.88, 0.32),
        unlit: true,
        alpha_mode: AlphaMode::Blend,
        ..default()
    });
    for i in 0..DROPS {
        commands.spawn((
            Drop { rank: (i as f32 + 0.5) / DROPS as f32, roofed: false },
            Mesh3d(streak.clone()),
            MeshMaterial3d(water.clone()),
            // Far below, so each one starts afresh the first time it rains.
            Transform::from_xyz(0.0, -1000.0, 0.0),
            Visibility::Hidden,
            NotShadowCaster,
            NotShadowReceiver,
        ));
    }
}

fn tick(time: Res<Time>, mut skies: ResMut<Skies>) {
    skies.tick(time.delta_secs().min(MAX_STEP_SECONDS));
}

/// The sky's colours change slowly, so they go to the graphics card a few times a second, and
/// every frame only while lightning flashes. The clouds drift on the shader's own clock.
fn paint_sky(
    time: Res<Time>,
    clock: Res<Clock>,
    weather: Res<Skies>,
    dome: Single<&MeshMaterial3d<SkyMaterial>, With<Dome>>,
    mut materials: ResMut<Assets<SkyMaterial>>,
    mut waters: Option<ResMut<Assets<WaterMaterial>>>,
    mut since: Local<f32>,
    mut flashing: Local<bool>,
) {
    *since += time.delta_secs();
    let flash = weather.flash > 0.0;
    if *since < SKY_SECONDS && !flash && !*flashing {
        return;
    }
    *since = 0.0;
    *flashing = flash;
    let (zenith, horizon, glow) = daynight::sky_colours(clock.sun_height(), weather.cloud);
    let (key, ground) = daynight::light_on_ground(clock.sun_height(), &weather);
    let colours = SkyColours {
        zenith: zenith.extend(1.0),
        horizon: horizon.extend(1.0),
        glow: glow.extend(daynight::GLOW_POWER),
        sun: daynight::toward_sun(clock.hour).extend(clock.daylight()),
        weather: Vec4::new(weather.cloud, weather.rain, weather.flash, weather.bolt_bearing),
        ground: ground.extend(1.0),
        key: key.extend(1.0),
    };
    if let Some(waters) = waters.as_mut() {
        for (_, water) in waters.iter_mut() {
            water.sky = colours.clone();
        }
    }
    if let Some(material) = materials.get_mut(&dome.0) {
        material.colours = colours;
    }
}

/// No sky through the murk: behind it is only the clear colour, which `daynight.rs` makes the same.
fn hide_sky(breathing: Res<crate::water_fx::Breathing>, mut dome: Single<&mut Visibility, With<Dome>>) {
    dome.set_if_neq(if breathing.head_under { Visibility::Hidden } else { Visibility::Inherited });
}

/// Lets the streaks fall round the camera. One that would start over a roof stays hidden, so it
/// does not rain indoors but can be seen falling outside.
fn rain_down(
    time: Res<Time>,
    weather: Res<Skies>,
    arena: Res<ArenaRes>,
    interiors: Res<Interiors>,
    breathing: Res<crate::water_fx::Breathing>,
    camera: Single<&GlobalTransform, With<PlayerCamera>>,
    mut drops: Query<(&mut Drop, &mut Transform, &mut Visibility)>,
    mut rng: Local<Option<Rng>>,
) {
    let _span = crate::perf::span("rain_down");
    let rng = rng.get_or_insert_with(|| Rng::new(0x0DD5));
    let dt = time.delta_secs().min(MAX_STEP_SECONDS);
    let eye = camera.translation();
    for (mut drop, mut transform, mut visibility) in &mut drops {
        if drop.rank > weather.rain || breathing.head_under {
            visibility.set_if_neq(Visibility::Hidden);
            continue;
        }
        let at = transform.translation;
        let gone = at.y < eye.y - 4.0
            || at.y > eye.y + ABOVE + 1.0
            || (at.x - eye.x).abs() > REACH
            || (at.z - eye.z).abs() > REACH
            || at.y < arena.0.ground(Ground::new(at.x, at.z));
        if gone {
            let x = eye.x + rng.signed() * REACH;
            let z = eye.z + rng.signed() * REACH;
            drop.roofed = interiors.contains(Ground::new(x, z));
            transform.translation = Vec3::new(x, eye.y + ABOVE * (0.5 + 0.5 * rng.signed()).max(0.05), z);
        } else {
            transform.translation.y -= FALL * dt;
        }
        visibility.set_if_neq(if drop.roofed { Visibility::Hidden } else { Visibility::Inherited });
    }
}
