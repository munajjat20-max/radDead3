//! Mobile-Friendly Graphics & Lighting Suite for RadDead:
//!
//! 1. **Mobile HDR & ACES Tonemapping (+ Lightweight Bloom)**: Filmic highlight compression so
//!    muzzle flashes, flashlight lenses, laser dots, headlights, and glowing special-zombie cues
//!    pop without washing out dark shadows.
//! 2. **Reflection Probes & Procedural 360° Cubemap IBL**: Pre-generated 6-face 32×32 environment
//!    cubemap (`EnvironmentMapLight`) so wet asphalt, gun metal, vehicles, and bloody zombie skin
//!    reflect sky & streetlight sheen without ray tracing or SSR.
//! 3. **3D Ambient Light Probe Grid**: Lightweight indoor/outdoor enclosure & bounce probe sampling
//!    via `Arena::ceiling_above` so moving players and zombies smoothly transition between open sky
//!    and dark building interiors.
//! 4. **Fake Volumetric Light Shafts**: Additive Fresnel-fading cone meshes (`volumetric_shaft.wgsl`)
//!    attached to gun flashlights and vehicle headlights at near-zero GPU cost.
//! 5. **Shader-Based Fresnel Rim Lighting**: `ZombieRimMaterial` (`zombie_rim.wgsl`) adds a subtle
//!    moonlit/sky silhouette rim to zombies so dark enemies remain readable in dark environments.

use std::f32::consts::PI;

use bevy::{
    core_pipeline::{bloom::Bloom, tonemapping::Tonemapping},
    pbr::{ExtendedMaterial, MaterialExtension, NotShadowCaster},
    prelude::*,
    render::{
        mesh::{Indices, PrimitiveTopology},
        render_asset::RenderAssetUsages,
        render_resource::{
            AsBindGroup, Extent3d, ShaderRef, ShaderType, TextureDimension, TextureFormat,
            TextureViewDescriptor, TextureViewDimension,
        },
        view::{ColorGrading, ColorGradingGlobal, ColorGradingSection},
    },
};

use crate::daynight::Clock;
use crate::player::{Player, PlayerCamera};
use crate::shared::ArenaRes;
use crate::vehicles::{HeadlightBeam, HeadlightMode};
use crate::weapon_attachments::GunFlashlightBeam;
use crate::weather::Skies;

const SHAFT_SHADER: &str = "shaders/volumetric_shaft.wgsl";
const RIM_SHADER: &str = "shaders/zombie_rim.wgsl";

// ---------------------------------------------------------------------------
// 1. Shader-Based Fresnel Rim Lighting + Probe Bounce for Zombies
// ---------------------------------------------------------------------------

#[derive(ShaderType, Reflect, Debug, Clone, Copy)]
pub struct ZombieRimUniform {
    /// rgb = linear rim color * strength, w = Fresnel exponent.
    pub rim: Vec4,
    /// rgb = subtle 3D light-probe ambient bounce tint, w = bounce intensity.
    pub probe: Vec4,
}

#[derive(Asset, AsBindGroup, Reflect, Debug, Clone)]
pub struct ZombieRimExt {
    #[uniform(100)]
    pub params: ZombieRimUniform,
}

impl Default for ZombieRimExt {
    fn default() -> Self {
        Self {
            params: ZombieRimUniform {
                rim: Vec4::new(0.16, 0.22, 0.30, 3.0),
                probe: Vec4::new(0.10, 0.12, 0.15, 0.12),
            },
        }
    }
}

impl MaterialExtension for ZombieRimExt {
    fn fragment_shader() -> ShaderRef {
        RIM_SHADER.into()
    }
}

pub type ZombieRimMaterial = ExtendedMaterial<StandardMaterial, ZombieRimExt>;

// ---------------------------------------------------------------------------
// 2. Fake Volumetric Light Shafts (Additive Fresnel Cone Shader)
// ---------------------------------------------------------------------------

#[derive(ShaderType, Reflect, Debug, Clone, Copy)]
struct ShaftUniform {
    /// rgb = linear light tint, a = base opacity.
    color: Vec4,
    /// x = fresnel edge power, y = length falloff power, z = dust shimmer, w = unused.
    params: Vec4,
}

#[derive(Asset, AsBindGroup, Reflect, Debug, Clone)]
struct VolumetricShaftMaterial {
    #[uniform(0)]
    shaft: ShaftUniform,
}

