//! First-person player: mouse look, WASD movement, jumping, the camera, and the whole soldier
//! body with its hands on the gun.
//!
//! The body is the rigged BAMEN soldier (`models/soldier/soldier_player.glb`), skinned and
//! posed every frame by `zs_core::fp_rig`: the stance, the spine following the look, the feet
//! stepping on the ground and both hands put on the gun by two-bone IK with the grips fitted in
//! Blender. The head and neck are drawn only into shadows, so the camera inside the head never
//! sees them.

use std::f32::consts::PI;

use bevy::gltf::GltfAssetLabel;
use bevy::input::mouse::AccumulatedMouseMotion;
use bevy::prelude::*;
use bevy::render::view::{NoFrustumCulling, RenderLayers};
use bevy::window::{CursorGrabMode, PrimaryWindow};
use zs_core::fp_rig::{self, BodyState, Feet, Grip, HandGoal, RigInput, StanceMix};
use zs_core::gun_action::{self, GunCycle, Swap};
use zs_core::math3 as m3;
use zs_core::soldier_data as soldier;
use zs_core::weapon_hold;
use zs_core::Wetness;
use zs_core::{
    Aim, Armory, Bodycam, EyeLevel, Gait, Hand, HandSway, HeadBob, Held, MoveInput, PlayerBody, ReloadBlend,
    ReloadMotion, SightOutput, SwayInput, Vec2 as Ground, Viewport, WeaponSway,
};

use crate::shared::{ArenaRes, MAX_STEP_SECONDS, MoveConfigRes, NoiseBus, SwayConfigRes};
use crate::touch::TouchWalk;
use crate::water_fx::Splash;
use crate::weapons::{WeaponPivot, WeaponSocket, turn_rate};

/// Camera height above the floor when standing, in metres: the soldier's eyes behind his
/// visor (`zs_core::fp_rig::eye_height` gives 1.645 for the standing pose).
pub const EYE_HEIGHT: f32 = 1.65;
/// How fast ducking and lying down move you (of walking).
const CROUCH_SPEED: f32 = 0.55;
const PRONE_SPEED: f32 = 0.25;
/// From the eyes to the top of the helmet, in metres: the body is this much taller than the
/// camera is high, for doorways and ceilings.
const HEAD_ABOVE_EYES: f32 = 0.155;
/// Render layer of the parts drawn only into shadows (the head and neck).
pub const SHADOW_ONLY_LAYER: usize = 1;

/// Standing, ducking or lying down. C ducks, Z goes prone, the same key again stands back up.
#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub enum Stance {
    #[default]
    Stand,
    Crouch,
    Prone,
}

impl Stance {
    /// How much of a zombie's sight range still reaches you.
    pub fn visibility(self) -> f32 {
        match self {
            Self::Stand => 1.0,
            Self::Crouch => 0.7,
            Self::Prone => 0.45,
        }
    }

    /// How much of a footstep's noise is left.
    pub fn quietness(self) -> f32 {
        match self {
            Self::Stand => 1.0,
            Self::Crouch => 0.6,
            Self::Prone => 0.35,
        }
    }

    /// The soldier's pose for this stance.
    fn mix(self) -> StanceMix {
        match self {
            Self::Stand => StanceMix::default(),
            Self::Crouch => StanceMix { crouch: 1.0, prone: 0.0 },
            Self::Prone => StanceMix { crouch: 0.0, prone: 1.0 },
        }
    }
}

/// Eye height of each stance, worked out once from the soldier's poses.
#[derive(Resource, Clone, Copy)]
pub struct StanceEyes {
    stand: f32,
    crouch: f32,
    prone: f32,
}

impl Default for StanceEyes {
    fn default() -> Self {
        Self {
            stand: EYE_HEIGHT,
            crouch: fp_rig::eye_height(Stance::Crouch.mix()),
            prone: fp_rig::eye_height(Stance::Prone.mix()),
        }
    }
}

