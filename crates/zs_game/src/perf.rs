//! Speed measurements on a desktop: the same trip over the island every time, timed per system.
//!
//! `RADDEAD_PERF=<file.csv>` starts the game by itself, carries the player along `TRIP` (city,
//! forest and port, at sprint and at car speed) at a fixed 30 steps a second, writes one line per
//! number and frame and quits. `tools/perf_report.py` turns the file into a table. Without the
//! variable the trip does not run and [`span`] costs one load of a flag.
//!
//! `RADDEAD_LOAD=<live>,<dead>` as well: no trip, but that many zombies in view in the city, and
//! some of them shot dead just before the measuring starts.
//!
//! On the phone, developer mode shows [`FrameStats::line`] and writes the same numbers to a file
//! once a second ([`log_file`]), to send back after playing.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::fs::File;
use std::io::Write as _;
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant};

use bevy::app::MainScheduleOrder;
use bevy::diagnostic::FrameCount;
use bevy::ecs::schedule::ScheduleLabel;
use bevy::input::InputSystem;
use bevy::pbr::{RenderCascadesVisibleEntities, RenderMeshInstances};
use bevy::platform::collections::{HashMap, HashSet};
use bevy::prelude::*;
use bevy::render::mesh::{RenderMesh, RenderMeshBufferInfo};
use bevy::render::render_asset::RenderAssets;
use bevy::render::sync_world::MainEntity;
use bevy::render::view::RenderVisibleEntities;
use bevy::render::{Render, RenderApp, RenderSet};
use bevy::time::TimeUpdateStrategy;
use zs_core::hit::Hit;
use zs_core::{Vec2 as Ground, Zone};

use crate::player::Player;
use crate::player_health::PlayerHealthRes;
use crate::settings::{Screen, Settings};
use crate::zombies::ZombieBrain;

/// Steps of game time per second, whatever the real speed.
const STEPS: f32 = 30.0;
/// Steps spent standing at the start of each leg while the place loads.
const SETTLE: usize = 90;
/// Steps travelled per leg.
const TRAVEL: usize = 75;
/// Name, start, end (metres) and speed (m/s) of each leg.
const TRIP: [(&str, Ground, Ground, f32); 6] = [
    ("city_sprint", Ground::new(120.0, -60.0), Ground::new(340.0, -110.0), 6.0),
    ("city_car", Ground::new(480.0, -260.0), Ground::new(60.0, -40.0), 22.0),
    ("forest_sprint", Ground::new(900.0, 1000.0), Ground::new(1000.0, 1150.0), 6.0),
    ("forest_car", Ground::new(700.0, 900.0), Ground::new(1150.0, 1200.0), 22.0),
    ("port_sprint", Ground::new(-850.0, 50.0), Ground::new(-1050.0, 100.0), 6.0),
    ("port_car", Ground::new(-600.0, 40.0), Ground::new(-1300.0, 110.0), 22.0),
];

/// Where the loaded frame is measured. The first leg gives everyone time to arrive.
const LOADED: [(&str, Ground, Ground, f32); 2] = [
    ("load_warm_up", Ground::new(120.0, -60.0), Ground::new(340.0, -110.0), 0.0),
    ("load", Ground::new(120.0, -60.0), Ground::new(340.0, -110.0), 0.0),
];

/// How many live and dead zombies to measure with, if asked.
pub static LOAD: LazyLock<Option<(usize, usize)>> = LazyLock::new(|| {
    let asked = std::env::var("RADDEAD_LOAD").ok()?;
    let (live, dead) = asked.split_once(',')?;
    FILE.as_ref()?;
    Some((live.trim().parse().ok()?, dead.trim().parse().ok()?))
});

static FILE: LazyLock<Option<std::path::PathBuf>> =
    LazyLock::new(|| if cfg!(target_os = "android") { None } else { std::env::var_os("RADDEAD_PERF").map(Into::into) });
static STARTED: LazyLock<Instant> = LazyLock::new(Instant::now);
/// Numbers gathered since the last frame was written: milliseconds or counts, added up by name.
static NUMBERS: Mutex<BTreeMap<&'static str, f64>> = Mutex::new(BTreeMap::new());

/// Which material each thing wears, for counting draws (the renderer keeps its own list private).
static WORN: LazyLock<Mutex<HashMap<Entity, AssetId<StandardMaterial>>>> = LazyLock::new(Mutex::default);