impl Material for VolumetricShaftMaterial {
    fn fragment_shader() -> ShaderRef {
        SHAFT_SHADER.into()
    }

    fn alpha_mode(&self) -> AlphaMode {
        AlphaMode::Add
    }
}

#[derive(Resource)]
struct ShaftAssets {
    cone_mesh: Handle<Mesh>,
    gun_mat: Handle<VolumetricShaftMaterial>,
    headlight_mat: Handle<VolumetricShaftMaterial>,
}

#[derive(Component)]
struct GunVolumetricShaft;

#[derive(Component)]
struct HeadlightVolumetricShaft;

// ---------------------------------------------------------------------------
// 3. Procedural 360° Reflection Probe Cubemap & 3D Ambient Probe State
// ---------------------------------------------------------------------------

#[derive(Resource)]
struct ProceduralEnvMaps {
    diffuse: Handle<Image>,
    specular: Handle<Image>,
}

/// Smoothed 3D ambient light probe + real-time human eye adaptation state.
#[derive(Resource)]
pub struct AmbientProbeState {
    /// 0.0 = fully indoors under a roof, 1.0 = open sky.
    pub sky_openness: f32,
    /// 0.0 = standing in shadow / indoors, 1.0 = standing in direct sunlight.
    pub sunlit: f32,
    /// Slow biologically-adapted eye luminance (0.12 dark-adapted .. 1.0 sunlit-adapted).
    pub adapted_luma: f32,
    /// Extra momentary exposure EV from dark adaptation & sun-exit glare.
    pub eye_exposure_ev: f32,
    /// Smoothed linear ambient bounce tint.
    pub bounce_rgb: Vec3,
}

impl Default for AmbientProbeState {
    fn default() -> Self {
        Self {
            sky_openness: 1.0,
            sunlit: 1.0,
            adapted_luma: 0.85,
            eye_exposure_ev: 0.0,
            bounce_rgb: Vec3::splat(0.12),
        }
    }
}

pub struct MobileLightingPlugin;

impl Plugin for MobileLightingPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins((
            MaterialPlugin::<VolumetricShaftMaterial> {
                prepass_enabled: false,
                shadows_enabled: false,
                ..default()
            },
            MaterialPlugin::<ZombieRimMaterial> {
                prepass_enabled: false,
                ..default()
            },
        ))
        .init_resource::<AmbientProbeState>()
        .add_systems(PreStartup, (create_cubemaps, create_shaft_assets))
        .add_systems(
            Update,
            (
                setup_camera_hdr_and_ibl,
                attach_gun_volumetric_shaft,
                attach_headlight_volumetric_shaft,
                update_probes_ibl_and_rim,
            ),
        );
    }
}

// ---------------------------------------------------------------------------
// Cubemap Generator (Reflection Probe & Environment Map)
// ---------------------------------------------------------------------------

fn create_cubemaps(mut commands: Commands, mut images: ResMut<Assets<Image>>) {
    let diffuse = images.add(build_environment_cubemap(16, true));
    let specular = images.add(build_environment_cubemap(32, false));
    commands.insert_resource(ProceduralEnvMaps { diffuse, specular });
}