impl StanceEyes {
    fn of(self, stance: Stance) -> f32 {
        match stance {
            Stance::Stand => self.stand,
            Stance::Crouch => self.crouch,
            Stance::Prone => self.prone,
        }
    }

    /// How far into crouching and lying down the body is when the eyes are at `eye`.
    fn mix_at(self, eye: f32) -> StanceMix {
        if eye >= self.crouch {
            StanceMix {
                crouch: ((self.stand - eye) / (self.stand - self.crouch)).clamp(0.0, 1.0),
                prone: 0.0,
            }
        } else {
            let prone = ((self.crouch - eye) / (self.crouch - self.prone)).clamp(0.0, 1.0);
            StanceMix { crouch: 1.0 - prone, prone }
        }
    }
}

/// The soldier model: a child of the player, turned to face -z and scaled to size.
#[derive(Component)]
pub struct BodyModel;

const SOLDIER_MODEL: &str = "models/soldier/soldier_player.glb";

/// The soldier's bones once the model has loaded, in `zs_core::soldier_data::BONES` order.
#[derive(Component)]
pub struct SoldierBones(pub [Entity; soldier::BONE_COUNT]);

/// The soldier's head: his own eyes do not see it, only its shadow, until he is seen from behind.
#[derive(Component)]
pub struct HeadMesh;

/// What the rig needs from frame to frame: the stepping feet, each hand's eased grip, and the
/// last posed skeleton (for the magazine carried to and from the pouch).
#[derive(Component, Default)]
pub struct SoldierRig {
    feet: Feet,
    hand_weight: [f32; 2],
    /// The fingers as shown last frame: they close and open instead of snapping between grips.
    fingers: Option<[[m3::Quat; 15]; 2]>,
    /// The posed skeleton in player space, from the last frame posed.
    pub posed: Option<[m3::Pose; soldier::BONE_COUNT]>,
    /// The gun in hand relative to the right hand bone, while that hand is off the grip to work
    /// the bolt. `None` while it holds the grip, which decides where the gun is.
    pub gun_off_hand: Option<m3::Pose>,
}

/// Radians turned per pixel of mouse movement.
const MOUSE_SENSITIVITY: f32 = 0.0022;

/// Looking through a scope turns this much faster than the plain zoom would, so it is not
/// sluggish (1.3 is 30 percent faster).
const SCOPE_SENSITIVITY_BOOST: f32 = 1.3;

/// How far up the sights must be before the mouse moves them instead of the camera.
const SIGHT_STEER_MIN_AIM: f32 = 0.02;

/// How far up or down the player can look, in radians.
pub const PITCH_LIMIT: f32 = 1.5;
/// Seed for the gun's random recoil twist.
const RECOIL_SEED: u32 = 1911;
/// Vertical field of view in degrees.
pub const FIELD_OF_VIEW_DEGREES: f32 = 80.0;
/// Where the right hand rests in front of the camera with nothing in it, in metres: right, up
/// and toward the camera. The left hand is its mirror.
const HAND_REST_RIGHT: Vec3 = Vec3::new(0.19, -0.2, -0.31);
/// How fast a hand takes hold of or lets go of the gun, per second.
const HAND_GRAB_RATE: f32 = 9.0;
/// How fast the fingers change from one grip to another, per second.
const FINGER_RATE: f32 = 16.0;
/// How far empty hands drop out of view while a gun is drawn or put away, in metres.
const HANDS_LOWERED: f32 = 0.35;

/// Where `hand` rests, relative to the camera.
fn hand_rest(hand: Hand) -> Vec3 {
    match hand {
        Hand::Left => Vec3::new(-HAND_REST_RIGHT.x, HAND_REST_RIGHT.y, HAND_REST_RIGHT.z),
        Hand::Right => HAND_REST_RIGHT,
    }
}

