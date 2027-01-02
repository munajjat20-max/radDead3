//! RadDead test room.
//!
//! This is the library, so Android can load it as `libzs_game.so`; the desktop
//! program in `main.rs` just calls [`main`].
//!
//! A grey room for tuning first-person movement and zombie senses before any
//! real map exists. All rules live in `zs_core`; this crate only reads input,
//! runs the core every frame and draws the result.

mod anim_shots;
mod audio;
mod blood;
mod bodycam_film;
mod bullets;
mod credits;
mod daynight;
mod destruction;
mod dev;
mod extra_sounds;
mod flashlight;
mod gore_fx;
mod heart_monitor;
mod house;
mod hud;
mod left_eye_squint;
mod loot;
mod loot_assets;
mod menu;
mod mobile;
mod mobile_lighting;
mod music;
mod player;
mod player_health;
mod settings;
mod shared;
mod shot_alert;
mod shots;
mod special_zombies;
mod ambience;
mod map;
mod map_visuals;
mod grass;
mod nav_stream;
mod perf;
mod terrain;
mod throwables;
mod touch;
mod touch_icons;
mod vehicle_mesh;
mod vehicles;
mod water_fx;
mod weapon_attachments;
mod weapons;
mod weather;
mod fx;
mod props;
mod world;
mod zombie_motion;
mod zombies;

use bevy::diagnostic::FrameTimeDiagnosticsPlugin;
use bevy::prelude::*;
use zs_core::{CrowdConfig, NavGrid, ZombieConfig};

use shared::{
    ArenaRes, CrowdConfigRes, GunSound, JointShaping, MoveConfigRes, NavRes, NoiseBus, SightRay,
    SurfaceShot, SwayConfigRes, ZombieConfigRes, ZombieShot,
};

/// Side length of one navigation cell in metres.
const NAV_CELL_SIZE: f32 = 0.5;
/// How far route cells stay from walls, in metres. A little more than a zombie's radius.
const NAV_CLEARANCE: f32 = 0.45;