/// Generates a 6-face RGBA8 environment cubemap representing an eerie overcast/moonlit sky,
/// cool atmospheric horizon, warm sodium streetlight pools, and dark wet-asphalt ground bounce.
fn build_environment_cubemap(size: u32, diffuse_soft: bool) -> Image {
    let mut data = Vec::with_capacity((size * size * 6 * 4) as usize);
    let s = size as f32;

    for face in 0..6 {
        for y in 0..size {
            let v = ((y as f32 + 0.5) / s) * 2.0 - 1.0;
            for x in 0..size {
                let u = ((x as f32 + 0.5) / s) * 2.0 - 1.0;
                // Standard cube face directions (+X, -X, +Y, -Y, +Z, -Z)
                let dir = match face {
                    0 => Vec3::new(1.0, -v, -u),
                    1 => Vec3::new(-1.0, -v, u),
                    2 => Vec3::new(u, 1.0, v),
                    3 => Vec3::new(u, -1.0, -v),
                    4 => Vec3::new(u, -v, 1.0),
                    _ => Vec3::new(-u, -v, -1.0),
                }
                .normalize();

                let up = dir.y;
                // Sky zenith -> cool slate horizon -> dark wet asphalt bounce
                let rgb = if up >= 0.0 {
                    let horizon = Vec3::new(0.42, 0.48, 0.58);
                    let zenith = Vec3::new(0.16, 0.24, 0.38);
                    let mut c = horizon.lerp(zenith, up.powf(0.55));
                    // Soft moon / key highlight lobe
                    let moon_dir = Vec3::new(0.45, 0.62, -0.64).normalize();
                    let moon = dir.dot(moon_dir).max(0.0);
                    let moon_pow = if diffuse_soft { 4.0 } else { 32.0 };
                    c += Vec3::new(0.55, 0.62, 0.78) * moon.powf(moon_pow);
                    // Subtle warm horizon streetlight pools for wet specular glints
                    let lamp_a = dir.dot(Vec3::new(-0.82, 0.18, 0.54).normalize()).max(0.0);
                    let lamp_b = dir.dot(Vec3::new(0.75, 0.15, 0.64).normalize()).max(0.0);
                    let lamp_pow = if diffuse_soft { 6.0 } else { 24.0 };
                    c += Vec3::new(0.65, 0.42, 0.20) * (lamp_a.powf(lamp_pow) + lamp_b.powf(lamp_pow)) * 0.45;
                    c
                } else {
                    let horizon = Vec3::new(0.28, 0.32, 0.38);
                    let ground = Vec3::new(0.06, 0.07, 0.08);
                    horizon.lerp(ground, (-up).powf(0.6))
                };

                data.push((rgb.x.clamp(0.0, 1.0) * 255.0) as u8);
                data.push((rgb.y.clamp(0.0, 1.0) * 255.0) as u8);
                data.push((rgb.z.clamp(0.0, 1.0) * 255.0) as u8);
                data.push(255);
            }
        }
    }

    let mut image = Image::new(
        Extent3d {
            width: size,
            height: size,
            depth_or_array_layers: 6,
        },
        TextureDimension::D2,
        data,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::RENDER_WORLD,
    );
    image.texture_view_descriptor = Some(TextureViewDescriptor {
        dimension: Some(TextureViewDimension::Cube),
        ..default()
    });
    image
}

// ---------------------------------------------------------------------------
// Volumetric Shaft Cone Mesh & Materials
// ---------------------------------------------------------------------------

fn create_shaft_assets(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<VolumetricShaftMaterial>>,
) {
    let cone_mesh = meshes.add(build_open_cone_mesh(16));
    let gun_mat = materials.add(VolumetricShaftMaterial {
        shaft: ShaftUniform {
            color: Vec4::new(1.0, 0.94, 0.80, 0.08),
            params: Vec4::new(1.85, 1.95, 0.14, 0.0),
        },
    });
    let headlight_mat = materials.add(VolumetricShaftMaterial {
        shaft: ShaftUniform {
            color: Vec4::new(1.0, 0.93, 0.76, 0.09),
            params: Vec4::new(1.75, 1.75, 0.12, 0.0),
        },
    });
    commands.insert_resource(ShaftAssets {
        cone_mesh,
        gun_mat,
        headlight_mat,
    });
}

/// Builds a unit open-ended cone extending along `-Z` from `z = 0` (radius `0.025`) to
/// `z = -1.0` (radius `1.0`), with `uv.y = 0` at the emitter tip and `uv.y = 1` at the far end.
fn build_open_cone_mesh(segments: usize) -> Mesh {
    let mut positions = Vec::with_capacity((segments + 1) * 2);
    let mut normals = Vec::with_capacity((segments + 1) * 2);
    let mut uvs = Vec::with_capacity((segments + 1) * 2);
    let mut indices = Vec::with_capacity(segments * 6);

    let r0 = 0.025_f32;
    let r1 = 1.0_f32;
    for i in 0..=segments {
        let frac = i as f32 / segments as f32;
        let angle = frac * 2.0 * PI;
        let (s, c) = angle.sin_cos();
        let n = Vec3::new(c, s, 0.35).normalize();

        // Near ring (tip at z = 0)
        positions.push([c * r0, s * r0, 0.0]);
        normals.push(n.to_array());
        uvs.push([frac, 0.0]);

        // Far ring (z = -1)
        positions.push([c * r1, s * r1, -1.0]);
        normals.push(n.to_array());
        uvs.push([frac, 1.0]);
    }
    for i in 0..segments {
        let a = (i * 2) as u32;
        let b = a + 1;
        let c = a + 2;
        let d = a + 3;
        indices.extend_from_slice(&[a, b, c, c, b, d]);
    }

    let mut mesh = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD);
    mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, positions);
    mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, normals);
    mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, uvs);
    mesh.insert_indices(Indices::U32(indices));
    mesh
}