/// The player: body state from `zs_core` plus where they are looking up or down.
#[derive(Component)]
pub struct Player {
    pub body: PlayerBody,
    /// Standing, ducking or prone: zombies see and hear a low player less.
    pub stance: Stance,
    /// Where the camera is between the stances, as a blend of the soldier's poses.
    pub stance_mix: StanceMix,
    pub bob: HeadBob,
    pub sway: HandSway,
    pub pitch: f32,
    /// What is in hand and how many rounds are left.
    pub armory: Armory,
    /// Springs that make the gun and camera loose.
    pub bodycam: Bodycam,
    /// How far the sights are up.
    pub aim: Aim,
    /// How fast the view turned last frame (yaw left, pitch up), in rad/s.
    pub look_rate: Ground,
    /// How the sights sway while aimed (see `zs_core::sway`).
    pub sights: WeaponSway,
    /// Where the sway put the sights last frame.
    pub sight: SightOutput,
    /// The magazine change as it is shown (eased back when a reload is cut short).
    pub reload_blend: ReloadBlend,
    /// The reload with the bolt, slide or pump working after a shot on top.
    pub reload_shown: ReloadMotion,
    pub gun_cycle: GunCycle,
    /// Carries the hands over from one gun to the next.
    pub swap: Swap,
}

/// One hand's goal in front of the camera. Its `Transform` (a child of the camera) is where
/// the palm goes, in hand space: palm centre at the origin, fingers toward -z, arm toward +z.
/// The soldier's arm is solved to it every frame. Things held in the hand hang from it.
#[derive(Component)]
pub struct HandRig(pub Hand);

/// How a hand holds: how firmly it follows its [`HandRig`] (0 lets the arm hang), the grip its
/// fingers make, and how far it may slide back along the gun (camera space).
#[derive(Component, Clone, Copy)]
pub struct HandHold {
    pub weight: f32,
    pub grip: Grip,
    pub slide: Vec3,
}

/// Marks the first-person camera, a child of the player.
#[derive(Component)]
pub struct PlayerCamera;

fn to_m3(v: Vec3) -> m3::Vec3 {
    m3::Vec3::new(v.x, v.y, v.z)
}

fn from_m3(v: m3::Vec3) -> Vec3 {
    Vec3::new(v.x, v.y, v.z)
}

fn quat_to_m3(q: Quat) -> m3::Quat {
    m3::Quat::from_array(q.to_array())
}

fn quat_from_m3(q: m3::Quat) -> Quat {
    Quat::from_array(q.to_array())
}

fn pose_of(transform: &Transform) -> m3::Pose {
    m3::Pose::new(quat_to_m3(transform.rotation), to_m3(transform.translation))
}

/// How the soldier's model stands in the player's frame.
pub fn body_stand() -> Transform {
    Transform::from_rotation(Quat::from_rotation_y(PI)).with_scale(Vec3::splat(soldier::SCALE))
}

