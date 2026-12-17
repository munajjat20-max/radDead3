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

use crate::settings;
use crate::weather::Skies;

/// Real minutes for one whole day and night.
const DAY_MINUTES: f32 = 30.0;
/// The hour the game starts at.
const START_HOUR: f32 = 8.0;
/// Seconds between pushes of the haze colour to the terrain material (each one re-uploads it).
const HAZE_EVERY: f32 = 0.5;

/// Sun at noon and the moon at midnight, in lux.
const SUN_LUX: f32 = 7500.0;
const MOON_LUX: f32 = 260.0;
const AMBIENT_DAY: f32 = 280.0;
const AMBIENT_NIGHT: f32 = 45.0;

/// Sky and haze colours (linear) for the middle of the day, sunset and the middle of the night:
/// an overcast, washed-out day and a blood-red dusk, for the dead island.
const SKY_DAY: Vec3 = Vec3::new(0.20, 0.225, 0.25);
const SKY_DUSK: Vec3 = Vec3::new(0.40, 0.13, 0.05);
const SKY_NIGHT: Vec3 = Vec3::new(0.010, 0.012, 0.022);
/// Sky straight up, by day and by night (the constants above are the sky at the horizon).
const ZENITH_DAY: Vec3 = Vec3::new(0.07, 0.095, 0.15);
const ZENITH_NIGHT: Vec3 = Vec3::new(0.002, 0.003, 0.010);
/// Haze over the far land, per metre: clearer by day, thick at night.
const HAZE_DAY: f32 = 0.003;
const HAZE_NIGHT: f32 = 0.0045;
/// Added at dawn and dusk (ground mist), and under a full downpour.
const HAZE_MIST: f32 = 0.0035;
const HAZE_RAIN: f32 = 0.0040;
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

/// The sky colour for a sun at `height`.
fn sky(height: f32) -> Vec3 {
    let day = smoothstep(-0.08, 0.22, height);
    let base = SKY_NIGHT.lerp(SKY_DAY, day);
    // Red near the horizon, on both sides of it.
    let dusk = 1.0 - smoothstep(0.0, 0.3, height.abs());
    base.lerp(SKY_DUSK, dusk * 0.7)
}

/// The sky straight up and at the horizon: cloud turns both grey.
pub fn sky_colours(height: f32, cloud: f32) -> (Vec3, Vec3) {
    let day = smoothstep(-0.08, 0.22, height);
    let grey = |c: Vec3| {
        let flat = Vec3::splat(c.dot(Vec3::new(0.21, 0.72, 0.07))) * 0.85;
        c.lerp(flat, cloud * cloud)
    };
    (grey(ZENITH_NIGHT.lerp(ZENITH_DAY, day)), grey(sky(height)))
}

/// How thick the haze is: more at night, with a mist at dawn and dusk, and in rain.
fn haze(height: f32, rain: f32) -> f32 {
    let day = smoothstep(-0.08, 0.22, height);
    let mist = 1.0 - smoothstep(0.05, 0.45, height.abs());
    HAZE_NIGHT + (HAZE_DAY - HAZE_NIGHT) * day + HAZE_MIST * mist + HAZE_RAIN * rain
}

pub struct DayNightPlugin;

impl Plugin for DayNightPlugin {
    fn build(&self, app: &mut App) {
        let hour = std::env::var("RADDEAD_HOUR").ok().and_then(|s| s.parse().ok()).unwrap_or(START_HOUR);
        let minutes_per_day = std::env::var("RADDEAD_DAY_MINUTES").ok().and_then(|s| s.parse().ok()).unwrap_or(DAY_MINUTES);
        app.insert_resource(Clock { hour, minutes_per_day })
            .add_systems(Update, (tick.run_if(settings::playing), light).chain());
    }
}

fn tick(time: Res<Time>, mut clock: ResMut<Clock>) {
    let hours_per_second = 24.0 / (clock.minutes_per_day.max(0.1) * 60.0);
    clock.hour = (clock.hour + time.delta_secs() * hours_per_second).rem_euclid(24.0);
}

#[allow(clippy::too_many_arguments)]
fn light(
    time: Res<Time>,
    clock: Res<Clock>,
    weather: Res<Skies>,
    mut suns: Query<(&mut DirectionalLight, &mut Transform)>,
    mut ambient: ResMut<AmbientLight>,
    mut clear: ResMut<ClearColor>,
    mut fogs: Query<&mut DistanceFog>,
    mut since: Local<f32>,
    mut terrain: Option<ResMut<Assets<crate::terrain::TerrainMaterial>>>,
) {
    let height = clock.sun_height();
    let sun = toward_sun(clock.hour);
    let (direction, lux, colour) = if height >= 0.0 {
        let warm = Vec3::new(1.0, 0.62, 0.36);
        let white = Vec3::new(1.0, 0.95, 0.88);
        (sun, SUN_LUX * smoothstep(0.0, 0.3, height), warm.lerp(white, smoothstep(0.05, 0.45, height)))
    } else {
        // The moon: opposite the sun, so it is up all night.
        (-sun, MOON_LUX * smoothstep(0.0, 0.3, -height), Vec3::new(0.55, 0.65, 1.0))
    };
    for (mut light, mut transform) in &mut suns {
        light.illuminance = lux * (1.0 - CLOUD_SHADE * weather.cloud * weather.cloud);
        light.color = Color::linear_rgb(colour.x, colour.y, colour.z);
        *transform = Transform::from_translation(direction * 100.0).looking_at(Vec3::ZERO, Vec3::Y);
    }
    let day = clock.daylight();
    ambient.brightness = (AMBIENT_NIGHT + (AMBIENT_DAY - AMBIENT_NIGHT) * day) * (1.0 - 0.25 * weather.rain)
        + FLASH_LIGHT * weather.flash;
    let cool = Vec3::new(0.30, 0.38, 0.62).lerp(Vec3::new(0.62, 0.68, 0.82), day);
    ambient.color = Color::srgb(cool.x, cool.y, cool.z);

    let (_, horizon) = sky_colours(height, weather.cloud);
    let sky = horizon + Vec3::splat(0.25 * weather.flash);
    let sky_colour = Color::linear_rgb(sky.x, sky.y, sky.z);
    clear.0 = sky_colour;
    let density = haze(height, weather.rain);
    for mut fog in &mut fogs {
        fog.color = sky_colour;
        fog.falloff = FogFalloff::Exponential { density };
    }
    *since += time.delta_secs();
    if *since >= HAZE_EVERY {
        *since = 0.0;
        if let Some(materials) = terrain.as_mut() {
            for (_, material) in materials.iter_mut() {
                material.extension.haze = sky.extend(density);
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
        let night = sky(at(0.0).sun_height());
        let noon = sky(at(12.0).sun_height());
        let sunset = sky(at(18.0).sun_height());
        assert!(night.length() < 0.05 && noon.length() > night.length() * 8.0);
        assert!(sunset.x > sunset.z * 2.0);
    }

    #[test]
    fn haze_is_thicker_at_night_at_dawn_and_in_rain() {
        let h = |hour| at(hour).sun_height();
        assert!(haze(h(0.0), 0.0) > haze(h(12.0), 0.0));
        assert!(haze(h(6.0), 0.0) > haze(h(0.0), 0.0));
        assert!(haze(h(12.0), 1.0) > haze(h(12.0), 0.0) * 2.0);
    }
}