// ---------------------------------------------------------------------------
// Camera HDR + ACES Tonemapping + Bloom + EnvironmentMapLight Setup
// ---------------------------------------------------------------------------

/// Computes *The Last of Us* filmic color grading + biological eye adaptation exposure.
///
/// - Normal daytime (`sun_height > 0.28`): cool-neutral overcast/sunlit daylight (NEVER sunset orange).
/// - Actual sunset/sunrise (`sun_height` near horizon): warm golden-amber glow.
/// - Night / rain / dark interiors: cold blue-teal horror grade.
/// - Eye adaptation: dark-adapted eyes boost exposure in shadows/buildings (`+EV`); stepping back
///   out into bright sun triggers a momentary bright glare that settles as pupils constrict.
fn tlou_color_grading(
    daylight: f32,
    sun_height: f32,
    sky_openness: f32,
    rain: f32,
    eye_exposure_ev: f32,
) -> ColorGrading {
    // Warm golden hour ONLY near true sunrise/sunset (sun_height < 0.24), zero at midday!
    let sunset = if sun_height > -0.02 && sun_height < 0.24 {
        let peak = 1.0 - ((sun_height - 0.08).abs() / 0.16).clamp(0.0, 1.0);
        peak * peak
    } else {
        0.0
    };
    let indoors = 1.0 - sky_openness;

    // Neutral-cool during normal day (-0.012), warm ONLY at actual sunset (+0.055), cold at night/indoors.
    let temp = (-0.055_f32).lerp(-0.012, daylight) + sunset * 0.068 - indoors * 0.032 - rain * 0.028;
    // Subtle natural olive-moss film undertone.
    let tint = -0.012 - indoors * 0.010 - rain * 0.008;
    let post_sat = (0.80_f32).lerp(0.89, daylight) - rain * 0.05 - indoors * 0.04;
    let base_exposure = (0.04_f32).lerp(0.08, daylight) + sunset * 0.03;

    ColorGrading {
        global: ColorGradingGlobal {
            exposure: (base_exposure + eye_exposure_ev).clamp(-0.25, 1.45),
            temperature: temp.clamp(-0.10, 0.07),
            tint: tint.clamp(-0.04, 0.02),
            hue: 0.0,
            post_saturation: post_sat.clamp(0.72, 0.94),
            midtones_range: 0.22..0.70,
        },
        // Keep lift at 0.0 so dark sky clouds & shadows never crush into black blobs.
        shadows: ColorGradingSection {
            saturation: 0.95,
            contrast: 1.06 + indoors * 0.03,
            gamma: 0.98,
            gain: 0.98,
            lift: 0.0,
        },
        midtones: ColorGradingSection {
            saturation: 0.92,
            contrast: 1.06,
            gamma: 1.0,
            gain: 1.01,
            lift: 0.0,
        },
        highlights: ColorGradingSection {
            saturation: 0.96,
            contrast: 1.04,
            gamma: 0.98,
            gain: 1.05 + sunset * 0.05,
            lift: 0.0,
        },
    }
}

fn setup_camera_hdr_and_ibl(
    mut commands: Commands,
    env: Res<ProceduralEnvMaps>,
    mut cameras: Query<(Entity, &mut Camera), (With<PlayerCamera>, Without<EnvironmentMapLight>)>,
) {
    for (entity, mut cam) in &mut cameras {
        cam.hdr = true;
        commands.entity(entity).insert((
            Tonemapping::AcesFitted,
            tlou_color_grading(1.0, 0.65, 1.0, 0.0, 0.0),
            Bloom {
                intensity: 0.16,
                low_frequency_boost: 0.45,
                high_pass_frequency: 1.0,
                ..Bloom::NATURAL
            },
            EnvironmentMapLight {
                diffuse_map: env.diffuse.clone(),
                specular_map: env.specular.clone(),
                intensity: 320.0,
                rotation: Quat::IDENTITY,
                affects_lightmapped_mesh_diffuse: true,
            },
        ));
    }
}

// ---------------------------------------------------------------------------
// Attach Volumetric Shafts to Gun Flashlights & Vehicle Headlights
// ---------------------------------------------------------------------------