/// Spawns the player at the south end of the room, facing north.
pub fn spawn_player(mut commands: Commands, assets: Res<AssetServer>, arena: Res<ArenaRes>) {
    let start = if crate::map::is_on() {
        crate::map::start(&arena.0)
    } else {
        Ground::new(0.0, 15.0)
    };
    let body_scene = SceneRoot(assets.load(GltfAssetLabel::Scene(0).from_asset(SOLDIER_MODEL)));
    commands
        .spawn((
            Player {
                body: PlayerBody::new(start, 0.0),
                bob: HeadBob::default(),
                sway: HandSway::default(),
                pitch: 0.0,
                armory: Armory::new(RECOIL_SEED),
                bodycam: Bodycam::new(),
                aim: Aim::new(),
                look_rate: Ground::ZERO,
                sights: WeaponSway::new(),
                sight: SightOutput::default(),
                stance: Stance::Stand,
                stance_mix: StanceMix::default(),
                reload_blend: ReloadBlend::default(),
                reload_shown: ReloadMotion::IDLE,
                gun_cycle: GunCycle::default(),
                swap: Swap::default(),
            },
            Transform::from_xyz(start.x, 0.0, start.y),
            Visibility::default(),
        ))
        .with_children(|parent| {
            // The soldier file faces +z and the game's forward is -z; `soldier_data` measures
            // everything in this turned and scaled frame, which is the player's own.
            parent.spawn((BodyModel, SoldierRig::default(), body_scene, body_stand()));
            parent
                .spawn((
                    PlayerCamera,
                    Camera3d::default(),
                    Projection::Perspective(PerspectiveProjection {
                        fov: FIELD_OF_VIEW_DEGREES.to_radians(),
                        // Close enough to see a gun held right in front of the eyes.
                        near: 0.03,
                        ..default()
                    }),
                    Transform::from_xyz(0.0, EYE_HEIGHT, 0.0),
                    Visibility::default(),
                ))
                .with_children(|camera| {
                    for hand in [Hand::Left, Hand::Right] {
                        camera.spawn((
                            HandRig(hand),
                            HandHold {
                                weight: 1.0,
                                grip: Grip::Relaxed,
                                slide: Vec3::ZERO,
                            },
                            Transform::from_translation(hand_rest(hand)),
                            Visibility::default(),
                        ));
                    }
                });
        });
}

/// Once the soldier model has loaded: finds its bones by their names in the file, keeps the
/// head and neck out of the camera (they still cast a shadow), stops the skinned meshes from
/// being culled by their rest pose, and hangs the guns from the right hand.
pub fn bind_soldier(
    mut commands: Commands,
    bodies: Query<Entity, (With<BodyModel>, Without<SoldierBones>)>,
    children: Query<&Children>,
    names: Query<&Name>,
    meshes: Query<(), With<Mesh3d>>,
    socket: Option<Single<Entity, With<WeaponSocket>>>,
) {
    for body in &bodies {
        let mut bones = [Entity::PLACEHOLDER; soldier::BONE_COUNT];
        let mut found = 0;
        let mut head_nodes = Vec::new();
        for entity in children.iter_descendants(body) {
            let Ok(name) = names.get(entity) else {
                continue;
            };
            if name.as_str().starts_with("fp_head_") {
                head_nodes.push(entity);
            }
            if let Some(i) = soldier::BONES.iter().position(|b| b.name == name.as_str()) {
                if bones[i] == Entity::PLACEHOLDER {
                    found += 1;
                }
                bones[i] = entity;
            }
        }
        if found < soldier::BONE_COUNT {
            // Still loading.
            continue;
        }
        for entity in children.iter_descendants(body) {
            if meshes.contains(entity) {
                // The skin is bent far from its rest pose (lying down, arms up), so its rest
                // bounds say nothing about where it is drawn.
                commands.entity(entity).insert(NoFrustumCulling);
            }
        }
        for node in head_nodes {
            for entity in children.iter_descendants(node) {
                if meshes.contains(entity) {
                    commands
                        .entity(entity)
                        .insert((HeadMesh, RenderLayers::layer(SHADOW_ONLY_LAYER)));
                }
            }
        }
        if let Some(socket) = &socket {
            let hand = bones[soldier::ARMS[1][3]];
            // The hand bone's frame is scaled down with the model (`ROOT_SCALE`); the socket
            // scales back up so the guns under it are in metres.
            commands.entity(**socket).insert(Transform::from_scale(Vec3::splat(1.0 / soldier::ROOT_SCALE)));
            commands.entity(hand).add_child(**socket);
            commands.entity(**socket).insert(crate::weapons::SocketOnHand);
        }
        commands.entity(body).insert(SoldierBones(bones));
    }
}

