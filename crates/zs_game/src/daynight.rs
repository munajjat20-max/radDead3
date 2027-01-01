//! Day and night: the sun crosses the sky, sets red, and the moon takes over with a cold, dim
//! light; the sky, the haze over the far land and the ambient light follow. A whole day takes
//! `DAY_MINUTES` real minutes and the game starts in the morning.
//!
//! `ambience.rs` reads [`Clock`] to play birds by day and crickets, night wind and wolves by night.
//!
//! On a desktop, `RADDEAD_HOUR=21.5` starts the game at that hour and `RADDEAD_DAY_MINUTES=2`
//! runs a day in two minutes (for checking the light without waiting).

use std::f32::consts::PI;

use bevy::pbr::{DistanceFog, FogFalloff};
use bevy::prelude::*;
use bevy::render::camera::Exposure;

use zs_core::Weather;

use crate::settings;
use crate::weather::Skies;

/// Real minutes for one whole day and night.
const DAY_MINUTES: f32 = 30.0;
/// Start in crisp late-morning daylight (11:30) so normal daytime looks like real day, not sunset.
const START_HOUR: f32 = 11.5;
/// Change in the rain that is worth telling the ground shader about (each one re-uploads it).
const RAIN_STEP: f32 = 0.02;

/// Dramatic key light: crisp daylight sun for clear shadow contrast, cold blue moonlight at night.
const SUN_LUX: f32 = 12_500.0;
const MOON_LUX: f32 = 1150.0;

/// How the air looks at one part of the day. Colours are linear.
#[derive(Clone, Copy)]
struct Look {
    /// Sky straight up.
    zenith: Vec3,
    /// Sky at the horizon, which is also what the distance fades to.
    horizon: Vec3,
    /// Light the haze takes on toward the sun or the moon.
    glow: Vec3,
    /// Light from the whole sky, and how bright it is.
    ambient: Vec3,
    ambient_brightness: f32,
    /// Haze per metre (squared falloff: clear close by, thick far off).
    haze: f32,
}

/// Crisp overgrown Last-of-Us daytime: natural slate-blue sky, dusty neutral horizon haze,
/// and cool-mossy shadow contrast without looking like sunset.
const DAY: Look = Look {
    zenith: Vec3::new(0.052, 0.088, 0.140),
    horizon: Vec3::new(0.195, 0.222, 0.235),
    glow: Vec3::new(0.20, 0.19, 0.16),
    ambient: Vec3::new(0.50, 0.62, 0.72),
    ambient_brightness: 310.0,
    haze: 0.0030,
};
/// Golden hour / dusk: rich burning amber horizon, dusty sun-scatter, deep moody shadows.
const DUSK: Look = Look {
    zenith: Vec3::new(0.016, 0.022, 0.038),
    horizon: Vec3::new(0.185, 0.082, 0.044),
    glow: Vec3::new(0.95, 0.30, 0.07),
    ambient: Vec3::new(0.46, 0.38, 0.44),
    ambient_brightness: 260.0,
    haze: 0.0052,
};
/// Moonlight: cold cinematic teal-blue night with crisp contrast against warm flashlights.
const NIGHT: Look = Look {
    zenith: Vec3::new(0.0022, 0.0044, 0.0105),
    horizon: Vec3::new(0.0110, 0.0185, 0.0290),
    glow: Vec3::new(0.016, 0.026, 0.038),
    ambient: Vec3::new(0.28, 0.42, 0.72),
    ambient_brightness: 165.0,
    haze: 0.0044,
};
/// Added to the haze under a full downpour.
const HAZE_RAIN: f32 = 0.0040;
/// River water with the eyes in it: its colour by day, how much of that is left at night, and how
/// thick it is (half hidden at 2.4 m, nothing to see past 6 m).
const MURK: Vec3 = Vec3::new(0.021, 0.031, 0.016);
const MURK_NIGHT: f32 = 0.1;
const MURK_DENSITY: f32 = 0.35;
/// How much the haze hides at most, so far hills stay as shapes.
const HAZE_LIMIT: f32 = 0.94;
/// How tight the glow round the sun is.
pub const GLOW_POWER: f32 = 6.0;
/// Share of the sun's light that full cloud takes away.
const CLOUD_SHADE: f32 = 0.8;
/// Extra ambient light at the brightest of a lightning flash.
const FLASH_LIGHT: f32 = 1400.0;

/// The time of day.
#[derive(Resource)]
pub struct Clock {
    /// 0 to 24.
    pub hour: f32,
    /// Real minutes per day.
    minutes_per_day: f32,
}

impl Clock {
    /// How high the sun is: 1 straight up, 0 on the horizon, below zero at night.
    pub fn sun_height(&self) -> f32 {
        toward_sun(self.hour).y
    }

    /// 1 in full day, 0 in full night, in between at dawn and dusk.
    pub fn daylight(&self) -> f32 {
        smoothstep(-0.08, 0.22, self.sun_height())
    }
}