fn attach_gun_volumetric_shaft(
    mut commands: Commands,
    assets: Res<ShaftAssets>,
    beams: Query<Entity, Added<GunFlashlightBeam>>,
) {
    for beam in &beams {
        commands.entity(beam).with_children(|parent| {
            parent.spawn((
                GunVolumetricShaft,
                Mesh3d(assets.cone_mesh.clone()),
                MeshMaterial3d(assets.gun_mat.clone()),
                // Subtle narrow volumetric cone reaching 7.5 m ahead of the muzzle bezel.
                Transform::from_scale(Vec3::new(1.55, 1.55, 7.5)),
                NotShadowCaster,
            ));
        });
    }
}

fn attach_headlight_volumetric_shaft(
    mut commands: Commands,
    assets: Res<ShaftAssets>,
    beams: Query<Entity, Added<HeadlightBeam>>,
) {
    for beam in &beams {
        commands.entity(beam).with_children(|parent| {
            parent.spawn((
                HeadlightVolumetricShaft,
                Mesh3d(assets.cone_mesh.clone()),
                MeshMaterial3d(assets.headlight_mat.clone()),
                Transform::from_scale(Vec3::new(2.2, 1.6, 12.0)),
                NotShadowCaster,
            ));
        });
    }
}

// ---------------------------------------------------------------------------
// 3D Ambient Light Probe Grid + Dynamic IBL, Volumetric & Rim Sync
// ---------------------------------------------------------------------------