/// Click to capture the mouse, Escape to give it back.
pub fn cursor_grab(
    mut window: Single<&mut Window, With<PrimaryWindow>>,
    mouse: Res<ButtonInput<MouseButton>>,
    keys: Res<ButtonInput<KeyCode>>,
) {
    if mouse.just_pressed(MouseButton::Left) {
        // Windows cannot lock the cursor in place, but confining it still
        // gives raw mouse movement, which is all the look code reads.
        window.cursor_options.grab_mode = if cfg!(windows) {
            CursorGrabMode::Confined
        } else {
            CursorGrabMode::Locked
        };
        window.cursor_options.visible = false;
    }
    if keys.just_pressed(KeyCode::Escape) {
        window.cursor_options.grab_mode = CursorGrabMode::None;
        window.cursor_options.visible = true;
    }
}

/// Reads input, moves the body through `zs_core`, and places the camera.
pub fn drive_player(
    time: Res<Time>,
    keys: Res<ButtonInput<KeyCode>>,
    motion: Res<AccumulatedMouseMotion>,
    window: Single<&Window, With<PrimaryWindow>>,
    arena: Res<ArenaRes>,
    config: Res<MoveConfigRes>,
    sway_config: Res<SwayConfigRes>,
    eyes: Res<StanceEyes>,
    touch_walk: Res<TouchWalk>,
    mut noise: ResMut<NoiseBus>,
    mut splashes: EventWriter<Splash>,
    mut steps: EventWriter<crate::shared::PlayerStep>,
    mut eye: Local<Option<EyeLevel>>,
    mut player: Single<(&mut Player, &mut Transform), Without<PlayerCamera>>,
    mut camera: Single<&mut Transform, With<PlayerCamera>>,
) {
    let _span = crate::perf::span("drive_player");
    let dt = time.delta_secs().min(MAX_STEP_SECONDS);
    let (player, transform) = &mut *player;

    // How far the view turned this frame, for the hands to lag behind.
    let mut look = Ground::ZERO;
    if window.cursor_options.grab_mode != CursorGrabMode::None {
        // Zoomed in, the same mouse movement sweeps more of the screen, so turn slower.
        let mut scoped = false;
        let aim_fov = match player.armory.equipped() {
            // Through a scope you track the lens, which zooms far more than the screen.
            Held::Gun(kind) => {
                let spec = kind.spec();
                scoped = spec.scope_fov_degrees.is_some();
                spec.scope_fov_degrees.unwrap_or(spec.aim_fov_degrees)
            }
            Held::Hands => FIELD_OF_VIEW_DEGREES,
        };
        let mut sensitivity =
            MOUSE_SENSITIVITY * player.aim.look_scale(FIELD_OF_VIEW_DEGREES, aim_fov);
        if scoped {
            sensitivity *= 1.0 + (SCOPE_SENSITIVITY_BOOST - 1.0) * player.aim.blend();
        }
        let turn = -motion.delta.x * sensitivity;
        let tilt = -motion.delta.y * sensitivity;
        look = Ground::new(turn, tilt);
        // Looking down the sights the mouse slides the sights across the screen and the camera
        // stays still until they are at the lines in `SwayConfig` (10 percent left, right,
        // up and down); the rest of the movement is the camera's. With the sights down the whole
        // movement is the camera's.
        let (camera_turn, camera_tilt) = if player.aim.blend() > SIGHT_STEER_MIN_AIM {
            let viewport = Viewport::new(
                player
                    .aim
                    .fov_degrees(FIELD_OF_VIEW_DEGREES, aim_fov)
                    .to_radians(),
                window.width() / window.height().max(1.0),
            );
            player.sights.steer(turn, tilt, &sway_config.0, &viewport)
        } else {
            (turn, tilt)
        };
        player.body.yaw += camera_turn;
        player.pitch = (player.pitch + camera_tilt).clamp(-PITCH_LIMIT, PITCH_LIMIT);
    }

    let mut wish = Ground::ZERO;
    if keys.pressed(KeyCode::KeyW) {
        wish.y += 1.0;
    }
    if keys.pressed(KeyCode::KeyS) {
        wish.y -= 1.0;
    }
    if keys.pressed(KeyCode::KeyD) {
        wish.x += 1.0;
    }
    if keys.pressed(KeyCode::KeyA) {
        wish.x -= 1.0;
    }
    // The touch stick is analog; the body clamps the sum to full speed.
    wish += touch_walk.0;
    // Looking down the sights slows you down and rules out sprinting.
    wish = wish * player.aim.walk_scale();
    let mut wanted = player.stance;
    if keys.just_pressed(KeyCode::KeyC) {
        wanted = if wanted == Stance::Crouch {
            Stance::Stand
        } else {
            Stance::Crouch
        };
    }
    if keys.just_pressed(KeyCode::KeyZ) {
        wanted = if wanted == Stance::Prone {
            Stance::Stand
        } else {
            Stance::Prone
        };
    }
    // Getting up needs room: under a low ceiling (a crawl space, a table) you stay down.
    let room = player.body.headroom(&arena.0);
    if eyes.of(wanted) + HEAD_ABOVE_EYES <= room {
        player.stance = wanted;
    }
    let stance = player.stance;
    // Ducking takes a swimmer down, it does not slow the arms and legs.
    let was = player.body.water(&arena.0, EYE_HEIGHT);
    let swims = was.wetness == Wetness::Swimming;
    let stance_speed = match stance {
        _ if swims => 1.0,
        Stance::Stand => 1.0,
        Stance::Crouch => CROUCH_SPEED,
        Stance::Prone => PRONE_SPEED,
    };
    let target_eye = eyes.of(stance);
    let current_eye = eye.get_or_insert(EyeLevel::at(EYE_HEIGHT)).update(target_eye, dt);
    // Doorways, ceilings and stairwells are checked against the body as it is now.
    player.body.set_body_height(current_eye.max(target_eye) + HEAD_ABOVE_EYES);
    player.stance_mix = eyes.mix_at(current_eye);
    let standing = stance == Stance::Stand;
    wish = wish * stance_speed;
    let jump = keys.pressed(KeyCode::Space) && standing;
    let gait = if keys.pressed(KeyCode::ShiftLeft) && !player.aim.wants() && standing {
        Gait::Sprint
    } else {
        Gait::Walk
    };

    if let Some(mut footstep) =
        player
            .body
            .step(MoveInput { wish, gait, jump }, &config.0, &arena.0, dt)
    {
        let at = player.body.position;
        let depth = player.body.water(&arena.0, EYE_HEIGHT).depth;
        if depth > 0.02
            && let Some(level) = arena.0.water_level(at)
        {
            let fell_in = was.depth <= 0.0 && depth > 0.5;
            let size = if fell_in { Splash::BODY } else { Splash::FOOT };
            splashes.write(Splash { at: Vec3::new(at.x, level, at.y), size });
        } else {
            steps.write(crate::shared::PlayerStep {
                sprint: gait == Gait::Sprint,
                quiet: stance.quietness(),
            });
        }
        footstep.radius *= stance.quietness();
        noise.0.push(footstep);
    }

    player.look_rate = turn_rate(look, dt);

    let at = player.body.position;
    transform.translation = Vec3::new(at.x, player.body.height(), at.y);
    transform.rotation = Quat::from_rotation_y(player.body.yaw);

    // No walking bob while the feet are off the floor.
    let speed = if player.body.is_grounded() {
        player.body.speed()
    } else {
        0.0
    };
    // The camera bob, the hands and the gun all follow the feet's stride.
    let stride_cycle = player.body.stride_cycle();
    let bob = player.bob.update(stride_cycle, speed, dt);
    let grounded = player.body.is_grounded();
    player.sway.update(
        SwayInput {
            speed,
            stride_cycle,
            grounded,
            look,
        },
        dt,
    );
    // The head turns about the neck: looking down brings the eyes forward and down, as the
    // soldier's skeleton does, so the camera stays inside his head.
    let head = from_m3(fp_rig::eye_offset(player.stance_mix, player.pitch));
    camera.translation = Vec3::new(bob.lateral, current_eye + bob.vertical + player.bodycam.landing_dip(), 0.0) + head;
    camera.rotation = Quat::from_euler(EulerRot::YXZ, 0.0, player.pitch, bob.roll);
}