fn add(name: &'static str, value: f64) {
    if let Ok(mut numbers) = NUMBERS.lock() {
        *numbers.entry(name).or_default() += value;
    }
}

/// Times the code until it is dropped.
pub struct Span(&'static str, Instant);

impl Drop for Span {
    fn drop(&mut self) {
        add(self.0, self.1.elapsed().as_secs_f64() * 1000.0);
    }
}

/// `let _span = perf::span("name");` times the rest of a block while measuring.
pub fn span(name: &'static str) -> Option<Span> {
    FILE.is_some().then(|| Span(name, Instant::now()))
}

/// Logs how long after the start of the program something was reached, while measuring.
pub fn mark(name: &str) {
    if FILE.is_some() {
        println!("PERF start {name} {:.0} ms", STARTED.elapsed().as_secs_f64() * 1000.0);
    }
}

#[derive(ScheduleLabel, Debug, Clone, PartialEq, Eq, Hash)]
struct BeforeUpdate;
#[derive(ScheduleLabel, Debug, Clone, PartialEq, Eq, Hash)]
struct AfterUpdate;

#[derive(Resource)]
struct Trip {
    step: usize,
    last_frame: Instant,
    csv: String,
}

/// When the parts of the main schedule began.
#[derive(Resource)]
struct Began(Instant);

/// Frames the numbers on screen look back over.
const FRAMES_KEPT: usize = 600;

/// How long the last frames took.
#[derive(Resource, Default)]
pub struct FrameStats {
    /// Milliseconds, the oldest overwritten first.
    frames: Vec<f32>,
    next: usize,
    /// Why there is no log, if there is none.
    log_error: Option<String>,
}

impl FrameStats {
    fn add(&mut self, ms: f32) {
        if self.frames.len() < FRAMES_KEPT {
            self.frames.push(ms);
        } else {
            self.frames[self.next] = ms;
        }
        self.next = (self.next + 1) % FRAMES_KEPT;
    }

    /// Mean frame time, and the mean of the slowest one in a hundred.
    fn mean_and_slowest(&self) -> (f32, f32) {
        if self.frames.is_empty() {
            return (0.0, 0.0);
        }
        let mean = |f: &[f32]| f.iter().sum::<f32>() / f.len() as f32;
        let mut sorted = self.frames.clone();
        sorted.sort_by(|a, b| b.total_cmp(a));
        (mean(&sorted), mean(&sorted[..sorted.len().div_ceil(100)]))
    }

    /// The line in the developer text.
    pub fn line(&self, entities: usize) -> String {
        let (mean, slowest) = self.mean_and_slowest();
        let fps = |ms: f32| if ms > 0.0 { 1000.0 / ms } else { 0.0 };
        let log = self.log_error.as_ref().map_or(String::new(), |e| format!("  no log: {e}"));
        format!("{:.0} fps  1% low {:.0}  {mean:.1} ms  slow {slowest:.1} ms  {entities} entities{log}", fps(mean), fps(slowest))
    }
}

/// Where the log goes: on Android the app's own folder, which a computer sees over USB as
/// `Android/data/<app>/files/raddead_perf.csv` and which needs no permission.
fn log_file() -> std::path::PathBuf {
    let folder = if cfg!(target_os = "android") {
        // The process is named after the app.
        let name = std::fs::read_to_string("/proc/self/cmdline").unwrap_or_default();
        format!("/storage/emulated/0/Android/data/{}/files", name.trim_matches(char::from(0))).into()
    } else {
        std::env::temp_dir()
    };
    folder.join("raddead_perf.csv")
}

/// In developer mode: measures every frame and adds a line to the log once a second.
fn measure(
    time: Res<Time<Real>>,
    settings: Res<Settings>,
    mut stats: ResMut<FrameStats>,
    player: Single<&Player>,
    zombies: Query<&ZombieBrain>,
    entities: Query<()>,
    mut second: Local<Vec<f32>>,
    mut log: Local<Option<File>>,
) {
    let ms = time.delta_secs() * 1000.0;
    stats.add(ms);
    second.push(ms);
    if second.iter().sum::<f32>() < 1000.0 {
        return;
    }
    if log.is_none() && stats.log_error.is_none() {
        let opened = File::create(log_file()).and_then(|mut file| {
            writeln!(file, "seconds,quality,x,z,fps,worst_ms,entities,zombies,ram_mb")?;
            Ok(file)
        });
        match opened {
            Ok(file) => *log = Some(file),
            Err(error) => stats.log_error = Some(error.to_string()),
        }
    }
    if let Some(file) = log.as_mut() {
        let at = player.body.position;
        let worst = second.iter().copied().fold(0.0, f32::max);
        let fps = second.len() as f32 * 1000.0 / second.iter().sum::<f32>();
        let written = writeln!(
            file,
            "{:.0},{:?},{:.0},{:.0},{fps:.1},{worst:.1},{},{},{}",
            time.elapsed_secs(),
            settings.quality,
            at.x,
            at.y,
            entities.iter().len(),
            zombies.iter().len(),
            crate::hud::resident_megabytes()
        );
        if let Err(error) = written {
            stats.log_error = Some(error.to_string());
            *log = None;
        }
    }
    second.clear();
}

pub struct PerfPlugin;

impl Plugin for PerfPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<FrameStats>().add_systems(Update, measure.run_if(crate::settings::developer));
        if FILE.is_none() {
            return;
        }
        app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f32(1.0 / STEPS)))
            .insert_resource(Trip { step: 0, last_frame: Instant::now(), csv: "step,leg,name,value\n".into() })
            .insert_resource(Began(Instant::now()))
            .add_systems(First, |mut began: ResMut<Began>| began.0 = Instant::now())
            .init_schedule(BeforeUpdate)
            .init_schedule(AfterUpdate)
            .add_systems(BeforeUpdate, |mut began: ResMut<Began>| lap(&mut began, "main_pre_update"))
            .add_systems(AfterUpdate, |mut began: ResMut<Began>| lap(&mut began, "main_update"))
            .add_systems(PreUpdate, travel.after(InputSystem))
            .add_systems(Last, (|mut began: ResMut<Began>| lap(&mut began, "main_post_update"), write_frame).chain());
        let mut order = app.world_mut().resource_mut::<MainScheduleOrder>();
        order.insert_before(Update, BeforeUpdate);
        order.insert_after(Update, AfterUpdate);
        if let Some(render) = app.get_sub_app_mut(RenderApp) {
            render
                .insert_resource(Began(Instant::now()))
                .add_systems(Render, (|mut began: ResMut<Began>| began.0 = Instant::now()).in_set(RenderSet::ExtractCommands))
                .add_systems(
                    Render,
                    (|mut began: ResMut<Began>| lap(&mut began, "render_prepare"), count_drawn)
                        .chain()
                        .after(RenderSet::PrepareBindGroups)
                        .before(RenderSet::Render),
                );
        }
    }
}