/// Unit vector toward the sun: up from the east at six, highest at noon (about 58 degrees), down
/// in the west at six in the evening, below the ground at night.
pub fn toward_sun(hour: f32) -> Vec3 {
    let turn = (hour - 6.0) / 12.0 * PI;
    Vec3::new(turn.cos(), turn.sin() * 0.85, 0.35).normalize()
}

fn smoothstep(low: f32, high: f32, x: f32) -> f32 {
    let t = ((x - low) / (high - low)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

impl Look {
    fn at(height: f32) -> Self {
        let (to, share) = if height >= 0.0 {
            (DAY, smoothstep(0.02, 0.34, height))
        } else {
            // Slowly, so the afterglow lights the ground until the moon is high enough to.
            (NIGHT, smoothstep(0.0, 0.55, -height))
        };
        Self {
            zenith: DUSK.zenith.lerp(to.zenith, share),
            horizon: DUSK.horizon.lerp(to.horizon, share),
            glow: DUSK.glow.lerp(to.glow, share),
            ambient: DUSK.ambient.lerp(to.ambient, share),
            ambient_brightness: DUSK.ambient_brightness.lerp(to.ambient_brightness, share),
            haze: DUSK.haze.lerp(to.haze, share),
        }
    }
}

/// The sky straight up, at the horizon, and its glow round the sun or moon: cloud turns the first
/// two grey and hides most of the third.
pub fn sky_colours(height: f32, cloud: f32) -> (Vec3, Vec3, Vec3) {
    let look = Look::at(height);
    let grey = |c: Vec3| {
        let flat = Vec3::splat(c.dot(Vec3::new(0.21, 0.72, 0.07))) * 0.85;
        c.lerp(flat, 0.8 * cloud * cloud)
    };
    (grey(look.zenith), grey(look.horizon), look.glow * (1.0 - 0.7 * cloud * cloud))
}

/// The sun or, opposite it all night, the moon: its lux through the clouds, and its colour.
fn key_light(height: f32, cloud: f32) -> (f32, Vec3) {
    let (lux, colour) = if height >= 0.0 {
        let sunset = Vec3::new(1.0, 0.52, 0.22);
        let daylight = Vec3::new(1.0, 0.96, 0.91);
        (SUN_LUX * smoothstep(0.0, 0.26, height), sunset.lerp(daylight, smoothstep(0.04, 0.30, height)))
    } else {
        (MOON_LUX * smoothstep(0.0, 0.3, -height), Vec3::new(0.42, 0.60, 0.96))
    };
    (lux * (1.0 - CLOUD_SHADE * cloud * cloud), colour)
}

fn sky_light(look: &Look, weather: &Weather) -> f32 {
    look.ambient_brightness * (1.0 - 0.25 * weather.rain) + FLASH_LIGHT * weather.flash
}

/// For shaders that do their own light (the water): the sun's or moon's light on the picture, and
/// all the light that a white patch of level ground gives back.
pub fn light_on_ground(height: f32, weather: &Weather) -> (Vec3, Vec3) {
    let look = Look::at(height);
    let (lux, colour) = key_light(height, weather.cloud);
    let exposure = Exposure::default().exposure();
    let key = colour * lux * exposure;
    let blue = Color::srgb(look.ambient.x, look.ambient.y, look.ambient.z).to_linear().to_vec3();
    (key, key * height.abs() / PI + blue * sky_light(&look, weather) * exposure)
}

pub struct DayNightPlugin;

impl Plugin for DayNightPlugin {
    fn build(&self, app: &mut App) {
        let hour = std::env::var("RADDEAD_HOUR").ok().and_then(|s| s.parse().ok()).unwrap_or(START_HOUR);
        let minutes_per_day = std::env::var("RADDEAD_DAY_MINUTES").ok().and_then(|s| s.parse().ok()).unwrap_or(DAY_MINUTES);
        app.insert_resource(Clock { hour, minutes_per_day })
            .add_systems(Update, (tick.run_if(settings::playing), light.after(crate::water_fx::breathe)).chain());
    }
}

fn tick(time: Res<Time>, mut clock: ResMut<Clock>) {
    let hours_per_second = 24.0 / (clock.minutes_per_day.max(0.1) * 60.0);
    clock.hour = (clock.hour + time.delta_secs() * hours_per_second).rem_euclid(24.0);
}

/// The camera's fog, all of it every frame: so the air's haze is back the moment the eyes are up.
/// `glow` is the light in the haze toward the sun.
fn fog(look: &Look, sky: Vec3, glow: Vec3, rain: f32, daylight: f32, under: bool) -> DistanceFog {
    let colour = |c: Vec3| Color::linear_rgb(c.x, c.y, c.z);
    if under {
        return DistanceFog {
            color: colour(MURK * MURK_NIGHT.lerp(1.0, daylight)),
            directional_light_color: Color::NONE,
            directional_light_exponent: GLOW_POWER,
            falloff: FogFalloff::ExponentialSquared { density: MURK_DENSITY },
        };
    }
    // Smooth depth-fade horror mist: slightly denser cool-slate haze at night & in rain to hide
    // distant LOD pop-in while keeping foreground flashlight combat sharp.
    let night_mist = (1.0 - daylight) * 0.0024;
    DistanceFog {
        color: colour(sky).with_alpha(HAZE_LIMIT),
        directional_light_color: colour(glow),
        directional_light_exponent: GLOW_POWER,
        falloff: FogFalloff::ExponentialSquared {
            density: look.haze + HAZE_RAIN * rain + night_mist,
        },
    }
}

fn light(
    clock: Res<Clock>,
    breathing: Res<crate::water_fx::Breathing>,
    weather: Res<Skies>,
    mut suns: Query<(&mut DirectionalLight, &mut Transform)>,
    mut ambient: ResMut<AmbientLight>,
    mut clear: ResMut<ClearColor>,
    mut fogs: Query<&mut DistanceFog>,
    mut terrain: Option<ResMut<Assets<crate::terrain::TerrainMaterial>>>,
) {
    let height = clock.sun_height();
    let sun = toward_sun(clock.hour);
    let direction = if height >= 0.0 { sun } else { -sun };
    let (lux, colour) = key_light(height, weather.cloud);
    for (mut light, mut transform) in &mut suns {
        light.illuminance = lux;
        light.color = Color::linear_rgb(colour.x, colour.y, colour.z);
        *transform = Transform::from_translation(direction * 100.0).looking_at(Vec3::ZERO, Vec3::Y);
    }
    let look = Look::at(height);
    ambient.brightness = sky_light(&look, &weather);
    ambient.color = Color::srgb(look.ambient.x, look.ambient.y, look.ambient.z);

    let (_, horizon, glow) = sky_colours(height, weather.cloud);
    let sky = horizon + Vec3::splat(0.25 * weather.flash);
    // Bevy multiplies the glow by the sun's own light on the picture, so that is divided out: the
    // haze then takes the same glow as the sky behind it (`sky.wgsl`).
    let lit = colour * (lux * Exposure::default().exposure()).max(0.001);
    let glow = glow / lit;
    let fog = fog(&look, sky, glow, weather.rain, clock.daylight(), breathing.head_under);
    clear.0 = fog.color.with_alpha(1.0);
    for mut on_camera in &mut fogs {
        *on_camera = fog.clone();
    }
    if let Some(materials) = terrain.as_mut() {
        let stale: Vec<_> = materials
            .iter()
            .filter(|(_, m)| (m.extension.place.z - weather.rain).abs() > RAIN_STEP)
            .map(|(id, _)| id)
            .collect();
        for id in stale {
            if let Some(material) = materials.get_mut(id) {
                material.extension.place.z = weather.rain;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(hour: f32) -> Clock {
        Clock { hour, minutes_per_day: DAY_MINUTES }
    }

    #[test]
    fn noon_is_day_and_midnight_is_night() {
        assert!(at(12.0).daylight() > 0.99);
        assert!(at(0.0).daylight() < 0.01);
        assert!(at(6.0).daylight() > 0.1 && at(6.0).daylight() < 0.9);
        assert!(at(18.0).daylight() > 0.1 && at(18.0).daylight() < 0.9);
    }

    #[test]
    fn the_sky_is_dark_at_night_and_red_at_sunset() {
        let horizon = |hour| Look::at(at(hour).sun_height()).horizon;
        assert!(horizon(0.0).length() < 0.05 && horizon(12.0).length() > horizon(0.0).length() * 5.0);
        assert!(horizon(18.0).x > horizon(18.0).z * 2.0);
    }

    #[test]
    fn water_hides_all_but_the_nearest_metres_and_the_air_is_as_it_was_after() {
        let look = Look::at(at(12.0).sun_height());
        let seen = |fog: &DistanceFog, metres: f32| {
            let FogFalloff::ExponentialSquared { density } = fog.falloff else { panic!("one kind of fog") };
            1.0 - fog.color.alpha() * (1.0 - (-(density * metres).powi(2)).exp())
        };
        let fog = |under| super::fog(&look, Vec3::splat(0.3), Vec3::ONE, 0.5, 1.0, under);
        assert!(seen(&fog(true), 1.0) > 0.8, "the hands stay clear");
        assert!(seen(&fog(true), 6.0) < 0.02 && seen(&fog(false), 6.0) > 0.98);
        let FogFalloff::ExponentialSquared { density } = fog(false).falloff else { panic!("one kind of fog") };
        assert_eq!(density, look.haze + HAZE_RAIN * 0.5);
        assert_eq!(fog(false).color, Color::linear_rgb(0.3, 0.3, 0.3).with_alpha(HAZE_LIMIT));
    }

    #[test]
    fn haze_is_thicker_at_night_and_thickest_at_dawn() {
        let haze = |hour| Look::at(at(hour).sun_height()).haze;
        assert!(haze(0.0) > haze(12.0));
        assert!(haze(6.0) > haze(0.0));
    }
}