fn update_probes_ibl_and_rim(
    time: Res<Time>,
    clock: Res<Clock>,
    weather: Res<Skies>,
    arena: Res<ArenaRes>,
    player: Single<&Player>,
    headlight_mode: Res<HeadlightMode>,
    shaft_assets: Res<ShaftAssets>,
    mut probe_state: ResMut<AmbientProbeState>,
    mut env_lights: Query<(&mut EnvironmentMapLight, &mut ColorGrading), With<PlayerCamera>>,
    mut shaft_mats: ResMut<Assets<VolumetricShaftMaterial>>,
    mut rim_mats: ResMut<Assets<ZombieRimMaterial>>,
    mut headlight_shafts: Query<&mut Transform, With<HeadlightVolumetricShaft>>,
    mut tick_acc: Local<f32>,
) {
    let dt = time.delta_secs().min(0.1);
    let pos = player.body.position;
    let feet = player.body.height();

    // Sample a 5-point 3D air probe cluster around the player (center + 4 cardinal probes 2.2 m out)
    // to compute smooth indoor/outdoor sky openness without sudden pops at doorways.
    let offsets = [
        zs_core::Vec2::new(0.0, 0.0),
        zs_core::Vec2::new(2.2, 0.0),
        zs_core::Vec2::new(-2.2, 0.0),
        zs_core::Vec2::new(0.0, 2.2),
        zs_core::Vec2::new(0.0, -2.2),
    ];
    let mut open_probes = 0.0_f32;
    for off in offsets {
        let p = pos + off;
        let ceil = arena.0.ceiling_above(p, feet + 0.5);
        if ceil > feet + 18.0 {
            open_probes += 1.0;
        } else if ceil > feet + 5.5 {
            // High warehouse / bridge underpass: partial sky bounce.
            open_probes += 0.45;
        }
    }
    let target_open = open_probes / offsets.len() as f32;
    let blend = (dt * 4.5).min(1.0);
    probe_state.sky_openness += (target_open - probe_state.sky_openness) * blend;

    // Cast a cheap shadow ray from eye height toward the sun to detect when the player
    // is standing in building/roof shadow vs. direct sunlight (for realistic eye adaptation).
    let sun_dir = crate::daynight::toward_sun(clock.hour);
    let eye_y = feet + 1.65;
    let direct_sun = if sun_dir.y > 0.05 && target_open > 0.3 {
        let ray_end = pos + zs_core::Vec2::new(sun_dir.x, sun_dir.z) * 35.0;
        let end_y = eye_y + sun_dir.y * 35.0;
        if arena.0.first_obstacle(pos, ray_end, eye_y, end_y).is_none() {
            1.0
        } else {
            0.0
        }
    } else {
        0.0
    };
    probe_state.sunlit += (direct_sun - probe_state.sunlit) * (dt * 5.0).min(1.0);

    let daylight = clock.daylight();
    // Instantaneous scene luminance: 1.0 in open sun, ~0.38 in outdoor building shadow, ~0.14 indoors.
    let cloud_dim = 1.0 - weather.cloud * 0.35;
    let instant_luma = (0.14 + daylight * (0.28 * probe_state.sky_openness + 0.58 * probe_state.sunlit) * cloud_dim)
        .clamp(0.12, 1.0);

    // Biological eye adaptation:
    // - Darkening (entering shadow or dark building): slow pupil dilation (~2.5 s) -> eyes adjust and see brighter!
    // - Brightening (stepping out into sunlight): pupils are still wide open -> momentary bright glare (~1.3 s)
    //   that settles smoothly back to normal daylight exposure.
    let adapt_rate = if instant_luma < probe_state.adapted_luma {
        0.48
    } else {
        1.45
    };
    probe_state.adapted_luma += (instant_luma - probe_state.adapted_luma) * (dt * adapt_rate).min(1.0);

    // Dark adaptation boost (higher EV when adapted to darkness/shadow) + momentary sun-exit glare
    // whenever `instant_luma > adapted_luma` (wide pupils hit by sudden sunlight).
    let dark_boost = ((0.65 - probe_state.adapted_luma).max(0.0) / 0.53) * 0.78;
    let sun_glare = (instant_luma - probe_state.adapted_luma).max(0.0) * 1.15;
    probe_state.eye_exposure_ev = (dark_boost + sun_glare).clamp(0.0, 1.25);

    let rain_wet_boost = 1.0 + weather.rain * 0.45;
    // Outdoor IBL scales from moonlit night (95) to overcast/sunny day (520); indoors drops to ~35%.
    let indoor_factor = 0.32 + 0.68 * probe_state.sky_openness;
    let ibl_intensity = (95.0 + 425.0 * daylight) * indoor_factor * rain_wet_boost;

    let grading = tlou_color_grading(
        daylight,
        clock.sun_height(),
        probe_state.sky_openness,
        weather.rain,
        probe_state.eye_exposure_ev,
    );
    for (mut env, mut cg) in &mut env_lights {
        env.intensity = ibl_intensity;
        *cg = grading.clone();
    }

    // Update fake volumetric shaft opacity: subtle in bright daylight, atmospheric at night/rain/indoors.
    let darkness = (1.0 - daylight * 0.85) * (1.15 - 0.35 * probe_state.sky_openness);
    let mist_boost = 1.0 + weather.rain * 0.55 + weather.cloud * 0.20;
    let gun_alpha = (0.025 + 0.075 * darkness) * mist_boost;
    if let Some(mat) = shaft_mats.get_mut(&shaft_assets.gun_mat) {
        mat.shaft.color.w = gun_alpha.clamp(0.015, 0.14);
    }
    let hl_mult = match *headlight_mode {
        HeadlightMode::Off => 0.0,
        HeadlightMode::Normal => 1.0,
        HeadlightMode::High => 1.45,
    };
    if let Some(mat) = shaft_mats.get_mut(&shaft_assets.headlight_mat) {
        mat.shaft.color.w = ((0.03 + 0.08 * darkness) * mist_boost * hl_mult).clamp(0.0, 0.18);
    }
    let hl_scale = match *headlight_mode {
        HeadlightMode::High => Vec3::new(3.1, 2.1, 18.0),
        _ => Vec3::new(2.2, 1.6, 12.0),
    };
    for mut tf in &mut headlight_shafts {
        tf.scale = hl_scale;
    }

    // Throttle zombie rim/probe uniform updates to ~4 Hz (shared across all 4 quantized buckets).
    *tick_acc += dt;
    if *tick_acc < 0.25 {
        return;
    }
    *tick_acc = 0.0;

    // Cool moonlit rim at night / dark interiors so zombie silhouettes pop from dark backgrounds;
    // gentle warm-neutral rim in daylight.
    let night_rim = Vec3::new(0.22, 0.30, 0.42);
    let day_rim = Vec3::new(0.09, 0.09, 0.08);
    let rim_rgb = night_rim.lerp(day_rim, daylight) * (0.75 + 0.35 * (1.0 - probe_state.sky_openness));
    let bounce_rgb = Vec3::new(0.07, 0.09, 0.12).lerp(Vec3::new(0.14, 0.15, 0.16), daylight) * indoor_factor;
    probe_state.bounce_rgb = bounce_rgb;

    let ids: Vec<_> = rim_mats.iter().map(|(id, _)| id).collect();
    for id in ids {
        if let Some(mat) = rim_mats.get_mut(id) {
            mat.extension.params.rim = Vec4::new(rim_rgb.x, rim_rgb.y, rim_rgb.z, 3.0);
            mat.extension.params.probe = Vec4::new(bounce_rgb.x, bounce_rgb.y, bounce_rgb.z, 0.14);
        }
    }
}