/// Puts each hand's goal in front of the camera. Empty-handed, it follows [`HandSway`] (swing,
/// sprint pump, jump lift, turn lag). With a gun, it follows the gun and closes round it; the
/// pistols' support hand lets go while sprinting, and the arm drops to the side.
pub fn animate_hands(
    mut player: Single<&mut Player>,
    pivot: Single<&Transform, With<WeaponPivot>>,
    mut hands: Query<(&HandRig, &mut Transform, &mut HandHold), Without<WeaponPivot>>,
) {
    let held = player.armory.equipped();
    let raise = player.armory.raise();
    let shown = player.reload_shown;
    let palms = match held {
        Held::Gun(kind) => {
            [gun_action::left_palm(kind, shown), gun_action::right_palm(kind, shown)].map(|palm| pose_of(&pivot) * palm)
        }
        Held::Hands => [Hand::Left, Hand::Right].map(|hand| {
            let pose = player.sway.pose(hand);
            let down = Vec3::Y * HANDS_LOWERED * (1.0 - raise * raise * (3.0 - 2.0 * raise));
            m3::Pose::new(
                m3::Quat::from_euler_yxz(pose.yaw, pose.pitch, pose.roll),
                to_m3(hand_rest(hand) + Vec3::new(pose.x, pose.y, pose.z) - down),
            )
        }),
    };
    let palms = player.swap.update(held, palms, raise);
    for (rig, mut transform, mut hold) in &mut hands {
        let palm = palms[usize::from(rig.0 == Hand::Right)];
        transform.translation = from_m3(palm.position);
        transform.rotation = quat_from_m3(palm.rotation);
        if let Held::Gun(kind) = held {
            let gun = weapon_hold::hold(kind);
            let sprint = player.bodycam.sprint_blend().clamp(0.0, 1.0);
            hold.weight = if rig.0 == Hand::Left && gun.one_hand_sprint && shown.reach <= 0.0 {
                1.0 - sprint
            } else {
                1.0
            };
            hold.grip = if rig.0 == Hand::Left && player.reload_shown.reach > 0.0 {
                Grip::Gripping
            } else {
                Grip::Gun(kind)
            };
            hold.slide = if rig.0 == Hand::Left {
                pivot.rotation * Vec3::new(0.0, 0.0, gun.support_slide)
            } else {
                Vec3::ZERO
            };
            continue;
        }
        hold.weight = 1.0;
        hold.grip = Grip::Relaxed;
        hold.slide = Vec3::ZERO;
    }
}