/// Starts the game. On Android the `bevy_main` attribute makes this the app's entry point.
#[bevy_main]
pub fn main() {
    perf::mark("main");
    // map: RADDEAD_MAP puts the whole island under the player instead of the test room.
    let (arena, nav, interiors, destruction_items, extra_loot, destruction_summary) =
        if map::is_on() {
            let mut arena = map::island();
            let (items, extra_solids, extra_loot, summary) = destruction::compute_layout(&arena);
            arena.extend_solids(extra_solids);
            let nav = map::nav(&arena, map::start(&arena), NAV_CELL_SIZE, NAV_CLEARANCE);
            (arena, nav, map::interiors(), items, extra_loot, summary)
        } else {
            let arena = house::arena_with_house();
            let nav = NavGrid::build(&arena, NAV_CELL_SIZE, NAV_CLEARANCE);
            (
                arena,
                nav,
                house::interiors(),
                Vec::new(),
                Vec::new(),
                String::new(),
            )
        };

    perf::mark("arena and routes");

    let mut app = App::new();
    app.add_plugins(DefaultPlugins.set(WindowPlugin {
        primary_window: Some(Window {
            title: "RadDead test room".into(),
            ..default()
        }),
        ..default()
    }))
    .insert_resource(ClearColor(Color::srgb(0.03, 0.035, 0.04)))
    .insert_resource(ArenaRes(arena.into()))
    .insert_resource(interiors)
    .insert_resource(destruction::DestructionWorld {
        items: destruction_items,
        summary: destruction_summary,
    })
    .insert_resource(loot::ExtraLootAnchors(extra_loot))
    .insert_resource(NavRes(nav.into()))
    .init_resource::<MoveConfigRes>()
    .init_resource::<player::StanceEyes>()
    .insert_resource(ZombieConfigRes(ZombieConfig::in_game()))
    .insert_resource(CrowdConfigRes(CrowdConfig::in_game()))
    .init_resource::<JointShaping>()
    .init_resource::<NoiseBus>()
    .init_resource::<zombies::CapsRes>()
    .init_resource::<throwables::Holding>()
    .init_resource::<throwables::LureBus>()
    .add_event::<GunSound>()
    .add_event::<ZombieShot>()
    .add_event::<SurfaceShot>()
    .add_event::<shared::PlayerStep>()
    .init_resource::<SwayConfigRes>()
    .init_resource::<settings::Settings>()
    .init_resource::<credits::CreditsPage>()
    .insert_resource(settings::Screen::MainMenu)
    .insert_resource(settings::SettingsFrom(settings::Screen::MainMenu))
    .init_resource::<SightRay>()
    .add_plugins(left_eye_squint::LeftEyeSquintPlugin)
    .add_plugins(heart_monitor::HeartMonitorPlugin)
    .add_plugins(player_health::PlayerHealthPlugin)
    .add_plugins(shot_alert::ShotAlertPlugin)
    .add_plugins(blood::BloodPlugin)
    .add_plugins(gore_fx::GoreFxPlugin)
    .add_plugins(special_zombies::SpecialZombiesPlugin)
    .add_plugins(bodycam_film::BodycamFilmPlugin)
    .add_plugins(flashlight::FlashlightPlugin)
    .add_plugins(weapon_attachments::WeaponAttachmentsPlugin)
    .add_plugins(loot::LootPlugin)
    .add_plugins(house::HousePlugin)
    .add_plugins(grass::GrassPlugin)
    .add_plugins(daynight::DayNightPlugin)
    .add_plugins(mobile_lighting::MobileLightingPlugin)
    .add_plugins(weather::WeatherPlugin)
    .add_plugins(fx::FxPlugin)
    .add_plugins(water_fx::WaterFxPlugin)
    .add_plugins(ambience::AmbiencePlugin)
    .add_plugins(nav_stream::NavStreamPlugin)
    .add_plugins(map_visuals::MapVisualsPlugin)
    .add_plugins(destruction::DestructionPlugin)
    .add_plugins(vehicles::VehiclesPlugin)
    .add_plugins(touch::TouchPlugin)
    .add_plugins(menu::MenuPlugin)
    .add_plugins(music::MusicPlugin)
    .add_plugins(dev::DevPlugin)
    .add_plugins(mobile::MobileQualityPlugin)
    .add_plugins(terrain::TerrainPlugin)
    .add_plugins(FrameTimeDiagnosticsPlugin::default())
    .add_plugins(shots::ShotsPlugin)
    .add_plugins(perf::PerfPlugin)
    .add_plugins(anim_shots::AnimShotsPlugin)
    .add_systems(
        Startup,
        (
            world::setup_world,
            (
                player::spawn_player,
                weapons::spawn_weapons,
                weapons::spawn_scope,
                bullets::spawn_muzzle_flash,
            )
                .chain(),
            zombies::spawn_zombies,
            audio::load_sfx,
            audio::start_ambience,
            extra_sounds::load_extra_sounds,
            props::load_throwables,
            hud::spawn_hud,
        ),
    )
    // One chain: the player moves and makes noise, then zombies react to it
    // in the same frame, then colours and text show the result.
    .add_systems(
        Update,
        (
            (player::bind_soldier, weapons::seat_guns_in_hand, weapons::bind_gun_parts).chain(),
            player::cursor_grab,
            // The dead cannot move or shoot.
            player::drive_player.run_if(player_health::alive.and(vehicles::on_foot)),
            weapons::drive_weapons.run_if(player_health::alive.and(vehicles::on_foot)),
            weapons::update_gun_visibility,
            weapons::update_scope,
            weapons::update_sight_ray,
            bullets::fire_bullets,
            bullets::move_bullets,
            bullets::animate_muzzle_flash,
            bullets::animate_smoke,
            (
                throwables::hold_and_throw.run_if(player_health::alive.and(vehicles::on_foot)),
                throwables::advance_throw.run_if(player_health::alive),
                throwables::fly_thrown,
                throwables::clear_resting,
                throwables::lure_zombies,
            )
                .chain(),
            // The hands' goals, then the soldier posed onto them (the gun hangs from the right
            // hand), then the magazine that the left hand carries.
            (
                player::animate_hands,
                throwables::pose_hands,
                player::pose_soldier.run_if(vehicles::on_foot),
                weapons::work_gun,
                weapons::update_magazines,
                weapons::drop_magazines,
            )
                .chain(),
            throwables::show_landing,
            (
                (zombies::fit_zombie_bounds, zombies::swap_far_bodies).chain(),
                zombies::think_zombies,
                zombies::clean_corpses,
                zombies::remove_far_zombies,
                zombies::size_crowd,
                zombies::hide_unseen,
                zombies::refill_zombies,
                zombies::crowd_zombies,
                zombies::knock_over_on_key,
                zombies::toggle_joint_shaping,
                zombies::place_zombies,
                zombies::attach_animation,
                zombies::drive_animation,
                zombies::update_attack_blend,
                zombies::update_motion,
                zombies::drive_ragdoll,
                zombies::pose_zombies,
                zombies::tint_zombies,
                zombies::update_zombie_colors,
            )
                .chain(),
            (
                audio::add_listener,
                audio::give_voices,
                audio::play_gun_sounds,
                audio::fade_ambience,
                audio::play_zombie_voices,
                audio::play_hit_sounds,
                extra_sounds::zombie_footsteps,
                extra_sounds::player_footsteps,
                extra_sounds::player_vitals_audio,
            )
                .chain(),
        )
            .chain()
            // A menu stops the whole game.
            .run_if(settings::playing),
    )
    .add_systems(
        Update,
        (
            hud::update_hud.run_if(settings::developer),
            hud::update_rec_stamp,
        ),
    );
    zombies::add_joint_shaping(&mut app);
    app.add_plugins(zombie_motion::ZombieMotionPlugin);
    perf::mark("plugins");
    app.run();
}
