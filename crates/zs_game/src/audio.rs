//! Sound: zombie voices, gun shots and reloads. Shots fired inside a building (`Interiors`) use the
//! `*_room.ogg` clips, and outdoors the dry `*_single.ogg` ones.
//!
//! Clips live in `assets/audio`. Each pool (a voice and a kind of sound) remembers its last
//! picks (`zs_core::NoRepeat`) so a crowd never plays the same groan twice in a row. Full-auto
//! fire is one single-shot clip per round with a little random pitch and volume, so a burst does
//! not sound like one copied sample.

use std::collections::HashMap;

use bevy::audio::Volume;
use bevy::prelude::*;
use zs_core::hit::Zone;
use zs_core::{Archetype, NoRepeat, Rng, WeaponKind, ZombieState};

use crate::player::{Player, PlayerCamera};
use crate::shared::{GunSound, Interiors, MAX_STEP_SECONDS, SurfaceShot, ZombieShot};
use crate::zombies::{ZombieBrain, ZombieVariant};

use zs_core::variation::is_female;
/// Gap between the two ears for stereo placement, in metres.
const EAR_GAP: f32 = 0.2;
/// How far a shot's pitch and volume wander, as a fraction (0.03 is 3 per cent).
const SHOT_PITCH_SPREAD: f32 = 0.03;
const SHOT_GAIN_SPREAD: f32 = 0.07;
/// The M4's clips are louder than the other guns', so it plays at this share of full volume.
const M4_VOLUME: f32 = 0.75;
/// How much of a sound gets through a wall: anything on the other side of a wall from the listener
/// (one indoors, one out) is heard muffled.
const MUFFLED: f32 = 0.35;
/// How fast the two tones trade places when you walk through a door, per second.
const TONE_FADE: f32 = 2.5;
/// Pitch spread of a zombie voice, on top of its size (big zombies sound deeper).
const VOICE_PITCH_SPREAD: f32 = 0.06;
const VOICE_GAIN: f32 = 1.0;
/// Seconds between a zombie's own moans while it has nothing else to do, from..to.
const MOAN_EVERY: (f32, f32) = (6.0, 15.0);
/// And while it chases.
const GROWL_EVERY: (f32, f32) = (2.5, 5.0);

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Cue {
    /// Idle talk: groans, mumbles, shuffling noises.
    Moan,
    /// Spotted something.
    Alert,
    /// Running at someone.
    Growl,
    Attack,
    Hit,
    Death,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Group {
    Pistol,
    Glock,
    Rifle,
    M4,
    Shotgun,
    Sniper,
    Smg,
    Ump9,
}

fn group(kind: WeaponKind) -> Group {
    match kind {
        WeaponKind::M1911 => Group::Pistol,
        WeaponKind::Glock19 => Group::Glock,
        WeaponKind::Ak47 => Group::Rifle,
        WeaponKind::M4 => Group::M4,
        WeaponKind::Shotgun => Group::Shotgun,
        WeaponKind::Awm => Group::Sniper,
        WeaponKind::Marten => Group::Smg,
        WeaponKind::Ump9 => Group::Ump9,
    }
}

/// The part of the body a bullet hit, as far as the flesh sound goes.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Part {
    Head,
    Torso,
    Arm,
    Leg,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Key {
    Zombie {
        female: bool,
        cue: Cue,
    },
    /// The same voice recorded with a room's echo, for a zombie standing indoors.
    ZombieRoom {
        female: bool,
        cue: Cue,
    },
    /// A shot in the open (`*_single.ogg`: dry, no echo).
    Shot(Group),
    /// A shot fired indoors (`*_room.ogg`: the shot plus the echo of the room).
    ShotRoom(Group),
    Reload(Group),
    /// The click of an empty gun, each with its own.
    Dry(Group),
    /// A body hitting the floor.
    Thud,
    /// And indoors.
    ThudRoom,
    /// A bullet in flesh.
    Flesh(Part),
    /// A head bursting.
    Explode,
    /// A bullet in a wall.
    Wall,
    /// A bullet in the floor.
    Ground,
}

/// (female, which file name, which cue, how many numbered clips). Files are
/// `audio/zombie_<male|female>/zombie_<m|f>_<name>_<01..>.ogg`.
const ZOMBIE_CLIPS: [(bool, &str, Cue, u32); 18] = [
    (false, "alert", Cue::Alert, 4),
    (false, "attack", Cue::Attack, 4),
    (false, "death", Cue::Death, 4),
    (false, "groan", Cue::Moan, 4),
    (false, "hit", Cue::Hit, 4),
    (false, "idle", Cue::Moan, 4),
    (false, "run", Cue::Growl, 4),
    (false, "walk", Cue::Moan, 4),
    (true, "alert", Cue::Alert, 5),
    (true, "attack", Cue::Attack, 5),
    (true, "attack_lunge", Cue::Attack, 4),
    (true, "death", Cue::Death, 5),
    (true, "groan", Cue::Moan, 5),
    (true, "groan_low", Cue::Moan, 4),
    (true, "hit", Cue::Hit, 5),
    (true, "idle", Cue::Moan, 5),
    (true, "run", Cue::Growl, 4),
    (true, "walk", Cue::Moan, 4),
];

const GUN_CLIPS: [(Key, &str); 27] = [
    (Key::Shot(Group::Pistol), "audio/guns/pistol_single.ogg"),
    (Key::Shot(Group::Rifle), "audio/guns/rifle_single.ogg"),
    (Key::Shot(Group::Shotgun), "audio/guns/shotgun_single.ogg"),
    (Key::Shot(Group::Sniper), "audio/guns/sniper_single.ogg"),
    (Key::Shot(Group::Smg), "audio/guns/smg_single.ogg"),
    (Key::Shot(Group::Glock), "audio/guns/glock_single.ogg"),
    (Key::Shot(Group::M4), "audio/guns/m4_single.ogg"),
    (Key::Shot(Group::Ump9), "audio/guns/ump9_single.ogg"),
    (Key::Dry(Group::Pistol), "audio/guns/pistol_dry_fire.ogg"),
    (Key::Dry(Group::Glock), "audio/guns/glock_dry_fire.ogg"),
    (Key::Dry(Group::Rifle), "audio/guns/rifle_dry_fire.ogg"),
    (Key::Dry(Group::M4), "audio/guns/m4_dry_fire.ogg"),
    (Key::Dry(Group::Shotgun), "audio/guns/shotgun_dry_fire.ogg"),
    (Key::Dry(Group::Sniper), "audio/guns/sniper_dry_fire.ogg"),
    (Key::Dry(Group::Smg), "audio/guns/p90_dry_fire.ogg"),
    (Key::Dry(Group::Ump9), "audio/guns/ump9_dry_fire.ogg"),
    (
        Key::Reload(Group::Pistol),
        "audio/reloads/pistol_reload.ogg",
    ),
    (Key::Reload(Group::Rifle), "audio/reloads/rifle_reload.ogg"),
    (
        Key::Reload(Group::Shotgun),
        "audio/reloads/shotgun_pump.ogg",
    ),
    (
        Key::Reload(Group::Sniper),
        "audio/reloads/sniper_reload.ogg",
    ),
    (Key::Reload(Group::Smg), "audio/reloads/smg_reload.ogg"),
    (Key::Reload(Group::Glock), "audio/reloads/glock_reload.ogg"),
    (Key::Reload(Group::M4), "audio/reloads/m4_reload.ogg"),
    (Key::Reload(Group::Ump9), "audio/reloads/ump9_reload.ogg"),
    (Key::Thud, "audio/zombie_female/body_fall_ragdoll.ogg"),
    (Key::Wall, "audio/impacts/impact_concrete.ogg"),
    (Key::Ground, "audio/impacts/impact_dirt.ogg"),
];

/// (what it is, file name, how many numbered clips): `audio/impacts/<name>_<01..>.ogg`.
const IMPACT_CLIPS: [(Key, &str, u32); 5] = [
    (Key::Flesh(Part::Head), "hit_head", 3),
    (Key::Flesh(Part::Torso), "hit_torso", 3),
    (Key::Flesh(Part::Arm), "hit_arm", 3),
    (Key::Flesh(Part::Leg), "hit_leg", LEG_CLIPS),
    (Key::Explode, "head_explode", 7),
];
/// Leg hits that exist so far.
const LEG_CLIPS: u32 = 3;

#[derive(Default)]
struct Pool {
    clips: Vec<Handle<AudioSource>>,
    recent: NoRepeat,
}

/// Every loaded clip, and the dice used to pick between them.
#[derive(Resource)]
pub struct Sfx {
    pools: HashMap<Key, Pool>,
    rng: Rng,
}

impl Sfx {
    /// A clip from the pool, never one of its last few picks, with `spread` of random
    /// pitch and `gain_spread` of random volume. None when the pool has no clips.
    fn roll(
        &mut self,
        key: Key,
        spread: f32,
        gain_spread: f32,
    ) -> Option<(Handle<AudioSource>, f32, f32)> {
        let pool = self
            .pools
            .get_mut(&key)
            .filter(|pool| !pool.clips.is_empty())?;
        let index = pool.recent.pick(pool.clips.len(), &mut self.rng);
        let speed = 1.0 + self.rng.signed() * spread;
        let gain = 1.0 + self.rng.signed() * gain_spread;
        Some((pool.clips[index].clone(), speed, gain))
    }
}

/// 1 when the listener and the sound are both inside or both outside, `MUFFLED` when a wall is between.
fn through_wall(interiors: &Interiors, listener: zs_core::Vec2, at: Vec3) -> f32 {
    let source = zs_core::Vec2::new(at.x, at.z);
    if interiors.contains(listener) == interiors.contains(source) {
        1.0
    } else {
        MUFFLED
    }
}

/// Whether a point in the world is indoors.
fn indoors(interiors: &Interiors, at: Vec3) -> bool {
    interiors.contains(zs_core::Vec2::new(at.x, at.z))
}

/// A zombie's voice: the room recording when it stands indoors, the dry one outside.
fn voice_key(room: bool, female: bool, cue: Cue) -> Key {
    if room {
        Key::ZombieRoom { female, cue }
    } else {
        Key::Zombie { female, cue }
    }
}

/// Plays a clip: at a place in the world (heard left or right, quieter with distance) or,
/// with `at` empty, straight in the player's ears.
fn emit(
    commands: &mut Commands,
    clip: (Handle<AudioSource>, f32, f32),
    volume: f32,
    at: Option<Vec3>,
) {
    let (handle, speed, gain) = clip;
    let settings = PlaybackSettings::DESPAWN
        .with_speed(speed)
        .with_volume(Volume::Linear(volume * gain))
        .with_spatial(at.is_some());
    match at {
        Some(position) => commands.spawn((
            AudioPlayer::new(handle),
            settings,
            Transform::from_translation(position),
        )),
        None => commands.spawn((AudioPlayer::new(handle), settings)),
    };
}

pub fn load_sfx(mut commands: Commands, assets: Res<AssetServer>) {
    let mut pools: HashMap<Key, Pool> = HashMap::new();
    for (female, name, cue, count) in ZOMBIE_CLIPS {
        let (folder, letter) = if female {
            ("female", 'f')
        } else {
            ("male", 'm')
        };
        let pool = pools.entry(Key::Zombie { female, cue }).or_default();
        for number in 1..=count {
            let path = format!("audio/zombie_{folder}/zombie_{letter}_{name}_{number:02}.ogg");
            pool.clips.push(assets.load(path));
        }
        let room = pools.entry(Key::ZombieRoom { female, cue }).or_default();
        for number in 1..=count {
            let path = format!("audio/zombie_{folder}/zombie_{letter}_{name}_{number:02}_room.ogg");
            room.clips.push(assets.load(path));
        }
    }
    pools
        .entry(Key::ThudRoom)
        .or_default()
        .clips
        .push(assets.load("audio/zombie_female/body_fall_ragdoll_room.ogg"));
    for (key, name, count) in IMPACT_CLIPS {
        let pool = pools.entry(key).or_default();
        for number in 1..=count {
            pool.clips
                .push(assets.load(format!("audio/impacts/{name}_{number:02}.ogg")));
        }
    }
    for (key, path) in GUN_CLIPS {
        pools.entry(key).or_default().clips.push(assets.load(path));
        // Every shot also has an indoor version next to it.
        if let Key::Shot(group) = key {
            let room = path.replace("_single", "_room");
            pools
                .entry(Key::ShotRoom(group))
                .or_default()
                .clips
                .push(assets.load(room));
        }
    }
    commands.insert_resource(Sfx {
        pools,
        rng: Rng::new(0x5EED),
    });
}

/// A looping background tone: the wind outdoors, or a muffled wind and the hum of a room indoors.
#[derive(Component)]
pub struct Tone {
    indoor: bool,
    loudness: f32,
}

/// (file, heard indoors, loudness) of the background loops.
const TONES: [(&str, bool, f32); 3] = [
    ("audio/ambience/wind.ogg", false, 0.35),
    ("audio/ambience/wind_indoor.ogg", true, 0.3),
    ("audio/ambience/indoor_room.ogg", true, 0.3),
];

/// Starts the loops silent; `fade_ambience` brings up the ones that fit where you are.
pub fn start_ambience(mut commands: Commands, assets: Res<AssetServer>) {
    for (path, indoor, loudness) in TONES {
        commands.spawn((
            Tone { indoor, loudness },
            AudioPlayer::new(assets.load(path)),
            PlaybackSettings::LOOP.with_volume(Volume::Linear(0.0)),
        ));
    }
}

/// Fades the indoor tones in and the outdoor wind out when you step indoors, and back when you leave.
pub fn fade_ambience(
    time: Res<Time>,
    interiors: Res<Interiors>,
    player: Single<&Player>,
    mut tones: Query<(&Tone, &mut AudioSink)>,
    mut inside: Local<f32>,
    settings: Res<crate::settings::Settings>,
) {
    let target = if interiors.contains(player.body.position) {
        1.0
    } else {
        0.0
    };
    let step = TONE_FADE * time.delta_secs();
    *inside += (target - *inside).clamp(-step, step);
    for (tone, mut sink) in &mut tones {
        let mix = if tone.indoor { *inside } else { 1.0 - *inside };
        sink.set_volume(Volume::Linear(
            mix * tone.loudness * settings.master * settings.effects,
        ));
    }
}

/// Puts the ears on the player's camera.
pub fn add_listener(mut commands: Commands, cameras: Query<Entity, Added<PlayerCamera>>) {
    for camera in &cameras {
        commands
            .entity(camera)
            .insert(SpatialListener::new(EAR_GAP));
    }
}

/// Plays one single-shot clip for every round fired, so full-auto is a stream of slightly different
/// single shots, the reload clip when a reload starts and a dry click when the gun is empty.
pub fn play_gun_sounds(
    mut commands: Commands,
    time: Res<Time>,
    mut sfx: ResMut<Sfx>,
    mut events: EventReader<GunSound>,
    interiors: Res<Interiors>,
    player: Single<&Player>,
    mut last_shot_gap: Local<f32>,
) {
    *last_shot_gap = (*last_shot_gap + time.delta_secs()).min(1.0);
    // The shooter is the player, so the room they stand in decides which version plays.
    let indoors = interiors.contains(player.body.position);
    for event in events.read() {
        // Avoid piling up multiple long indoor reverb decoders inside the same 55 ms window.
        if indoors && matches!(*event, GunSound::Shot(_)) && *last_shot_gap < 0.055 {
            continue;
        }
        if matches!(*event, GunSound::Shot(_)) {
            *last_shot_gap = 0.0;
        }
        let (key, pitch, gain) = match *event {
            GunSound::Shot(kind) if indoors => (
                Key::ShotRoom(group(kind)),
                SHOT_PITCH_SPREAD,
                SHOT_GAIN_SPREAD,
            ),
            GunSound::Shot(kind) => (Key::Shot(group(kind)), SHOT_PITCH_SPREAD, SHOT_GAIN_SPREAD),
            GunSound::Reload(kind) => (Key::Reload(group(kind)), 0.0, 0.0),
            GunSound::Dry(kind) => (Key::Dry(group(kind)), 0.0, SHOT_GAIN_SPREAD),
        };
        let volume = match key {
            Key::Shot(Group::M4) | Key::ShotRoom(Group::M4) => M4_VOLUME,
            _ => 1.0,
        };
        if let Some(clip) = sfx.roll(key, pitch, gain) {
            emit(&mut commands, clip, volume, None);
        }
    }
}

/// What a zombie said last and when it will next speak up on its own.
#[derive(Component)]
pub struct Voice {
    state: ZombieState,
    down: bool,
    next_moan: f32,
}

/// Gives every new zombie a voice, with its first moan at a different time from its neighbours.
pub fn give_voices(
    mut commands: Commands,
    mut sfx: ResMut<Sfx>,
    new: Query<(Entity, &ZombieBrain), Added<ZombieBrain>>,
) {
    for (zombie, brain) in &new {
        let wait = MOAN_EVERY.0 + (sfx.rng.signed() * 0.5 + 0.5) * (MOAN_EVERY.1 - MOAN_EVERY.0);
        commands.entity(zombie).insert(Voice {
            state: brain.0.state,
            down: false,
            next_moan: wait,
        });
    }
}

/// Zombies cry out when they notice something, attack or get knocked down, and now and then
/// groan or growl on their own. Women and men use their own clips.
pub fn play_zombie_voices(
    time: Res<Time>,
    mut commands: Commands,
    mut sfx: ResMut<Sfx>,
    mut zombies: Query<(&ZombieBrain, &ZombieVariant, &GlobalTransform, &mut Voice)>,
    interiors: Res<Interiors>,
    player: Single<&Player>,
) {
    let you = player.body.position;
    let dt = time.delta_secs().min(MAX_STEP_SECONDS);
    for (brain, variant, place, mut voice) in &mut zombies {
        let state = brain.0.state;
        let down = brain.0.is_down();
        let mut cue = None;
        if state != voice.state {
            cue = match state {
                ZombieState::Suspicious | ZombieState::Chase => Some(Cue::Alert),
                ZombieState::Attack => Some(Cue::Attack),
                _ => None,
            };
        }
        let mouth = if brain.0.kind() == Archetype::Crawler { 0.3 } else { 1.5 };
        let at = place.translation() + Vec3::Y * mouth;
        let female = is_female(variant.0.body);
        if down && !voice.down {
            let thud = if indoors(&interiors, place.translation()) {
                Key::ThudRoom
            } else {
                Key::Thud
            };
            if let Some(clip) = sfx.roll(thud, VOICE_PITCH_SPREAD, 0.0) {
                emit(
                    &mut commands,
                    clip,
                    VOICE_GAIN * through_wall(&interiors, you, place.translation()),
                    Some(place.translation()),
                );
            }
        }
        voice.state = state;
        voice.down = down;

        voice.next_moan -= dt;
        if voice.next_moan <= 0.0 {
            let (from, to) = if state == ZombieState::Chase {
                GROWL_EVERY
            } else {
                MOAN_EVERY
            };
            voice.next_moan = from + (sfx.rng.signed() * 0.5 + 0.5) * (to - from);
            if cue.is_none() && !down && state != ZombieState::Attack {
                cue = Some(if state == ZombieState::Chase {
                    Cue::Growl
                } else {
                    Cue::Moan
                });
            }
        }
        // Its breath is for the scream (`special_zombies.rs`).
        let Some(cue) = cue.filter(|_| !brain.0.scream().is_on()) else { continue };
        if let Some((handle, speed, gain)) = sfx.roll(
            voice_key(indoors(&interiors, at), female, cue),
            VOICE_PITCH_SPREAD,
            0.0,
        ) {
            // Big zombies sound deeper, small ones higher.
            let pitch = speed / variant.0.scale.max(0.5);
            emit(
                &mut commands,
                (handle, pitch, gain),
                VOICE_GAIN * through_wall(&interiors, you, at),
                Some(at),
            );
        }
    }
}

/// The most hit sounds and cries played in one frame, so a shotgun blast is not a wall of noise.
const MAX_HIT_SOUNDS_PER_FRAME: usize = 3;

/// A bullet in flesh, by the part of the body it hit; a head that is shot to death bursts instead.
/// The zombie cries out when hit and when it dies (a burst head makes no cry). Bullets in walls and
/// floor make their own sounds.
pub fn play_hit_sounds(
    mut commands: Commands,
    mut sfx: ResMut<Sfx>,
    mut zombie_shots: EventReader<ZombieShot>,
    mut surface_shots: EventReader<SurfaceShot>,
    interiors: Res<Interiors>,
    player: Single<&Player>,
) {
    let you = player.body.position;
    let mut cried = false;
    for (played, shot) in zombie_shots.read().enumerate() {
        let part = match shot.zone {
            Zone::Head => Part::Head,
            Zone::Chest | Zone::Belly => Part::Torso,
            Zone::ArmLeft | Zone::ArmRight => Part::Arm,
            Zone::LegLeft | Zone::LegRight => Part::Leg,
        };
        let burst = shot.killed && shot.zone == Zone::Head;
        if played < MAX_HIT_SOUNDS_PER_FRAME {
            let key = if burst {
                Key::Explode
            } else {
                Key::Flesh(part)
            };
            if let Some(clip) = sfx.roll(key, VOICE_PITCH_SPREAD, 0.1) {
                emit(
                    &mut commands,
                    clip,
                    through_wall(&interiors, you, shot.at),
                    Some(shot.at),
                );
            }
        }
        let cue = match (shot.killed, burst) {
            (true, true) => None,
            (true, false) => Some(Cue::Death),
            (false, _) => Some(Cue::Hit),
        };
        if let (Some(cue), false) = (cue, cried) {
            cried = true;
            let female = is_female(shot.body);
            if let Some(clip) = sfx.roll(
                voice_key(indoors(&interiors, shot.at), female, cue),
                VOICE_PITCH_SPREAD,
                0.0,
            ) {
                emit(
                    &mut commands,
                    clip,
                    VOICE_GAIN * through_wall(&interiors, you, shot.at),
                    Some(shot.at),
                );
            }
        }
    }
    for shot in surface_shots.read().take(MAX_HIT_SOUNDS_PER_FRAME) {
        let key = if shot.floor { Key::Ground } else { Key::Wall };
        if let Some(clip) = sfx.roll(key, 0.08, 0.1) {
            emit(
                &mut commands,
                clip,
                through_wall(&interiors, you, shot.at),
                Some(shot.at),
            );
        }
    }
}