fn lap(began: &mut Began, name: &'static str) {
    add(name, began.0.elapsed().as_secs_f64() * 1000.0);
    began.0 = Instant::now();
}

/// Where the traveller is at a step: the leg, the place and the way it looks.
fn place(step: usize) -> Option<(&'static str, Ground, Ground, bool)> {
    let legs: &[_] = if LOAD.is_some() { &LOADED } else { &TRIP };
    let (name, from, to, speed) = legs.get(step / (SETTLE + TRAVEL))?;
    let moving = (step % (SETTLE + TRAVEL)).checked_sub(SETTLE);
    let along = (*to - *from).normalized_or_zero();
    let at = *from + along * (moving.unwrap_or(0) as f32 / STEPS * speed);
    Some((name, at, along, moving.is_some()))
}

fn travel(
    mut trip: ResMut<Trip>,
    mut player: Single<&mut Player>,
    mut screen: ResMut<Screen>,
    mut health: ResMut<PlayerHealthRes>,
    mut exit: EventWriter<AppExit>,
    mut ended: Local<bool>,
    mut brains: Query<&mut ZombieBrain>,
) {
    if *ended {
        return;
    }
    if let Some((_, dead)) = *LOAD
        // A second before the measuring, so the bodies still tumble but their deaths are not in it.
        && trip.step == 2 * SETTLE + TRAVEL - 30
    {
        for mut brain in brains.iter_mut().take(dead) {
            let away = brain.0.position - player.body.position;
            brain.0.health = 1.0;
            brain.0.take_hit(Hit { zone: Zone::Chest, damage: 90.0, impact: 5.0, direction: away, shooter: player.body.position });
        }
    }
    if *screen != Screen::Playing {
        *screen = Screen::Playing;
        mark("playing");
    }
    *health = PlayerHealthRes::default();
    if let Some((_, at, along, _)) = place(trip.step) {
        player.body.position = at;
        player.body.yaw = along.x.atan2(-along.y);
        trip.step += 1;
        // Saved after every leg, so a run that is stopped early still counts.
        if trip.step % (SETTLE + TRAVEL) == 0 {
            mark(&format!("end of leg {}", trip.step / (SETTLE + TRAVEL)));
            save(&trip.csv);
        }
        return;
    }
    *ended = true;
    save(&trip.csv);
    exit.write(AppExit::Success);
}

