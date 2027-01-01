//! Pure game logic for RadDead.
//!
//! Everything here is plain Rust with no engine dependency, so it can be
//! tested on any machine without a window or a GPU. The Bevy crate `zs_game`
//! is a thin shell that feeds input in and draws what comes out.
//!
//! The ground plane uses [`Vec2`] where `x` is world x and `y` is world z.
//! Yaw 0 faces world north (`-z`) and a positive yaw turns left.

#![forbid(unsafe_code)]

pub mod aim;
pub mod arena;
pub mod attack;
pub mod bodycam;
pub mod crawl;
pub mod crowd;
pub mod director;
pub mod dismember;
pub mod foot_plant;
pub mod fp_rig;
pub mod grip_data;
pub mod gun_action;
pub mod health;
pub mod hit;
pub mod ik;
pub mod loot;
pub mod math;
pub mod math3;
pub mod motion;
pub mod movement;
pub mod nav;
pub mod perception;
pub mod pick;
pub mod placements;
pub mod population;
pub mod ragdoll;
pub mod reload;
pub mod rng;
pub mod skeleton;
pub mod soldier_data;
pub mod solid;
pub mod special;
pub mod sway;
pub mod throwable;
pub mod touch;
pub mod variation;
pub mod vehicle;
pub mod viewmodel;
pub mod walk;
mod walk_table;
pub mod water;
pub mod weapon;
pub mod weapon_hold;
pub mod weather;
pub mod zombie;
pub mod zombie_pose;

pub use aim::Aim;
pub use arena::{Aabb, Arena, Obstacle};
pub use bodycam::{Bodycam, BodycamInput, BodycamPose, EyeLevel};
pub use crowd::{Body, CrowdConfig, Knockdown};
pub use director::{Director, Phase};
pub use dismember::{LIMB_PARTS, Limbs, LossCase};
pub use health::PlayerHealth;
pub use hit::{BodyPart, Died, Hit, HitReport, HitSprings, HitTaken, KnockedDown, Limb, LimbLost, Reaction, Zone};
pub use math::Vec2;
pub use weather::{Front, Weather};
pub use motion::{AttackMix, Motion, MotionMix, motion_offset, style_of};
pub use movement::{BobOffset, Gait, HeadBob, MoveConfig, MoveInput, Noise, PlayerBody};
pub use nav::{FlowField, NavGrid};
pub use pick::NoRepeat;
pub use ragdoll::Ragdoll;
pub use fp_rig::{BodyState, Feet, FootGoal, Grip, HandGoal, RigInput, RigOutput, StanceMix};
pub use math3::{Pose, Quat, Vec3};
pub use gun_action::GunCycle;
pub use reload::{ReloadBlend, ReloadMotion, reload_for, reload_motion, shell_motion};
pub use rng::Rng;
pub use skeleton::{BoneId, Joint, JointLimit, Side};
pub use solid::{Solid, parse_solids, read_solids};
pub use sway::{SightInput, SightOutput, Spring, SwayConfig, Viewport, WeaponSway};
pub use touch::{
    Button as TouchButton, Frame as TouchFrame, Layout as TouchLayout,
    SIZE_RANGE as TOUCH_SIZE_RANGE, SLOTS as WEAPON_SLOTS, Touchpad, Tweaks as TouchTweaks,
};
pub use variation::{Archetype, Carriage, UPRIGHT_SHARE, Variant};
pub use viewmodel::{Hand, HandPose, HandSway, SwayInput};
pub use water::{Breath, WaterConfig, WaterEffect, WaterField, Wetness};
pub use weapon::{Armory, FireMode, Held, Shot, SprintPose, WeaponClass, WeaponKind, WeaponSpec};
pub use zombie::{ChaseRole, Posture, Stimuli, Zombie, ZombieConfig, ZombieState};
pub use vehicle::{Blow, Class, Controls, SPECS, Spec, Vehicle};