/// Closes and opens the fingers in `locals` toward their new grip from how they were `shown`.
fn ease_fingers(shown: &mut Option<[[m3::Quat; 15]; 2]>, locals: &mut [m3::Quat; soldier::BONE_COUNT], dt: f32) {
    let follow = 1.0 - (-FINGER_RATE * dt).exp();
    let shown = shown.get_or_insert_with(|| soldier::FINGERS.map(|side| side.map(|bone| locals[bone])));
    for (hand, side) in shown.iter_mut().zip(&soldier::FINGERS) {
        for (finger, &bone) in hand.iter_mut().zip(side) {
            *finger = finger.slerp(locals[bone], follow);
            locals[bone] = *finger;
        }
    }
}

/// Poses the soldier: stance, look, feet and both arms, and writes every bone.
///
/// Runs after the hands' goals are set and before transforms spread down the hierarchy, so
/// the hands, the gun hanging from the right one and the camera all agree on the same frame.
pub fn pose_soldier(
    time: Res<Time>,
    arena: Res<ArenaRes>,
    player: Single<&Player>,
    camera: Single<&Transform, (With<PlayerCamera>, Without<SoldierBones>)>,
    pivot: Single<&Transform, (With<WeaponPivot>, Without<SoldierBones>)>,
    hands: Query<(&HandRig, &Transform, &HandHold), Without<SoldierBones>>,
    mut body: Single<(&SoldierBones, &mut SoldierRig)>,
    mut bones: Query<&mut Transform, (Without<PlayerCamera>, Without<HandRig>, Without<Player>, Without<WeaponPivot>)>,
) {
    let _span = crate::perf::span("pose_soldier");
    let dt = time.delta_secs().min(MAX_STEP_SECONDS);
    let (bone_entities, rig) = &mut *body;
    let camera_pose = pose_of(&camera);
    let mut goals = [None, None];
    for (hand, transform, hold) in &hands {
        let side = usize::from(hand.0 == Hand::Right);
        let eased = &mut rig.hand_weight[side];
        *eased += (hold.weight - *eased) * (1.0 - (-HAND_GRAB_RATE * dt).exp());
        goals[side] = Some(HandGoal {
            palm: camera_pose * pose_of(transform),
            weight: *eased,
            grip: hold.grip,
            slide: quat_to_m3(camera.rotation) * to_m3(hold.slide),
        });
    }

    let walker = &player.body;
    let feet = rig.feet.update(
        &BodyState {
            position: walker.position,
            height: walker.height(),
            yaw: walker.yaw,
            velocity: walker.velocity,
            grounded: walker.is_grounded(),
            stance: player.stance_mix,
        },
        &arena.0,
        dt,
    );
    let two_handed = match player.armory.equipped() {
        Held::Gun(kind) => {
            if weapon_hold::hold(kind).one_hand_sprint {
                0.0
            } else {
                1.0
            }
        }
        Held::Hands => 0.0,
    };
    let mut out = fp_rig::solve(&RigInput {
        stance: player.stance_mix,
        pitch: player.pitch,
        eye: to_m3(camera.translation),
        hands: goals,
        feet,
        reload: player.reload_shown,
        two_handed,
        stride: walker.stride_cycle(),
        swing: (walker.speed() / 4.6).clamp(0.0, 1.0),
    });

    ease_fingers(&mut rig.fingers, &mut out.locals, dt);
    let right_hand = out.globals[soldier::ARMS[1][3]];
    rig.gun_off_hand =
        (player.reload_shown.bolt_hand > 0.0).then(|| right_hand.inverse() * camera_pose * pose_of(&pivot));

    write_bones(bone_entities, &out, |entity, turn, place| {
        let Ok(mut transform) = bones.get_mut(entity) else {
            return;
        };
        transform.rotation = turn;
        if let Some(place) = place {
            transform.translation = place;
        }
    });
    rig.posed = Some(out.globals);
}

/// Hands each bone's rotation, and the hips' place, to `write`.
pub fn write_bones(bones: &SoldierBones, out: &fp_rig::RigOutput, mut write: impl FnMut(Entity, Quat, Option<Vec3>)) {
    for (i, &entity) in bones.0.iter().enumerate() {
        if i == soldier::HIPS {
            // Player space into the frame of the node above the hips.
            let turn = m3::Quat::from_array(soldier::ROOT_TURN).inverse();
            let hips = out.globals[soldier::HIPS];
            let local = turn * (hips.position - m3::Vec3::from_array(soldier::ROOT_SHIFT));
            write(entity, quat_from_m3((turn * hips.rotation).normalize()), Some(from_m3(local) / soldier::ROOT_SCALE));
        } else {
            write(entity, quat_from_m3(out.locals[i]), None);
        }
    }
}