fn save(csv: &str) {
    if let Some(file) = FILE.as_ref()
        && let Err(error) = std::fs::write(file, csv)
    {
        error!("cannot write {}: {error}", file.display());
    }
}

fn write_frame(
    mut trip: ResMut<Trip>,
    frame: Res<FrameCount>,
    entities: Query<()>,
    zombies: Query<&ZombieBrain>,
    meshes: Res<Assets<Mesh>>,
    materials: Res<Assets<StandardMaterial>>,
    worn: Query<(Entity, &MeshMaterial3d<StandardMaterial>)>,
) {
    if frame.0 < 3 {
        mark("frame");
    }
    add("frame", trip.last_frame.elapsed().as_secs_f64() * 1000.0);
    if let Ok(mut known) = WORN.lock() {
        known.clear();
        known.extend(worn.iter().map(|(entity, material)| (entity, material.id())));
    }
    trip.last_frame = Instant::now();
    add("entities", entities.iter().len() as f64);
    add("zombies", zombies.iter().len() as f64);
    add("mesh_assets", meshes.len() as f64);
    add("material_assets", materials.len() as f64);
    add("ram_mb", crate::hud::resident_megabytes() as f64);
    let step = trip.step.saturating_sub(1);
    let Some((leg, _, _, moving)) = place(step) else {
        return;
    };
    let numbers = NUMBERS.lock().map(|mut n| std::mem::take(&mut *n)).unwrap_or_default();
    let settle = if moving { "" } else { "settle_" };
    for (name, value) in numbers {
        let _ = writeln!(trip.csv, "{step},{settle}{leg},{name},{value:.3}");
    }
}

/// Triangles, draws and materials that the cameras and the sun's shadow maps ask the GPU for.
/// A draw here is one mesh with one material (every zombie has a material of its own).
fn count_drawn(
    cameras: Query<&RenderVisibleEntities>,
    suns: Query<&RenderCascadesVisibleEntities>,
    instances: Option<Res<RenderMeshInstances>>,
    meshes: Res<RenderAssets<RenderMesh>>,
) {
    let (Some(instances), Ok(worn)) = (instances, WORN.lock()) else {
        return;
    };
    let mut kinds = HashSet::new();
    let mut count = |entities: &[(Entity, MainEntity)], names: [&'static str; 3]| {
        let mut draws = HashSet::new();
        let mut triangles = 0_u64;
        for &(_, entity) in entities {
            let Some(id) = instances.mesh_asset_id(entity) else { continue };
            let Some(mesh) = meshes.get(id) else { continue };
            let points = match mesh.buffer_info {
                RenderMeshBufferInfo::Indexed { count, .. } => count,
                RenderMeshBufferInfo::NonIndexed => mesh.vertex_count,
            };
            triangles += u64::from(points / 3);
            let material = worn.get(&entity.id()).copied();
            kinds.insert(material);
            draws.insert((id, material));
        }
        add(names[0], triangles as f64);
        add(names[1], draws.len() as f64);
        add(names[2], entities.len() as f64);
    };
    for seen in &cameras {
        count(seen.get::<Mesh3d>(), ["view_triangles", "view_draws", "view_objects"]);
    }
    for sun in &suns {
        for cascade in sun.entities.values().flatten() {
            count(&cascade.entities, ["shadow_triangles", "shadow_draws", "shadow_objects"]);
        }
    }
    add("materials_seen", kinds.len() as f64);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_slowest_hundredth_shows_the_hitches_the_mean_hides() {
        let mut stats = FrameStats::default();
        for n in 0..2 * FRAMES_KEPT {
            stats.add(if n % 100 == 0 { 110.0 } else { 10.0 });
        }
        assert_eq!(stats.frames.len(), FRAMES_KEPT);
        let (mean, slowest) = stats.mean_and_slowest();
        assert!((mean - 11.0).abs() < 0.01 && (slowest - 110.0).abs() < 0.01);
    }
}
